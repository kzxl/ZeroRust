//! Actuation handlers (`act`, `plan_batch`, `parallel`, `auto` probing, `lock_region`).

use std::time::Duration;

use serde_json::{json, Map, Value};
use zero_desktop_win::{geometry, overlay, uia, window};
use zero_input::{clipboard_get, clipboard_set_text, EmergencyAndLockHook, Win32PhysicalInjector, Win32PointerArm};

use crate::observe::HostState;

pub fn resolve_lock_rect(p: &Value, key: &str, hwnd: isize) -> Option<[i32; 4]> {
    let raw = p.get(key).or_else(|| {
        if key != "lock_region" {
            p.get("lock_region")
        } else {
            None
        }
    })?;

    if let Some(spec) = raw.as_str() {
        let s = spec.trim().to_ascii_lowercase();
        if s == "none" || s == "off" || s.is_empty() {
            return None;
        }
        if s == "roi" {
            if let Some(arr) = p.get("roi").and_then(|v| v.as_array()) {
                if arr.len() == 4 {
                    let rx = arr[0].as_i64().unwrap_or(0) as i32;
                    let ry = arr[1].as_i64().unwrap_or(0) as i32;
                    let rw = arr[2].as_i64().unwrap_or(0) as i32;
                    let rh = arr[3].as_i64().unwrap_or(0) as i32;
                    if rw > 0 && rh > 0 {
                        return Some([rx, ry, rw, rh]);
                    }
                }
            }
        }
        if (s == "window" || s == "roi") && window::is_valid_window(hwnd) {
            if let Some(vr) = window::get_visible_window_rect(hwnd) {
                let w = vr.right - vr.left;
                let h = vr.bottom - vr.top;
                if w > 0 && h > 0 {
                    return Some([vr.left, vr.top, w, h]);
                }
            }
        }
        return None;
    }

    if let Some(arr) = raw.as_array() {
        if arr.len() == 4 {
            let ax = arr[0].as_i64().unwrap_or(0) as i32;
            let ay = arr[1].as_i64().unwrap_or(0) as i32;
            let aw = arr[2].as_i64().unwrap_or(0) as i32;
            let ah = arr[3].as_i64().unwrap_or(0) as i32;
            if aw > 0 && ah > 0 {
                return Some([ax, ay, aw, ah]);
            }
        }
    }
    None
}

pub fn handle_act(state: &HostState, p: &Value) -> Result<Value, String> {
    execute_act_internal(state, p, 1, true)
}

