use crate::backoff::Backoff;
use crate::cache_padded::CachePadded;
use crate::mpmc::MpmcRing;
use core::fmt;
use core::sync::atomic::{fence, AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

/// Error returned when sending on a closed [`ZeroSender`].
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct SendError<T>(pub T);

impl<T> fmt::Debug for SendError<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("SendError").finish()
    }
}

/// Error returned by non-blocking [`ZeroSender::try_send`].
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum TrySendError<T> {
    /// The bounded channel is currently full.
    Full(T),
    /// The channel has been closed or all receivers were dropped.
    Closed(T),
}

impl<T> fmt::Debug for TrySendError<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Full(_) => f.write_str("TrySendError::Full(..)"),
            Self::Closed(_) => f.write_str("TrySendError::Closed(..)"),
        }
    }
}

/// Error returned by [`ZeroSender::send_timeout`].
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SendTimeoutError<T> {
    /// Timed out before space became available.
    Timeout(T),
    /// The channel has been closed or all receivers were dropped.
    Closed(T),
}

impl<T> fmt::Debug for SendTimeoutError<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Timeout(_) => f.write_str("SendTimeoutError::Timeout(..)"),
            Self::Closed(_) => f.write_str("SendTimeoutError::Closed(..)"),
        }
    }
}

/// Error returned when receiving from an empty, closed [`ZeroReceiver`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecvError {
    /// The channel is closed and drained.
    Closed,
}

/// Error returned by non-blocking [`ZeroReceiver::try_recv`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TryRecvError {
    /// No items are currently queued.
    Empty,
    /// The channel is closed and drained.
    Closed,
}

/// Error returned by [`ZeroReceiver::recv_timeout`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecvTimeoutError {
    /// Timed out before an item arrived.
    Timeout,
    /// The channel is closed and drained.
    Closed,
}

struct ChannelShared<T> {
    ring: MpmcRing<T>,
    closed: AtomicBool,
    sender_count: AtomicUsize,
    receiver_count: AtomicUsize,
    waiting_senders: CachePadded<AtomicUsize>,
    waiting_receivers: CachePadded<AtomicUsize>,
    park_lock: Mutex<()>,
    send_cv: Condvar,
    recv_cv: Condvar,
}

impl<T> ChannelShared<T> {
    fn close(&self) {
        if !self.closed.swap(true, Ordering::AcqRel) {
            let _guard = self.park_lock.lock().unwrap_or_else(|e| e.into_inner());
            self.send_cv.notify_all();
            self.recv_cv.notify_all();
        }
    }

    #[inline]
    fn notify_receiver(&self) {
        fence(Ordering::SeqCst);
        if self.waiting_receivers.load(Ordering::Relaxed) > 0 {
            let _guard = self.park_lock.lock().unwrap_or_else(|e| e.into_inner());
            self.recv_cv.notify_one();
        }
    }

    #[inline]
    fn notify_sender(&self) {
        fence(Ordering::SeqCst);
        if self.waiting_senders.load(Ordering::Relaxed) > 0 {
            let _guard = self.park_lock.lock().unwrap_or_else(|e| e.into_inner());
            self.send_cv.notify_one();
        }
    }
}

/// Multi-producer sending endpoint of a bounded CSP channel.
pub struct ZeroSender<T> {
    shared: Arc<ChannelShared<T>>,
}

/// Multi-consumer receiving endpoint of a bounded CSP channel.
pub struct ZeroReceiver<T> {
    shared: Arc<ChannelShared<T>>,
}

