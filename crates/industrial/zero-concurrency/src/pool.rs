use crate::backoff::Backoff;
use crate::cache_padded::CachePadded;
use crate::mpmc::MpmcRing;
use crate::worker::GenerationGate;
use core::sync::atomic::{fence, AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};

type Job = Box<dyn FnOnce() + Send + 'static>;

const LOCAL_QUEUE_CAP: usize = 256;
const GLOBAL_QUEUE_CAP: usize = 2048;

struct PoolShared {
    locals: Vec<Arc<MpmcRing<Job>>>,
    global: MpmcRing<Job>,
    shutdown: AtomicBool,
    waiting_workers: CachePadded<AtomicUsize>,
    park_lock: Mutex<()>,
    wake_cv: Condvar,
    next_rr: CachePadded<AtomicUsize>,
}

/// Multi-threaded work-stealing execution pool with lock-free per-worker rings
/// and adaptive spin-then-park idle workers.
pub struct WorkStealingPool {
    shared: Arc<PoolShared>,
    handles: Vec<JoinHandle<()>>,
}

impl WorkStealingPool {
    /// Creates a pool with `num_threads` worker threads (minimum 1).
    pub fn new(num_threads: usize) -> Self {
        let count = num_threads.max(1);
        let mut locals = Vec::with_capacity(count);
        for _ in 0..count {
            locals.push(Arc::new(MpmcRing::new(LOCAL_QUEUE_CAP)));
        }

        let shared = Arc::new(PoolShared {
            locals,
            global: MpmcRing::new(GLOBAL_QUEUE_CAP),
            shutdown: AtomicBool::new(false),
            waiting_workers: CachePadded::new(AtomicUsize::new(0)),
            park_lock: Mutex::new(()),
            wake_cv: Condvar::new(),
            next_rr: CachePadded::new(AtomicUsize::new(0)),
        });

        let mut handles = Vec::with_capacity(count);
        for worker_idx in 0..count {
            let shared_ref = Arc::clone(&shared);
            let handle = thread::Builder::new()
                .name(format!("zero-pool-{worker_idx}"))
                .spawn(move || run_pool_worker(worker_idx, &shared_ref))
                .unwrap_or_else(|_| thread::spawn(|| {}));
            handles.push(handle);
        }

        Self { shared, handles }
    }

    /// Creates a pool sized to `std::thread::available_parallelism()`.
    pub fn with_default_threads() -> Self {
        let count = thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4);
        Self::new(count)
    }

    /// Returns the number of worker threads in this pool.
    #[inline]
    pub fn worker_count(&self) -> usize {
        self.shared.locals.len()
    }

    /// Submits a closure for asynchronous execution by the worker pool.
    pub fn execute<F>(&self, f: F)
    where
        F: FnOnce() + Send + 'static,
    {
        if self.shared.shutdown.load(Ordering::Acquire) {
            return;
        }
        let mut job: Job = Box::new(f);
        let idx = self.shared.next_rr.fetch_add(1, Ordering::Relaxed) % self.shared.locals.len();

        if let Err(returned) = self.shared.locals[idx].try_push(job) {
            job = returned;
            let mut backoff = Backoff::new();
            loop {
                match self.shared.global.try_push(job) {
                    Ok(()) => break,
                    Err(returned) => {
                        job = returned;
                        if backoff.is_completed() {
                            // Execute inline if both local and global queues are saturated.
                            job();
                            return;
                        }
                        backoff.snooze();
                    }
                }
            }
        }

        fence(Ordering::SeqCst);
        if self.shared.waiting_workers.load(Ordering::Relaxed) > 0 {
            let _guard = self
                .shared
                .park_lock
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            self.shared.wake_cv.notify_one();
        }
    }

    /// Submits `f` only if `gate.is_current(expected_gen)` is true at both submit and run time.
    pub fn execute_if_current<F>(&self, gate: &GenerationGate, expected_gen: u64, f: F)
    where
        F: FnOnce() + Send + 'static,
    {
        if !gate.is_current(expected_gen) {
            return;
        }
        let gate_clone = gate.clone();
        self.execute(move || {
            if gate_clone.is_current(expected_gen) {
                f();
            }
        });
    }

    /// Executes `f` across all elements of `items` in parallel and blocks until all finish.
    pub fn parallel_for_each<T, F>(&self, items: Vec<T>, f: F)
    where
        T: Send + 'static,
        F: Fn(T) + Send + Sync + 'static,
    {
        let total = items.len();
        if total == 0 {
            return;
        }
        if total == 1 {
            if let Some(item) = items.into_iter().next() {
                f(item);
            }
            return;
        }

        let remaining = Arc::new(AtomicUsize::new(total));
        let done_pair = Arc::new((Mutex::new(false), Condvar::new()));
        let func = Arc::new(f);

        for item in items {
            let rem = Arc::clone(&remaining);
            let pair = Arc::clone(&done_pair);
            let func_ref = Arc::clone(&func);
            self.execute(move || {
                func_ref(item);
                if rem.fetch_sub(1, Ordering::AcqRel) == 1 {
                    let (lock, cv) = &*pair;
                    let mut done = lock.lock().unwrap_or_else(|e| e.into_inner());
                    *done = true;
                    cv.notify_one();
                }
            });
        }

        let (lock, cv) = &*done_pair;
        let mut done = lock.lock().unwrap_or_else(|e| e.into_inner());
        while !*done {
            done = cv.wait(done).unwrap_or_else(|e| e.into_inner());
        }
    }
}

impl Drop for WorkStealingPool {
    fn drop(&mut self) {
        self.shared.shutdown.store(true, Ordering::Release);
        {
            let _guard = self
                .shared
                .park_lock
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            self.shared.wake_cv.notify_all();
        }
        for handle in self.handles.drain(..) {
            if handle.thread().id() != thread::current().id() {
                let _ = handle.join();
            }
        }
    }
}

fn try_pop_job(worker_idx: usize, shared: &PoolShared) -> Option<Job> {
    if let Some(job) = shared.locals[worker_idx].try_pop() {
        return Some(job);
    }
    if let Some(job) = shared.global.try_pop() {
        return Some(job);
    }
    let n = shared.locals.len();
    for offset in 1..n {
        let victim = (worker_idx + offset) % n;
        if let Some(job) = shared.locals[victim].try_pop() {
            return Some(job);
        }
    }
    None
}

fn run_pool_worker(worker_idx: usize, shared: &PoolShared) {
    loop {
        if let Some(job) = try_pop_job(worker_idx, shared) {
            job();
            continue;
        }

        let mut backoff = Backoff::new();
        let mut found = None;
        while !backoff.is_completed() {
            backoff.snooze();
            if let Some(job) = try_pop_job(worker_idx, shared) {
                found = Some(job);
                break;
            }
            if shared.shutdown.load(Ordering::Acquire) {
                return;
            }
        }
        if let Some(job) = found {
            job();
            continue;
        }

        let mut guard = shared.park_lock.lock().unwrap_or_else(|e| e.into_inner());
        shared.waiting_workers.fetch_add(1, Ordering::SeqCst);
        loop {
            if let Some(job) = try_pop_job(worker_idx, shared) {
                shared.waiting_workers.fetch_sub(1, Ordering::SeqCst);
                drop(guard);
                job();
                break;
            }
            if shared.shutdown.load(Ordering::Acquire) {
                shared.waiting_workers.fetch_sub(1, Ordering::SeqCst);
                return;
            }
            guard = shared.wake_cv.wait(guard).unwrap_or_else(|e| e.into_inner());
        }
    }
}