pub fn execute_act_internal(
    state: &HostState,
    p: &Value,
    arrow_id: i32,
    manage_focus_and_cursor: bool,
) -> Result<Value, String> {
    if EmergencyAndLockHook::is_emergency_stopped() {
        return Err("emergency_stopped: Esc or Stop halted input".into());
    }

    let hwnd = p.get("hwnd").and_then(|v| v.as_i64()).unwrap_or(0) as isize;
    let action = p.get("action").and_then(|v| v.as_str()).unwrap_or("");
    let requested_mode = p
        .get("mode")
        .and_then(|v| v.as_str())
        .unwrap_or("physical")
        .to_ascii_lowercase();
    let speed = p.get("speed").and_then(|v| v.as_str()).unwrap_or("normal");
    let px_per_step = p.get("px_per_step").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
    let pressure = p.get("pressure").and_then(|v| v.as_u64()).unwrap_or(720) as u32;
    let x = p.get("x").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
    let y = p.get("y").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
    let index = p.get("index").and_then(|v| v.as_i64()).unwrap_or(-1);
    let physical = p.get("physical").and_then(|v| v.as_bool()).unwrap_or(true);
    let restore_cursor = p
        .get("restore_cursor")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let show_arrows = p
        .get("show_arrows")
        .and_then(|v| v.as_bool())
        .unwrap_or(requested_mode != "physical");
    let expect_change = p
        .get("expect_change")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);

    let record_saved_cursor = manage_focus_and_cursor && restore_cursor && action != "move";
    let (saved_cx, saved_cy) = if record_saved_cursor {
        Win32PhysicalInjector::cursor_pos()
    } else {
        (0, 0)
    };
    let mut physical_executed = false;

    let mut did_lock_region = false;
    if manage_focus_and_cursor {
        if let Some(lock_rect) = resolve_lock_rect(p, "lock_region", hwnd) {
            let lock_policy = p
                .get("lock_policy")
                .and_then(|v| v.as_str())
                .unwrap_or("soft");
            let lock_ttl = p
                .get("lock_ttl_ms")
                .and_then(|v| v.as_u64())
                .unwrap_or(30000);
            let follow_win = p
                .get("lock_region")
                .and_then(|v| v.as_str())
                .is_some_and(|s| s.eq_ignore_ascii_case("window"));
            overlay::lock_region(lock_rect, hwnd, lock_policy, lock_ttl, follow_win, "");
            did_lock_region = true;
        }
    }

    if expect_change && window::is_valid_window(hwnd) {
        if let Some(vr) = window::get_visible_window_rect(hwnd) {
            let rr = window::get_raw_window_rect(hwnd).unwrap_or(vr);
            if let Ok(pre) = state.capture_target_bitmap(
                hwnd,
                (rr.left, rr.top, rr.right, rr.bottom),
                (vr.left, vr.top, vr.right, vr.bottom),
                None,
            ) {
                let _ = state.compute_frame_diff(hwnd, "__expect__", &pre, vr.left, vr.top);
            }
        }
    }

    struct ActGuard {
        did_lock: bool,
        restore: bool,
        physical_used: bool,
        cx: i32,
        cy: i32,
    }
    impl Drop for ActGuard {
        fn drop(&mut self) {
            if self.did_lock {
                overlay::unlock_region();
            }
            if self.restore && self.physical_used {
                let _ = Win32PhysicalInjector::new().move_abs(self.cx, self.cy, true);
            }
        }
    }
    let mut cleanup = ActGuard {
        did_lock: did_lock_region,
        restore: record_saved_cursor && action != "move",
        physical_used: false,
        cx: saved_cx,
        cy: saved_cy,
    };

    let mut resolved_mode = requested_mode.clone();
    let mut semantic_used = false;

    if requested_mode == "auto" {
        if index >= 0
            && window::is_valid_window(hwnd)
            && matches!(
                action,
                "click" | "double_click" | "right_click" | "clear_and_type" | "set_value"
            )
        {
            let uia_op = if action == "clear_and_type" || action == "set_value" {
                "set_value"
            } else {
                "click"
            };
            let uia_val = if uia_op == "set_value" {
                Some(p.get("text").and_then(|v| v.as_str()).unwrap_or(""))
            } else {
                None
            };
            if uia::try_semantic_action(hwnd, index as usize, uia_op, uia_val).is_ok() {
                resolved_mode = "uia".to_string();
                semantic_used = true;
            }
        }

        if !semantic_used {
            if !window::is_valid_window(hwnd) || !is_probeable_auto_action(action) {
                resolved_mode = if action == "move" && hwnd != 0 {
                    "virtual".to_string()
                } else {
                    "physical".to_string()
                };
                if resolved_mode == "physical" {
                    physical_executed = true;
                }
                semantic_used = execute_single_action(
                    state,
                    p,
                    hwnd,
                    action,
                    &resolved_mode,
                    arrow_id,
                    show_arrows,
                    speed,
                    px_per_step,
                    pressure,
                    x,
                    y,
                    index,
                    physical,
                    manage_focus_and_cursor,
                )?;
            } else if let Some(cached_cap) = state.get_cached_capability(hwnd) {
                resolved_mode =
                    if cached_cap == "pen" && !matches!(action, "drag" | "batch_strokes") {
                        "virtual".to_string()
                    } else {
                        cached_cap
                    };
                if resolved_mode == "physical" {
                    physical_executed = true;
                }
                semantic_used = execute_single_action(
                    state,
                    p,
                    hwnd,
                    action,
                    &resolved_mode,
                    arrow_id,
                    show_arrows,
                    speed,
                    px_per_step,
                    pressure,
                    x,
                    y,
                    index,
                    physical,
                    manage_focus_and_cursor,
                )?;
            } else {
                let candidate =
                    if matches!(action, "drag" | "batch_strokes") && Win32PointerArm::is_pen_available() {
                        "pen"
                    } else {
                        "virtual"
                    };

                let mut captured_pre = false;
                if let Some(vr) = window::get_visible_window_rect(hwnd) {
                    let rr = window::get_raw_window_rect(hwnd).unwrap_or(vr);
                    if let Ok(pre_auto) = state.capture_target_bitmap(
                        hwnd,
                        (rr.left, rr.top, rr.right, rr.bottom),
                        (vr.left, vr.top, vr.right, vr.bottom),
                        None,
                    ) {
                        let _ = state.compute_frame_diff(hwnd, "__auto__", &pre_auto, vr.left, vr.top);
                        captured_pre = true;
                    }
                }

                let mut candidate_failed = false;
                match execute_single_action(
                    state,
                    p,
                    hwnd,
                    action,
                    candidate,
                    arrow_id,
                    show_arrows,
                    speed,
                    px_per_step,
                    pressure,
                    x,
                    y,
                    index,
                    physical,
                    manage_focus_and_cursor,
                ) {
                    Ok(sem) => semantic_used = sem,
                    Err(e) => {
                        if EmergencyAndLockHook::is_emergency_stopped() {
                            return Err(e);
                        }
                        candidate_failed = true;
                    }
                }

                let mut probe_changed = !candidate_failed;
                if !candidate_failed && captured_pre && !semantic_used {
                    std::thread::sleep(Duration::from_millis(35));
                    if let Some(vr) = window::get_visible_window_rect(hwnd) {
                        let rr = window::get_raw_window_rect(hwnd).unwrap_or(vr);
                        if let Ok(post_auto) = state.capture_target_bitmap(
                            hwnd,
                            (rr.left, rr.top, rr.right, rr.bottom),
                            (vr.left, vr.top, vr.right, vr.bottom),
                            None,
                        ) {
                            let diff = state.compute_frame_diff(
                                hwnd,
                                "__auto__",
                                &post_auto,
                                vr.left,
                                vr.top,
                            );
                            probe_changed = diff.visual_changed;
                        }
                    }
                }

                if probe_changed {
                    resolved_mode = if semantic_used {
                        "uia".to_string()
                    } else {
                        candidate.to_string()
                    };
                    let cache_val = if resolved_mode == "uia" {
                        "virtual"
                    } else {
                        resolved_mode.as_str()
                    };
                    state.set_cached_capability(hwnd, cache_val);
                } else {
                    resolved_mode = "physical".to_string();
                    physical_executed = true;
                    semantic_used = execute_single_action(
                        state,
                        p,
                        hwnd,
                        action,
                        "physical",
                        arrow_id,
                        show_arrows,
                        speed,
                        px_per_step,
                        pressure,
                        x,
                        y,
                        index,
                        true,
                        true,
                    )?;
                    state.set_cached_capability(hwnd, "physical");
                }
            }
        }
    } else {
        if requested_mode == "physical" {
            physical_executed = true;
        }
        semantic_used = execute_single_action(
            state,
            p,
            hwnd,
            action,
            &requested_mode,
            arrow_id,
            show_arrows,
            speed,
            px_per_step,
            pressure,
            x,
            y,
            index,
            physical,
            manage_focus_and_cursor,
        )?;
        if semantic_used {
            resolved_mode = "uia".to_string();
        }
    }

    cleanup.physical_used = physical_executed;
    drop(cleanup);

    if expect_change && window::is_valid_window(hwnd) {
        std::thread::sleep(Duration::from_millis(30));
        if let Some(vr) = window::get_visible_window_rect(hwnd) {
            let rr = window::get_raw_window_rect(hwnd).unwrap_or(vr);
            if let Ok(post) = state.capture_target_bitmap(
                hwnd,
                (rr.left, rr.top, rr.right, rr.bottom),
                (vr.left, vr.top, vr.right, vr.bottom),
                None,
            ) {
                let diff = state.compute_frame_diff(hwnd, "__expect__", &post, vr.left, vr.top);
                if !diff.visual_changed {
                    return Err("no_visual_effect: Action produced 0 changed pixels".into());
                }
            }
        }
    }

    let mut res = Map::new();
    res.insert("executed".into(), json!(true));
    res.insert("action".into(), json!(action));
    res.insert("mode".into(), json!(requested_mode));
    res.insert("resolved_mode".into(), json!(resolved_mode));
    if semantic_used {
        res.insert("semantic".into(), json!(true));
    }
    Ok(Value::Object(res))
}

