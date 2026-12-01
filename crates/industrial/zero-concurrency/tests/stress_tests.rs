use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{mpsc, Arc};
use std::thread;
use std::time::{Duration, Instant};
use zero_concurrency::{
    channel, disruptor, spsc_channel, Backoff, DedicatedWorker, GenerationGate, MpmcRing,
    RecvError, TokenBucket, WorkStealingPool, WorkerMode,
};

struct DropTracked {
    val: usize,
    drops: Arc<AtomicUsize>,
}

impl Drop for DropTracked {
    fn drop(&mut self) {
        self.drops.fetch_add(1, Ordering::Relaxed);
    }
}

#[test]
fn spsc_million_items_fifo_and_drop_exact() {
    const TOTAL: usize = 1_000_000;
    let drops = Arc::new(AtomicUsize::new(0));
    let (mut tx, mut rx) = spsc_channel::<DropTracked>(4096);

    let prod_drops = Arc::clone(&drops);
    let prod = thread::spawn(move || {
        let mut backoff = Backoff::new();
        for i in 0..TOTAL {
            let mut item = DropTracked {
                val: i,
                drops: Arc::clone(&prod_drops),
            };
            while let Err(returned) = tx.try_push(item) {
                item = returned;
                backoff.snooze();
            }
            backoff.reset();
        }
    });

    let cons = thread::spawn(move || {
        let mut backoff = Backoff::new();
        let mut expected = 0usize;
        while expected < TOTAL {
            if let Some(item) = rx.try_pop() {
                assert_eq!(item.val, expected);
                expected += 1;
                backoff.reset();
            } else {
                backoff.snooze();
            }
        }
    });

    prod.join().unwrap();
    cons.join().unwrap();
    assert_eq!(drops.load(Ordering::Acquire), TOTAL);

    // Partial drain drop check: remaining items in ring must drop once.
    let partial_drops = Arc::new(AtomicUsize::new(0));
    let (mut p_tx, mut p_rx) = spsc_channel::<DropTracked>(1024);
    for i in 0..500 {
        p_tx.try_push(DropTracked {
            val: i,
            drops: Arc::clone(&partial_drops),
        })
        .ok()
        .unwrap();
    }
    for i in 0..123 {
        let item = p_rx.try_pop().unwrap();
        assert_eq!(item.val, i);
    }
    drop(p_tx);
    drop(p_rx);
    assert_eq!(partial_drops.load(Ordering::Acquire), 500);
}

#[test]
fn mpmc_4p4c_stress_sum_and_drop_exact() {
    const PRODUCERS: usize = 4;
    const CONSUMERS: usize = 4;
    const PER_PRODUCER: usize = 100_000;
    const TOTAL: usize = PRODUCERS * PER_PRODUCER;

    let drops = Arc::new(AtomicUsize::new(0));
    let ring = Arc::new(MpmcRing::<DropTracked>::new(2048));
    let consumed_count = Arc::new(AtomicUsize::new(0));
    let consumed_sum = Arc::new(AtomicUsize::new(0));

    let mut handles = Vec::new();
    for _ in 0..PRODUCERS {
        let r = Arc::clone(&ring);
        let d = Arc::clone(&drops);
        handles.push(thread::spawn(move || {
            let mut backoff = Backoff::new();
            for i in 0..PER_PRODUCER {
                let mut item = DropTracked {
                    val: i,
                    drops: Arc::clone(&d),
                };
                while let Err(returned) = r.try_push(item) {
                    item = returned;
                    backoff.snooze();
                }
                backoff.reset();
            }
        }));
    }

    for _ in 0..CONSUMERS {
        let r = Arc::clone(&ring);
        let cnt = Arc::clone(&consumed_count);
        let sum = Arc::clone(&consumed_sum);
        handles.push(thread::spawn(move || {
            let mut backoff = Backoff::new();
            let mut local_sum = 0usize;
            let mut local_cnt = 0usize;
            loop {
                if let Some(item) = r.try_pop() {
                    local_sum += item.val;
                    local_cnt += 1;
                    backoff.reset();
                } else {
                    if cnt.load(Ordering::Acquire) >= TOTAL {
                        break;
                    }
                    if local_cnt > 0 {
                        cnt.fetch_add(local_cnt, Ordering::AcqRel);
                        sum.fetch_add(local_sum, Ordering::Relaxed);
                        local_cnt = 0;
                        local_sum = 0;
                    }
                    backoff.snooze();
                }
            }
            if local_cnt > 0 {
                cnt.fetch_add(local_cnt, Ordering::AcqRel);
                sum.fetch_add(local_sum, Ordering::Relaxed);
            }
        }));
    }

    for h in handles {
        h.join().unwrap();
    }

    let expected_sum = PRODUCERS * (PER_PRODUCER * (PER_PRODUCER - 1) / 2);
    assert_eq!(consumed_count.load(Ordering::Acquire), TOTAL);
    assert_eq!(consumed_sum.load(Ordering::Acquire), expected_sum);
    assert_eq!(drops.load(Ordering::Acquire), TOTAL);

    // Partial drain drop check on MpmcRing.
    let partial_drops = Arc::new(AtomicUsize::new(0));
    let partial_ring = MpmcRing::<DropTracked>::new(512);
    for i in 0..300 {
        partial_ring
            .try_push(DropTracked {
                val: i,
                drops: Arc::clone(&partial_drops),
            })
            .ok()
            .unwrap();
    }
    for _ in 0..50 {
        let _ = partial_ring.try_pop().unwrap();
    }
    drop(partial_ring);
    assert_eq!(partial_drops.load(Ordering::Acquire), 300);
}

