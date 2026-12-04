//! Command dispatcher for all 20 NDJSON RPC commands matching `ZVisionHost.cs`.

use serde_json::{json, Value};
use zero_capture::{capture_screen_rect_gdi, capture_window_gdi};
use zero_desktop_win::{ocr, overlay, uia, window};
use zero_graphics::desktop_vision::{
    bgra32_to_gray8_vec, compare_reference_bgra32, find_color_bounds_bgra32,
    find_template_multi_gray8, sample_pixels_bgra32, vectorize_bgra32,
};
use zero_input::{
    clipboard_clear, clipboard_get, clipboard_set_files, clipboard_set_image_bgra,
    clipboard_set_text, EmergencyAndLockHook, Win32PhysicalInjector, Win32PointerArm,
};

use crate::act::{handle_act, handle_parallel, handle_plan_batch, resolve_lock_rect};
use crate::codec::{load_image_bgra, load_image_gray8, save_bgra_png};
use crate::observe::{handle_observe, parse_roi, HostState};

pub fn dispatch_command(state: &HostState, cmd: &str, p: &Value) -> Result<Value, String> {
    match cmd {
        "ping" | "status" => Ok(handle_status(state)),
        "windows" => handle_windows(p),
        "window_info" => handle_window_info(p),
        "launch" => handle_launch(p),
        "observe" => handle_observe(state, p),
        "ocr" => handle_ocr(state, p),
        "match_template" => handle_match_template(state, p),
        "sample_pixels" => handle_sample_pixels(state, p),
        "find_color_bounds" => handle_find_color_bounds(state, p),
        "vectorize_image" => handle_vectorize_image(p),
        "compare_reference" => handle_compare_reference(state, p),
        "extract_table" => handle_extract_table(p),
        "clipboard_get" => handle_clipboard_get(p),
        "clipboard_set" => handle_clipboard_set(p),
        "act" => handle_act(state, p),
        "plan_batch" => handle_plan_batch(state, p),
        "parallel" => handle_parallel(state, p),
        "lock" => handle_lock(p),
        "stop" => Ok(handle_stop(state, p)),
        _ => Err(format!("unknown_command: {cmd}")),
    }
}

fn handle_status(state: &HostState) -> Value {
    let (cx, cy) = Win32PhysicalInjector::cursor_pos();
    json!({
        "platform": "win32",
        "host_backend": "rust",
        "capture_backend": state.last_capture_backend(),
        "pid": std::process::id(),
        "desktop": window::get_current_desktop_name(),
        "emergency_stopped": EmergencyAndLockHook::is_emergency_stopped(),
        "virtual_mouse": true,
        "touch_injection_available": Win32PointerArm::is_touch_available(),
        "pen_injection_available": Win32PointerArm::is_pen_available(),
        "cursor_pos": [cx, cy],
        "winrt_ocr_available": ocr::is_winrt_ocr_available(),
        "ocr_languages": ocr::get_ocr_languages(),
        "region_lock": overlay::get_lock_state(),
        "monitors": window::get_monitors(),
    })
}

fn handle_windows(p: &Value) -> Result<Value, String> {
    let include_hidden = p
        .get("include_hidden")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let filter = p.get("filter").and_then(|v| v.as_str()).unwrap_or("");
    let list = window::list_windows(include_hidden, filter);
    Ok(json!({ "windows": list }))
}

fn handle_window_info(p: &Value) -> Result<Value, String> {
    let hwnd = p.get("hwnd").and_then(|v| v.as_i64()).unwrap_or(0) as isize;
    let info = window::window_info(hwnd)?;
    serde_json::to_value(info).map_err(|e| format!("serialize_error: {e}"))
}

fn handle_launch(p: &Value) -> Result<Value, String> {
    let exe = p.get("exe").and_then(|v| v.as_str()).unwrap_or("");
    let args = p.get("args").and_then(|v| v.as_str()).unwrap_or("");
    let timeout_ms = p.get("timeout_ms").and_then(|v| v.as_u64()).unwrap_or(8000);
    let res = window::launch_and_wait_raw_args(exe, args, None, timeout_ms)?;
    serde_json::to_value(res).map_err(|e| format!("serialize_error: {e}"))
}