/// Creates a bounded lock-free fast-path CSP channel with adaptive spin-then-park blocking.
pub fn channel<T>(capacity: usize) -> (ZeroSender<T>, ZeroReceiver<T>) {
    let shared = Arc::new(ChannelShared {
        ring: MpmcRing::new(capacity),
        closed: AtomicBool::new(false),
        sender_count: AtomicUsize::new(1),
        receiver_count: AtomicUsize::new(1),
        waiting_senders: CachePadded::new(AtomicUsize::new(0)),
        waiting_receivers: CachePadded::new(AtomicUsize::new(0)),
        park_lock: Mutex::new(()),
        send_cv: Condvar::new(),
        recv_cv: Condvar::new(),
    });
    (
        ZeroSender {
            shared: Arc::clone(&shared),
        },
        ZeroReceiver { shared },
    )
}

impl<T> Clone for ZeroSender<T> {
    fn clone(&self) -> Self {
        self.shared.sender_count.fetch_add(1, Ordering::Relaxed);
        Self {
            shared: Arc::clone(&self.shared),
        }
    }
}

impl<T> Drop for ZeroSender<T> {
    fn drop(&mut self) {
        if self.shared.sender_count.fetch_sub(1, Ordering::AcqRel) == 1 {
            self.shared.close();
        }
    }
}

impl<T> Clone for ZeroReceiver<T> {
    fn clone(&self) -> Self {
        self.shared.receiver_count.fetch_add(1, Ordering::Relaxed);
        Self {
            shared: Arc::clone(&self.shared),
        }
    }
}

impl<T> Drop for ZeroReceiver<T> {
    fn drop(&mut self) {
        if self.shared.receiver_count.fetch_sub(1, Ordering::AcqRel) == 1 {
            self.shared.close();
        }
    }
}

impl<T> ZeroSender<T> {
    /// Attempts to send `item` without blocking.
    #[inline]
    pub fn try_send(&self, item: T) -> Result<(), TrySendError<T>> {
        if self.shared.closed.load(Ordering::Acquire) {
            return Err(TrySendError::Closed(item));
        }
        match self.shared.ring.try_push(item) {
            Ok(()) => {
                self.shared.notify_receiver();
                Ok(())
            }
            Err(item) => {
                if self.shared.closed.load(Ordering::Acquire) {
                    Err(TrySendError::Closed(item))
                } else {
                    Err(TrySendError::Full(item))
                }
            }
        }
    }

    /// Sends `item`, spinning adaptively before parking on a `Condvar` if full.
    pub fn send(&self, mut item: T) -> Result<(), SendError<T>> {
        let mut backoff = Backoff::new();
        loop {
            match self.try_send(item) {
                Ok(()) => return Ok(()),
                Err(TrySendError::Closed(val)) => return Err(SendError(val)),
                Err(TrySendError::Full(val)) => {
                    item = val;
                    if !backoff.is_completed() {
                        backoff.snooze();
                        continue;
                    }
                    break;
                }
            }
        }

        let mut guard = self
            .shared
            .park_lock
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        self.shared.waiting_senders.fetch_add(1, Ordering::SeqCst);
        loop {
            if self.shared.closed.load(Ordering::Acquire) {
                self.shared.waiting_senders.fetch_sub(1, Ordering::SeqCst);
                return Err(SendError(item));
            }
            match self.shared.ring.try_push(item) {
                Ok(()) => {
                    self.shared.waiting_senders.fetch_sub(1, Ordering::SeqCst);
                    drop(guard);
                    self.shared.notify_receiver();
                    return Ok(());
                }
                Err(val) => item = val,
            }
            guard = self
                .shared
                .send_cv
                .wait(guard)
                .unwrap_or_else(|e| e.into_inner());
        }
    }

    /// Sends `item` without blocking, evicting the oldest queued item if the channel is full.
    pub fn send_drop_oldest(&self, mut item: T) -> Result<(), SendError<T>> {
        let mut backoff = Backoff::new();
        loop {
            match self.try_send(item) {
                Ok(()) => return Ok(()),
                Err(TrySendError::Closed(val)) => return Err(SendError(val)),
                Err(TrySendError::Full(val)) => {
                    item = val;
                    if self.shared.ring.try_pop().is_none() {
                        backoff.snooze();
                    }
                }
            }
        }
    }

