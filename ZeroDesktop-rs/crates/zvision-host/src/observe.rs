//! Shared host state, parallel `observe` pipeline, and frame diff cache.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, UNIX_EPOCH};

use serde_json::{json, Value};
use zero_capture::{RawBgraFrame, Win32CaptureRouter};
use zero_desktop_win::{ocr, uia, window};
use zero_graphics::desktop_vision::{
    build_som_marks_bgra32, compute_frame_diff_bgra32, dhash_to_hex, render_som_overlay_bgra32,
    FrameDiffResult,
};
use zero_input::Win32PhysicalInjector;

use crate::codec::{encode_jpeg_base64, load_image_gray8, resize_bgra_if_needed, save_jpeg_file};

struct CachedFrame {
    w: u32,
    h: u32,
    stride: usize,
    data: Vec<u8>,
    dhash: u64,
    seq: u64,
}

struct CachedTemplate {
    len: u64,
    modified_ns: u128,
    width: usize,
    height: usize,
    gray: Arc<Vec<u8>>,
    seq: u64,
}

/// Thread-safe shared state for the persistent `zvision-host` process.
pub struct HostState {
    pub capture_router: Mutex<Win32CaptureRouter>,
    pub physical: Mutex<Win32PhysicalInjector>,
    frame_cache: Mutex<(u64, HashMap<String, CachedFrame>)>,
    template_cache: Mutex<(u64, HashMap<String, CachedTemplate>)>,
    last_uia_hash_by_hwnd: Mutex<HashMap<isize, String>>,
    capability_by_hwnd: Mutex<HashMap<isize, String>>,
}

impl Default for HostState {
    fn default() -> Self {
        Self::new()
    }
}

impl HostState {
    pub fn new() -> Self {
        Self {
            capture_router: Mutex::new(Win32CaptureRouter::new()),
            physical: Mutex::new(Win32PhysicalInjector::new()),
            frame_cache: Mutex::new((0, HashMap::new())),
            template_cache: Mutex::new((0, HashMap::new())),
            last_uia_hash_by_hwnd: Mutex::new(HashMap::new()),
            capability_by_hwnd: Mutex::new(HashMap::new()),
        }
    }

    /// Loads and caches decoded grayscale template pixels keyed by `(len, modified_ns)`.
    pub fn load_template_gray8_cached(&self, path: &str) -> Result<(Arc<Vec<u8>>, usize, usize), String> {
        let meta = std::fs::metadata(path)
            .map_err(|_| format!("invalid_argument: template_path does not exist: {path}"))?;
        let len = meta.len();
        let modified_ns = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_nanos())
            .unwrap_or(0);

        if let Ok(guard) = self.template_cache.lock() {
            if let Some(hit) = guard.1.get(path) {
                if hit.len == len && hit.modified_ns == modified_ns {
                    return Ok((Arc::clone(&hit.gray), hit.width, hit.height));
                }
            }
        }