fn handle_ocr(state: &HostState, p: &Value) -> Result<Value, String> {
    let mut hwnd = p.get("hwnd").and_then(|v| v.as_i64()).unwrap_or(0) as isize;
    let lang = p.get("language").and_then(|v| v.as_str()).unwrap_or("");
    let roi = parse_roi(p.get("roi"));

    let (cap_x, cap_y, frame) = if let Some((rx, ry, rw, rh)) = roi {
        let f = capture_screen_rect_gdi(rx, ry, rw, rh)
            .map_err(|e| format!("capture_failed: {e}"))?;
        (rx, ry, f)
    } else {
        if hwnd == 0 {
            hwnd = window::foreground_hwnd();
        }
        if !window::is_valid_window(hwnd) {
            return Err("window_not_found: Window not found for OCR".into());
        }
        let rr = window::get_raw_window_rect(hwnd)
            .ok_or_else(|| "window_not_found: Cannot read bounds".to_string())?;
        let vr = window::get_visible_window_rect(hwnd).unwrap_or(rr);
        let f = state
            .capture_target_bitmap(
                hwnd,
                (rr.left, rr.top, rr.right, rr.bottom),
                (vr.left, vr.top, vr.right, vr.bottom),
                None,
            )
            .or_else(|_| {
                capture_window_gdi(
                    hwnd,
                    (rr.left, rr.top, rr.right, rr.bottom),
                    (rr.left, rr.top, rr.right, rr.bottom),
                )
                .map_err(|e| format!("capture_failed: {e}"))
            })?;
        (vr.left, vr.top, f)
    };

    let mut val = serde_json::to_value(ocr::run_winrt_ocr_bgra32(
        &frame.data,
        frame.stride,
        frame.width,
        frame.height,
        lang,
        cap_x,
        cap_y,
    ))
    .map_err(|e| format!("serialize_error: {e}"))?;
    if let Some(map) = val.as_object_mut() {
        map.insert("hwnd".into(), json!(hwnd));
    }
    Ok(val)
}

fn handle_match_template(state: &HostState, p: &Value) -> Result<Value, String> {
    let mut hwnd = p.get("hwnd").and_then(|v| v.as_i64()).unwrap_or(0) as isize;
    if hwnd == 0 {
        hwnd = window::foreground_hwnd();
    }
    let tpl_path = p.get("template_path").and_then(|v| v.as_str()).unwrap_or("");
    if tpl_path.is_empty() || !std::path::Path::new(tpl_path).exists() {
        return Err("invalid_argument: template_path does not exist".into());
    }
    let min_score = p.get("min_score").and_then(|v| v.as_f64()).unwrap_or(0.85);
    let max_matches = p.get("max_matches").and_then(|v| v.as_u64()).unwrap_or(1) as usize;
    let scales: Vec<f64> = p
        .get("scales")
        .and_then(|v| v.as_array())
        .map(|arr| arr.iter().filter_map(|x| x.as_f64()).collect())
        .unwrap_or_else(|| vec![1.0]);
    let roi = parse_roi(p.get("roi"));

    let vr = window::get_visible_window_rect(hwnd)
        .ok_or_else(|| "window_not_found: Cannot read window rect".to_string())?;
    let rr = window::get_raw_window_rect(hwnd).unwrap_or(vr);
    let (ox, oy) = match roi {
        Some((rx, ry, _, _)) => (rx, ry),
        None => (vr.left, vr.top),
    };

    let frame = state.capture_target_bitmap(
        hwnd,
        (rr.left, rr.top, rr.right, rr.bottom),
        (vr.left, vr.top, vr.right, vr.bottom),
        roi,
    )?;
    let search_gray = bgra32_to_gray8_vec(
        &frame.data,
        frame.stride,
        frame.width as usize,
        frame.height as usize,
    );
    let (tpl_gray, tw, th) = load_image_gray8(tpl_path)?;

    let hits = find_template_multi_gray8(
        &search_gray,
        frame.width as usize,
        frame.height as usize,
        &tpl_gray,
        tw,
        th,
        min_score,
        ox,
        oy,
        &scales,
        max_matches,
    );

    if hits.is_empty() {
        return Ok(json!({ "found": false, "score": 0.0, "matches": [] }));
    }

    let match_list: Vec<Value> = hits
        .iter()
        .map(|h| {
            json!({
                "score": (h.score * 10000.0).round() / 10000.0,
                "scale": (h.scale * 1000.0).round() / 1000.0,
                "x": h.x,
                "y": h.y,
                "width": h.width,
                "height": h.height,
                "cx": h.cx,
                "cy": h.cy,
                "screen_cx": ox + h.cx,
                "screen_cy": oy + h.cy,
            })
        })
        .collect();
    let best = &hits[0];
    Ok(json!({
        "found": true,
        "score": (best.score * 10000.0).round() / 10000.0,
        "scale": (best.scale * 1000.0).round() / 1000.0,
        "x": best.x,
        "y": best.y,
        "width": best.width,
        "height": best.height,
        "cx": best.cx,
        "cy": best.cy,
        "screen_cx": ox + best.cx,
        "screen_cy": oy + best.cy,
        "matches": match_list,
    }))
}