#[test]
fn disruptor_multi_consumer_backpressure_and_order() {
    const EVENTS: usize = 50_000;
    let (mut prod, mut consumers) = disruptor::<usize>(256, 2);
    let mut c1 = consumers.remove(0);
    let mut c2 = consumers.remove(0);

    let p_handle = thread::spawn(move || {
        let mut backoff = Backoff::new();
        for seq in 0..EVENTS {
            while !prod.try_publish_with(|slot| *slot = seq) {
                backoff.snooze();
            }
            backoff.reset();
        }
    });

    let c1_handle = thread::spawn(move || {
        let mut backoff = Backoff::new();
        let mut expected = 0usize;
        while expected < EVENTS {
            if let Some(val) = c1.try_read_with(|slot| *slot) {
                assert_eq!(val, expected);
                expected += 1;
                backoff.reset();
            } else {
                backoff.snooze();
            }
        }
    });

    let c2_handle = thread::spawn(move || {
        let mut backoff = Backoff::new();
        let mut expected = 0usize;
        while expected < EVENTS {
            if let Some(val) = c2.try_read_with(|slot| *slot) {
                assert_eq!(val, expected);
                expected += 1;
                if expected.is_multiple_of(1000) {
                    thread::yield_now();
                }
                backoff.reset();
            } else {
                backoff.snooze();
            }
        }
    });

    p_handle.join().unwrap();
    c1_handle.join().unwrap();
    c2_handle.join().unwrap();
}

#[test]
fn channel_blocking_batch_latest_and_disconnect() {
    let (tx, rx) = channel::<usize>(16);

    let tx_bg = tx.clone();
    let t = thread::spawn(move || {
        for i in 0..200 {
            tx_bg.send(i).unwrap();
        }
    });

    for i in 0..200 {
        assert_eq!(rx.recv().unwrap(), i);
    }
    t.join().unwrap();

    // Batch send & batch recv.
    let sent = tx.try_send_batch(&[10, 20, 30, 40]);
    assert_eq!(sent, 4);
    let mut batch = Vec::new();
    let recvd = rx.try_recv_batch(&mut batch, 8);
    assert_eq!(recvd, 4);
    assert_eq!(batch, vec![10, 20, 30, 40]);

    // Latest coalescing.
    for v in 1..=5 {
        tx.try_send(v).unwrap();
    }
    assert_eq!(rx.recv_latest().unwrap(), 5);
    assert!(rx.is_empty());

    // Non-blocking drop-oldest send never blocks when saturated.
    let (cap_tx, cap_rx) = channel::<usize>(2);
    for v in 0..10 {
        cap_tx.send_drop_oldest(v).unwrap();
    }
    assert_eq!(cap_rx.recv_latest().unwrap(), 9);
    assert!(cap_rx.is_empty());

    // Disconnect unblocking.
    drop(tx);
    assert_eq!(rx.recv(), Err(RecvError::Closed));
}

