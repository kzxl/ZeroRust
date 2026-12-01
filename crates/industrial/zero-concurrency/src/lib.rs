//! # ZeroConcurrency
//!
//! Zero-dependency, lock-free concurrency primitives, Disruptor rings, CSP channels,
//! dedicated workers, work-stealing pool, and GCRA token-bucket rate limiter for ZeroRust.
//!
//! - **`no_std`** core: [`CachePadded`], [`Backoff`]
//! - **`alloc`** Data-Plane: [`spsc_channel`], [`MpmcRing`], [`disruptor`]
//! - **`std`** Control-Plane: [`channel`], [`DedicatedWorker`], [`GenerationGate`], [`WorkStealingPool`], [`TokenBucket`]

#![cfg_attr(not(feature = "std"), no_std)]
#![warn(missing_docs)]

#[cfg(feature = "alloc")]
extern crate alloc;

/// Exponential spin/yield backoff helper.
pub mod backoff;
/// Cache-line padding wrapper preventing false sharing.
pub mod cache_padded;

/// Pre-allocated LMAX Disruptor ring and gating sequences.
#[cfg(feature = "alloc")]
pub mod disruptor;
/// Dmitry Vyukov 64-bit monotonic bounded MPMC ring buffer.
#[cfg(feature = "alloc")]
pub mod mpmc;
/// Lock-free bounded SPSC ring buffer with cached shadow indices.
#[cfg(feature = "alloc")]
pub mod spsc;

/// Bounded CSP channel with lock-free fast paths and Condvar parking.
#[cfg(feature = "std")]
pub mod channel;
/// Multi-threaded work-stealing execution pool.
#[cfg(feature = "std")]
pub mod pool;
/// Single-atomic lock-free GCRA token bucket rate limiter.
#[cfg(feature = "std")]
pub mod rate_limit;
/// Dedicated background workers and generation cancellation gate.
#[cfg(feature = "std")]
pub mod worker;

pub use backoff::Backoff;
pub use cache_padded::CachePadded;

#[cfg(feature = "alloc")]
pub use disruptor::{disruptor, DisruptorConsumer, DisruptorProducer, Sequence};
#[cfg(feature = "alloc")]
pub use mpmc::MpmcRing;
#[cfg(feature = "alloc")]
pub use spsc::{spsc_channel, SpscConsumer, SpscProducer};

#[cfg(feature = "std")]
pub use channel::{
    channel, RecvError, RecvTimeoutError, SendError, SendTimeoutError, TryRecvError, TrySendError,
    ZeroReceiver, ZeroSender,
};
#[cfg(feature = "std")]
pub use pool::WorkStealingPool;
#[cfg(feature = "std")]
pub use rate_limit::TokenBucket;
#[cfg(feature = "std")]
pub use worker::{DedicatedWorker, GenerationGate, WorkerMode};