fn handle_sample_pixels(state: &HostState, p: &Value) -> Result<Value, String> {
    let mut hwnd = p.get("hwnd").and_then(|v| v.as_i64()).unwrap_or(0) as isize;
    if hwnd == 0 {
        hwnd = window::foreground_hwnd();
    }
    if !window::is_valid_window(hwnd) {
        return Err("window_not_found: Window not found".into());
    }

    let pts: Vec<[i32; 2]> = p
        .get("points")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|item| {
                    let pair = item.as_array()?;
                    if pair.len() >= 2 {
                        Some([
                            pair[0].as_i64()? as i32,
                            pair[1].as_i64()? as i32,
                        ])
                    } else {
                        None
                    }
                })
                .collect()
        })
        .unwrap_or_default();

    let vr = window::get_visible_window_rect(hwnd)
        .ok_or_else(|| "window_not_found: Cannot read window rect".to_string())?;
    let rr = window::get_raw_window_rect(hwnd).unwrap_or(vr);
    let win_w = (vr.right - vr.left).max(1);
    let win_h = (vr.bottom - vr.top).max(1);

    let mut all_inside = !pts.is_empty();
    let (mut min_x, mut min_y, mut max_x, mut max_y) = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
    for &[px, py] in &pts {
        if px < vr.left || py < vr.top || px >= vr.right || py >= vr.bottom {
            all_inside = false;
            break;
        }
        min_x = min_x.min(px);
        min_y = min_y.min(py);
        max_x = max_x.max(px);
        max_y = max_y.max(py);
    }

    let mut roi_opt = None;
    let (mut bx, mut by) = (vr.left, vr.top);
    if all_inside {
        let pad_x = (min_x - 2).max(vr.left);
        let pad_y = (min_y - 2).max(vr.top);
        let pad_r = (max_x + 3).min(vr.right);
        let pad_b = (max_y + 3).min(vr.bottom);
        let tw = (pad_r - pad_x).max(1);
        let th = (pad_b - pad_y).max(1);
        if (tw as i64 * th as i64) < (win_w as i64 * win_h as i64) / 2 {
            bx = pad_x;
            by = pad_y;
            roi_opt = Some((pad_x, pad_y, tw as u32, th as u32));
        }
    }

    let frame = state.capture_target_bitmap(
        hwnd,
        (rr.left, rr.top, rr.right, rr.bottom),
        (vr.left, vr.top, vr.right, vr.bottom),
        roi_opt,
    )?;
    let sampled = sample_pixels_bgra32(
        &frame.data,
        frame.stride,
        frame.width as usize,
        frame.height as usize,
        bx,
        by,
        &pts,
    );
    let px_json: Vec<Value> = sampled
        .into_iter()
        .map(|s| {
            if s.in_bounds {
                json!({
                    "x": s.x,
                    "y": s.y,
                    "in_bounds": true,
                    "r": s.r,
                    "g": s.g,
                    "b": s.b,
                    "hex": s.hex
                })
            } else {
                json!({ "x": s.x, "y": s.y, "in_bounds": false })
            }
        })
        .collect();

    Ok(json!({ "hwnd": hwnd, "pixels": px_json }))
}

