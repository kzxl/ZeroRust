use crate::abi::ZEXT_ERR_PANIC;
use std::mem::ManuallyDrop;
use std::panic::{catch_unwind, UnwindSafe};
use std::vec::Vec;

/// Shields C-ABI entrypoints from unwinding across FFI boundaries (`E2`).
#[inline]
pub fn zext_catch_unwind<F: FnOnce() -> i32 + UnwindSafe>(f: F) -> i32 {
    catch_unwind(f).unwrap_or(ZEXT_ERR_PANIC)
}

/// Transfers ownership of a `Vec<u8>` across the C-ABI without dropping it.
#[inline]
pub fn vec_into_raw_parts(buf: Vec<u8>) -> (*mut u8, usize, usize) {
    let mut owned = ManuallyDrop::new(buf);
    (owned.as_mut_ptr(), owned.len(), owned.capacity())
}

/// Reclaims and drops a raw `Vec<u8>` created by `vec_into_raw_parts` inside the same allocator (`E1`).
///
/// # Safety
/// `(ptr, len, cap)` must have originated from `vec_into_raw_parts` in the same extension allocator and not been freed before.
#[inline]
pub unsafe fn free_raw_vec(ptr: *mut u8, len: usize, cap: usize) {
    if !ptr.is_null() && cap > 0 {
        drop(Vec::from_raw_parts(ptr, len, cap));
    }
}
