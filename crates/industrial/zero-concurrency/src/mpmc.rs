use crate::cache_padded::CachePadded;
use alloc::boxed::Box;
use alloc::vec::Vec;
use core::cell::UnsafeCell;
use core::hint;
use core::mem::MaybeUninit;
use core::sync::atomic::{AtomicU64, Ordering};

struct Slot<T> {
    sequence: AtomicU64,
    value: UnsafeCell<MaybeUninit<T>>,
}

/// Lock-free bounded Multi-Producer Multi-Consumer ring buffer using Dmitry Vyukov's
/// 64-bit monotonic sequence protocol (ABA-free, zero heap allocation after creation).
pub struct MpmcRing<T> {
    buffer: Box<[Slot<T>]>,
    mask: u64,
    head: CachePadded<AtomicU64>,
    tail: CachePadded<AtomicU64>,
}

unsafe impl<T: Send> Send for MpmcRing<T> {}
unsafe impl<T: Send> Sync for MpmcRing<T> {}

impl<T> MpmcRing<T> {
    /// Creates a bounded MPMC ring with capacity rounded up to the next power of two (minimum 2).
    pub fn new(capacity: usize) -> Self {
        let max_cap = 1usize << (usize::BITS - 2);
        let cap = capacity.clamp(2, max_cap).next_power_of_two();
        let mut slots = Vec::with_capacity(cap);
        for i in 0..cap {
            slots.push(Slot {
                sequence: AtomicU64::new(i as u64),
                value: UnsafeCell::new(MaybeUninit::uninit()),
            });
        }
        Self {
            buffer: slots.into_boxed_slice(),
            mask: (cap - 1) as u64,
            head: CachePadded::new(AtomicU64::new(0)),
            tail: CachePadded::new(AtomicU64::new(0)),
        }
    }

    /// Returns the fixed capacity of the ring buffer.
    #[inline]
    pub fn capacity(&self) -> usize {
        (self.mask + 1) as usize
    }

    /// Returns an approximate count of queued elements.
    #[inline]
    pub fn len(&self) -> usize {
        let tail = self.tail.load(Ordering::Acquire);
        let head = self.head.load(Ordering::Acquire);
        tail.saturating_sub(head) as usize
    }

    /// Returns `true` if the ring appears empty.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Attempts to enqueue `item` without blocking. Returns `Err(item)` if the ring is full.
    #[inline]
    pub fn try_push(&self, item: T) -> Result<(), T> {
        let mut pos = self.tail.load(Ordering::Relaxed);
        loop {
            let slot = &self.buffer[(pos & self.mask) as usize];
            let seq = slot.sequence.load(Ordering::Acquire);
            let diff = seq.wrapping_sub(pos) as i64;
            if diff == 0 {
                match self.tail.compare_exchange_weak(
                    pos,
                    pos.wrapping_add(1),
                    Ordering::Relaxed,
                    Ordering::Relaxed,
                ) {
                    Ok(_) => {
                        unsafe {
                            (*slot.value.get()).write(item);
                        }
                        slot.sequence.store(pos.wrapping_add(1), Ordering::Release);
                        return Ok(());
                    }
                    Err(actual) => pos = actual,
                }
            } else if diff < 0 {
                return Err(item);
            } else {
                hint::spin_loop();
                pos = self.tail.load(Ordering::Relaxed);
            }
        }
    }

    /// Attempts to dequeue one item without blocking.
    #[inline]
    pub fn try_pop(&self) -> Option<T> {
        let mut pos = self.head.load(Ordering::Relaxed);
        loop {
            let slot = &self.buffer[(pos & self.mask) as usize];
            let seq = slot.sequence.load(Ordering::Acquire);
            let target = pos.wrapping_add(1);
            let diff = seq.wrapping_sub(target) as i64;
            if diff == 0 {
                match self.head.compare_exchange_weak(
                    pos,
                    target,
                    Ordering::Relaxed,
                    Ordering::Relaxed,
                ) {
                    Ok(_) => {
                        let item = unsafe { (*slot.value.get()).assume_init_read() };
                        slot.sequence
                            .store(pos.wrapping_add(self.mask + 1), Ordering::Release);
                        return Some(item);
                    }
                    Err(actual) => pos = actual,
                }
            } else if diff < 0 {
                return None;
            } else {
                hint::spin_loop();
                pos = self.head.load(Ordering::Relaxed);
            }
        }
    }

    /// Pops up to `max` items into `out` and returns the number of items popped.
    pub fn try_pop_batch(&self, out: &mut Vec<T>, max: usize) -> usize {
        let mut count = 0;
        while count < max {
            match self.try_pop() {
                Some(item) => {
                    out.push(item);
                    count += 1;
                }
                None => break,
            }
        }
        count
    }
}

impl<T> Drop for MpmcRing<T> {
    fn drop(&mut self) {
        while let Some(item) = self.try_pop() {
            drop(item);
        }
    }
}