    /// Sends `item`, waiting up to `timeout` if the channel is full.
    pub fn send_timeout(&self, mut item: T, timeout: Duration) -> Result<(), SendTimeoutError<T>> {
        let deadline = Instant::now() + timeout;
        match self.try_send(item) {
            Ok(()) => return Ok(()),
            Err(TrySendError::Closed(val)) => return Err(SendTimeoutError::Closed(val)),
            Err(TrySendError::Full(val)) => item = val,
        }

        let mut guard = self
            .shared
            .park_lock
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        self.shared.waiting_senders.fetch_add(1, Ordering::SeqCst);
        loop {
            if self.shared.closed.load(Ordering::Acquire) {
                self.shared.waiting_senders.fetch_sub(1, Ordering::SeqCst);
                return Err(SendTimeoutError::Closed(item));
            }
            match self.shared.ring.try_push(item) {
                Ok(()) => {
                    self.shared.waiting_senders.fetch_sub(1, Ordering::SeqCst);
                    drop(guard);
                    self.shared.notify_receiver();
                    return Ok(());
                }
                Err(val) => item = val,
            }
            let now = Instant::now();
            if now >= deadline {
                self.shared.waiting_senders.fetch_sub(1, Ordering::SeqCst);
                return Err(SendTimeoutError::Timeout(item));
            }
            let (next_guard, _) = self
                .shared
                .send_cv
                .wait_timeout(guard, deadline - now)
                .unwrap_or_else(|e| e.into_inner());
            guard = next_guard;
        }
    }

    /// Attempts to send a batch of cloned items, returning how many were enqueued.
    pub fn try_send_batch(&self, slice: &[T]) -> usize
    where
        T: Clone,
    {
        if self.shared.closed.load(Ordering::Acquire) {
            return 0;
        }
        let mut sent = 0;
        for item in slice {
            if self.shared.ring.try_push(item.clone()).is_err() {
                break;
            }
            sent += 1;
        }
        if sent > 0 {
            fence(Ordering::SeqCst);
            if self.shared.waiting_receivers.load(Ordering::Relaxed) > 0 {
                let _guard = self.shared.park_lock.lock().unwrap_or_else(|e| e.into_inner());
                self.shared.recv_cv.notify_all();
            }
        }
        sent
    }

    /// Closes the channel immediately; queued items can still be drained by receivers.
    pub fn close(&self) {
        self.shared.close();
    }

    /// Returns `true` if the channel has been closed.
    #[inline]
    pub fn is_closed(&self) -> bool {
        self.shared.closed.load(Ordering::Acquire)
    }

    /// Returns the approximate number of queued items.
    #[inline]
    pub fn len(&self) -> usize {
        self.shared.ring.len()
    }

    /// Returns `true` if the channel appears empty.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.shared.ring.is_empty()
    }
}

impl<T> ZeroReceiver<T> {
    /// Attempts to receive one item without blocking.
    #[inline]
    pub fn try_recv(&self) -> Result<T, TryRecvError> {
        if let Some(item) = self.shared.ring.try_pop() {
            self.shared.notify_sender();
            return Ok(item);
        }
        if self.shared.closed.load(Ordering::Acquire) {
            // Re-check ring after observing closed to avoid racing final sends.
            if let Some(item) = self.shared.ring.try_pop() {
                return Ok(item);
            }
            Err(TryRecvError::Closed)
        } else {
            Err(TryRecvError::Empty)
        }
    }

    /// Drains currently queued items and returns only the newest one (coalescing stale items).
    #[inline]
    pub fn try_recv_latest(&self) -> Result<T, TryRecvError> {
        let mut newest = self.try_recv()?;
        while let Some(next) = self.shared.ring.try_pop() {
            newest = next;
        }
        self.shared.notify_sender();
        Ok(newest)
    }

