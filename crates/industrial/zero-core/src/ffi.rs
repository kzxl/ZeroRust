//! C-ABI compatible primitive bridges and status codes for ZeroC (`ZeroEmbedded` legacy).
//!
//! Designed strictly for `#![no_std]` bare-metal microcontroller targets and FFI boundaries.

use crate::error::ZeroError;
use core::ffi::c_void;

/// C-ABI compatible status code matching ZeroC's `fw_status_t`.
#[repr(i32)]
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum FwStatus {
    /// Operation completed successfully.
    Ok = 0,
    /// Unspecified generic error.
    ErrGeneric = -1,
    /// Provided argument is invalid or null.
    ErrInvalidArgument = -2,
    /// Memory pool or arena exhausted.
    ErrOutOfMemory = -3,
    /// Buffer capacity exceeded.
    ErrBufferOverflow = -4,
    /// Operation timed out.
    ErrTimeout = -5,
    /// Resource or peripheral is busy.
    ErrBusy = -6,
    /// Requested item or frame was not found.
    ErrNotFound = -7,
    /// Operation is not supported on this target.
    ErrNotSupported = -8,
    /// Hardware or bus I/O error.
    ErrIo = -9,
    /// Data integrity or CRC check failed.
    ErrCorrupted = -10,
    /// Operation is forbidden in ISR context.
    ErrIsrViolation = -11,
    /// DMA buffer does not meet hardware alignment requirements.
    ErrDmaUnaligned = -12,
}

impl From<FwStatus> for ZeroError {
    fn from(status: FwStatus) -> Self {
        match status {
            FwStatus::Ok | FwStatus::ErrGeneric => Self::HardwareFault,
            FwStatus::ErrInvalidArgument | FwStatus::ErrDmaUnaligned => Self::InvalidArgument,
            FwStatus::ErrOutOfMemory | FwStatus::ErrBufferOverflow => Self::BufferOverflow,
            FwStatus::ErrTimeout => Self::Timeout,
            FwStatus::ErrBusy | FwStatus::ErrIo | FwStatus::ErrCorrupted | FwStatus::ErrIsrViolation => {
                Self::HardwareFault
            }
            FwStatus::ErrNotFound => Self::UnexpectedEndOfBuffer,
            FwStatus::ErrNotSupported => Self::Unsupported,
        }
    }
}

impl From<ZeroError> for FwStatus {
    fn from(err: ZeroError) -> Self {
        match err {
            ZeroError::BufferFull | ZeroError::BufferOverflow => Self::ErrBufferOverflow,
            ZeroError::BufferEmpty | ZeroError::UnexpectedEndOfBuffer => Self::ErrNotFound,
            ZeroError::InvalidArgument | ZeroError::MathError => Self::ErrInvalidArgument,
            ZeroError::HardwareFault => Self::ErrIo,
            ZeroError::Timeout => Self::ErrTimeout,
            ZeroError::Unsupported => Self::ErrNotSupported,
        }
    }
}

/// C-ABI compatible mutable memory span matching ZeroC's `fw_span_t`.
#[repr(C)]
#[derive(Debug, Copy, Clone)]
pub struct FwSpan {
    /// Raw pointer to the mutable byte buffer.
    pub data: *mut c_void,
    /// Length of the span in bytes.
    pub length: usize,
}

impl Default for FwSpan {
    fn default() -> Self {
        Self::empty()
    }
}

impl FwSpan {
    /// Creates an empty null span.
    pub const fn empty() -> Self {
        Self {
            data: core::ptr::null_mut(),
            length: 0,
        }
    }

    /// Converts a safe Rust mutable byte slice into a C-ABI `FwSpan`.
    pub fn from_slice_mut(slice: &mut [u8]) -> Self {
        Self {
            data: slice.as_mut_ptr().cast::<c_void>(),
            length: slice.len(),
        }
    }

    /// Converts this C-ABI span back into a mutable Rust byte slice.
    ///
    /// # Safety
    /// Caller must guarantee `data` is valid for reads and writes up to `length` bytes
    /// for the returned lifetime `'a` and is not aliased elsewhere.
    pub unsafe fn as_slice_mut<'a>(&self) -> &'a mut [u8] {
        if self.data.is_null() || self.length == 0 {
            &mut []
        } else {
            core::slice::from_raw_parts_mut(self.data.cast::<u8>(), self.length)
        }
    }
}

/// C-ABI compatible UTF-8 string view matching ZeroC's `fw_string_view_t`.
#[repr(C)]
#[derive(Debug, Copy, Clone)]
pub struct FwStringView {
    /// Raw pointer to UTF-8 bytes.
    pub data: *const u8,
    /// Length of the string in bytes.
    pub length: usize,
}

impl Default for FwStringView {
    fn default() -> Self {
        Self::from_str("")
    }
}

impl FwStringView {
    /// Creates a `FwStringView` from a Rust string slice.
    pub const fn from_str(s: &str) -> Self {
        Self {
            data: s.as_ptr(),
            length: s.len(),
        }
    }

    /// Converts this C-ABI view into a Rust string slice.
    ///
    /// # Safety
    /// Caller must guarantee `data` points to valid memory for `length` bytes
    /// for the returned lifetime `'a`.
    pub unsafe fn as_str<'a>(&self) -> Result<&'a str, core::str::Utf8Error> {
        if self.data.is_null() || self.length == 0 {
            Ok("")
        } else {
            let bytes = core::slice::from_raw_parts(self.data, self.length);
            core::str::from_utf8(bytes)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_fw_span_roundtrip() {
        let mut buf = [1u8, 2, 3, 4];
        let span = FwSpan::from_slice_mut(&mut buf);
        assert_eq!(span.length, 4);

        // SAFETY: `buf` is uniquely borrowed here and valid for 4 bytes.
        let slice = unsafe { span.as_slice_mut() };
        slice[1] = 42;
        assert_eq!(buf, [1, 42, 3, 4]);
    }

    #[test]
    fn test_fw_span_empty() {
        let span = FwSpan::empty();
        // SAFETY: Empty span returns an empty static slice without dereferencing.
        let slice = unsafe { span.as_slice_mut() };
        assert!(slice.is_empty());
    }

    #[test]
    fn test_fw_string_view_roundtrip() {
        let text = "ZeroC-ZeroRust";
        let view = FwStringView::from_str(text);
        // SAFETY: `text` outlives `view` and is valid UTF-8.
        let decoded = unsafe { view.as_str() }.expect("valid utf-8");
        assert_eq!(decoded, text);

        let empty = FwStringView::default();
        // SAFETY: Default view is valid empty str.
        assert_eq!(unsafe { empty.as_str() }.unwrap(), "");
    }

    #[test]
    fn test_fw_status_zero_error_conversion() {
        assert_eq!(ZeroError::from(FwStatus::ErrInvalidArgument), ZeroError::InvalidArgument);
        assert_eq!(ZeroError::from(FwStatus::ErrTimeout), ZeroError::Timeout);
        assert_eq!(ZeroError::from(FwStatus::ErrNotFound), ZeroError::UnexpectedEndOfBuffer);
        assert_eq!(ZeroError::from(FwStatus::ErrNotSupported), ZeroError::Unsupported);

        assert_eq!(FwStatus::from(ZeroError::BufferFull), FwStatus::ErrBufferOverflow);
        assert_eq!(FwStatus::from(ZeroError::Timeout), FwStatus::ErrTimeout);
        assert_eq!(FwStatus::from(ZeroError::Unsupported), FwStatus::ErrNotSupported);
    }
}