        let (gray_vec, w, h) = load_image_gray8(path)?;
        let gray = Arc::new(gray_vec);
        if let Ok(mut guard) = self.template_cache.lock() {
            let (seq, cache) = &mut *guard;
            *seq += 1;
            let next_seq = *seq;
            cache.insert(
                path.to_string(),
                CachedTemplate {
                    len,
                    modified_ns,
                    width: w,
                    height: h,
                    gray: Arc::clone(&gray),
                    seq: next_seq,
                },
            );
            if cache.len() > 16 {
                if let Some(oldest) = cache.iter().min_by_key(|(_, v)| v.seq).map(|(k, _)| k.clone()) {
                    cache.remove(&oldest);
                }
            }
        }
        Ok((gray, w, h))
    }

    pub fn last_capture_backend(&self) -> &'static str {
        self.capture_router
            .lock()
            .map(|r| r.last_backend())
            .unwrap_or("unknown")
    }

    pub fn get_cached_capability(&self, hwnd: isize) -> Option<String> {
        if hwnd == 0 {
            return None;
        }
        self.capability_by_hwnd
            .lock()
            .ok()
            .and_then(|m| m.get(&hwnd).cloned())
    }

    pub fn set_cached_capability(&self, hwnd: isize, cap: &str) {
        if hwnd == 0 || cap.is_empty() {
            return;
        }
        if let Ok(mut m) = self.capability_by_hwnd.lock() {
            m.insert(hwnd, cap.to_string());
        }
    }

    /// Captures the target window (or ROI) using the unified Win32 router.
    pub fn capture_target_bitmap(
        &self,
        hwnd: isize,
        raw_rect: (i32, i32, i32, i32),
        vis_rect: (i32, i32, i32, i32),
        roi: Option<(i32, i32, u32, u32)>,
    ) -> Result<RawBgraFrame, String> {
        let is_fg = window::foreground_hwnd() == hwnd;
        let mut router = self
            .capture_router
            .lock()
            .map_err(|_| "Capture router mutex poisoned".to_string())?;
        router
            .capture_window(hwnd, raw_rect, vis_rect, roi, is_fg)
            .map_err(|e| format!("capture_failed: {e}"))
    }

    /// Updates the LRU frame cache (max 16 keys) and computes SIMD tile-XOR frame diff + 64-bit dHash.
    pub fn compute_frame_diff(
        &self,
        hwnd: isize,
        roi_key: &str,
        frame: &RawBgraFrame,
        origin_x: i32,
        origin_y: i32,
    ) -> FrameDiffResult {
        let key = format!("{hwnd}|{roi_key}");
        let Ok(mut guard) = self.frame_cache.lock() else {
            return compute_frame_diff_bgra32(
                &frame.data,
                None,
                frame.stride,
                frame.width as usize,
                frame.height as usize,
                origin_x,
                origin_y,
                None,
            );
        };

        let (seq_counter, cache) = &mut *guard;
        let diff = if let Some(prev) = cache.get(&key) {
            if prev.w == frame.width && prev.h == frame.height && prev.stride == frame.stride {
                compute_frame_diff_bgra32(
                    &frame.data,
                    Some(&prev.data),
                    frame.stride,
                    frame.width as usize,
                    frame.height as usize,
                    origin_x,
                    origin_y,
                    Some(prev.dhash),
                )
            } else {
                compute_frame_diff_bgra32(
                    &frame.data,
                    None,
                    frame.stride,
                    frame.width as usize,
                    frame.height as usize,
                    origin_x,
                    origin_y,
                    None,
                )
            }
        } else {
            compute_frame_diff_bgra32(
                &frame.data,
                None,
                frame.stride,
                frame.width as usize,
                frame.height as usize,
                origin_x,
                origin_y,
                None,
            )
        };

        *seq_counter += 1;
        let next_seq = *seq_counter;
        cache.insert(
            key,
            CachedFrame {
                w: frame.width,
                h: frame.height,
                stride: frame.stride,
                data: frame.data.clone(),
                dhash: diff.dhash,
                seq: next_seq,
            },
        );
        if cache.len() > 16 {
            if let Some(oldest_k) = cache
                .iter()
                .min_by_key(|(_, v)| v.seq)
                .map(|(k, _)| k.clone())
            {
                cache.remove(&oldest_k);
            }
        }
        diff
    }
}

