use crate::cache_padded::CachePadded;
use alloc::boxed::Box;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::cell::{Cell, UnsafeCell};
use core::marker::PhantomData;
use core::mem::MaybeUninit;
use core::ptr;
use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

struct SpscShared<T> {
    buffer: Box<[UnsafeCell<MaybeUninit<T>>]>,
    mask: usize,
    head: CachePadded<AtomicUsize>,
    tail: CachePadded<AtomicUsize>,
    producer_dropped: CachePadded<AtomicBool>,
    consumer_dropped: CachePadded<AtomicBool>,
}

impl<T> Drop for SpscShared<T> {
    fn drop(&mut self) {
        let mut head = self.head.load(Ordering::Relaxed);
        let tail = self.tail.load(Ordering::Relaxed);
        while head != tail {
            unsafe {
                (*self.buffer[head & self.mask].get()).assume_init_drop();
            }
            head = head.wrapping_add(1);
        }
    }
}

/// Producer endpoint of a bounded lock-free SPSC ring buffer.
///
/// Implements `Send` but intentionally `!Sync` so only a single thread can push.
pub struct SpscProducer<T> {
    shared: Arc<SpscShared<T>>,
    cached_head: usize,
    _not_sync: PhantomData<Cell<()>>,
}

/// Consumer endpoint of a bounded lock-free SPSC ring buffer.
///
/// Implements `Send` but intentionally `!Sync` so only a single thread can pop.
pub struct SpscConsumer<T> {
    shared: Arc<SpscShared<T>>,
    cached_tail: usize,
    _not_sync: PhantomData<Cell<()>>,
}

unsafe impl<T: Send> Send for SpscProducer<T> {}
unsafe impl<T: Send> Send for SpscConsumer<T> {}

/// Creates a cache-line padded, power-of-two bounded SPSC ring channel.
///
/// `capacity` is rounded up to the next power of two (minimum 2).
pub fn spsc_channel<T>(capacity: usize) -> (SpscProducer<T>, SpscConsumer<T>) {
    let max_cap = 1usize << (usize::BITS - 2);
    let cap = capacity.clamp(2, max_cap).next_power_of_two();
    let mut slots = Vec::with_capacity(cap);
    for _ in 0..cap {
        slots.push(UnsafeCell::new(MaybeUninit::uninit()));
    }
    let shared = Arc::new(SpscShared {
        buffer: slots.into_boxed_slice(),
        mask: cap - 1,
        head: CachePadded::new(AtomicUsize::new(0)),
        tail: CachePadded::new(AtomicUsize::new(0)),
        producer_dropped: CachePadded::new(AtomicBool::new(false)),
        consumer_dropped: CachePadded::new(AtomicBool::new(false)),
    });
    (
        SpscProducer {
            shared: Arc::clone(&shared),
            cached_head: 0,
            _not_sync: PhantomData,
        },
        SpscConsumer {
            shared,
            cached_tail: 0,
            _not_sync: PhantomData,
        },
    )
}

impl<T> SpscProducer<T> {
    /// Returns the fixed capacity of the ring buffer.
    #[inline]
    pub fn capacity(&self) -> usize {
        self.shared.mask + 1
    }

    /// Returns an approximate count of queued items.
    #[inline]
    pub fn len(&self) -> usize {
        let tail = self.shared.tail.load(Ordering::Relaxed);
        let head = self.shared.head.load(Ordering::Acquire);
        tail.wrapping_sub(head)
    }

    /// Returns `true` if no items are currently queued.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Returns `true` if the consumer endpoint has been dropped.
    #[inline]
    pub fn is_disconnected(&self) -> bool {
        self.shared.consumer_dropped.load(Ordering::Acquire)
    }

    /// Attempts to push one item without blocking or allocating.
    #[inline]
    pub fn try_push(&mut self, item: T) -> Result<(), T> {
        let cap = self.shared.mask + 1;
        let tail = self.shared.tail.load(Ordering::Relaxed);
        if tail.wrapping_sub(self.cached_head) >= cap {
            self.cached_head = self.shared.head.load(Ordering::Acquire);
            if tail.wrapping_sub(self.cached_head) >= cap {
                return Err(item);
            }
        }

        let idx = tail & self.shared.mask;
        unsafe {
            (*self.shared.buffer[idx].get()).write(item);
        }
        self.shared
            .tail
            .store(tail.wrapping_add(1), Ordering::Release);
        Ok(())
    }