#[allow(clippy::too_many_arguments)]
fn execute_single_action(
    state: &HostState,
    p: &Value,
    hwnd: isize,
    action: &str,
    exec_mode: &str,
    arrow_id: i32,
    show_arrows: bool,
    speed: &str,
    px_per_step: usize,
    pressure: u32,
    x: i32,
    y: i32,
    index: i64,
    physical: bool,
    manage_focus: bool,
) -> Result<bool, String> {
    let modifiers = p.get("modifiers").and_then(|v| v.as_str()).unwrap_or("");
    let is_pointer_op = matches!(
        action,
        "click"
            | "double_click"
            | "right_click"
            | "drag"
            | "modifier_drag"
            | "batch_strokes"
            | "draw_shape"
            | "scroll"
    );

    if !modifiers.is_empty() && is_pointer_op {
        let phys = state
            .physical
            .lock()
            .map_err(|_| "Physical input mutex poisoned".to_string())?;
        return phys
            .with_modifiers(modifiers, || {
                execute_single_action_core(
                    state, p, hwnd, action, exec_mode, arrow_id, show_arrows, speed, px_per_step,
                    pressure, x, y, index, physical, manage_focus,
                )
                .map_err(zero_input::InputError::InjectionFailed)
            })
            .map_err(|e| e.to_string());
    }

    execute_single_action_core(
        state,
        p,
        hwnd,
        action,
        exec_mode,
        arrow_id,
        show_arrows,
        speed,
        px_per_step,
        pressure,
        x,
        y,
        index,
        physical,
        manage_focus,
    )
}