fn handle_find_color_bounds(state: &HostState, p: &Value) -> Result<Value, String> {
    let mut hwnd = p.get("hwnd").and_then(|v| v.as_i64()).unwrap_or(0) as isize;
    if hwnd == 0 {
        hwnd = window::foreground_hwnd();
    }
    if !window::is_valid_window(hwnd) {
        return Err("window_not_found: Window not found".into());
    }

    let rgb = p
        .get("target_rgb")
        .and_then(|v| v.as_array())
        .filter(|a| a.len() >= 3)
        .ok_or_else(|| "invalid_argument: target_rgb [r,g,b] is required".to_string())?;
    let tr = rgb[0].as_i64().unwrap_or(0).clamp(0, 255) as u8;
    let tg = rgb[1].as_i64().unwrap_or(0).clamp(0, 255) as u8;
    let tb = rgb[2].as_i64().unwrap_or(0).clamp(0, 255) as u8;
    let tol = p.get("tolerance").and_then(|v| v.as_i64()).unwrap_or(12) as i32;
    let invert = p.get("invert").and_then(|v| v.as_bool()).unwrap_or(false);
    let roi = parse_roi(p.get("roi"));

    let vr = window::get_visible_window_rect(hwnd)
        .ok_or_else(|| "window_not_found: Cannot read window rect".to_string())?;
    let rr = window::get_raw_window_rect(hwnd).unwrap_or(vr);
    let (ox, oy) = match roi {
        Some((rx, ry, _, _)) => (rx, ry),
        None => (vr.left, vr.top),
    };

    let frame = state.capture_target_bitmap(
        hwnd,
        (rr.left, rr.top, rr.right, rr.bottom),
        (vr.left, vr.top, vr.right, vr.bottom),
        roi,
    )?;
    let cb = find_color_bounds_bgra32(
        &frame.data,
        frame.stride,
        frame.width as usize,
        frame.height as usize,
        ox,
        oy,
        tr,
        tg,
        tb,
        tol,
        invert,
    );
    if !cb.found {
        Ok(json!({ "found": false, "pixel_count": 0 }))
    } else {
        Ok(json!({
            "found": true,
            "x": cb.x,
            "y": cb.y,
            "w": cb.w,
            "h": cb.h,
            "pixel_count": cb.pixel_count
        }))
    }
}

fn handle_vectorize_image(p: &Value) -> Result<Value, String> {
    let img_path = p.get("image_path").and_then(|v| v.as_str()).unwrap_or("");
    let rect = p
        .get("canvas_rect")
        .and_then(|v| v.as_array())
        .filter(|a| a.len() >= 4)
        .ok_or_else(|| "invalid_argument: canvas_rect [x,y,w,h] is required".to_string())?;
    let cx = rect[0].as_i64().unwrap_or(0) as i32;
    let cy = rect[1].as_i64().unwrap_or(0) as i32;
    let cw = rect[2].as_i64().unwrap_or(0) as i32;
    let ch = rect[3].as_i64().unwrap_or(0) as i32;
    if cw < 8 || ch < 8 {
        return Err("invalid_argument: canvas_rect dimensions must be >= 8".into());
    }
    let pal_size = p.get("palette_size").and_then(|v| v.as_u64()).unwrap_or(9) as usize;
    let max_strokes = p.get("max_strokes").and_then(|v| v.as_u64()).unwrap_or(320) as usize;

    let (bgra, sw, sh) = load_image_bgra(img_path)?;
    let vres = vectorize_bgra32(
        &bgra,
        sw * 4,
        sw,
        sh,
        cx,
        cy,
        cw,
        ch,
        pal_size,
        max_strokes,
    );

    let palette: Vec<Value> = vres
        .palette
        .into_iter()
        .map(|it| {
            json!({
                "id": it.id,
                "r": it.r,
                "g": it.g,
                "b": it.b,
                "hex": it.hex,
                "coverage_pct": it.coverage_pct
            })
        })
        .collect();
    let layers: Vec<Value> = vres
        .layers
        .into_iter()
        .map(|lg| {
            json!({
                "scale": lg.scale,
                "brush_hint": lg.brush_hint,
                "color_id": lg.color_id,
                "hex": lg.hex,
                "r": lg.r,
                "g": lg.g,
                "b": lg.b,
                "strokes": lg.strokes
            })
        })
        .collect();

    Ok(json!({
        "source_size": vres.source_size,
        "canvas_rect": vres.canvas_rect,
        "palette": palette,
        "stroke_count": vres.stroke_count,
        "layers": layers
    }))
}

