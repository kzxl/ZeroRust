//! Zero-copy WinRT `Windows.Media.Ocr` engine using `IMemoryBufferByteAccess`.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use serde::Serialize;
use windows::core::Interface;
use windows::Globalization::Language;
use windows::Graphics::Imaging::{BitmapAlphaMode, BitmapBufferAccessMode, BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Win32::System::WinRT::{IMemoryBufferByteAccess, RoInitialize, RO_INIT_MULTITHREADED};

#[derive(Debug, Clone, Serialize)]
pub struct OcrWordOut {
    pub text: String,
    pub bounds: [i32; 4],
    pub cx: i32,
    pub cy: i32,
}

#[derive(Debug, Clone, Serialize)]
pub struct OcrLineOut {
    pub text: String,
    pub bounds: [i32; 4],
    pub cx: i32,
    pub cy: i32,
    pub words: Vec<OcrWordOut>,
}

#[derive(Debug, Clone, Serialize)]
pub struct OcrOutput {
    pub available: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lines: Option<Vec<OcrLineOut>>,
}

impl OcrOutput {
    fn unavailable(reason: impl Into<String>) -> Self {
        Self {
            available: false,
            reason: Some(reason.into()),
            language: None,
            text: None,
            lines: None,
        }
    }
}

static OCR_AVAILABLE: OnceLock<bool> = OnceLock::new();
static OCR_ENGINE_CACHE: OnceLock<Mutex<HashMap<String, OcrEngine>>> = OnceLock::new();

fn cached_ocr_engine(language_tag: &str) -> Option<OcrEngine> {
    let key = language_tag.trim().to_ascii_lowercase();
    let cache = OCR_ENGINE_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(guard) = cache.lock() {
        if let Some(eng) = guard.get(&key) {
            return Some(eng.clone());
        }
    }

    let engine = if !key.is_empty() {
        let tag_h = windows::core::HSTRING::from(language_tag.trim());
        Language::CreateLanguage(&tag_h)
            .ok()
            .filter(|lang| OcrEngine::IsLanguageSupported(lang).unwrap_or(false))
            .and_then(|lang| OcrEngine::TryCreateFromLanguage(&lang).ok())
            .or_else(|| OcrEngine::TryCreateFromUserProfileLanguages().ok())
    } else {
        OcrEngine::TryCreateFromUserProfileLanguages().ok()
    }?;

    if let Ok(mut guard) = cache.lock() {
        guard.insert(key, engine.clone());
    }
    Some(engine)
}

/// Checks if at least one WinRT OCR recognizer language is installed.
pub fn is_winrt_ocr_available() -> bool {
    *OCR_AVAILABLE.get_or_init(|| {
        unsafe {
            let _ = RoInitialize(RO_INIT_MULTITHREADED);
        }
        cached_ocr_engine("").is_some()
    })
}

/// Returns all installed WinRT OCR recognizer BCP-47 language tags.
pub fn get_ocr_languages() -> Vec<String> {
    unsafe {
        let _ = RoInitialize(RO_INIT_MULTITHREADED);
    }
    let mut out = Vec::new();
    if let Ok(langs) = OcrEngine::AvailableRecognizerLanguages() {
        if let Ok(size) = langs.Size() {
            for i in 0..size {
                if let Ok(lang) = langs.GetAt(i) {
                    if let Ok(tag) = lang.LanguageTag() {
                        out.push(tag.to_string());
                    }
                }
            }
        }
    }
    out
}

/// Runs WinRT OCR directly on an in-memory top-down BGRA32 buffer (zero PNG round-trip).
pub fn run_winrt_ocr_bgra32(
    bgra: &[u8],
    stride: usize,
    width: u32,
    height: u32,
    language_tag: &str,
    origin_x: i32,
    origin_y: i32,
) -> OcrOutput {
    if width == 0 || height == 0 || stride < (width as usize) * 4 || bgra.len() < stride * (height as usize) {
        return OcrOutput::unavailable("invalid_buffer");
    }

    unsafe {
        let _ = RoInitialize(RO_INIT_MULTITHREADED);
    }

    let Some(engine) = cached_ocr_engine(language_tag) else {
        return OcrOutput::unavailable("no_ocr_language_installed");
    };

    let sb = match SoftwareBitmap::CreateWithAlpha(
        BitmapPixelFormat::Bgra8,
        width as i32,
        height as i32,
        BitmapAlphaMode::Premultiplied,
    ) {
        Ok(b) => b,
        Err(e) => return OcrOutput::unavailable(format!("winrt_ocr_error: Create SoftwareBitmap {e}")),
    };

    // Copy BGRA32 directly into WinRT SoftwareBitmap buffer via IMemoryBufferByteAccess
    let copy_res: Result<(), String> = (|| {
        let buf = sb
            .LockBuffer(BitmapBufferAccessMode::Write)
            .map_err(|e| format!("LockBuffer: {e}"))?;
        let desc = buf
            .GetPlaneDescription(0)
            .map_err(|e| format!("GetPlaneDescription: {e}"))?;
        let mem_ref = buf
            .CreateReference()
            .map_err(|e| format!("CreateReference: {e}"))?;
        let byte_access: IMemoryBufferByteAccess = mem_ref
            .cast()
            .map_err(|e| format!("Cast IMemoryBufferByteAccess: {e}"))?;

        let mut dst_ptr: *mut u8 = std::ptr::null_mut();
        let mut dst_cap: u32 = 0;
        unsafe {
            byte_access
                .GetBuffer(&mut dst_ptr, &mut dst_cap)
                .map_err(|e| format!("GetBuffer: {e}"))?;
            if dst_ptr.is_null() {
                return Err("GetBuffer returned null".into());
            }
            let dst_stride = desc.Stride as usize;
            let start_off = desc.StartIndex as usize;
            let row_bytes = (width as usize) * 4;
            let needed = start_off + (height as usize - 1) * dst_stride + row_bytes;
            if (dst_cap as usize) < needed {
                return Err("SoftwareBitmap buffer too small".into());
            }
            if stride == dst_stride && start_off == 0 && (height as usize) > 0 {
                let total = (height as usize - 1) * stride + row_bytes;
                std::ptr::copy_nonoverlapping(bgra.as_ptr(), dst_ptr, total);
            } else {
                for y in 0..(height as usize) {
                    let s_row = &bgra[y * stride..y * stride + row_bytes];
                    let d_ptr = dst_ptr.add(start_off + y * dst_stride);
                    std::ptr::copy_nonoverlapping(s_row.as_ptr(), d_ptr, row_bytes);
                }
            }
        }
        let _ = mem_ref.Close();
        let _ = buf.Close();
        Ok(())
    })();

    if let Err(err) = copy_res {
        let _ = sb.Close();
        return OcrOutput::unavailable(format!("winrt_ocr_error: {err}"));
    }

    let op = match engine.RecognizeAsync(&sb) {
        Ok(o) => o,
        Err(e) => {
            let _ = sb.Close();
            return OcrOutput::unavailable(format!("winrt_ocr_error: RecognizeAsync {e}"));
        }
    };
    let ocr_res = match op.join() {
        Ok(r) => r,
        Err(e) => {
            let _ = sb.Close();
            return OcrOutput::unavailable(format!("winrt_ocr_error: RecognizeAsync.join {e}"));
        }
    };
    let _ = sb.Close();

    let mut lines_out = Vec::new();
    let mut full_text = String::new();

    if let Ok(lines) = ocr_res.Lines() {
        let line_count = lines.Size().unwrap_or(0);
        for i in 0..line_count {
            let Ok(line) = lines.GetAt(i) else { continue };
            let line_text = line.Text().map(|s| s.to_string()).unwrap_or_default();
            if i > 0 {
                full_text.push('\n');
            }
            full_text.push_str(&line_text);

            let mut min_x = f64::MAX;
            let mut min_y = f64::MAX;
            let mut max_x = 0.0f64;
            let mut max_y = 0.0f64;
            let mut words_out = Vec::new();

            if let Ok(words) = line.Words() {
                let wc = words.Size().unwrap_or(0);
                for j in 0..wc {
                    let Ok(w) = words.GetAt(j) else { continue };
                    let Ok(wr) = w.BoundingRect() else { continue };
                    let rx = wr.X as f64;
                    let ry = wr.Y as f64;
                    let rw = wr.Width as f64;
                    let rh = wr.Height as f64;
                    if rx < min_x {
                        min_x = rx;
                    }
                    if ry < min_y {
                        min_y = ry;
                    }
                    if rx + rw > max_x {
                        max_x = rx + rw;
                    }
                    if ry + rh > max_y {
                        max_y = ry + rh;
                    }

                    let wx = origin_x + rx.round() as i32;
                    let wy = origin_y + ry.round() as i32;
                    let ww = (rw.round() as i32).max(1);
                    let wh = (rh.round() as i32).max(1);
                    words_out.push(OcrWordOut {
                        text: w.Text().map(|s| s.to_string()).unwrap_or_default(),
                        bounds: [wx, wy, ww, wh],
                        cx: wx + ww / 2,
                        cy: wy + wh / 2,
                    });
                }
            }

            let lx = if min_x == f64::MAX {
                origin_x
            } else {
                origin_x + min_x.round() as i32
            };
            let ly = if min_y == f64::MAX {
                origin_y
            } else {
                origin_y + min_y.round() as i32
            };
            let lw = if min_x == f64::MAX {
                0
            } else {
                ((max_x - min_x).round() as i32).max(1)
            };
            let lh = if min_y == f64::MAX {
                0
            } else {
                ((max_y - min_y).round() as i32).max(1)
            };

            lines_out.push(OcrLineOut {
                text: line_text,
                bounds: [lx, ly, lw, lh],
                cx: lx + lw / 2,
                cy: ly + lh / 2,
                words: words_out,
            });
        }
    }

    let recognized_lang = engine
        .RecognizerLanguage()
        .and_then(|l| l.LanguageTag())
        .map(|s| s.to_string())
        .ok();

    OcrOutput {
        available: true,
        reason: None,
        language: recognized_lang,
        text: Some(full_text),
        lines: Some(lines_out),
    }
}
