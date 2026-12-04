//! Win32 window enumeration, DWM bounds, Per-Monitor DPI, monitor topology, process launch, and window management.

use std::collections::HashSet;
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

use serde::Serialize;
use windows::core::BOOL;
use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_EXTENDED_FRAME_BOUNDS};
use windows::Win32::Graphics::Gdi::{
    ClientToScreen, EnumDisplayMonitors, GetMonitorInfoW, MonitorFromWindow, HDC, HMONITOR,
    MONITORINFOEXW, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::System::StationsAndDesktops::{
    GetThreadDesktop, GetUserObjectInformationW, UOI_NAME,
};
use windows::Win32::System::Threading::{
    GetCurrentThreadId, OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_FORMAT,
    PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::HiDpi::{
    GetDpiForMonitor, SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
    MDT_EFFECTIVE_DPI,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClientRect, GetForegroundWindow, GetWindowRect, GetWindowTextLengthW,
    GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindow, IsWindowVisible, PostMessageW,
    SetWindowPos, ShowWindow, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SW_MAXIMIZE, SW_MINIMIZE,
    SW_RESTORE, WM_CLOSE,
};

#[derive(Debug, Clone, Serialize)]
pub struct BoundsRect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl BoundsRect {
    pub fn from_rect(r: RECT) -> Self {
        Self {
            x: r.left,
            y: r.top,
            w: (r.right - r.left).max(0),
            h: (r.bottom - r.top).max(0),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct WindowEntry {
    pub hwnd: isize,
    pub pid: u32,
    pub process: String,
    pub title: String,
    pub visible: bool,
    pub minimized: bool,
    pub foreground: bool,
    pub bounds: BoundsRect,
    pub raw_bounds: BoundsRect,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub client_bounds: Option<BoundsRect>,
}

#[derive(Debug, Clone, Serialize)]
pub struct MonitorEntry {
    pub device: String,
    pub primary: bool,
    pub dpi: u32,
    pub scale: f64,
    pub bounds: [i32; 4],
    pub work_area: [i32; 4],
}

#[derive(Debug, Clone, Serialize)]
pub struct LaunchResult {
    pub pid: u32,
    pub hwnd: isize,
    pub process: String,
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bounds: Option<BoundsRect>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub client_bounds: Option<BoundsRect>,
}

/// Enables `PER_MONITOR_AWARE_V2` DPI scaling for exact pixel coordinates.
pub fn enable_dpi_awareness() {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
}

/// Returns the active desktop name (e.g. `"Default"` or `"exebox-..."`).
pub fn get_current_desktop_name() -> String {
    unsafe {
        let Ok(hdesk) = GetThreadDesktop(GetCurrentThreadId()) else {
            return "unknown".to_string();
        };
        if hdesk.is_invalid() {
            return "unknown".to_string();
        }
        let mut buf = [0u16; 128];
        let mut needed = 0u32;
        if GetUserObjectInformationW(
            HANDLE(hdesk.0),
            UOI_NAME,
            Some(buf.as_mut_ptr() as *mut core::ffi::c_void),
            (buf.len() * 2) as u32,
            Some(&mut needed),
        )
        .is_ok()
        {
            let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
            let s = String::from_utf16_lossy(&buf[..len]);
            if !s.is_empty() {
                return s;
            }
        }
    }
    "unknown".to_string()
}

pub fn get_visible_window_rect(hwnd: isize) -> Option<RECT> {
    let h = HWND(hwnd as *mut core::ffi::c_void);
    let mut rect = RECT::default();
    unsafe {
        if DwmGetWindowAttribute(
            h,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            &mut rect as *mut RECT as *mut core::ffi::c_void,
            std::mem::size_of::<RECT>() as u32,
        )
        .is_ok()
            && rect.right > rect.left
            && rect.bottom > rect.top
        {
            return Some(rect);
        }
        if GetWindowRect(h, &mut rect).is_ok() {
            return Some(rect);
        }
    }
    None
}

pub fn get_raw_window_rect(hwnd: isize) -> Option<RECT> {
    let h = HWND(hwnd as *mut core::ffi::c_void);
    let mut rect = RECT::default();
    if unsafe { GetWindowRect(h, &mut rect).is_ok() } {
        Some(rect)
    } else {
        None
    }
}

pub fn get_client_bounds(hwnd: isize) -> Option<RECT> {
    let h = HWND(hwnd as *mut core::ffi::c_void);
    let mut cr = RECT::default();
    unsafe {
        if GetClientRect(h, &mut cr).is_err() {
            return None;
        }
        let mut tl = POINT {
            x: cr.left,
            y: cr.top,
        };
        if !ClientToScreen(h, &mut tl).as_bool() {
            return None;
        }
        Some(RECT {
            left: tl.x,
            top: tl.y,
            right: tl.x + (cr.right - cr.left),
            bottom: tl.y + (cr.bottom - cr.top),
        })
    }
}

pub fn get_window_title(hwnd: isize) -> String {
    let h = HWND(hwnd as *mut core::ffi::c_void);
    unsafe {
        let len = GetWindowTextLengthW(h);
        if len <= 0 {
            return String::new();
        }
        let mut buf = vec![0u16; (len as usize) + 1];
        let copied = GetWindowTextW(h, &mut buf);
        String::from_utf16_lossy(&buf[..copied as usize])
    }
}

pub fn get_process_name(pid: u32) -> String {
    if pid == 0 {
        return String::new();
    }
    unsafe {
        if let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
            let mut buf = [0u16; 520];
            let mut size = buf.len() as u32;
            let ok = QueryFullProcessImageNameW(
                handle,
                PROCESS_NAME_FORMAT(0),
                windows::core::PWSTR(buf.as_mut_ptr()),
                &mut size,
            )
            .is_ok();
            let _ = CloseHandle(handle);
            if ok && size > 0 {
                let full = String::from_utf16_lossy(&buf[..size as usize]);
                if let Some(name) = Path::new(&full).file_name().and_then(|s| s.to_str()) {
                    return name.to_string();
                }
            }
        }
    }
    String::new()
}

pub fn is_valid_window(hwnd: isize) -> bool {
    hwnd != 0 && unsafe { IsWindow(Some(HWND(hwnd as *mut core::ffi::c_void))).as_bool() }
}

pub fn is_window_iconic(hwnd: isize) -> bool {
    unsafe { IsIconic(HWND(hwnd as *mut core::ffi::c_void)).as_bool() }
}

pub fn foreground_hwnd() -> isize {
    unsafe { GetForegroundWindow().0 as isize }
}

pub fn window_pid_and_process(hwnd: isize) -> (u32, String) {
    let mut pid = 0u32;
    unsafe {
        GetWindowThreadProcessId(HWND(hwnd as *mut core::ffi::c_void), Some(&mut pid));
    }
    (pid, get_process_name(pid))
}

/// Enumerates visible (or all when `include_hidden=true`) top-level windows matching optional `filter`.
pub fn list_windows(include_hidden: bool, filter: &str) -> Vec<WindowEntry> {
    struct EnumCtx {
        include_hidden: bool,
        filter_lower: String,
        fg: isize,
        out: Vec<WindowEntry>,
    }

    unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let ctx = &mut *(lparam.0 as *mut EnumCtx);
        let vis = IsWindowVisible(hwnd).as_bool();
        if !ctx.include_hidden && !vis {
            return BOOL(1);
        }
        let h = hwnd.0 as isize;
        let title = get_window_title(h);
        if !ctx.include_hidden && title.is_empty() {
            return BOOL(1);
        }
        let Some(vis_rect) = get_visible_window_rect(h) else {
            return BOOL(1);
        };
        let w = vis_rect.right - vis_rect.left;
        let h_px = vis_rect.bottom - vis_rect.top;
        if !ctx.include_hidden && (w <= 1 || h_px <= 1) {
            return BOOL(1);
        }
        let raw_rect = get_raw_window_rect(h).unwrap_or(vis_rect);
        let (pid, proc_name) = window_pid_and_process(h);

        if !ctx.filter_lower.is_empty() {
            let t_match = title.to_ascii_lowercase().contains(&ctx.filter_lower);
            let p_match = proc_name.to_ascii_lowercase().contains(&ctx.filter_lower);
            if !t_match && !p_match {
                return BOOL(1);
            }
        }

        ctx.out.push(WindowEntry {
            hwnd: h,
            pid,
            process: proc_name,
            title,
            visible: vis,
            minimized: IsIconic(hwnd).as_bool(),
            foreground: h == ctx.fg,
            bounds: BoundsRect::from_rect(vis_rect),
            raw_bounds: BoundsRect::from_rect(raw_rect),
            client_bounds: get_client_bounds(h).map(BoundsRect::from_rect),
        });
        BOOL(1)
    }

    let mut ctx = EnumCtx {
        include_hidden,
        filter_lower: filter.trim().to_ascii_lowercase(),
        fg: foreground_hwnd(),
        out: Vec::new(),
    };
    unsafe {
        let _ = EnumWindows(Some(enum_proc), LPARAM(&mut ctx as *mut EnumCtx as isize));
    }
    ctx.out
}

/// Returns metadata for a single window (`hwnd == 0` uses foreground window).
pub fn window_info(hwnd: isize) -> Result<WindowEntry, String> {
    let target = if hwnd == 0 { foreground_hwnd() } else { hwnd };
    if !is_valid_window(target) {
        return Err("window_not_found: Window handle not found".into());
    }
    let vis_rect = get_visible_window_rect(target)
        .ok_or_else(|| "window_not_found: Cannot read window rect".to_string())?;
    let raw_rect = get_raw_window_rect(target).unwrap_or(vis_rect);
    let (pid, proc_name) = window_pid_and_process(target);
    let h = HWND(target as *mut core::ffi::c_void);
    Ok(WindowEntry {
        hwnd: target,
        pid,
        process: proc_name,
        title: get_window_title(target),
        visible: unsafe { IsWindowVisible(h).as_bool() },
        minimized: is_window_iconic(target),
        foreground: target == foreground_hwnd(),
        bounds: BoundsRect::from_rect(vis_rect),
        raw_bounds: BoundsRect::from_rect(raw_rect),
        client_bounds: get_client_bounds(target).map(BoundsRect::from_rect),
    })
}

/// Enumerates active monitors with effective DPI and work area.
pub fn get_monitors() -> Vec<MonitorEntry> {
    unsafe extern "system" fn mon_proc(
        hmon: HMONITOR,
        _hdc: HDC,
        _lprc: *mut RECT,
        lparam: LPARAM,
    ) -> BOOL {
        let out = &mut *(lparam.0 as *mut Vec<MonitorEntry>);
        let mut mi = MONITORINFOEXW::default();
        mi.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
        if GetMonitorInfoW(hmon, &mut mi.monitorInfo).as_bool() {
            let mut dx = 96u32;
            let mut dy = 96u32;
            if GetDpiForMonitor(hmon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy).is_err() {
                dx = 96;
            }
            let len = mi
                .szDevice
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(mi.szDevice.len());
            let device = String::from_utf16_lossy(&mi.szDevice[..len]);
            let r = mi.monitorInfo.rcMonitor;
            let w = mi.monitorInfo.rcWork;
            out.push(MonitorEntry {
                device,
                primary: (mi.monitorInfo.dwFlags & 1) != 0,
                dpi: dx,
                scale: ((dx as f64 / 96.0) * 100.0).round() / 100.0,
                bounds: [r.left, r.top, r.right - r.left, r.bottom - r.top],
                work_area: [w.left, w.top, w.right - w.left, w.bottom - w.top],
            });
        }
        BOOL(1)
    }

    let mut out = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(mon_proc), LPARAM(&mut out as *mut _ as isize));
    }
    out
}

/// Launches `exe` with a raw Windows command-line argument string (matching `ProcessStartInfo(exe, args)`),
/// waiting up to `timeout_ms` for its first visible top-level window.
pub fn launch_and_wait_raw_args(
    exe: &str,
    raw_args: &str,
    cwd: Option<&str>,
    timeout_ms: u64,
) -> Result<LaunchResult, String> {
    use std::os::windows::process::CommandExt;
    if exe.trim().is_empty() {
        return Err("invalid_argument: exe is required".into());
    }
    let pre_hwnds: HashSet<isize> = list_windows(true, "")
        .into_iter()
        .map(|w| w.hwnd)
        .collect();

    let mut cmd = Command::new(exe);
    if !raw_args.trim().is_empty() {
        cmd.raw_arg(raw_args);
    }
    if let Some(dir) = cwd {
        if !dir.trim().is_empty() {
            cmd.current_dir(dir);
        }
    }
    let child = cmd
        .spawn()
        .map_err(|e| format!("launch_failed: Cannot start '{exe}': {e}"))?;
    wait_for_launched_window(exe, child.id(), &pre_hwnds, timeout_ms)
}

/// Launches `exe` with optional `args`/`cwd` and waits up to `timeout_ms` for its first visible top-level window.
pub fn launch_and_wait(
    exe: &str,
    args: &[String],
    cwd: Option<&str>,
    timeout_ms: u64,
) -> Result<LaunchResult, String> {
    if exe.trim().is_empty() {
        return Err("invalid_argument: exe is required".into());
    }
    let pre_hwnds: HashSet<isize> = list_windows(true, "")
        .into_iter()
        .map(|w| w.hwnd)
        .collect();

    let mut cmd = Command::new(exe);
    cmd.args(args);
    if let Some(dir) = cwd {
        if !dir.trim().is_empty() {
            cmd.current_dir(dir);
        }
    }
    let child = cmd
        .spawn()
        .map_err(|e| format!("launch_failed: Cannot start '{exe}': {e}"))?;
    wait_for_launched_window(exe, child.id(), &pre_hwnds, timeout_ms)
}

fn wait_for_launched_window(
    exe: &str,
    child_pid: u32,
    pre_hwnds: &HashSet<isize>,
    timeout_ms: u64,
) -> Result<LaunchResult, String> {
    let target_stem = Path::new(exe)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    let deadline = Instant::now() + Duration::from_millis(timeout_ms.clamp(500, 30000));
    let mut found_hwnd = 0isize;

    while Instant::now() < deadline {
        for w in list_windows(false, "") {
            if pre_hwnds.contains(&w.hwnd) {
                continue;
            }
            if w.pid == child_pid
                || (!target_stem.is_empty() && w.process.to_ascii_lowercase().contains(&target_stem))
            {
                found_hwnd = w.hwnd;
                break;
            }
        }
        if found_hwnd != 0 {
            break;
        }
        std::thread::sleep(Duration::from_millis(120));
    }

    let mut resolved_pid = child_pid;
    let mut resolved_proc = Path::new(exe)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(exe)
        .to_string();
    let mut title = String::new();
    let mut bounds = None;
    let mut client_bounds = None;

    if found_hwnd != 0 {
        let (wpid, hp) = window_pid_and_process(found_hwnd);
        resolved_pid = wpid;
        if !hp.is_empty() {
            resolved_proc = hp;
        }
        title = get_window_title(found_hwnd);
        bounds = get_visible_window_rect(found_hwnd).map(BoundsRect::from_rect);
        client_bounds = get_client_bounds(found_hwnd).map(BoundsRect::from_rect);
    }

    Ok(LaunchResult {
        pid: resolved_pid,
        hwnd: found_hwnd,
        process: resolved_proc,
        title,
        bounds,
        client_bounds,
    })
}

/// Resizes window `hwnd` to `(width, height)`.
pub fn resize_window(hwnd: isize, width: i32, height: i32) -> Result<(), String> {
    if !is_valid_window(hwnd) {
        return Err("window_not_found: Invalid hwnd".into());
    }
    unsafe {
        SetWindowPos(
            HWND(hwnd as *mut core::ffi::c_void),
            None,
            0,
            0,
            width,
            height,
            SWP_NOMOVE | SWP_NOZORDER,
        )
        .map_err(|e| format!("window_op_failed: resize {e}"))?;
    }
    Ok(())
}

/// Applies `SW_MINIMIZE`, `SW_MAXIMIZE`, or `SW_RESTORE`.
pub fn show_window_state(hwnd: isize, state: &str) -> Result<(), String> {
    if !is_valid_window(hwnd) {
        return Err("window_not_found: Invalid hwnd".into());
    }
    let cmd = match state {
        "minimize" => SW_MINIMIZE,
        "maximize" => SW_MAXIMIZE,
        _ => SW_RESTORE,
    };
    unsafe {
        let _ = ShowWindow(HWND(hwnd as *mut core::ffi::c_void), cmd);
    }
    Ok(())
}

/// Moves (and optionally resizes when `width > 0 && height > 0`) window `hwnd`.
pub fn move_window(hwnd: isize, x: i32, y: i32, width: i32, height: i32) -> Result<(), String> {
    if !is_valid_window(hwnd) {
        return Err("window_not_found: Invalid hwnd".into());
    }
    let h = HWND(hwnd as *mut core::ffi::c_void);
    unsafe {
        if IsIconic(h).as_bool() {
            let _ = ShowWindow(h, SW_RESTORE);
        }
        let flags = if width > 0 && height > 0 {
            SWP_NOZORDER
        } else {
            SWP_NOSIZE | SWP_NOZORDER
        };
        SetWindowPos(h, None, x, y, width.max(0), height.max(0), flags)
            .map_err(|e| format!("window_op_failed: move_window {e}"))?;
    }
    Ok(())
}

/// Snaps window `hwnd` to `"left"`, `"right"`, `"top"`, `"bottom"`, or `"center"` of its monitor work area.
pub fn snap_window(hwnd: isize, snap: &str) -> Result<(), String> {
    if !is_valid_window(hwnd) {
        return Err("window_not_found: Invalid hwnd".into());
    }
    let h = HWND(hwnd as *mut core::ffi::c_void);
    unsafe {
        if IsIconic(h).as_bool() {
            let _ = ShowWindow(h, SW_RESTORE);
        }
        let hmon = MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST);
        let mut mi = MONITORINFOEXW::default();
        mi.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
        let (wx, wy, ww, wh) = if !hmon.0.is_null() && GetMonitorInfoW(hmon, &mut mi.monitorInfo).as_bool() {
            let r = mi.monitorInfo.rcWork;
            (r.left, r.top, (r.right - r.left).max(100), (r.bottom - r.top).max(100))
        } else {
            (0, 0, 1280, 720)
        };

        let norm = snap.trim().to_ascii_lowercase();
        let (tx, ty, tw, th) = match norm.as_str() {
            "right" => (wx + ww / 2, wy, ww - ww / 2, wh),
            "top" => (wx, wy, ww, wh / 2),
            "bottom" => (wx, wy + wh / 2, ww, wh - wh / 2),
            "center" => {
                let cw = (ww as f64 * 0.75) as i32;
                let ch = (wh as f64 * 0.8) as i32;
                (wx + (ww - cw) / 2, wy + (wh - ch) / 2, cw, ch)
            }
            _ => (wx, wy, ww / 2, wh),
        };
        SetWindowPos(h, None, tx, ty, tw, th, SWP_NOZORDER)
            .map_err(|e| format!("window_op_failed: snap_window {e}"))?;
    }
    Ok(())
}

/// Posts `WM_CLOSE` to window `hwnd`.
pub fn close_window(hwnd: isize) -> Result<(), String> {
    if !is_valid_window(hwnd) {
        return Err("window_not_found: Invalid hwnd".into());
    }
    unsafe {
        let _ = PostMessageW(
            Some(HWND(hwnd as *mut core::ffi::c_void)),
            WM_CLOSE,
            WPARAM(0),
            LPARAM(0),
        );
    }
    Ok(())
}