fn handle_compare_reference(state: &HostState, p: &Value) -> Result<Value, String> {
    let mut hwnd = p.get("hwnd").and_then(|v| v.as_i64()).unwrap_or(0) as isize;
    if hwnd == 0 {
        hwnd = window::foreground_hwnd();
    }
    if !window::is_valid_window(hwnd) {
        return Err("window_not_found: Window not found".into());
    }
    let img_path = p.get("image_path").and_then(|v| v.as_str()).unwrap_or("");
    let cols = p.get("grid_cols").and_then(|v| v.as_u64()).unwrap_or(6) as usize;
    let rows = p.get("grid_rows").and_then(|v| v.as_u64()).unwrap_or(4) as usize;
    let top_n = p.get("top_n").and_then(|v| v.as_u64()).unwrap_or(6) as usize;
    let roi = parse_roi(p.get("roi"));

    let vr = window::get_visible_window_rect(hwnd)
        .ok_or_else(|| "window_not_found: Cannot read window rect".to_string())?;
    let rr = window::get_raw_window_rect(hwnd).unwrap_or(vr);
    let (ox, oy) = match roi {
        Some((rx, ry, _, _)) => (rx, ry),
        None => (vr.left, vr.top),
    };

    let live = state.capture_target_bitmap(
        hwnd,
        (rr.left, rr.top, rr.right, rr.bottom),
        (vr.left, vr.top, vr.right, vr.bottom),
        roi,
    )?;
    let (ref_bgra, ref_w, ref_h) = load_image_bgra(img_path)?;

    let cmp = compare_reference_bgra32(
        &live.data,
        live.stride,
        live.width as usize,
        live.height as usize,
        &ref_bgra,
        ref_w * 4,
        ref_w,
        ref_h,
        ox,
        oy,
        cols,
        rows,
        top_n,
    );

    let tiles: Vec<Value> = cmp
        .high_error_tiles
        .into_iter()
        .map(|t| {
            json!({
                "rect": t.rect,
                "error": t.error,
                "target_rgb": t.target_rgb,
                "target_hex": t.target_hex,
                "live_rgb": t.live_rgb
            })
        })
        .collect();

    Ok(json!({
        "mae_rgb": cmp.mae_rgb,
        "rmse_rgb": cmp.rmse_rgb,
        "similarity_pct": cmp.similarity_pct,
        "high_error_tiles": tiles
    }))
}

fn handle_extract_table(p: &Value) -> Result<Value, String> {
    let mut hwnd = p.get("hwnd").and_then(|v| v.as_i64()).unwrap_or(0) as isize;
    if hwnd == 0 {
        hwnd = window::foreground_hwnd();
    }
    if !window::is_valid_window(hwnd) {
        return Err("window_not_found: Invalid hwnd".into());
    }
    let index = p.get("index").and_then(|v| v.as_i64()).unwrap_or(-1) as isize;
    let max_rows = p.get("max_rows").and_then(|v| v.as_u64()).unwrap_or(100) as usize;
    let max_cols = p.get("max_cols").and_then(|v| v.as_u64()).unwrap_or(32) as usize;
    let auto_scroll = p
        .get("auto_scroll")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let max_pages = p.get("max_pages").and_then(|v| v.as_u64()).unwrap_or(10) as usize;

    let res = uia::extract_table(hwnd, index, max_rows, max_cols, auto_scroll, max_pages);
    serde_json::to_value(res).map_err(|e| format!("serialize_error: {e}"))
}

fn handle_clipboard_get(p: &Value) -> Result<Value, String> {
    let save_path = p
        .get("save_image_path")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let snap = clipboard_get(!save_path.is_empty()).map_err(|e| e.to_string())?;
    let mut obj = serde_json::Map::new();
    obj.insert("has_text".into(), json!(snap.has_text));
    obj.insert("text".into(), json!(snap.text));
    obj.insert("text_length".into(), json!(snap.text_length));
    obj.insert("has_image".into(), json!(snap.has_image));
    obj.insert("image_size".into(), json!(snap.image_size));
    obj.insert("has_files".into(), json!(snap.has_files));
    obj.insert("files".into(), json!(snap.files));
    if !save_path.is_empty() {
        if let (Some([w, h]), Some(bgra)) = (snap.image_size, snap.image_bgra.as_ref()) {
            save_bgra_png(save_path, bgra, w, h)?;
            obj.insert("saved_image_path".into(), json!(save_path));
        }
    }
    Ok(Value::Object(obj))
}