    /// Copies up to `slice.len()` items into the ring in at most two contiguous writes.
    pub fn try_push_slice(&mut self, slice: &[T]) -> usize
    where
        T: Copy,
    {
        if slice.is_empty() {
            return 0;
        }
        let cap = self.shared.mask + 1;
        let tail = self.shared.tail.load(Ordering::Relaxed);
        let mut avail = cap - tail.wrapping_sub(self.cached_head);
        if avail == 0 {
            self.cached_head = self.shared.head.load(Ordering::Acquire);
            avail = cap - tail.wrapping_sub(self.cached_head);
            if avail == 0 {
                return 0;
            }
        }

        let count = slice.len().min(avail);
        let start = tail & self.shared.mask;
        let first_len = count.min(cap - start);
        let second_len = count - first_len;

        unsafe {
            let base = self.shared.buffer.as_ptr() as *mut MaybeUninit<T>;
            ptr::copy_nonoverlapping(
                slice.as_ptr(),
                base.add(start) as *mut T,
                first_len,
            );
            if second_len > 0 {
                ptr::copy_nonoverlapping(
                    slice.as_ptr().add(first_len),
                    base as *mut T,
                    second_len,
                );
            }
        }

        self.shared
            .tail
            .store(tail.wrapping_add(count), Ordering::Release);
        count
    }
}

impl<T> Drop for SpscProducer<T> {
    fn drop(&mut self) {
        self.shared.producer_dropped.store(true, Ordering::Release);
    }
}

impl<T> SpscConsumer<T> {
    /// Returns the fixed capacity of the ring buffer.
    #[inline]
    pub fn capacity(&self) -> usize {
        self.shared.mask + 1
    }

    /// Returns an approximate count of queued items.
    #[inline]
    pub fn len(&self) -> usize {
        let tail = self.shared.tail.load(Ordering::Acquire);
        let head = self.shared.head.load(Ordering::Relaxed);
        tail.wrapping_sub(head)
    }

    /// Returns `true` if no items are currently queued.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Returns `true` if the producer endpoint has been dropped.
    #[inline]
    pub fn is_disconnected(&self) -> bool {
        self.shared.producer_dropped.load(Ordering::Acquire)
    }

    /// Attempts to pop one item without blocking.
    #[inline]
    pub fn try_pop(&mut self) -> Option<T> {
        let head = self.shared.head.load(Ordering::Relaxed);
        if self.cached_tail == head {
            self.cached_tail = self.shared.tail.load(Ordering::Acquire);
            if self.cached_tail == head {
                return None;
            }
        }

        let idx = head & self.shared.mask;
        let item = unsafe { (*self.shared.buffer[idx].get()).assume_init_read() };
        self.shared
            .head
            .store(head.wrapping_add(1), Ordering::Release);
        Some(item)
    }

    /// Pops up to `max` available items into `out` with a single release store on `head`.
    pub fn try_pop_batch(&mut self, out: &mut Vec<T>, max: usize) -> usize {
        if max == 0 {
            return 0;
        }
        let head = self.shared.head.load(Ordering::Relaxed);
        let mut avail = self.cached_tail.wrapping_sub(head);
        if avail == 0 {
            self.cached_tail = self.shared.tail.load(Ordering::Acquire);
            avail = self.cached_tail.wrapping_sub(head);
            if avail == 0 {
                return 0;
            }
        }

        let count = avail.min(max);
        out.reserve(count);
        for offset in 0..count {
            let idx = head.wrapping_add(offset) & self.shared.mask;
            let item = unsafe { (*self.shared.buffer[idx].get()).assume_init_read() };
            out.push(item);
        }
        self.shared
            .head
            .store(head.wrapping_add(count), Ordering::Release);
        count
    }
}

impl<T> Drop for SpscConsumer<T> {
    fn drop(&mut self) {
        self.shared.consumer_dropped.store(true, Ordering::Release);
    }
}