#[test]
fn dedicated_worker_fifo_and_latest_wins() {
    let sum = Arc::new(AtomicUsize::new(0));
    let sum_ref = Arc::clone(&sum);
    let fifo = DedicatedWorker::spawn("test-fifo", 64, WorkerMode::Fifo, move |n: usize| {
        sum_ref.fetch_add(n, Ordering::Relaxed);
    });
    for i in 1..=200 {
        fifo.send(i).unwrap();
    }
    fifo.shutdown();
    assert_eq!(sum.load(Ordering::Acquire), 20_100);

    // LatestWins coalescing + GenerationGate.
    let gate = GenerationGate::new();
    let g1 = gate.advance();
    let g2 = gate.advance();
    assert!(!gate.is_current(g1));
    assert!(gate.is_current(g2));

    let last_seen = Arc::new(AtomicUsize::new(0));
    let last_ref = Arc::clone(&last_seen);
    let latest =
        DedicatedWorker::spawn("test-latest", 64, WorkerMode::LatestWins, move |n: usize| {
            last_ref.store(n, Ordering::Release);
            thread::sleep(Duration::from_millis(5));
        });
    for i in 1..=20 {
        latest.send(i).unwrap();
    }
    latest.shutdown();
    assert_eq!(last_seen.load(Ordering::Acquire), 20);
}

#[test]
fn work_stealing_pool_10k_tasks_and_parallel_for_each() {
    let pool = WorkStealingPool::new(4);
    let total = Arc::new(AtomicUsize::new(0));

    let done = Arc::new(AtomicUsize::new(0));
    for i in 0..10_000usize {
        let t = Arc::clone(&total);
        let d = Arc::clone(&done);
        pool.execute(move || {
            t.fetch_add(i, Ordering::Relaxed);
            d.fetch_add(1, Ordering::Relaxed);
        });
    }

    let deadline = Instant::now() + Duration::from_secs(5);
    while done.load(Ordering::Acquire) < 10_000 && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(done.load(Ordering::Acquire), 10_000);
    assert_eq!(total.load(Ordering::Acquire), 10_000 * 9_999 / 2);

    // parallel_for_each
    let p_sum = Arc::new(AtomicUsize::new(0));
    let p_ref = Arc::clone(&p_sum);
    let items: Vec<usize> = (1..=2_000).collect();
    pool.parallel_for_each(items, move |v| {
        p_ref.fetch_add(v, Ordering::Relaxed);
    });
    assert_eq!(p_sum.load(Ordering::Acquire), 2_000 * 2_001 / 2);

    // execute_if_current skips stale generation.
    let gate = GenerationGate::new();
    let stale_gen = gate.advance();
    let _active_gen = gate.advance();
    let ran_stale = Arc::new(AtomicUsize::new(0));
    let ran_ref = Arc::clone(&ran_stale);
    pool.execute_if_current(&gate, stale_gen, move || {
        ran_ref.fetch_add(1, Ordering::Relaxed);
    });
    drop(pool);
    assert_eq!(ran_stale.load(Ordering::Acquire), 0);
}

#[test]
fn token_bucket_burst_refill_and_contention() {
    let bucket = TokenBucket::new(100.0, 1_000.0);
    let mut burst_ok = 0usize;
    for _ in 0..150 {
        if bucket.try_acquire(1) {
            burst_ok += 1;
        }
    }
    assert!((100..=105).contains(&burst_ok), "unexpected burst_ok={burst_ok}");

    thread::sleep(Duration::from_millis(60));
    let mut refilled = 0usize;
    while bucket.try_acquire(1) {
        refilled += 1;
    }
    assert!(refilled >= 20, "expected >= 20 refilled tokens, got {refilled}");

    // 8-thread contention on slow bucket must never exceed burst capacity.
    let contended = Arc::new(TokenBucket::new(500.0, 1.0));
    let acquired = Arc::new(AtomicUsize::new(0));
    let mut workers = Vec::new();
    for _ in 0..8 {
        let b = Arc::clone(&contended);
        let a = Arc::clone(&acquired);
        workers.push(thread::spawn(move || {
            for _ in 0..200 {
                if b.try_acquire(1) {
                    a.fetch_add(1, Ordering::Relaxed);
                }
            }
        }));
    }
    for w in workers {
        w.join().unwrap();
    }
    assert_eq!(acquired.load(Ordering::Acquire), 500);
}

