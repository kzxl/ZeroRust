use crate::abi::ZextSlice;

/// C-ABI pixel buffer owned by the allocating extension until passed back to `free_decoded`.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct ZextPixelBuffer {
    pub width: u32,
    pub height: u32,
    pub stride: u32,
    pub pixels_ptr: *mut u8,
    pub pixels_len: usize,
    pub pixels_cap: usize,
}

impl Default for ZextPixelBuffer {
    fn default() -> Self {
        Self {
            width: 0,
            height: 0,
            stride: 0,
            pixels_ptr: core::ptr::null_mut(),
            pixels_len: 0,
            pixels_cap: 0,
        }
    }
}

/// Decoded BGRA32 image and optional UTF-8 JSON metadata returned by `ZextImageCodecVTable`.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct ZextDecodedImage {
    pub struct_size: u32,
    pub buffer: ZextPixelBuffer,
    pub metadata_json_ptr: *mut u8,
    pub metadata_json_len: usize,
    pub metadata_json_cap: usize,
    pub decode_latency_ms: f64,
}

impl Default for ZextDecodedImage {
    fn default() -> Self {
        Self {
            struct_size: core::mem::size_of::<Self>() as u32,
            buffer: ZextPixelBuffer::default(),
            metadata_json_ptr: core::ptr::null_mut(),
            metadata_json_len: 0,
            metadata_json_cap: 0,
            decode_latency_ms: 0.0,
        }
    }
}

/// VTable implemented by `ZextKind::ImageCodec` extensions.
#[repr(C)]
pub struct ZextImageCodecVTable {
    pub struct_size: u32,
    pub decode_file: unsafe extern "C" fn(
        path_utf8: ZextSlice,
        target_max_dim: u32,
        cancel_token: u64,
        out: *mut ZextDecodedImage,
    ) -> i32,
    pub decode_bytes: unsafe extern "C" fn(
        bytes: ZextSlice,
        ext_hint: ZextSlice,
        target_max_dim: u32,
        cancel_token: u64,
        out: *mut ZextDecodedImage,
    ) -> i32,
    pub free_decoded: unsafe extern "C" fn(img: *mut ZextDecodedImage),
}

unsafe impl Sync for ZextImageCodecVTable {}
