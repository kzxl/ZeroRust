use core::hint;

const SPIN_LIMIT: u32 = 6;
const YIELD_LIMIT: u32 = 10;

/// Exponential spin/yield backoff for lock-free contention loops.
#[derive(Debug, Clone)]
pub struct Backoff {
    step: u32,
}

impl Default for Backoff {
    #[inline]
    fn default() -> Self {
        Self::new()
    }
}

impl Backoff {
    /// Creates a new [`Backoff`] starting at step 0.
    #[inline]
    pub const fn new() -> Self {
        Self { step: 0 }
    }

    /// Resets the backoff counter back to 0.
    #[inline]
    pub fn reset(&mut self) {
        self.step = 0;
    }

    /// Executes an exponential CPU spin pause without yielding to the OS scheduler.
    #[inline]
    pub fn spin(&mut self) {
        let count = 1u32 << self.step.min(SPIN_LIMIT);
        for _ in 0..count {
            hint::spin_loop();
        }
        if self.step <= SPIN_LIMIT {
            self.step += 1;
        }
    }

    /// Spins briefly for low-latency contention, then yields the thread timeslice.
    #[inline]
    pub fn snooze(&mut self) {
        if self.step <= SPIN_LIMIT {
            let count = 1u32 << self.step;
            for _ in 0..count {
                hint::spin_loop();
            }
        } else {
            #[cfg(feature = "std")]
            std::thread::yield_now();
            #[cfg(not(feature = "std"))]
            for _ in 0..(1u32 << SPIN_LIMIT) {
                hint::spin_loop();
            }
        }
        if self.step <= YIELD_LIMIT {
            self.step += 1;
        }
    }

    /// Returns `true` once adaptive spin/yield retries are exhausted and OS parking is advisable.
    #[inline]
    pub fn is_completed(&self) -> bool {
        self.step > YIELD_LIMIT
    }
}