#[test]
fn benchmark_throughput_vs_std_mpsc() {
    const N: usize = if cfg!(debug_assertions) {
        50_000
    } else {
        1_000_000
    };

    // 1. SpscRing
    let (mut s_tx, mut s_rx) = spsc_channel::<usize>(4096);
    let t0 = Instant::now();
    let p = thread::spawn(move || {
        let mut b = Backoff::new();
        for i in 0..N {
            while s_tx.try_push(i).is_err() {
                b.snooze();
            }
            b.reset();
        }
    });
    let c = thread::spawn(move || {
        let mut b = Backoff::new();
        let mut count = 0usize;
        while count < N {
            if s_rx.try_pop().is_some() {
                count += 1;
                b.reset();
            } else {
                b.snooze();
            }
        }
    });
    p.join().unwrap();
    c.join().unwrap();
    let spsc_secs = t0.elapsed().as_secs_f64();

    // 2. MpmcRing (1P1C)
    let mpmc = Arc::new(MpmcRing::<usize>::new(4096));
    let m_tx = Arc::clone(&mpmc);
    let m_rx = Arc::clone(&mpmc);
    let t1 = Instant::now();
    let p = thread::spawn(move || {
        let mut b = Backoff::new();
        for i in 0..N {
            while m_tx.try_push(i).is_err() {
                b.snooze();
            }
            b.reset();
        }
    });
    let c = thread::spawn(move || {
        let mut b = Backoff::new();
        let mut count = 0usize;
        while count < N {
            if m_rx.try_pop().is_some() {
                count += 1;
                b.reset();
            } else {
                b.snooze();
            }
        }
    });
    p.join().unwrap();
    c.join().unwrap();
    let mpmc_secs = t1.elapsed().as_secs_f64();

    // 3. ZeroChannel (blocking send/recv)
    let (z_tx, z_rx) = channel::<usize>(4096);
    let t2 = Instant::now();
    let p = thread::spawn(move || {
        for i in 0..N {
            z_tx.send(i).unwrap();
        }
    });
    let c = thread::spawn(move || {
        for _ in 0..N {
            let _ = z_rx.recv().unwrap();
        }
    });
    p.join().unwrap();
    c.join().unwrap();
    let zchan_secs = t2.elapsed().as_secs_f64();

    // 4. std::sync::mpsc::sync_channel (baseline)
    let (std_tx, std_rx) = mpsc::sync_channel::<usize>(4096);
    let t3 = Instant::now();
    let p = thread::spawn(move || {
        for i in 0..N {
            std_tx.send(i).unwrap();
        }
    });
    let c = thread::spawn(move || {
        for _ in 0..N {
            let _ = std_rx.recv().unwrap();
        }
    });
    p.join().unwrap();
    c.join().unwrap();
    let std_secs = t3.elapsed().as_secs_f64();

    let mops = |secs: f64| (N as f64 / 1_000_000.0) / secs.max(1e-9);
    println!(
        "BENCH ({N} items, cap=4096): SpscRing={:.2} Mops/s ({:.1}ms) | MpmcRing={:.2} Mops/s ({:.1}ms) | ZeroChannel={:.2} Mops/s ({:.1}ms) | std::mpsc={:.2} Mops/s ({:.1}ms)",
        mops(spsc_secs),
        spsc_secs * 1000.0,
        mops(mpmc_secs),
        mpmc_secs * 1000.0,
        mops(zchan_secs),
        zchan_secs * 1000.0,
        mops(std_secs),
        std_secs * 1000.0,
    );
}
