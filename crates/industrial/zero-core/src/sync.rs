//! Minimal cooperative spin-lock synchronization primitives for `#![no_std]` targets.

use core::sync::atomic::{AtomicBool, Ordering};

/// Lightweight atomic boolean spin-lock flag for cooperative or single-core critical sections.
#[derive(Debug)]
pub struct SpinLockFlag {
    locked: AtomicBool,
}

impl Default for SpinLockFlag {
    fn default() -> Self {
        Self::new()
    }
}

impl SpinLockFlag {
    /// Creates an unlocked `SpinLockFlag`.
    pub const fn new() -> Self {
        Self {
            locked: AtomicBool::new(false),
        }
    }

    /// Attempts to acquire the lock without blocking, returning `true` if acquired.
    #[inline(always)]
    pub fn try_lock(&self) -> bool {
        !self.locked.swap(true, Ordering::Acquire)
    }

    /// Releases the lock.
    #[inline(always)]
    pub fn unlock(&self) {
        self.locked.store(false, Ordering::Release);
    }

    /// Returns `true` if the lock flag is currently held.
    #[inline(always)]
    pub fn is_locked(&self) -> bool {
        self.locked.load(Ordering::Relaxed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_spinlock_flag_lifecycle() {
        let lock = SpinLockFlag::new();
        assert!(!lock.is_locked());
        assert!(lock.try_lock());
        assert!(lock.is_locked());
        assert!(!lock.try_lock());

        lock.unlock();
        assert!(!lock.is_locked());
        assert!(lock.try_lock());
    }
}