fn handle_clipboard_set(p: &Value) -> Result<Value, String> {
    let kind = p
        .get("kind")
        .or_else(|| p.get("clipboard_kind"))
        .and_then(|v| v.as_str())
        .unwrap_or("text")
        .to_ascii_lowercase();

    let mut obj = serde_json::Map::new();
    obj.insert("ok".into(), json!(true));
    obj.insert("kind".into(), json!(kind));

    match kind.as_str() {
        "clear" => {
            clipboard_clear().map_err(|e| e.to_string())?;
        }
        "text" => {
            let txt = p.get("text").and_then(|v| v.as_str()).unwrap_or("");
            clipboard_set_text(txt).map_err(|e| e.to_string())?;
            obj.insert("text_length".into(), json!(txt.chars().count()));
        }
        "image" => {
            let img_path = p.get("image_path").and_then(|v| v.as_str()).unwrap_or("");
            if img_path.is_empty() || !std::path::Path::new(img_path).exists() {
                return Err("image_not_found: Clipboard image path does not exist".into());
            }
            let (bgra, w, h) = load_image_bgra(img_path)?;
            clipboard_set_image_bgra(&bgra, w as u32, h as u32, w * 4)
                .map_err(|e| e.to_string())?;
            obj.insert("image_size".into(), json!([w, h]));
        }
        "files" => {
            let files: Vec<String> = p
                .get("files")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|x| x.as_str().map(|s| s.to_string()))
                        .collect()
                })
                .unwrap_or_default();
            if files.is_empty() {
                return Err("invalid_argument: files array is required for clipboard kind=files".into());
            }
            clipboard_set_files(&files).map_err(|e| e.to_string())?;
            obj.insert("file_count".into(), json!(files.len()));
        }
        _ => return Err(format!("invalid_argument: Unsupported clipboard_kind: {kind}")),
    }

    Ok(Value::Object(obj))
}

fn handle_lock(p: &Value) -> Result<Value, String> {
    let act = p
        .get("action")
        .and_then(|v| v.as_str())
        .unwrap_or("lock")
        .to_ascii_lowercase();
    let active_flag = p.get("active").and_then(|v| v.as_bool()).unwrap_or(true);
    if act == "unlock" || !active_flag {
        overlay::unlock_region();
        return serde_json::to_value(overlay::get_lock_state())
            .map_err(|e| format!("serialize_error: {e}"));
    }
    let status_text = p.get("status_text").and_then(|v| v.as_str()).unwrap_or("");
    if act == "status_text" {
        overlay::set_lock_status_text(status_text);
        return serde_json::to_value(overlay::get_lock_state())
            .map_err(|e| format!("serialize_error: {e}"));
    }

    let hwnd = p.get("hwnd").and_then(|v| v.as_i64()).unwrap_or(0) as isize;
    let policy = p
        .get("policy")
        .or_else(|| p.get("lock_policy"))
        .and_then(|v| v.as_str())
        .unwrap_or("soft");
    let ttl_ms = p.get("ttl_ms").and_then(|v| v.as_u64()).unwrap_or(30000);
    let default_follow = p
        .get("region")
        .and_then(|v| v.as_str())
        .is_some_and(|s| s.eq_ignore_ascii_case("window"));
    let follow_win = p
        .get("follow_window")
        .and_then(|v| v.as_bool())
        .unwrap_or(default_follow);

    let mut rect = resolve_lock_rect(p, "region", hwnd);
    if rect.is_none() && window::is_valid_window(hwnd) {
        if let Some(vr) = window::get_visible_window_rect(hwnd) {
            let w = (vr.right - vr.left).max(0);
            let h = (vr.bottom - vr.top).max(0);
            if w > 0 && h > 0 {
                rect = Some([vr.left, vr.top, w, h]);
            }
        }
    }
    let Some(rect) = rect else {
        return Err("invalid_argument: lock requires valid hwnd window or [x, y, w, h] region".into());
    };

    overlay::lock_region(rect, hwnd, policy, ttl_ms, follow_win, status_text);
    serde_json::to_value(overlay::get_lock_state()).map_err(|e| format!("serialize_error: {e}"))
}

fn handle_stop(state: &HostState, p: &Value) -> Value {
    let act = p.get("action").and_then(|v| v.as_str()).unwrap_or("stop");
    let release = |s: &HostState| -> usize {
        s.physical
            .lock()
            .map(|mut phys| phys.release_all())
            .unwrap_or(0)
    };
    let released = if act == "reset" {
        let r = release(state);
        EmergencyAndLockHook::set_emergency_stopped(false);
        r
    } else if act == "release_inputs" {
        release(state)
    } else {
        EmergencyAndLockHook::set_emergency_stopped(true);
        overlay::clear_all_arrows();
        overlay::unlock_region();
        release(state)
    };
    json!({
        "emergency_stopped": EmergencyAndLockHook::is_emergency_stopped(),
        "released_inputs": released
    })
}
