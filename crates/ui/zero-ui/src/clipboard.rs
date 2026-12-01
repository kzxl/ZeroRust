//! Zero-dependency native OS clipboard access (Win32 Unicode UTF-16 & CF_DIB image).

pub fn encode_dib_bgra(width: u32, height: u32, bgra: &[u8]) -> Option<Vec<u8>> {
    if width == 0 || height == 0 || width > 32_768 || height > 32_768 {
        return None;
    }
    let row_bytes = (width as usize).checked_mul(4)?;
    let pixel_bytes = row_bytes.checked_mul(height as usize)?;
    if bgra.len() < pixel_bytes {
        return None;
    }
    let mut out = Vec::with_capacity(40 + pixel_bytes);
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&(width as i32).to_le_bytes());
    out.extend_from_slice(&(height as i32).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&32u16.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&(pixel_bytes as u32).to_le_bytes());
    out.extend_from_slice(&[0u8; 16]);
    for y in (0..height as usize).rev() {
        let start = y * row_bytes;
        out.extend_from_slice(&bgra[start..start + row_bytes]);
    }
    Some(out)
}

pub fn decode_dib_to_bgra(bytes: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    if bytes.len() < 40 {
        return None;
    }
    let bi_size = u32::from_le_bytes(bytes[0..4].try_into().ok()?);
    let w_i32 = i32::from_le_bytes(bytes[4..8].try_into().ok()?);
    let h_i32 = i32::from_le_bytes(bytes[8..12].try_into().ok()?);
    let bit_count = u16::from_le_bytes(bytes[14..16].try_into().ok()?);
    let compression = u32::from_le_bytes(bytes[16..20].try_into().ok()?);
    let clr_used = u32::from_le_bytes(bytes[32..36].try_into().ok()?);

    if bi_size < 40 || w_i32 <= 0 || h_i32 == 0 || !matches!(bit_count, 24 | 32) {
        return None;
    }
    if !matches!(compression, 0 | 3) {
        return None;
    }
    let width = w_i32 as u32;
    let height = h_i32.unsigned_abs();
    if width > 32_768 || height > 32_768 {
        return None;
    }
    let top_down = h_i32 < 0;

    let mut offset = bi_size as usize;
    if compression == 3 && bi_size == 40 {
        offset = offset.checked_add(12)?;
    }
    if clr_used > 0 {
        offset = offset.checked_add((clr_used as usize).checked_mul(4)?)?;
    }

    let bpp = (bit_count as usize) / 8;
    let src_stride = ((width as usize).checked_mul(bpp)?.checked_add(3)?) & !3;
    let needed = offset.checked_add(src_stride.checked_mul(height as usize)?)?;
    if bytes.len() < needed {
        return None;
    }

    let dst_row = (width as usize) * 4;
    let mut bgra = vec![0u8; dst_row * (height as usize)];
    let mut any_nonzero_alpha = bit_count == 24;

    for y in 0..height as usize {
        let src_y = if top_down {
            y
        } else {
            (height as usize) - 1 - y
        };
        let src = &bytes[offset + src_y * src_stride..offset + src_y * src_stride + src_stride];
        let dst = &mut bgra[y * dst_row..(y + 1) * dst_row];
        if bit_count == 32 {
            dst.copy_from_slice(&src[..dst_row]);
            if !any_nonzero_alpha && dst.as_chunks::<4>().0.iter().any(|px| px[3] != 0) {
                any_nonzero_alpha = true;
            }
        } else {
            for x in 0..width as usize {
                let s = x * 3;
                let d = x * 4;
                dst[d] = src[s];
                dst[d + 1] = src[s + 1];
                dst[d + 2] = src[s + 2];
                dst[d + 3] = 255;
            }
        }
    }

    if bit_count == 32 && !any_nonzero_alpha {
        for px in bgra.as_chunks_mut::<4>().0 {
            px[3] = 255;
        }
    }
    Some((width, height, bgra))
}

#[cfg(target_os = "windows")]
mod imp {
    use super::{decode_dib_to_bgra, encode_dib_bgra};
    use std::ffi::c_void;

    const CF_DIB: u32 = 8;
    const CF_UNICODETEXT: u32 = 13;
    const GMEM_MOVEABLE: u32 = 0x0002;
    const MAX_CLIPBOARD_DIB_BYTES: usize = 256 * 1024 * 1024;

    #[link(name = "user32")]
    extern "system" {
        fn OpenClipboard(hwnd_new_owner: *mut c_void) -> i32;
        fn CloseClipboard() -> i32;
        fn EmptyClipboard() -> i32;
        fn GetClipboardData(format: u32) -> *mut c_void;
        fn SetClipboardData(format: u32, mem: *mut c_void) -> *mut c_void;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GlobalAlloc(flags: u32, bytes: usize) -> *mut c_void;
        fn GlobalLock(mem: *mut c_void) -> *mut c_void;
        fn GlobalUnlock(mem: *mut c_void) -> i32;
        fn GlobalFree(mem: *mut c_void) -> *mut c_void;
        fn GlobalSize(mem: *mut c_void) -> usize;
    }

