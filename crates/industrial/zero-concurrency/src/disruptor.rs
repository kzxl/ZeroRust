use crate::cache_padded::CachePadded;
use alloc::boxed::Box;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::cell::{Cell, UnsafeCell};
use core::marker::PhantomData;
use core::sync::atomic::{AtomicI64, Ordering};

/// Cache-line padded 64-bit sequence counter for LMAX Disruptor-style coordination.
#[derive(Debug)]
pub struct Sequence {
    value: CachePadded<AtomicI64>,
}

impl Default for Sequence {
    #[inline]
    fn default() -> Self {
        Self::new(-1)
    }
}

impl Sequence {
    /// Creates a new [`Sequence`] initialized to `initial`.
    #[inline]
    pub const fn new(initial: i64) -> Self {
        Self {
            value: CachePadded::new(AtomicI64::new(initial)),
        }
    }

    /// Reads the current sequence value with acquire semantics.
    #[inline]
    pub fn get(&self) -> i64 {
        self.value.load(Ordering::Acquire)
    }

    /// Updates the sequence value with release semantics.
    #[inline]
    pub fn set(&self, val: i64) {
        self.value.store(val, Ordering::Release);
    }

    /// Atomically adds `delta` and returns the new sequence value.
    #[inline]
    pub fn add_and_get(&self, delta: i64) -> i64 {
        self.value.fetch_add(delta, Ordering::AcqRel) + delta
    }
}

struct DisruptorShared<T> {
    buffer: Box<[UnsafeCell<T>]>,
    mask: i64,
    capacity: i64,
    cursor: Sequence,
    gating_sequences: Vec<Arc<Sequence>>,
}

/// Single-producer handle for a pre-allocated LMAX Disruptor ring.
pub struct DisruptorProducer<T> {
    shared: Arc<DisruptorShared<T>>,
    next_seq: i64,
    cached_gating_seq: i64,
    _not_sync: PhantomData<Cell<()>>,
}

/// Independent consumer handle for a pre-allocated LMAX Disruptor ring.
///
/// Every consumer observes every published event in order without copying or removing slots.
pub struct DisruptorConsumer<T> {
    shared: Arc<DisruptorShared<T>>,
    own_seq: Arc<Sequence>,
    next_seq: i64,
    cached_available: i64,
    _not_sync: PhantomData<Cell<()>>,
}

unsafe impl<T: Send> Send for DisruptorProducer<T> {}
unsafe impl<T: Send> Send for DisruptorConsumer<T> {}

/// Creates a pre-allocated Disruptor ring with `num_consumers` independent gating consumers.
///
/// `capacity` is rounded up to the next power of two (minimum 2).
pub fn disruptor<T: Default>(
    capacity: usize,
    num_consumers: usize,
) -> (DisruptorProducer<T>, Vec<DisruptorConsumer<T>>) {
    let max_cap = 1usize << 30;
    let cap = capacity.clamp(2, max_cap).next_power_of_two();
    let consumer_count = num_consumers.max(1);

    let mut buffer = Vec::with_capacity(cap);
    for _ in 0..cap {
        buffer.push(UnsafeCell::new(T::default()));
    }

    let mut gating_sequences = Vec::with_capacity(consumer_count);
    for _ in 0..consumer_count {
        gating_sequences.push(Arc::new(Sequence::new(-1)));
    }

    let shared = Arc::new(DisruptorShared {
        buffer: buffer.into_boxed_slice(),
        mask: (cap - 1) as i64,
        capacity: cap as i64,
        cursor: Sequence::new(-1),
        gating_sequences: gating_sequences.clone(),
    });

    let consumers = gating_sequences
        .into_iter()
        .map(|own_seq| DisruptorConsumer {
            shared: Arc::clone(&shared),
            own_seq,
            next_seq: 0,
            cached_available: -1,
            _not_sync: PhantomData,
        })
        .collect();

    let producer = DisruptorProducer {
        shared,
        next_seq: 0,
        cached_gating_seq: -1,
        _not_sync: PhantomData,
    };

    (producer, consumers)
}

impl<T> DisruptorProducer<T> {
    /// Returns the fixed capacity of the ring.
    #[inline]
    pub fn capacity(&self) -> usize {
        self.shared.capacity as usize
    }

    /// Returns the latest published sequence (`-1` before any publish).
    #[inline]
    pub fn published_cursor(&self) -> i64 {
        self.shared.cursor.get()
    }

    /// Attempts to claim the next slot, mutate it in place via `writer`, and publish it.
    ///
    /// Returns `false` if the slowest consumer has not yet freed the wrapped slot.
    #[inline]
    pub fn try_publish_with(&mut self, writer: impl FnOnce(&mut T)) -> bool {
        let wrap_point = self.next_seq - self.shared.capacity;
        if wrap_point > self.cached_gating_seq {
            let mut min_seq = i64::MAX;
            for gate in &self.shared.gating_sequences {
                let s = gate.get();
                if s < min_seq {
                    min_seq = s;
                }
            }
            self.cached_gating_seq = min_seq;
            if wrap_point > min_seq {
                return false;
            }
        }

        let idx = (self.next_seq & self.shared.mask) as usize;
        unsafe {
            let slot = &mut *self.shared.buffer[idx].get();
            writer(slot);
        }
        self.shared.cursor.set(self.next_seq);
        self.next_seq += 1;
        true
    }
}

impl<T> DisruptorConsumer<T> {
    /// Returns a reference to this consumer's gating [`Sequence`].
    #[inline]
    pub fn sequence(&self) -> &Arc<Sequence> {
        &self.own_seq
    }

    /// Reads the next available published slot via `reader` and advances this consumer's gate.
    #[inline]
    pub fn try_read_with<R>(&mut self, reader: impl FnOnce(&T) -> R) -> Option<R> {
        if self.next_seq > self.cached_available {
            self.cached_available = self.shared.cursor.get();
            if self.next_seq > self.cached_available {
                return None;
            }
        }

        let idx = (self.next_seq & self.shared.mask) as usize;
        let result = unsafe {
            let slot = &*self.shared.buffer[idx].get();
            reader(slot)
        };
        self.own_seq.set(self.next_seq);
        self.next_seq += 1;
        Some(result)
    }

    /// Drains up to `max` available events in a single batch and advances the gate once.
    pub fn try_drain_with(&mut self, max: usize, mut reader: impl FnMut(&T)) -> usize {
        if max == 0 {
            return 0;
        }
        if self.next_seq > self.cached_available {
            self.cached_available = self.shared.cursor.get();
            if self.next_seq > self.cached_available {
                return 0;
            }
        }

        let avail = (self.cached_available - self.next_seq + 1) as usize;
        let count = avail.min(max);
        for offset in 0..count {
            let seq = self.next_seq + offset as i64;
            let idx = (seq & self.shared.mask) as usize;
            unsafe {
                reader(&*self.shared.buffer[idx].get());
            }
        }
        self.next_seq += count as i64;
        self.own_seq.set(self.next_seq - 1);
        count
    }
}
