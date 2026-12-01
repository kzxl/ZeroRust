use crate::channel::{channel, SendError, TrySendError, ZeroSender};
use core::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};

/// Lock-free monotonic generation counter used for zero-cost stale-work cancellation.
#[derive(Debug, Clone)]
pub struct GenerationGate {
    inner: Arc<AtomicU64>,
}

impl Default for GenerationGate {
    fn default() -> Self {
        Self::new()
    }
}

impl GenerationGate {
    /// Creates a new [`GenerationGate`] initialized to generation `0`.
    pub fn new() -> Self {
        Self {
            inner: Arc::new(AtomicU64::new(0)),
        }
    }

    /// Advances the generation counter and returns the new generation token.
    #[inline]
    pub fn advance(&self) -> u64 {
        self.inner.fetch_add(1, Ordering::AcqRel) + 1
    }

    /// Returns the active generation token.
    #[inline]
    pub fn current(&self) -> u64 {
        self.inner.load(Ordering::Acquire)
    }

    /// Returns `true` if `generation` matches the currently active generation.
    #[inline]
    pub fn is_current(&self, generation: u64) -> bool {
        self.inner.load(Ordering::Acquire) == generation
    }
}

/// Dispatch mode for [`DedicatedWorker`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkerMode {
    /// Process every queued message strictly in order.
    Fifo,
    /// Drain queued backlog and process only the newest message on each wake.
    LatestWins,
}

/// Dedicated OS background worker backed by a bounded [`ZeroSender`].
pub struct DedicatedWorker<T: Send + 'static> {
    tx: Option<ZeroSender<T>>,
    handle: Option<JoinHandle<()>>,
}

impl<T: Send + 'static> DedicatedWorker<T> {
    /// Spawns a named background worker thread processing items via `handler`.
    pub fn spawn<F>(name: &str, capacity: usize, mode: WorkerMode, mut handler: F) -> Self
    where
        F: FnMut(T) + Send + 'static,
    {
        let (tx, rx) = channel::<T>(capacity);
        let worker_fn = move || match mode {
            WorkerMode::Fifo => {
                while let Ok(item) = rx.recv() {
                    handler(item);
                }
            }
            WorkerMode::LatestWins => {
                while let Ok(item) = rx.recv_latest() {
                    handler(item);
                }
            }
        };

        let handle = thread::Builder::new()
            .name(name.to_string())
            .spawn(worker_fn)
            .unwrap_or_else(|_| thread::spawn(move || {}));

        Self {
            tx: Some(tx),
            handle: Some(handle),
        }
    }

    /// Enqueues an item, blocking if the worker queue is full.
    #[inline]
    pub fn send(&self, item: T) -> Result<(), SendError<T>> {
        match self.tx {
            Some(ref tx) => tx.send(item),
            None => Err(SendError(item)),
        }
    }

    /// Attempts to enqueue an item without blocking.
    #[inline]
    pub fn try_send(&self, item: T) -> Result<(), TrySendError<T>> {
        match self.tx {
            Some(ref tx) => tx.try_send(item),
            None => Err(TrySendError::Closed(item)),
        }
    }

    /// Enqueues an item without blocking, evicting the oldest queued item if full.
    #[inline]
    pub fn send_latest(&self, item: T) -> Result<(), SendError<T>> {
        match self.tx {
            Some(ref tx) => tx.send_drop_oldest(item),
            None => Err(SendError(item)),
        }
    }

    /// Closes the worker queue and waits for the background thread to finish.
    pub fn shutdown(mut self) {
        self.stop_and_join();
    }

    fn stop_and_join(&mut self) {
        if let Some(tx) = self.tx.take() {
            tx.close();
        }
        if let Some(handle) = self.handle.take() {
            if handle.thread().id() != thread::current().id() {
                let _ = handle.join();
            }
        }
    }
}

impl<T: Send + 'static> Drop for DedicatedWorker<T> {
    fn drop(&mut self) {
        self.stop_and_join();
    }
}
