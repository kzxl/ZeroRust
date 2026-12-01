use crate::cache_padded::CachePadded;
use core::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

/// Lock-free, zero-allocation GCRA (Generic Cell Rate Algorithm) token bucket rate limiter.
///
/// Tracks bucket state in a single cache-padded 64-bit Theoretical Arrival Time (TAT) atomic.
pub struct TokenBucket {
    epoch: Instant,
    capacity: f64,
    rate_per_sec: f64,
    emission_ns: f64,
    burst_ns: u64,
    tat_ns: CachePadded<AtomicU64>,
}

impl TokenBucket {
    /// Creates a new full token bucket with maximum burst `capacity` and sustained `rate_per_sec`.
    pub fn new(capacity: f64, rate_per_sec: f64) -> Self {
        let cap = capacity.max(1.0);
        let rate = rate_per_sec.max(0.001);
        let emission_ns = 1_000_000_000.0 / rate;
        let burst_ns = ((cap * emission_ns).min(u64::MAX as f64 / 2.0)) as u64;
        Self {
            epoch: Instant::now(),
            capacity: cap,
            rate_per_sec: rate,
            emission_ns,
            burst_ns: burst_ns.max(1),
            tat_ns: CachePadded::new(AtomicU64::new(0)),
        }
    }

    /// Returns the maximum burst capacity.
    #[inline]
    pub fn capacity(&self) -> f64 {
        self.capacity
    }

    /// Returns the sustained refill rate in tokens per second.
    #[inline]
    pub fn rate_per_sec(&self) -> f64 {
        self.rate_per_sec
    }

    #[inline]
    fn elapsed_ns(&self) -> u64 {
        self.epoch.elapsed().as_nanos().min(u64::MAX as u128) as u64
    }

    /// Attempts to acquire `tokens` immediately without blocking or locking.
    #[inline]
    pub fn try_acquire(&self, tokens: u64) -> bool {
        if tokens == 0 {
            return true;
        }
        let cost_f = (tokens as f64) * self.emission_ns;
        if cost_f > self.burst_ns as f64 {
            return false;
        }
        let cost_ns = (cost_f as u64).max(1);
        let now_ns = self.elapsed_ns();

        let mut tat = self.tat_ns.load(Ordering::Relaxed);
        loop {
            let base = tat.max(now_ns);
            let new_tat = base.saturating_add(cost_ns);
            if new_tat.saturating_sub(now_ns) > self.burst_ns {
                return false;
            }
            match self.tat_ns.compare_exchange_weak(
                tat,
                new_tat,
                Ordering::AcqRel,
                Ordering::Relaxed,
            ) {
                Ok(_) => return true,
                Err(actual) => tat = actual,
            }
        }
    }

    /// Returns the estimated number of currently available tokens.
    #[inline]
    pub fn available_tokens(&self) -> f64 {
        let now_ns = self.elapsed_ns();
        let tat = self.tat_ns.load(Ordering::Acquire);
        let used_ns = tat.saturating_sub(now_ns).min(self.burst_ns);
        let free_ns = self.burst_ns - used_ns;
        (free_ns as f64 / self.emission_ns).min(self.capacity)
    }
}