/// Handles `observe` with parallel UIA tree snapshot + Capture/FrameDiff.
pub fn handle_observe(state: &HostState, p: &Value) -> Result<Value, String> {
    let mut hwnd = p.get("hwnd").and_then(|v| v.as_i64()).unwrap_or(0) as isize;
    if hwnd == 0 {
        hwnd = window::foreground_hwnd();
    }
    if !window::is_valid_window(hwnd) {
        return Err("window_not_found: Target window not found".into());
    }

    let max_nodes = p.get("max_nodes").and_then(|v| v.as_u64()).unwrap_or(120) as usize;
    let query = p.get("query").and_then(|v| v.as_str()).unwrap_or("");
    let only_interactive = p
        .get("only_interactive")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let with_image = p
        .get("with_image")
        .and_then(|v| v.as_bool())
        .unwrap_or(true);
    let auto_gate = p
        .get("auto_gate")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let with_ocr = p.get("with_ocr").and_then(|v| v.as_bool()).unwrap_or(false);
    let with_som = p
        .get("with_som")
        .and_then(|v| v.as_str())
        .unwrap_or("off")
        .to_ascii_lowercase();
    let with_uia = p
        .get("with_uia")
        .and_then(|v| v.as_str())
        .unwrap_or("full")
        .to_ascii_lowercase();
    let max_width = p.get("max_width").and_then(|v| v.as_u64()).unwrap_or(1280) as u32;
    let settle_ms = p.get("settle_ms").and_then(|v| v.as_u64()).unwrap_or(0);
    let ocr_lang = p.get("language").and_then(|v| v.as_str()).unwrap_or("");
    let save_path = p.get("save_path").and_then(|v| v.as_str()).unwrap_or("");

    if settle_ms > 0 {
        std::thread::sleep(Duration::from_millis(settle_ms.min(2000)));
    }

    let vis_rect = window::get_visible_window_rect(hwnd)
        .ok_or_else(|| "window_not_found: Cannot read window rect".to_string())?;
    let raw_rect = window::get_raw_window_rect(hwnd).unwrap_or(vis_rect);
    let client_rect = window::get_client_bounds(hwnd);

    let win_w = (vis_rect.right - vis_rect.left).max(1);
    let win_h = (vis_rect.bottom - vis_rect.top).max(1);
    let (pid, proc_name) = window::window_pid_and_process(hwnd);
    let title = window::get_window_title(hwnd);

    let roi_opt = parse_roi(p.get("roi"));
    let (cap_origin_x, cap_origin_y, cap_w, cap_h, roi_key, roi_out) = match roi_opt {
        Some((rx, ry, rw, rh)) => (
            rx,
            ry,
            rw as i32,
            rh as i32,
            format!("{rx},{ry},{rw},{rh}"),
            Some([rx, ry, rw as i32, rh as i32]),
        ),
        None => (vis_rect.left, vis_rect.top, win_w, win_h, String::new(), None),
    };

    let uia_skipped = with_uia == "off" || with_uia == "false" || with_uia == "none";
    let raw_tuple = (raw_rect.left, raw_rect.top, raw_rect.right, raw_rect.bottom);
    let vis_tuple = (vis_rect.left, vis_rect.top, vis_rect.right, vis_rect.bottom);

    // Parallel execution: UIA snapshot || Capture + FrameDiff
    let (nodes_raw, capture_res) = std::thread::scope(|s| {
        let uia_handle = s.spawn(|| {
            if uia_skipped {
                Vec::new()
            } else {
                uia::snapshot_window(hwnd, max_nodes, query, only_interactive)
            }
        });
        let cap_res = state.capture_target_bitmap(hwnd, raw_tuple, vis_tuple, roi_opt);
        let nodes = uia_handle.join().unwrap_or_default();
        (nodes, cap_res)
    });

    let mut nodes = nodes_raw;
    let node_count_for_gate = nodes.len();
    let mut uia_unchanged = false;
    let uia_hash = if !uia_skipped {
        let h = uia::compute_tree_hash(&nodes);
        if with_uia == "diff" {
            let prev = state
                .last_uia_hash_by_hwnd
                .lock()
                .ok()
                .and_then(|mut m| m.insert(hwnd, h.clone()));
            if prev.as_deref() == Some(h.as_str()) {
                uia_unchanged = true;
                nodes.clear();
            }
        } else if let Ok(mut m) = state.last_uia_hash_by_hwnd.lock() {
            m.insert(hwnd, h.clone());
        }
        Some(h)
    } else {
        None
    };

    let run_som = (with_som == "on" || with_som == "true")
        || (with_som == "auto" && node_count_for_gate < 3);

    let mut dhash_hex = "0000000000000000".to_string();
    let mut dhash_distance = 64u32;
    let mut changed_pct = 0.0f64;
    let mut dirty_rect: Option<[i32; 4]> = None;
    let mut visual_changed = true;
    let mut ocr_result: Option<ocr::OcrOutput> = None;
    let mut som_marks_out: Option<Vec<Value>> = None;
    let mut image_suppressed = false;
    let mut image_b64: Option<String> = None;
    let mut image_mime: Option<&'static str> = None;
    let mut img_w = cap_w;
    let mut img_h = cap_h;

    if let Ok(frame) = capture_res {
        let diff = state.compute_frame_diff(hwnd, &roi_key, &frame, cap_origin_x, cap_origin_y);
        dhash_hex = dhash_to_hex(diff.dhash);
        dhash_distance = diff.dhash_distance;
        changed_pct = diff.changed_pixels_pct;
        dirty_rect = diff.dirty_rect;
        visual_changed = diff.visual_changed;

        if with_ocr || run_som {
            if with_ocr || ocr::is_winrt_ocr_available() {
                ocr_result = Some(ocr::run_winrt_ocr_bgra32(
                    &frame.data,
                    frame.stride,
                    frame.width,
                    frame.height,
                    ocr_lang,
                    cap_origin_x,
                    cap_origin_y,
                ));
            }
        }

        let som_marks = if run_som {
            let ocr_lines: Vec<(String, [i32; 4])> = ocr_result
                .as_ref()
                .and_then(|o| o.lines.as_ref())
                .map(|lines| lines.iter().map(|l| (l.text.clone(), l.bounds)).collect())
                .unwrap_or_default();
            let marks = build_som_marks_bgra32(
                &frame.data,
                frame.stride,
                frame.width as usize,
                frame.height as usize,
                &ocr_lines,
                cap_origin_x,
                cap_origin_y,
                30,
            );
            if !marks.is_empty() {
                som_marks_out = Some(
                    marks
                        .iter()
                        .map(|m| {
                            json!({
                                "id": m.id,
                                "label": m.label,
                                "rect": m.rect,
                                "cx": m.cx,
                                "cy": m.cy,
                                "source": m.source
                            })
                        })
                        .collect(),
                );
            }
            Some(marks)
        } else {
            None
        };

        let suppress_now = auto_gate
            && with_image
            && save_path.is_empty()
            && !visual_changed
            && (uia_skipped || node_count_for_gate >= 5)
            && !run_som;

        if suppress_now {
            image_suppressed = true;
        } else if with_image || !save_path.is_empty() {
            let (mut scaled_bgra, sw, sh) =
                resize_bgra_if_needed(&frame.data, frame.stride, frame.width, frame.height, max_width)?;
            img_w = sw as i32;
            img_h = sh as i32;
            if let Some(ref marks) = som_marks {
                if !marks.is_empty() {
                    render_som_overlay_bgra32(
                        &mut scaled_bgra,
                        (sw as usize) * 4,
                        sw as usize,
                        sh as usize,
                        marks,
                        cap_w.max(1) as usize,
                        cap_h.max(1) as usize,
                        cap_origin_x,
                        cap_origin_y,
                    );
                }
            }
            if !save_path.is_empty() {
                save_jpeg_file(save_path, &scaled_bgra, sw, sh, 84)?;
            }
            if with_image {
                image_b64 = Some(encode_jpeg_base64(&scaled_bgra, sw, sh, 80)?);
                image_mime = Some("image/jpeg");
            }
        }
    }

    let eff_w = if with_image && !image_suppressed { img_w } else { cap_w };
    let eff_h = if with_image && !image_suppressed { img_h } else { cap_h };

    let mut obj = serde_json::Map::new();
    obj.insert("hwnd".into(), json!(hwnd));
    obj.insert("pid".into(), json!(pid));
    obj.insert("process".into(), json!(proc_name));
    obj.insert("title".into(), json!(title));
    obj.insert(
        "bounds".into(),
        json!({ "x": vis_rect.left, "y": vis_rect.top, "w": win_w, "h": win_h }),
    );
    obj.insert(
        "raw_bounds".into(),
        json!({
            "x": raw_rect.left,
            "y": raw_rect.top,
            "w": (raw_rect.right - raw_rect.left).max(1),
            "h": (raw_rect.bottom - raw_rect.top).max(1),
        }),
    );
    if let Some(cb) = client_rect {
        obj.insert(
            "client_bounds".into(),
            json!({
                "x": cb.left,
                "y": cb.top,
                "w": (cb.right - cb.left).max(0),
                "h": (cb.bottom - cb.top).max(0),
            }),
        );
    }
    if let Some(ro) = roi_out {
        obj.insert("roi".into(), json!(ro));
    }
    obj.insert("image_size".into(), json!({ "w": eff_w, "h": eff_h }));
    obj.insert("dhash".into(), json!(dhash_hex));
    obj.insert("dhash_distance".into(), json!(dhash_distance));
    obj.insert("changed_pixels_pct".into(), json!(changed_pct));
    obj.insert("dirty_rect".into(), json!(dirty_rect));
    obj.insert("visual_changed".into(), json!(visual_changed));
    obj.insert("image_suppressed".into(), json!(image_suppressed));
    obj.insert("nodes".into(), serde_json::to_value(&nodes).unwrap_or(json!([])));
    if let Some(uh) = uia_hash {
        obj.insert("uia_hash".into(), json!(uh));
    }
    if uia_unchanged {
        obj.insert("uia_unchanged".into(), json!(true));
    }
    if uia_skipped {
        obj.insert("uia_skipped".into(), json!(true));
    }
    if let Some(ocr_res) = ocr_result {
        obj.insert("ocr".into(), serde_json::to_value(ocr_res).unwrap_or(Value::Null));
    }
    if let Some(marks) = som_marks_out {
        obj.insert("som_marks".into(), json!(marks));
    }
    if let Some(b64) = image_b64 {
        obj.insert("image_base64".into(), json!(b64));
        obj.insert("image_mime".into(), json!(image_mime));
    }

    Ok(Value::Object(obj))
}

pub fn parse_roi(v: Option<&Value>) -> Option<(i32, i32, u32, u32)> {
    let arr = v?.as_array()?;
    if arr.len() != 4 {
        return None;
    }
    let x = arr[0].as_i64()? as i32;
    let y = arr[1].as_i64()? as i32;
    let w = arr[2].as_i64()?.max(1) as u32;
    let h = arr[3].as_i64()?.max(1) as u32;
    Some((x, y, w, h))
}
