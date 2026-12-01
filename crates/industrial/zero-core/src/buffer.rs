//! Static fixed-capacity byte buffer with zero heap (`alloc`) dependency.

use crate::error::{ZeroError, ZeroResult};
use crate::ffi::FwSpan;

/// Fixed-capacity stack/static byte buffer for `#![no_std]` targets.
#[derive(Debug, Clone)]
pub struct StaticBuffer<const CAPACITY: usize> {
    storage: [u8; CAPACITY],
    len: usize,
}

impl<const CAPACITY: usize> Default for StaticBuffer<CAPACITY> {
    fn default() -> Self {
        Self::new()
    }
}

impl<const CAPACITY: usize> StaticBuffer<CAPACITY> {
    /// Creates an empty `StaticBuffer`.
    pub const fn new() -> Self {
        Self {
            storage: [0u8; CAPACITY],
            len: 0,
        }
    }

    /// Returns the compile-time maximum capacity in bytes.
    #[inline]
    pub const fn capacity(&self) -> usize {
        CAPACITY
    }

    /// Returns the number of initialized bytes currently stored.
    #[inline]
    pub fn len(&self) -> usize {
        self.len
    }

    /// Returns `true` if no bytes are stored.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Resets the buffer length to zero without zeroing backing storage.
    #[inline]
    pub fn clear(&mut self) {
        self.len = 0;
    }

    /// Returns an immutable slice over the populated portion of the buffer.
    #[inline]
    pub fn as_slice(&self) -> &[u8] {
        &self.storage[..self.len]
    }

    /// Returns a mutable slice over the populated portion of the buffer.
    #[inline]
    pub fn as_mut_slice(&mut self) -> &mut [u8] {
        &mut self.storage[..self.len]
    }

    /// Appends `data` to the buffer, returning `Err(ZeroError::BufferOverflow)` if capacity is insufficient.
    pub fn try_extend_from_slice(&mut self, data: &[u8]) -> ZeroResult<()> {
        let remaining = CAPACITY - self.len;
        if data.len() > remaining {
            return Err(ZeroError::BufferOverflow);
        }
        self.storage[self.len..self.len + data.len()].copy_from_slice(data);
        self.len += data.len();
        Ok(())
    }

    /// Returns a C-ABI `FwSpan` pointing at the active bytes.
    pub fn as_span_mut(&mut self) -> FwSpan {
        FwSpan::from_slice_mut(&mut self.storage[..self.len])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_static_buffer_operations() {
        let mut buf: StaticBuffer<8> = StaticBuffer::new();
        assert_eq!(buf.capacity(), 8);
        assert!(buf.is_empty());

        buf.try_extend_from_slice(b"abc").unwrap();
        assert_eq!(buf.len(), 3);
        assert_eq!(buf.as_slice(), b"abc");

        buf.try_extend_from_slice(b"defgh").unwrap();
        assert_eq!(buf.as_slice(), b"abcdefgh");
        assert_eq!(buf.try_extend_from_slice(b"!"), Err(ZeroError::BufferOverflow));

        let span = buf.as_span_mut();
        assert_eq!(span.length, 8);
        // SAFETY: `buf` owns the 8-byte buffer and is uniquely accessible here.
        unsafe { span.as_slice_mut()[0] = b'A' };
        assert_eq!(&buf.as_slice()[..2], b"Ab");

        buf.clear();
        assert!(buf.is_empty());
    }
}