#[allow(clippy::too_many_arguments)]
fn execute_single_action_core(
    state: &HostState,
    p: &Value,
    hwnd: isize,
    action: &str,
    exec_mode: &str,
    arrow_id: i32,
    show_arrows: bool,
    speed: &str,
    px_per_step: usize,
    pressure: u32,
    x: i32,
    y: i32,
    index: i64,
    physical: bool,
    manage_focus: bool,
) -> Result<bool, String> {
    if manage_focus
        && (exec_mode == "physical" || exec_mode == "pen")
        && window::is_valid_window(hwnd)
        && action != "move"
    {
        Win32PhysicalInjector::ensure_foreground(hwnd, 120);
    }

    match action {
        "focus" => {
            if !window::is_valid_window(hwnd) {
                return Err("window_not_found: Invalid hwnd".into());
            }
            Win32PhysicalInjector::ensure_foreground(hwnd, 150);
            Ok(false)
        }
        "click" | "double_click" | "right_click" => {
            if !physical && index >= 0 && hwnd != 0 {
                uia::try_semantic_action(hwnd, index as usize, "click", None)
                    .map_err(|e| format!("semantic_failed: {e}"))?;
                return Ok(true);
            }
            let btn = if action == "right_click" {
                "right"
            } else {
                p.get("button").and_then(|v| v.as_str()).unwrap_or("left")
            };
            let clicks = if action == "double_click" {
                2
            } else {
                p.get("clicks").and_then(|v| v.as_u64()).unwrap_or(1) as u32
            };

            if exec_mode == "virtual" && hwnd != 0 {
                if show_arrows {
                    overlay::show_arrow(arrow_id, x, y, &format!("#{arrow_id}"), 900);
                }
                Win32PointerArm::virtual_click(hwnd, x, y, btn, clicks).map_err(|e| e.to_string())?;
            } else if exec_mode == "pen" && action != "right_click" {
                if show_arrows {
                    overlay::show_arrow(1, x, y, "#PEN", 1200);
                }
                Win32PointerArm::pen_click(x, y, pressure).map_err(|e| e.to_string())?;
            } else if exec_mode == "touch" {
                if show_arrows {
                    overlay::show_arrow(1, x, y, "#1", 1200);
                }
                Win32PointerArm::multi_touch_drag(&[vec![[x, y], [x, y]]], 1)
                    .map_err(|e| e.to_string())?;
            } else {
                state
                    .physical
                    .lock()
                    .map_err(|_| "Physical input mutex poisoned".to_string())?
                    .click(x, y, btn, clicks)
                    .map_err(|e| e.to_string())?;
            }
            Ok(false)
        }
        "move" => {
            if exec_mode == "virtual" && hwnd != 0 {
                if show_arrows {
                    overlay::show_arrow(arrow_id, x, y, &format!("#{arrow_id}"), 900);
                }
                Win32PointerArm::virtual_move(hwnd, x, y).map_err(|e| e.to_string())?;
            } else {
                let steps = p.get("steps").and_then(|v| v.as_u64()).unwrap_or(6) as usize;
                let delay = Win32PhysicalInjector::resolve_speed_delay_ms(speed);
                state
                    .physical
                    .lock()
                    .map_err(|_| "Physical input mutex poisoned".to_string())?
                    .move_smooth(x, y, steps, delay)
                    .map_err(|e| e.to_string())?;
            }
            Ok(false)
        }
        "hover" => {
            let dur_ms = p.get("duration_ms").and_then(|v| v.as_u64()).unwrap_or(400);
            if exec_mode == "virtual" && hwnd != 0 {
                if show_arrows {
                    overlay::show_arrow(arrow_id, x, y, &format!("#{arrow_id}"), 900);
                }
                Win32PointerArm::virtual_move(hwnd, x, y).map_err(|e| e.to_string())?;
                if dur_ms > 0 {
                    std::thread::sleep(Duration::from_millis(dur_ms.min(5000)));
                }
            } else {
                let steps = p.get("steps").and_then(|v| v.as_u64()).unwrap_or(6) as usize;
                let delay = Win32PhysicalInjector::resolve_speed_delay_ms(speed);
                state
                    .physical
                    .lock()
                    .map_err(|_| "Physical input mutex poisoned".to_string())?
                    .hover(x, y, dur_ms, steps, delay)
                    .map_err(|e| e.to_string())?;
            }
            Ok(false)
        }
        "drag" | "modifier_drag" => {
            let pts = parse_drag_points(p);
            let btn = p.get("button").and_then(|v| v.as_str()).unwrap_or("left");
            let steps = p.get("steps").and_then(|v| v.as_u64()).unwrap_or(8) as usize;
            let delay = Win32PhysicalInjector::resolve_speed_delay_ms(speed);
            execute_stroke_list(
                state,
                &[pts],
                hwnd,
                exec_mode,
                btn,
                steps,
                pressure,
                delay,
                speed,
                px_per_step,
                arrow_id,
                show_arrows,
            )?;
            Ok(false)
        }
        "draw_shape" => {
            let shape = p.get("shape").and_then(|v| v.as_str()).unwrap_or("");
            let pts = parse_stroke_list(p.get("points").and_then(|v| v.as_array()));
            let rect_arr = p.get("rect").and_then(|v| v.as_array()).and_then(|a| {
                if a.len() == 4 {
                    Some([
                        a[0].as_i64().unwrap_or(0) as i32,
                        a[1].as_i64().unwrap_or(0) as i32,
                        a[2].as_i64().unwrap_or(0) as i32,
                        a[3].as_i64().unwrap_or(0) as i32,
                    ])
                } else {
                    None
                }
            });
            let fill = p.get("fill").and_then(|v| v.as_bool()).unwrap_or(false);
            let segs = p.get("segments").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
            let spacing = p.get("fill_spacing").and_then(|v| v.as_i64()).unwrap_or(4) as i32;

            let strokes = geometry::build_shape_strokes(shape, &pts, rect_arr, fill, segs, spacing)?;
            if strokes.is_empty() {
                return Err("invalid_argument: draw_shape produced zero strokes".into());
            }
            let btn = p.get("button").and_then(|v| v.as_str()).unwrap_or("left");
            let steps = p.get("steps").and_then(|v| v.as_u64()).unwrap_or(2) as usize;
            let delay = Win32PhysicalInjector::resolve_speed_delay_ms(speed);
            execute_stroke_list(
                state,
                &strokes,
                hwnd,
                exec_mode,
                btn,
                steps,
                pressure,
                delay,
                speed,
                px_per_step,
                arrow_id,
                show_arrows,
            )?;
            Ok(false)
        }
        "batch_strokes" => {
            let strokes_arr = p
                .get("strokes")
                .and_then(|v| v.as_array())
                .ok_or_else(|| "invalid_argument: batch_strokes requires non-empty strokes array".to_string())?;
            if strokes_arr.is_empty() {
                return Err("invalid_argument: batch_strokes requires non-empty strokes array".into());
            }
            let strokes: Vec<Vec<[i32; 2]>> = strokes_arr
                .iter()
                .map(|s| parse_stroke_list(s.as_array()))
                .collect();
            let btn = p.get("button").and_then(|v| v.as_str()).unwrap_or("left");
            let steps = p.get("steps").and_then(|v| v.as_u64()).unwrap_or(6) as usize;
            let delay = Win32PhysicalInjector::resolve_speed_delay_ms(speed);
            execute_stroke_list(
                state,
                &strokes,
                hwnd,
                exec_mode,
                btn,
                steps,
                pressure,
                delay,
                speed,
                px_per_step,
                arrow_id,
                show_arrows,
            )?;
            Ok(false)
        }
        "scroll" => {
            let amount = p.get("amount").and_then(|v| v.as_i64()).unwrap_or(-3) as i32;
            let horiz = p.get("horizontal").and_then(|v| v.as_bool()).unwrap_or(false);
            if exec_mode == "virtual" && hwnd != 0 {
                Win32PointerArm::virtual_scroll(hwnd, x, y, amount, horiz)
                    .map_err(|e| e.to_string())?;
            } else {
                state
                    .physical
                    .lock()
                    .map_err(|_| "Physical input mutex poisoned".to_string())?
                    .scroll(x, y, amount, horiz)
                    .map_err(|e| e.to_string())?;
            }
            Ok(false)
        }
        "type" => {
            let text = p.get("text").and_then(|v| v.as_str()).unwrap_or("");
            let click_first = p.get("click_first").and_then(|v| v.as_bool()).unwrap_or(false);
            let has_xy = p.get("x").is_some() && p.get("y").is_some();
            if exec_mode == "virtual" && hwnd != 0 {
                if has_xy && click_first {
                    if show_arrows {
                        overlay::show_arrow(arrow_id, x, y, &format!("#{arrow_id}"), 900);
                    }
                    Win32PointerArm::virtual_click(hwnd, x, y, "left", 1)
                        .map_err(|e| e.to_string())?;
                }
                Win32PointerArm::virtual_type(hwnd, text).map_err(|e| e.to_string())?;
            } else {
                let phys = state
                    .physical
                    .lock()
                    .map_err(|_| "Physical input mutex poisoned".to_string())?;
                if has_xy && click_first {
                    phys.click(x, y, "left", 1).map_err(|e| e.to_string())?;
                    std::thread::sleep(Duration::from_millis(25));
                }
                phys.type_unicode(text).map_err(|e| e.to_string())?;
            }
            Ok(false)
        }
        "clear_and_type" | "set_value" => {
            let text = p.get("text").and_then(|v| v.as_str()).unwrap_or("");
            if index >= 0 && hwnd != 0 && uia::try_semantic_action(hwnd, index as usize, "set_value", Some(text)).is_ok() {
                return Ok(true);
            }
            if p.get("x").is_some() && p.get("y").is_some() {
                if exec_mode == "virtual" && hwnd != 0 {
                    Win32PointerArm::virtual_click(hwnd, x, y, "left", 1)
                        .map_err(|e| e.to_string())?;
                } else {
                    state
                        .physical
                        .lock()
                        .map_err(|_| "Physical input mutex poisoned".to_string())?
                        .click(x, y, "left", 1)
                        .map_err(|e| e.to_string())?;
                }
                std::thread::sleep(Duration::from_millis(25));
            }
            state
                .physical
                .lock()
                .map_err(|_| "Physical input mutex poisoned".to_string())?
                .clear_and_type(text)
                .map_err(|e| e.to_string())?;
            Ok(false)
        }
        "paste" => {
            let phys = state
                .physical
                .lock()
                .map_err(|_| "Physical input mutex poisoned".to_string())?;
            if p.get("x").is_some() && p.get("y").is_some() && p.get("click_first").and_then(|v| v.as_bool()).unwrap_or(false) {
                phys.click(x, y, "left", 1).map_err(|e| e.to_string())?;
                std::thread::sleep(Duration::from_millis(25));
            }
            let text = p.get("text").and_then(|v| v.as_str()).unwrap_or("");
            let prior = clipboard_get(false).ok().filter(|s| s.has_text).map(|s| s.text);
            clipboard_set_text(text).map_err(|e| e.to_string())?;
            std::thread::sleep(Duration::from_millis(20));
            phys.press_chord("ctrl+v").map_err(|e| e.to_string())?;
            std::thread::sleep(Duration::from_millis(70));
            if let Some(prev) = prior {
                if let Ok(cur) = clipboard_get(false) {
                    if cur.has_text && cur.text == text {
                        let _ = clipboard_set_text(&prev);
                    }
                }
            }
            Ok(false)
        }
        "key" => {
            let keys = p.get("keys").and_then(|v| v.as_str()).unwrap_or("");
            state
                .physical
                .lock()
                .map_err(|_| "Physical input mutex poisoned".to_string())?
                .press_chord(keys)
                .map_err(|e| e.to_string())?;
            Ok(false)
        }
        "resize" => {
            let cw = p.get("width").and_then(|v| v.as_i64()).unwrap_or(800) as i32;
            let ch = p.get("height").and_then(|v| v.as_i64()).unwrap_or(600) as i32;
            window::resize_window(hwnd, cw, ch)?;
            Ok(false)
        }
        "minimize" | "maximize" | "restore" => {
            window::show_window_state(hwnd, action)?;
            Ok(false)
        }
        "move_window" => {
            let w = p.get("width").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
            let h = p.get("height").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
            window::move_window(hwnd, x, y, w, h)?;
            Ok(false)
        }
        "snap_window" => {
            let snap = p
                .get("snap")
                .or_else(|| p.get("value"))
                .or_else(|| p.get("text"))
                .and_then(|v| v.as_str())
                .unwrap_or("left");
            window::snap_window(hwnd, snap)?;
            Ok(false)
        }
        "close_window" => {
            window::close_window(hwnd)?;
            Ok(false)
        }
        "expand" | "collapse" | "toggle" | "select_item" | "set_range" | "scroll_into_view" => {
            if hwnd == 0 || index < 0 {
                return Err(format!(
                    "invalid_argument: UIA semantic action '{action}' requires hwnd and UIA control selector/index"
                ));
            }
            let sem_arg = if let Some(val) = p.get("value").filter(|v| !v.is_null()) {
                if let Some(s) = val.as_str() {
                    s.to_string()
                } else {
                    val.to_string()
                }
            } else {
                p.get("text")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string()
            };
            uia::try_semantic_action(hwnd, index as usize, action, Some(&sem_arg))
                .map_err(|e| format!("semantic_failed: {e}"))?;
            Ok(true)
        }
        "file_dialog" => {
            let fp = p
                .get("file_path")
                .or_else(|| p.get("text"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let confirm = p.get("confirm").and_then(|v| v.as_bool()).unwrap_or(true);
            uia::automate_file_dialog(hwnd, fp, confirm)?;
            Ok(true)
        }
        _ => Err(format!("unsupported_action: {action}")),
    }
}

#[allow(clippy::too_many_arguments)]
fn execute_stroke_list(
    state: &HostState,
    strokes: &[Vec<[i32; 2]>],
    hwnd: isize,
    exec_mode: &str,
    btn: &str,
    steps: usize,
    pressure: u32,
    delay_ms: u64,
    speed: &str,
    px_per_step: usize,
    arrow_id: i32,
    show_arrows: bool,
) -> Result<(), String> {
    for pts in strokes {
        if EmergencyAndLockHook::is_emergency_stopped() {
            return Err("emergency_stopped: Esc or Stop halted input".into());
        }
        if pts.len() < 2 {
            continue;
        }
        if exec_mode == "virtual" && hwnd != 0 {
            if show_arrows {
                overlay::show_arrow(arrow_id, pts[0][0], pts[0][1], &format!("#{arrow_id}"), 1200);
            }
            Win32PointerArm::virtual_drag(hwnd, pts, btn, steps, delay_ms)
                .map_err(|e| e.to_string())?;
        } else if exec_mode == "pen" {
            if show_arrows {
                overlay::show_arrow(1, pts[0][0], pts[0][1], "#PEN", 1200);
            }
            Win32PointerArm::pen_drag(pts, steps, pressure, delay_ms).map_err(|e| e.to_string())?;
        } else if exec_mode == "touch" {
            if show_arrows {
                overlay::show_arrow(1, pts[0][0], pts[0][1], "#1", 1200);
            }
            Win32PointerArm::multi_touch_drag(&[pts.clone()], steps).map_err(|e| e.to_string())?;
        } else {
            state
                .physical
                .lock()
                .map_err(|_| "Physical input mutex poisoned".to_string())?
                .drag(pts, btn, steps, speed, px_per_step)
                .map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

pub fn handle_plan_batch(state: &HostState, p: &Value) -> Result<Value, String> {
    if EmergencyAndLockHook::is_emergency_stopped() {
        return Err("emergency_stopped: Esc or Stop halted input".into());
    }

    let default_hwnd = p.get("hwnd").and_then(|v| v.as_i64()).unwrap_or(0) as isize;
    let restore_cursor = p
        .get("restore_cursor")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let default_mode = p
        .get("mode")
        .and_then(|v| v.as_str())
        .unwrap_or("physical")
        .to_ascii_lowercase();
    let default_speed = p.get("speed").and_then(|v| v.as_str()).unwrap_or("normal");
    let default_px = p.get("px_per_step").and_then(|v| v.as_u64()).unwrap_or(0);
    let steps = p
        .get("steps")
        .and_then(|v| v.as_array())
        .filter(|a| !a.is_empty())
        .ok_or_else(|| "invalid_argument: plan_batch requires non-empty steps".to_string())?;

    let has_physical = steps.iter().any(|st| {
        let sm = st
            .get("mode")
            .and_then(|v| v.as_str())
            .unwrap_or(&default_mode)
            .to_ascii_lowercase();
        let sa = st.get("action").and_then(|v| v.as_str()).unwrap_or("");
        sm == "physical" && sa != "sleep" && sa != "move"
    });

    let (saved_cx, saved_cy) = if restore_cursor {
        Win32PhysicalInjector::cursor_pos()
    } else {
        (0, 0)
    };
    let mut any_physical_used = has_physical;

    let mut did_lock_region = false;
    if let Some(lock_rect) = resolve_lock_rect(p, "lock_region", default_hwnd) {
        let lock_policy = p
            .get("lock_policy")
            .and_then(|v| v.as_str())
            .unwrap_or("soft");
        let lock_ttl = p
            .get("lock_ttl_ms")
            .and_then(|v| v.as_u64())
            .unwrap_or(30000);
        let follow_win = p
            .get("lock_region")
            .and_then(|v| v.as_str())
            .is_some_and(|s| s.eq_ignore_ascii_case("window"));
        overlay::lock_region(
            lock_rect,
            default_hwnd,
            lock_policy,
            lock_ttl,
            follow_win,
            &format!("Plan 0/{}", steps.len()),
        );
        did_lock_region = true;
    }

    if has_physical && window::is_valid_window(default_hwnd) {
        Win32PhysicalInjector::ensure_foreground(default_hwnd, 150);
    }

    let mut completed = 0usize;
    let mut resolved_modes: Vec<String> = Vec::new();
    let mut err_out: Option<(String, String)> = None;

    for (i, st) in steps.iter().enumerate() {
        if EmergencyAndLockHook::is_emergency_stopped() {
            err_out = Some(("emergency_stopped".into(), "Esc or Stop halted input".into()));
            break;
        }
        let Some(st_obj) = st.as_object() else {
            completed += 1;
            continue;
        };
        let sa = st_obj.get("action").and_then(|v| v.as_str()).unwrap_or("");
        if did_lock_region {
            let lbl = st_obj.get("reason").and_then(|v| v.as_str()).unwrap_or(sa);
            let clipped = if lbl.chars().count() > 28 {
                let mut s: String = lbl.chars().take(25).collect();
                s.push_str("...");
                s
            } else {
                lbl.to_string()
            };
            overlay::set_lock_status_text(&format!("Step {}/{}: {clipped}", i + 1, steps.len()));
        }

        if sa == "sleep" {
            let ms = st_obj.get("ms").and_then(|v| v.as_u64()).unwrap_or(100).min(5000);
            std::thread::sleep(Duration::from_millis(ms));
        } else {
            let mut exec_obj = st_obj.clone();
            if !exec_obj.contains_key("hwnd") && default_hwnd != 0 {
                exec_obj.insert("hwnd".into(), json!(default_hwnd));
            }
            if !exec_obj.contains_key("mode") {
                exec_obj.insert("mode".into(), json!(default_mode));
            }
            if !exec_obj.contains_key("speed") {
                exec_obj.insert("speed".into(), json!(default_speed));
            }
            if !exec_obj.contains_key("px_per_step") && default_px > 0 {
                exec_obj.insert("px_per_step".into(), json!(default_px));
            }
            let step_hwnd = exec_obj
                .get("hwnd")
                .and_then(|v| v.as_i64())
                .unwrap_or(default_hwnd as i64) as isize;
            let step_mode = exec_obj
                .get("mode")
                .and_then(|v| v.as_str())
                .unwrap_or(&default_mode)
                .to_ascii_lowercase();
            if (step_mode == "physical" || step_mode == "pen")
                && step_hwnd != 0
                && step_hwnd != default_hwnd
                && window::is_valid_window(step_hwnd)
            {
                Win32PhysicalInjector::ensure_foreground(step_hwnd, 120);
            }

            match execute_act_internal(state, &Value::Object(exec_obj), 1, false) {
                Ok(step_res) => {
                    let rm = step_res
                        .get("resolved_mode")
                        .and_then(|v| v.as_str())
                        .unwrap_or(&step_mode)
                        .to_string();
                    if rm == "physical" {
                        any_physical_used = true;
                    }
                    if !resolved_modes.contains(&rm) {
                        resolved_modes.push(rm);
                    }
                }
                Err(msg) => {
                    let (code, clean_msg) = split_error_code(&msg, "step_failed");
                    err_out = Some((code, clean_msg));
                    break;
                }
            }
        }
        completed += 1;
    }

    if did_lock_region {
        overlay::unlock_region();
    }
    if restore_cursor && any_physical_used {
        let _ = Win32PhysicalInjector::new().move_abs(saved_cx, saved_cy, true);
    }

    if let Some((code, message)) = err_out {
        Ok(json!({
            "ok": false,
            "completed_steps": completed,
            "failed_step": completed,
            "error": { "code": code, "message": message }
        }))
    } else {
        Ok(json!({
            "ok": true,
            "completed_steps": completed,
            "resolved_modes": resolved_modes,
            "region_locked": did_lock_region
        }))
    }
}

pub fn handle_parallel(state: &HostState, p: &Value) -> Result<Value, String> {
    if EmergencyAndLockHook::is_emergency_stopped() {
        return Err("emergency_stopped: Esc or Stop halted input".into());
    }
    let mut mode = p
        .get("mode")
        .and_then(|v| v.as_str())
        .unwrap_or("virtual")
        .to_ascii_lowercase();
    let show_arrows = p
        .get("show_arrows")
        .and_then(|v| v.as_bool())
        .unwrap_or(true);
    let lanes = p
        .get("lanes")
        .and_then(|v| v.as_array())
        .filter(|a| !a.is_empty())
        .ok_or_else(|| "invalid_argument: lanes must be non-empty".to_string())?;
    if lanes.len() > 8 {
        return Err("invalid_argument: max 8 parallel lanes supported".into());
    }

    if mode == "touch" {
        let mut all_single_drag = true;
        let mut tracks = Vec::new();
        let mut steps = 8usize;
        for lane in lanes {
            let Some(steps_list) = lane.get("steps").and_then(|v| v.as_array()) else {
                all_single_drag = false;
                break;
            };
            if steps_list.len() != 1 {
                all_single_drag = false;
                break;
            }
            let st = &steps_list[0];
            if st.get("action").and_then(|v| v.as_str()).unwrap_or("") != "drag" {
                all_single_drag = false;
                break;
            }
            let pts = parse_drag_points(st);
            if pts.len() < 2 {
                all_single_drag = false;
                break;
            }
            steps = steps.max(st.get("steps").and_then(|v| v.as_u64()).unwrap_or(4) as usize);
            tracks.push(pts);
        }

        if all_single_drag && Win32PointerArm::is_touch_available() {
            if show_arrows {
                for (i, tr) in tracks.iter().enumerate() {
                    overlay::show_arrow((i + 1) as i32, tr[0][0], tr[0][1], &format!("#{}", i + 1), 1200);
                }
            }
            Win32PointerArm::multi_touch_drag(&tracks, steps).map_err(|e| e.to_string())?;
            let touch_results: Vec<Value> = lanes
                .iter()
                .enumerate()
                .map(|(i, lane)| {
                    let id = lane
                        .get("id")
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string())
                        .unwrap_or_else(|| format!("lane_{}", i + 1));
                    json!({ "id": id, "ok": true, "completed_steps": 1 })
                })
                .collect();
            return Ok(json!({ "mode": "touch", "lanes": touch_results }));
        }
        mode = "virtual".to_string();
    }

    let out_lanes: Vec<Value> = std::thread::scope(|s| {
        let handles: Vec<_> = lanes
            .iter()
            .enumerate()
            .map(|(i, lane)| {
                s.spawn(move || {
                    let lane_id = lane
                        .get("id")
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string())
                        .unwrap_or_else(|| format!("lane_{}", i + 1));
                    let lane_hwnd = lane.get("hwnd").and_then(|v| v.as_i64()).unwrap_or(0);
                    let steps_list = lane
                        .get("steps")
                        .and_then(|v| v.as_array())
                        .cloned()
                        .unwrap_or_default();

                    let mut done = 0usize;
                    for st in &steps_list {
                        if EmergencyAndLockHook::is_emergency_stopped() {
                            return json!({
                                "id": lane_id,
                                "ok": false,
                                "completed_steps": done,
                                "error": "emergency_stopped: Esc or Stop halted input"
                            });
                        }
                        let Some(st_obj) = st.as_object() else { continue };
                        let sa = st_obj.get("action").and_then(|v| v.as_str()).unwrap_or("");
                        if sa == "sleep" {
                            let ms = st_obj.get("ms").and_then(|v| v.as_u64()).unwrap_or(100).min(5000);
                            std::thread::sleep(Duration::from_millis(ms));
                        } else {
                            let mut exec_obj = st_obj.clone();
                            if !exec_obj.contains_key("hwnd") && lane_hwnd != 0 {
                                exec_obj.insert("hwnd".into(), json!(lane_hwnd));
                            }
                            exec_obj.insert("mode".into(), json!("virtual"));
                            exec_obj.insert("show_arrows".into(), json!(show_arrows));
                            if let Err(err) = execute_act_internal(
                                state,
                                &Value::Object(exec_obj),
                                (i + 1) as i32,
                                false,
                            ) {
                                return json!({
                                    "id": lane_id,
                                    "ok": false,
                                    "completed_steps": done,
                                    "error": err
                                });
                            }
                        }
                        done += 1;
                    }
                    json!({ "id": lane_id, "ok": true, "completed_steps": done })
                })
            })
            .collect();

        handles
            .into_iter()
            .map(|h| h.join().unwrap_or_else(|_| json!({ "ok": false, "error": "lane panicked" })))
            .collect()
    });

    Ok(json!({ "mode": mode, "lanes": out_lanes }))
}

fn is_probeable_auto_action(action: &str) -> bool {
    matches!(
        action,
        "click"
            | "double_click"
            | "right_click"
            | "drag"
            | "modifier_drag"
            | "batch_strokes"
            | "draw_shape"
            | "scroll"
            | "type"
            | "clear_and_type"
            | "set_value"
    )
}

fn parse_stroke_list(arr: Option<&Vec<Value>>) -> Vec<[i32; 2]> {
    let mut pts = Vec::new();
    if let Some(list) = arr {
        for item in list {
            if let Some(pair) = item.as_array() {
                if pair.len() >= 2 {
                    pts.push([
                        pair[0].as_i64().unwrap_or(0) as i32,
                        pair[1].as_i64().unwrap_or(0) as i32,
                    ]);
                }
            }
        }
    }
    pts
}

fn parse_drag_points(p: &Value) -> Vec<[i32; 2]> {
    let pts = parse_stroke_list(p.get("points").and_then(|v| v.as_array()));
    if pts.len() >= 2 {
        return pts;
    }
    if let (Some(from), Some(to)) = (
        p.get("from").and_then(|v| v.as_array()),
        p.get("to").and_then(|v| v.as_array()),
    ) {
        if from.len() >= 2 && to.len() >= 2 {
            return vec![
                [
                    from[0].as_i64().unwrap_or(0) as i32,
                    from[1].as_i64().unwrap_or(0) as i32,
                ],
                [
                    to[0].as_i64().unwrap_or(0) as i32,
                    to[1].as_i64().unwrap_or(0) as i32,
                ],
            ];
        }
    }
    Vec::new()
}

pub fn split_error_code(msg: &str, default_code: &str) -> (String, String) {
    if let Some(colon) = msg.find(':') {
        if colon > 0 && colon < 32 && !msg[..colon].contains(' ') {
            return (msg[..colon].to_string(), msg[colon + 1..].trim().to_string());
        }
    }
    (default_code.to_string(), msg.to_string())
}