    pub fn get_text() -> Option<String> {
        unsafe {
            if OpenClipboard(std::ptr::null_mut()) == 0 {
                return None;
            }
            let handle = GetClipboardData(CF_UNICODETEXT);
            let mut result = None;
            if !handle.is_null() {
                let ptr = GlobalLock(handle) as *const u16;
                if !ptr.is_null() {
                    let mut len = 0usize;
                    while *ptr.add(len) != 0 {
                        len += 1;
                        if len > 4 * 1024 * 1024 {
                            break;
                        }
                    }
                    let slice = std::slice::from_raw_parts(ptr, len);
                    result = Some(String::from_utf16_lossy(slice));
                    let _ = GlobalUnlock(handle);
                }
            }
            let _ = CloseClipboard();
            result
        }
    }

    pub fn set_text(text: &str) -> bool {
        let mut utf16: Vec<u16> = text.encode_utf16().collect();
        utf16.push(0);
        let byte_len = utf16.len() * std::mem::size_of::<u16>();
        unsafe {
            if OpenClipboard(std::ptr::null_mut()) == 0 {
                return false;
            }
            let _ = EmptyClipboard();
            let hmem = GlobalAlloc(GMEM_MOVEABLE, byte_len);
            if hmem.is_null() {
                let _ = CloseClipboard();
                return false;
            }
            let dst = GlobalLock(hmem) as *mut u16;
            if dst.is_null() {
                let _ = GlobalFree(hmem);
                let _ = CloseClipboard();
                return false;
            }
            std::ptr::copy_nonoverlapping(utf16.as_ptr(), dst, utf16.len());
            let _ = GlobalUnlock(hmem);
            let res = SetClipboardData(CF_UNICODETEXT, hmem);
            if res.is_null() {
                let _ = GlobalFree(hmem);
            }
            let _ = CloseClipboard();
            !res.is_null()
        }
    }

    pub fn get_image_bgra() -> Option<(u32, u32, Vec<u8>)> {
        unsafe {
            if OpenClipboard(std::ptr::null_mut()) == 0 {
                return None;
            }
            let handle = GetClipboardData(CF_DIB);
            let mut result = None;
            if !handle.is_null() {
                let size = GlobalSize(handle);
                if (40..=MAX_CLIPBOARD_DIB_BYTES).contains(&size) {
                    let ptr = GlobalLock(handle) as *const u8;
                    if !ptr.is_null() {
                        let slice = std::slice::from_raw_parts(ptr, size);
                        result = decode_dib_to_bgra(slice);
                        let _ = GlobalUnlock(handle);
                    }
                }
            }
            let _ = CloseClipboard();
            result
        }
    }

    pub fn set_image_bgra(width: u32, height: u32, bgra: &[u8]) -> bool {
        let Some(dib) = encode_dib_bgra(width, height, bgra) else {
            return false;
        };
        unsafe {
            if OpenClipboard(std::ptr::null_mut()) == 0 {
                return false;
            }
            let _ = EmptyClipboard();
            let hmem = GlobalAlloc(GMEM_MOVEABLE, dib.len());
            if hmem.is_null() {
                let _ = CloseClipboard();
                return false;
            }
            let dst = GlobalLock(hmem) as *mut u8;
            if dst.is_null() {
                let _ = GlobalFree(hmem);
                let _ = CloseClipboard();
                return false;
            }
            std::ptr::copy_nonoverlapping(dib.as_ptr(), dst, dib.len());
            let _ = GlobalUnlock(hmem);
            let res = SetClipboardData(CF_DIB, hmem);
            if res.is_null() {
                let _ = GlobalFree(hmem);
            }
            let _ = CloseClipboard();
            !res.is_null()
        }
    }
}

#[cfg(not(target_os = "windows"))]
mod imp {
    pub fn get_text() -> Option<String> {
        None
    }

    pub fn set_text(_text: &str) -> bool {
        false
    }

    pub fn get_image_bgra() -> Option<(u32, u32, Vec<u8>)> {
        None
    }

    pub fn set_image_bgra(_width: u32, _height: u32, _bgra: &[u8]) -> bool {
        false
    }
}

pub fn get_text() -> Option<String> {
    imp::get_text()
}

pub fn set_text(text: &str) -> bool {
    imp::set_text(text)
}

pub fn get_image_bgra() -> Option<(u32, u32, Vec<u8>)> {
    imp::get_image_bgra()
}

pub fn set_image_bgra(width: u32, height: u32, bgra: &[u8]) -> bool {
    imp::set_image_bgra(width, height, bgra)
}