    /// Pops up to `max` items into `out` and wakes waiting senders if any were consumed.
    pub fn try_recv_batch(&self, out: &mut Vec<T>, max: usize) -> usize {
        let count = self.shared.ring.try_pop_batch(out, max);
        if count > 0 {
            fence(Ordering::SeqCst);
            if self.shared.waiting_senders.load(Ordering::Relaxed) > 0 {
                let _guard = self.shared.park_lock.lock().unwrap_or_else(|e| e.into_inner());
                self.shared.send_cv.notify_all();
            }
        }
        count
    }

    /// Blocks until an item is available or the channel is closed and drained.
    pub fn recv(&self) -> Result<T, RecvError> {
        let mut backoff = Backoff::new();
        loop {
            match self.try_recv() {
                Ok(item) => return Ok(item),
                Err(TryRecvError::Closed) => return Err(RecvError::Closed),
                Err(TryRecvError::Empty) => {
                    if !backoff.is_completed() {
                        backoff.snooze();
                        continue;
                    }
                    break;
                }
            }
        }

        let mut guard = self
            .shared
            .park_lock
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        self.shared.waiting_receivers.fetch_add(1, Ordering::SeqCst);
        loop {
            if let Some(item) = self.shared.ring.try_pop() {
                self.shared.waiting_receivers.fetch_sub(1, Ordering::SeqCst);
                drop(guard);
                self.shared.notify_sender();
                return Ok(item);
            }
            if self.shared.closed.load(Ordering::Acquire) {
                self.shared.waiting_receivers.fetch_sub(1, Ordering::SeqCst);
                return Err(RecvError::Closed);
            }
            guard = self
                .shared
                .recv_cv
                .wait(guard)
                .unwrap_or_else(|e| e.into_inner());
        }
    }

    /// Blocks for at least one item, then drains any newer queued items and returns the latest.
    pub fn recv_latest(&self) -> Result<T, RecvError> {
        let mut newest = self.recv()?;
        let mut drained = false;
        while let Some(next) = self.shared.ring.try_pop() {
            newest = next;
            drained = true;
        }
        if drained {
            self.shared.notify_sender();
        }
        Ok(newest)
    }

    /// Blocks up to `timeout` waiting for an item.
    pub fn recv_timeout(&self, timeout: Duration) -> Result<T, RecvTimeoutError> {
        let deadline = Instant::now() + timeout;
        match self.try_recv() {
            Ok(item) => return Ok(item),
            Err(TryRecvError::Closed) => return Err(RecvTimeoutError::Closed),
            Err(TryRecvError::Empty) => {}
        }

        let mut guard = self
            .shared
            .park_lock
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        self.shared.waiting_receivers.fetch_add(1, Ordering::SeqCst);
        loop {
            if let Some(item) = self.shared.ring.try_pop() {
                self.shared.waiting_receivers.fetch_sub(1, Ordering::SeqCst);
                drop(guard);
                self.shared.notify_sender();
                return Ok(item);
            }
            if self.shared.closed.load(Ordering::Acquire) {
                self.shared.waiting_receivers.fetch_sub(1, Ordering::SeqCst);
                return Err(RecvTimeoutError::Closed);
            }
            let now = Instant::now();
            if now >= deadline {
                self.shared.waiting_receivers.fetch_sub(1, Ordering::SeqCst);
                return Err(RecvTimeoutError::Timeout);
            }
            let (next_guard, _) = self
                .shared
                .recv_cv
                .wait_timeout(guard, deadline - now)
                .unwrap_or_else(|e| e.into_inner());
            guard = next_guard;
        }
    }

    /// Returns `true` if the channel has been closed.
    #[inline]
    pub fn is_closed(&self) -> bool {
        self.shared.closed.load(Ordering::Acquire)
    }

    /// Returns the approximate number of queued items.
    #[inline]
    pub fn len(&self) -> usize {
        self.shared.ring.len()
    }

    /// Returns `true` if the channel appears empty.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.shared.ring.is_empty()
    }
}
