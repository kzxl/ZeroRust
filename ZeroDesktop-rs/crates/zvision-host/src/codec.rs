//! SIMD image scaling (`fast_image_resize`), JPEG/PNG encoding, and template/reference image loading.

use std::fs::File;
use std::io::BufWriter;
use std::path::Path;

use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use fast_image_resize::images::{Image, ImageRef};
use fast_image_resize::{PixelType, ResizeAlg, ResizeOptions, Resizer};
use jpeg_encoder::{ColorType, Encoder};

/// Resizes a top-down BGRA32 buffer to `max_width` (if `max_width > 0 && width > max_width`) using SIMD Bilinear/Lanczos3.
/// Returns tightly-packed `(bgra_bytes, out_w, out_h)`.
pub fn resize_bgra_if_needed(
    bgra: &[u8],
    stride: usize,
    width: u32,
    height: u32,
    max_width: u32,
) -> Result<(Vec<u8>, u32, u32), String> {
    let w = width.max(1);
    let h = height.max(1);
    let row_bytes = (w as usize) * 4;
    let mut tight = Vec::with_capacity(row_bytes * (h as usize));
    if stride == row_bytes && bgra.len() >= row_bytes * (h as usize) {
        tight.extend_from_slice(&bgra[..row_bytes * (h as usize)]);
    } else {
        for y in 0..(h as usize) {
            let off = y * stride;
            if off + row_bytes <= bgra.len() {
                tight.extend_from_slice(&bgra[off..off + row_bytes]);
            } else {
                tight.resize(tight.len() + row_bytes, 0);
            }
        }
    }

    if max_width == 0 || w <= max_width {
        return Ok((tight, w, h));
    }

    let nw = max_width;
    let nh = ((h as f64) * (nw as f64 / w as f64)).round().max(1.0) as u32;

    let src_img = ImageRef::new(w, h, &tight, PixelType::U8x4)
        .map_err(|e| format!("fast_image_resize src error: {e}"))?;
    let mut dst_img = Image::new(nw, nh, PixelType::U8x4);
    let mut resizer = Resizer::new();
    let opts = ResizeOptions::new().resize_alg(ResizeAlg::Convolution(
        fast_image_resize::FilterType::Bilinear,
    ));
    resizer
        .resize(&src_img, &mut dst_img, Some(&opts))
        .map_err(|e| format!("fast_image_resize error: {e}"))?;

    Ok((dst_img.into_vec(), nw, nh))
}

/// Encodes tightly packed BGRA32 pixels into JPEG bytes (`quality` in `1..=100`).
pub fn encode_jpeg_bgra(bgra: &[u8], width: u32, height: u32, quality: u8) -> Result<Vec<u8>, String> {
    let w = width as usize;
    let h = height as usize;
    if bgra.len() < w * h * 4 {
        return Err("Buffer smaller than BGRA dimensions".into());
    }
    let mut rgb = Vec::with_capacity(w * h * 3);
    for px in bgra[..w * h * 4].chunks_exact(4) {
        rgb.push(px[2]);
        rgb.push(px[1]);
        rgb.push(px[0]);
    }
    let mut out = Vec::with_capacity((w * h) / 4);
    let enc = Encoder::new(&mut out, quality.clamp(1, 100));
    enc.encode(&rgb, width as u16, height as u16, ColorType::Rgb)
        .map_err(|e| format!("JPEG encode error: {e}"))?;
    Ok(out)
}

/// Encodes BGRA32 pixels directly to a base64 JPEG string.
pub fn encode_jpeg_base64(bgra: &[u8], width: u32, height: u32, quality: u8) -> Result<String, String> {
    let bytes = encode_jpeg_bgra(bgra, width, height, quality)?;
    Ok(B64.encode(&bytes))
}

/// Saves BGRA32 pixels as a JPEG file on disk (creating parent directories as needed).
pub fn save_jpeg_file(path: &str, bgra: &[u8], width: u32, height: u32, quality: u8) -> Result<(), String> {
    if let Some(parent) = Path::new(path).parent() {
        if !parent.as_os_str().is_empty() && !parent.exists() {
            std::fs::create_dir_all(parent).map_err(|e| format!("mkdir failed: {e}"))?;
        }
    }
    let bytes = encode_jpeg_bgra(bgra, width, height, quality)?;
    std::fs::write(path, &bytes).map_err(|e| format!("write JPEG failed: {e}"))
}

/// Saves tightly-packed top-down BGRA32 pixels as a PNG file.
pub fn save_bgra_png(path: &str, bgra: &[u8], width: u32, height: u32) -> Result<(), String> {
    if let Some(parent) = Path::new(path).parent() {
        if !parent.as_os_str().is_empty() && !parent.exists() {
            std::fs::create_dir_all(parent).map_err(|e| format!("mkdir failed: {e}"))?;
        }
    }
    let file = File::create(path).map_err(|e| format!("create PNG failed: {e}"))?;
    let w = BufWriter::new(file);
    let mut enc = png::Encoder::new(w, width, height);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut writer = enc
        .write_header()
        .map_err(|e| format!("PNG header error: {e}"))?;

    let count = (width as usize) * (height as usize);
    let mut rgba = Vec::with_capacity(count * 4);
    for px in bgra[..count * 4].chunks_exact(4) {
        rgba.push(px[2]);
        rgba.push(px[1]);
        rgba.push(px[0]);
        rgba.push(px[3]);
    }
    writer
        .write_image_data(&rgba)
        .map_err(|e| format!("PNG write error: {e}"))
}

/// Loads a PNG/JPEG/BMP image file into tightly-packed top-down BGRA32 bytes.
pub fn load_image_bgra(path: &str) -> Result<(Vec<u8>, usize, usize), String> {
    if path.is_empty() || !Path::new(path).exists() {
        return Err(format!("invalid_argument: image path does not exist: {path}"));
    }
    let dyn_img = image::open(path).map_err(|e| format!("image_load_failed: {e}"))?;
    let rgba = dyn_img.to_rgba8();
    let w = rgba.width() as usize;
    let h = rgba.height() as usize;
    let mut bgra = rgba.into_raw();
    for px in bgra.chunks_exact_mut(4) {
        px.swap(0, 2);
    }
    Ok((bgra, w, h))
}

/// Loads a PNG/JPEG/BMP image file directly as BT.709 Gray8 bytes.
pub fn load_image_gray8(path: &str) -> Result<(Vec<u8>, usize, usize), String> {
    let (bgra, w, h) = load_image_bgra(path)?;
    let gray = zero_graphics::desktop_vision::bgra32_to_gray8_vec(&bgra, w * 4, w, h);
    Ok((gray, w, h))
}
