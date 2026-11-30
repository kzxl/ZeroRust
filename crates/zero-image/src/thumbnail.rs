use crate::decoder::{
    apply_orientation_bgra, decode_bytes_to_bgra, decode_svg_to_bgra, read_file_bytes,
    rgba_to_bgra_in_place, DecodeError, PixelBuffer,
};
use crate::exif::read_exif_orientation;
use crate::formats::{detect_format, ImageFormatKind};
use crate::raw_preview::try_extract_embedded_jpeg;
use fast_image_resize::images::Image as FirImage;
use fast_image_resize::{PixelType, ResizeAlg, ResizeOptions, Resizer};
use image::{ImageFormat, ImageReader};
use std::io::Cursor;
use std::path::Path;

/// Decodes a fast, memory-efficient thumbnail preserving aspect ratio within `target_size`.
/// Uses SVG direct rasterization, embedded EXIF/RAW JPEG preview fast-path, and SIMD resize.
pub fn decode_thumbnail(path: &Path, target_size: u32) -> Result<PixelBuffer, DecodeError> {
    let target = target_size.clamp(32, 1024);
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default();

    let file_bytes = read_file_bytes(path)?;
    let bytes = file_bytes.as_ref();
    let kind = detect_format(bytes, ext);

    if kind == ImageFormatKind::PlatformCodec {
        return Err(DecodeError::NeedsPlatformCodec(ext.to_string()));
    }
    if kind == ImageFormatKind::Unknown {
        return Err(DecodeError::Unsupported(ext.to_string()));
    }

    // Fast-path 1: SVG direct rasterization at target size
    if kind == ImageFormatKind::Svg {
        let (w, h, bgra) = decode_svg_to_bgra(bytes, Some(target))?;
        return Ok(PixelBuffer {
            width: w,
            height: h,
            stride: w * 4,
            bgra_pixels: bgra,
        });
    }

    let orientation = read_exif_orientation(bytes);

    // Fast-path 2: Embedded JPEG preview (RAW or large JPEG with EXIF thumbnail)
    if matches!(kind, ImageFormatKind::CameraRaw | ImageFormatKind::Jpeg) {
        let is_raw = kind == ImageFormatKind::CameraRaw;
        if let Some(emb) = try_extract_embedded_jpeg(bytes, false) {
            if let Ok(dyn_img) = ImageReader::with_format(Cursor::new(emb), ImageFormat::Jpeg).decode()
            {
                let rgba = dyn_img.to_rgba8();
                let mut w = rgba.width();
                let mut h = rgba.height();
                let mut bgra = rgba.into_raw();
                rgba_to_bgra_in_place(&mut bgra);
                if orientation > 1 && orientation <= 8 {
                    let (nw, nh, rot) = apply_orientation_bgra(w, h, &bgra, orientation);
                    w = nw;
                    h = nh;
                    bgra = rot;
                }
                if !is_raw && w.max(h) < target / 2 {
                    // Embedded JPEG thumbnail is tiny; fall through to full decode for crispness
                } else {
                    return resize_bgra_simd(w, h, bgra, target);
                }
            }
        }
    }

    // Fast-path 3: Full decode + SIMD resize
    let (mut w, mut h, mut bgra, skip_rotate) = decode_bytes_to_bgra(bytes, kind, Some(target))?;
    if !skip_rotate && orientation > 1 && orientation <= 8 {
        let (nw, nh, rot) = apply_orientation_bgra(w, h, &bgra, orientation);
        w = nw;
        h = nh;
        bgra = rot;
    }

    resize_bgra_simd(w, h, bgra, target)
}

fn resize_bgra_simd(
    src_w: u32,
    src_h: u32,
    src_bgra: Vec<u8>,
    target_max: u32,
) -> Result<PixelBuffer, DecodeError> {
    if src_w == 0 || src_h == 0 {
        return Err(DecodeError::DecodeFailed("Zero image dimensions".to_string()));
    }
    if src_w <= target_max && src_h <= target_max {
        return Ok(PixelBuffer {
            width: src_w,
            height: src_h,
            stride: src_w * 4,
            bgra_pixels: src_bgra,
        });
    }

    let scale = target_max as f64 / src_w.max(src_h) as f64;
    let dst_w = ((src_w as f64 * scale).round() as u32).max(1);
    let dst_h = ((src_h as f64 * scale).round() as u32).max(1);

    let src_img = FirImage::from_vec_u8(src_w, src_h, src_bgra, PixelType::U8x4)
        .map_err(|e| DecodeError::DecodeFailed(format!("FIR src error: {e}")))?;
    let mut dst_img = FirImage::new(dst_w, dst_h, PixelType::U8x4);

    let mut resizer = Resizer::new();
    let options = ResizeOptions::new()
        .resize_alg(ResizeAlg::Convolution(fast_image_resize::FilterType::Bilinear));
    resizer
        .resize(&src_img, &mut dst_img, Some(&options))
        .map_err(|e| DecodeError::DecodeFailed(format!("FIR resize error: {e}")))?;

    let bgra_pixels = dst_img.into_vec();
    Ok(PixelBuffer {
        width: dst_w,
        height: dst_h,
        stride: dst_w * 4,
        bgra_pixels,
    })
}
