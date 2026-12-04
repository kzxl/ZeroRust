//! Raw Win32 `UpdateLayeredWindow` HUD overlays (`RegionLockOverlay` & `ArrowOverlay`) with `WDA_EXCLUDEFROMCAPTURE`.

use std::collections::HashMap;
use std::ptr;
use std::sync::atomic::{AtomicI32, AtomicIsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

use serde::Serialize;
use windows::core::w;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, EndPaint,
    GetDC, InvalidateRect, ReleaseDC, SelectObject, AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO,
    BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION, DIB_RGB_COLORS, HBITMAP, HDC, HGDIOBJ, PAINTSTRUCT,
    SRCCOPY,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, GetSystemMetrics, KillTimer,
    PostMessageW, PostQuitMessage, RegisterClassW, SetLayeredWindowAttributes, SetTimer,
    SetWindowDisplayAffinity, SetWindowPos, ShowWindow, TranslateMessage, UpdateLayeredWindow,
    LWA_ALPHA, MSG, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN,
    SWP_NOACTIVATE, SWP_NOZORDER, SW_HIDE, SW_SHOWNA, ULW_ALPHA, WDA_EXCLUDEFROMCAPTURE,
    WM_DESTROY, WM_PAINT, WM_TIMER, WM_USER, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};
use zero_input::EmergencyAndLockHook;

use crate::window::{get_visible_window_rect, is_valid_window, is_window_iconic};

const MAX_TTL_MS: u64 = 30_000;
const TIMER_ID: usize = 1;
const WM_HUD_SYNC: u32 = WM_USER + 1;
static LOCK_HWND_RAW: AtomicIsize = AtomicIsize::new(0);
static LOCK_MEM_DC_RAW: AtomicIsize = AtomicIsize::new(0);
static LOCK_W: AtomicI32 = AtomicI32::new(0);
static LOCK_H: AtomicI32 = AtomicI32::new(0);

const ARROW_PALETTE: [[u8; 3]; 8] = [
    [0, 190, 255],   // #1 cyan
    [16, 210, 130],  // #2 emerald
    [250, 180, 20],  // #3 amber
    [170, 110, 255], // #4 violet
    [255, 95, 130],  // #5 rose
    [65, 150, 255],  // #6 sky
    [145, 220, 45],  // #7 lime
    [255, 135, 50],  // #8 orange
];

#[derive(Debug, Clone, Serialize)]
pub struct RegionLockState {
    pub active: bool,
    pub policy: String,
    pub target_hwnd: isize,
    pub ttl_remaining_ms: u64,
    pub blocked_events: u64,
    pub exclude_from_capture: bool,
    pub status_text: String,
    pub follow_window: bool,
    pub bounds: Option<[i32; 4]>,
}

#[derive(Clone)]
struct ArrowSlot {
    id: i32,
    x: i32,
    y: i32,
    label: String,
    expires_at: Instant,
}

struct SharedOverlayState {
    locked: bool,
    exclude_from_capture: bool,
    follow_window: bool,
    status_text: String,
    status_version: u64,
    target_hwnd: isize,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    policy: String,
    unlock_at: Instant,
    flash_until: Instant,
    last_flash_seq: u64,
    arrows: HashMap<i32, ArrowSlot>,
}

impl Default for SharedOverlayState {
    fn default() -> Self {
        let now = Instant::now();
        Self {
            locked: false,
            exclude_from_capture: false,
            follow_window: false,
            status_text: String::new(),
            status_version: 0,
            target_hwnd: 0,
            x: 0,
            y: 0,
            w: 0,
            h: 0,
            policy: "soft".to_string(),
            unlock_at: now,
            flash_until: now,
            last_flash_seq: 0,
            arrows: HashMap::new(),
        }
    }
}

struct OverlayRuntime {
    state: Mutex<SharedOverlayState>,
    sync_seq: Mutex<u64>,
    sync_cv: Condvar,
}

static RUNTIME: OnceLock<OverlayRuntime> = OnceLock::new();
static THREAD_STARTED: OnceLock<()> = OnceLock::new();

fn rt() -> &'static OverlayRuntime {
    RUNTIME.get_or_init(|| OverlayRuntime {
        state: Mutex::new(SharedOverlayState::default()),
        sync_seq: Mutex::new(0),
        sync_cv: Condvar::new(),
    })
}

fn ensure_overlay_thread() {
    THREAD_STARTED.get_or_init(|| {
        let ready = Arc::new((Mutex::new(false), Condvar::new()));
        let ready_bg = Arc::clone(&ready);
        let _ = std::thread::Builder::new()
            .name("zvision-hud-overlays".into())
            .spawn(move || unsafe {
                let hmod = GetModuleHandleW(None).ok().map(|h| h.into());
                let lock_cls = w!("ZVisionLockHudWnd");
                let arrow_cls = w!("ZVisionArrowHudWnd");

                let wc_lock = WNDCLASSW {
                    lpfnWndProc: Some(hud_wnd_proc),
                    hInstance: hmod.unwrap_or_default(),
                    lpszClassName: lock_cls,
                    ..Default::default()
                };
                let wc_arrow = WNDCLASSW {
                    lpfnWndProc: Some(hud_wnd_proc),
                    hInstance: hmod.unwrap_or_default(),
                    lpszClassName: arrow_cls,
                    ..Default::default()
                };
                let _ = RegisterClassW(&wc_lock);
                let _ = RegisterClassW(&wc_arrow);

                let ex_style = WS_EX_LAYERED
                    | WS_EX_TRANSPARENT
                    | WS_EX_TOOLWINDOW
                    | WS_EX_NOACTIVATE
                    | WS_EX_TOPMOST;

                let lock_hwnd = CreateWindowExW(
                    ex_style,
                    lock_cls,
                    w!("ZVisionLock"),
                    WS_POPUP,
                    -32000,
                    -32000,
                    10,
                    10,
                    None,
                    None,
                    hmod,
                    None,
                )
                .unwrap_or_default();

                let arrow_hwnd = CreateWindowExW(
                    ex_style,
                    arrow_cls,
                    w!("ZVisionArrows"),
                    WS_POPUP,
                    0,
                    0,
                    10,
                    10,
                    None,
                    None,
                    hmod,
                    None,
                )
                .unwrap_or_default();

                let exclude_ok = if !lock_hwnd.0.is_null() {
                    let _ = SetLayeredWindowAttributes(lock_hwnd, COLORREF(0), 72, LWA_ALPHA);
                    SetWindowDisplayAffinity(lock_hwnd, WDA_EXCLUDEFROMCAPTURE).is_ok()
                } else {
                    false
                };
                if !arrow_hwnd.0.is_null() {
                    let _ = SetWindowDisplayAffinity(arrow_hwnd, WDA_EXCLUDEFROMCAPTURE);
                }

                if let Ok(mut st) = rt().state.lock() {
                    st.exclude_from_capture = exclude_ok;
                }

                if !lock_hwnd.0.is_null() {
                    LOCK_HWND_RAW.store(lock_hwnd.0 as isize, Ordering::Release);
                    let _ = SetTimer(Some(lock_hwnd), TIMER_ID, 33, None);
                }

                {
                    let (lk, cv) = &*ready_bg;
                    if let Ok(mut done) = lk.lock() {
                        *done = true;
                        cv.notify_all();
                    }
                }

                let mut lock_surface = LayeredSurface::default();
                let mut arrow_surface = LayeredSurface::default();
                let mut last_lock_ver = u64::MAX;
                let mut last_lock_bounds = [0i32; 4];
                let mut last_flashing = false;
                let mut lock_visible = false;
                let mut arrow_visible = false;

                let mut msg = MSG::default();
                while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                    if msg.message == WM_TIMER || msg.message == WM_HUD_SYNC {
                        tick_overlays(
                            lock_hwnd,
                            arrow_hwnd,
                            &mut lock_surface,
                            &mut arrow_surface,
                            &mut last_lock_ver,
                            &mut last_lock_bounds,
                            &mut last_flashing,
                            &mut lock_visible,
                            &mut arrow_visible,
                        );
                    } else {
                        let _ = TranslateMessage(&msg);
                        let _ = DispatchMessageW(&msg);
                    }
                }

                if !lock_hwnd.0.is_null() {
                    let _ = KillTimer(Some(lock_hwnd), TIMER_ID);
                }
            });

        let (lk, cv) = &*ready;
        if let Ok(done) = lk.lock() {
            let _ = cv.wait_timeout_while(done, Duration::from_secs(2), |d| !*d);
        };
    });
}

unsafe extern "system" fn hud_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_PAINT && hwnd.0 as isize == LOCK_HWND_RAW.load(Ordering::Relaxed) {
        let mut ps = PAINTSTRUCT::default();
        let hdc = BeginPaint(hwnd, &mut ps);
        let src_raw = LOCK_MEM_DC_RAW.load(Ordering::Relaxed);
        let w = LOCK_W.load(Ordering::Relaxed);
        let h = LOCK_H.load(Ordering::Relaxed);
        if src_raw != 0 && w > 0 && h > 0 {
            let src_dc = HDC(src_raw as *mut core::ffi::c_void);
            let _ = BitBlt(hdc, 0, 0, w, h, Some(src_dc), 0, 0, SRCCOPY);
        }
        let _ = EndPaint(hwnd, &ps);
        return LRESULT(0);
    }
    if msg == WM_DESTROY {
        PostQuitMessage(0);
        return LRESULT(0);
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

#[derive(Default)]
struct LayeredSurface {
    mem_dc: HDC,
    bitmap: HBITMAP,
    old_obj: HGDIOBJ,
    bits: *mut u8,
    w: i32,
    h: i32,
}

impl LayeredSurface {
    unsafe fn ensure(&mut self, w: i32, h: i32) -> Option<&mut [u8]> {
        let w = w.max(1);
        let h = h.max(1);
        if self.w != w || self.h != h || self.bits.is_null() {
            self.free();
            let screen_dc = GetDC(None);
            let mem_dc = CreateCompatibleDC(Some(screen_dc));
            let mut bmi = BITMAPINFO::default();
            bmi.bmiHeader = BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            };
            let mut bits: *mut core::ffi::c_void = ptr::null_mut();
            let bmp = CreateDIBSection(Some(screen_dc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0);
            let _ = ReleaseDC(None, screen_dc);
            let Ok(bitmap) = bmp else {
                if !mem_dc.is_invalid() {
                    let _ = DeleteDC(mem_dc);
                }
                return None;
            };
            if bits.is_null() {
                let _ = DeleteObject(bitmap.into());
                let _ = DeleteDC(mem_dc);
                return None;
            }
            let old_obj = SelectObject(mem_dc, bitmap.into());
            self.mem_dc = mem_dc;
            self.bitmap = bitmap;
            self.old_obj = old_obj;
            self.bits = bits as *mut u8;
            self.w = w;
            self.h = h;
        }
        let slice = std::slice::from_raw_parts_mut(self.bits, (self.w as usize) * (self.h as usize) * 4);
        slice.fill(0);
        Some(slice)
    }

    unsafe fn commit(&self, hwnd: HWND, x: i32, y: i32) {
        let screen_dc = GetDC(None);
        let pt_dst = POINT { x, y };
        let sz = SIZE {
            cx: self.w,
            cy: self.h,
        };
        let pt_src = POINT { x: 0, y: 0 };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        let _ = UpdateLayeredWindow(
            hwnd,
            Some(screen_dc),
            Some(&pt_dst),
            Some(&sz),
            Some(self.mem_dc),
            Some(&pt_src),
            COLORREF(0),
            Some(&blend),
            ULW_ALPHA,
        );
        let _ = ReleaseDC(None, screen_dc);
    }

    unsafe fn free(&mut self) {
        if !self.old_obj.is_invalid() && !self.mem_dc.is_invalid() {
            let _ = SelectObject(self.mem_dc, self.old_obj);
        }
        if !self.bitmap.is_invalid() {
            let _ = DeleteObject(self.bitmap.into());
        }
        if !self.mem_dc.is_invalid() {
            let _ = DeleteDC(self.mem_dc);
        }
        self.mem_dc = HDC::default();
        self.bitmap = HBITMAP::default();
        self.old_obj = HGDIOBJ::default();
        self.bits = ptr::null_mut();
        self.w = 0;
        self.h = 0;
    }
}

impl Drop for LayeredSurface {
    fn drop(&mut self) {
        unsafe { self.free() };
    }
}

#[allow(clippy::too_many_arguments)]
unsafe fn tick_overlays(
    lock_hwnd: HWND,
    arrow_hwnd: HWND,
    lock_surface: &mut LayeredSurface,
    arrow_surface: &mut LayeredSurface,
    last_lock_ver: &mut u64,
    last_lock_bounds: &mut [i32; 4],
    last_flashing: &mut bool,
    lock_visible: &mut bool,
    arrow_visible: &mut bool,
) {
    let now = Instant::now();
    let stopped = EmergencyAndLockHook::is_emergency_stopped();
    let flash_seq = EmergencyAndLockHook::flash_sequence();

    let (lock_snap, arrow_snap) = {
        let Ok(mut st) = rt().state.lock() else {
            return;
        };

        if st.locked && (stopped || now >= st.unlock_at) {
            st.locked = false;
            EmergencyAndLockHook::clear_input_lock();
        }
        if st.locked && flash_seq != st.last_flash_seq {
            st.last_flash_seq = flash_seq;
            st.flash_until = now + Duration::from_millis(350);
        }
        if st.locked && st.follow_window && st.target_hwnd != 0 && is_valid_window(st.target_hwnd) {
            if is_window_iconic(st.target_hwnd) {
                if *lock_visible && !lock_hwnd.0.is_null() {
                    let _ = ShowWindow(lock_hwnd, SW_HIDE);
                    *lock_visible = false;
                }
            } else if let Some(vr) = get_visible_window_rect(st.target_hwnd) {
                let nw = vr.right - vr.left;
                let nh = vr.bottom - vr.top;
                if nw > 10 && nh > 10 && (vr.left != st.x || vr.top != st.y || nw != st.w || nh != st.h) {
                    st.x = vr.left;
                    st.y = vr.top;
                    st.w = nw;
                    st.h = nh;
                    EmergencyAndLockHook::set_input_lock(
                        st.x,
                        st.y,
                        st.x + st.w,
                        st.y + st.h,
                        st.target_hwnd,
                        st.policy == "strict",
                    );
                }
            }
        }

        let flashing = st.locked && st.flash_until > now;
        let lock_info = (
            st.locked,
            [st.x, st.y, st.w, st.h],
            st.status_text.clone(),
            st.status_version,
            flashing,
        );

        st.arrows.retain(|_, a| a.expires_at > now);
        let arrows: Vec<ArrowSlot> = st.arrows.values().cloned().collect();
        (lock_info, arrows)
    };

    // Update RegionLockOverlay
    let (locked, bounds, status_text, status_ver, flashing) = lock_snap;
    if !lock_hwnd.0.is_null() {
        if !locked || bounds[2] <= 4 || bounds[3] <= 4 {
            if *lock_visible {
                let _ = ShowWindow(lock_hwnd, SW_HIDE);
                *lock_visible = false;
            }
        } else {
            let dirty = !*lock_visible
                || bounds != *last_lock_bounds
                || status_ver != *last_lock_ver
                || flashing != *last_flashing;
            if dirty {
                if let Some(buf) = lock_surface.ensure(bounds[2], bounds[3]) {
                    draw_lock_hud(buf, bounds[2], bounds[3], &status_text, flashing);
                    LOCK_MEM_DC_RAW.store(lock_surface.mem_dc.0 as isize, Ordering::Release);
                    LOCK_W.store(bounds[2], Ordering::Release);
                    LOCK_H.store(bounds[3], Ordering::Release);
                    let _ = SetWindowPos(
                        lock_hwnd,
                        None,
                        bounds[0],
                        bounds[1],
                        bounds[2],
                        bounds[3],
                        SWP_NOACTIVATE | SWP_NOZORDER,
                    );
                    let _ = SetLayeredWindowAttributes(lock_hwnd, COLORREF(0), 72, LWA_ALPHA);
                    if !*lock_visible {
                        let _ = ShowWindow(lock_hwnd, SW_SHOWNA);
                        *lock_visible = true;
                    }
                    let _ = InvalidateRect(Some(lock_hwnd), None, false);
                    let affinity_ok = SetWindowDisplayAffinity(lock_hwnd, WDA_EXCLUDEFROMCAPTURE).is_ok();
                    if affinity_ok {
                        if let Ok(mut st) = rt().state.lock() {
                            st.exclude_from_capture = true;
                        }
                    }
                    *last_lock_bounds = bounds;
                    *last_lock_ver = status_ver;
                    *last_flashing = flashing;
                }
            }
        }
    }

    // Update ArrowOverlay
    if !arrow_hwnd.0.is_null() {
        if arrow_snap.is_empty() {
            if *arrow_visible {
                let _ = ShowWindow(arrow_hwnd, SW_HIDE);
                *arrow_visible = false;
            }
        } else {
            let vx = GetSystemMetrics(SM_XVIRTUALSCREEN);
            let vy = GetSystemMetrics(SM_YVIRTUALSCREEN);
            let vw = GetSystemMetrics(SM_CXVIRTUALSCREEN).max(1);
            let vh = GetSystemMetrics(SM_CYVIRTUALSCREEN).max(1);
            if let Some(buf) = arrow_surface.ensure(vw, vh) {
                for a in &arrow_snap {
                    let lx = a.x - vx;
                    let ly = a.y - vy;
                    let pal = ARROW_PALETTE[(a.id - 1).unsigned_abs() as usize % ARROW_PALETTE.len()];
                    draw_arrow_marker(buf, vw, vh, lx, ly, pal, &a.label);
                }
                arrow_surface.commit(arrow_hwnd, vx, vy);
                if !*arrow_visible {
                    let _ = ShowWindow(arrow_hwnd, SW_SHOWNA);
                    *arrow_visible = true;
                }
            }
        }
    }

    if let Ok(mut seq) = rt().sync_seq.lock() {
        *seq = seq.wrapping_add(1);
        rt().sync_cv.notify_all();
    }
}

/// Activates or updates the dimmed click-through region input-lock HUD overlay.
pub fn lock_region(
    rect: [i32; 4],
    target_hwnd: isize,
    policy: &str,
    ttl_ms: u64,
    follow_window: bool,
    status_text: &str,
) {
    if rect[2] <= 0 || rect[3] <= 0 {
        unlock_region();
        return;
    }
    let norm_policy = if policy.eq_ignore_ascii_case("strict") {
        "strict".to_string()
    } else {
        "soft".to_string()
    };
    let clamped_ttl = if ttl_ms == 0 {
        MAX_TTL_MS
    } else {
        ttl_ms.clamp(500, MAX_TTL_MS)
    };
    let clipped = clip_status(status_text);

    ensure_overlay_thread();
    if let Ok(mut st) = rt().state.lock() {
        st.x = rect[0];
        st.y = rect[1];
        st.w = rect[2];
        st.h = rect[3];
        st.policy = norm_policy.clone();
        st.follow_window = follow_window && target_hwnd != 0;
        st.status_text = clipped;
        st.status_version += 1;
        st.target_hwnd = target_hwnd;
        st.unlock_at = Instant::now() + Duration::from_millis(clamped_ttl);
        st.last_flash_seq = EmergencyAndLockHook::flash_sequence();
        st.flash_until = Instant::now();
        st.locked = true;
    }

    EmergencyAndLockHook::set_input_lock(
        rect[0],
        rect[1],
        rect[0] + rect[2],
        rect[1] + rect[3],
        target_hwnd,
        norm_policy == "strict",
    );
    let raw = LOCK_HWND_RAW.load(Ordering::Acquire);
    if raw != 0 {
        let before_seq = rt().sync_seq.lock().map(|g| *g).unwrap_or(0);
        unsafe {
            let _ = PostMessageW(Some(HWND(raw as *mut core::ffi::c_void)), WM_HUD_SYNC, WPARAM(0), LPARAM(0));
        }
        if let Ok(guard) = rt().sync_seq.lock() {
            let _ = rt()
                .sync_cv
                .wait_timeout_while(guard, Duration::from_millis(100), |s| *s == before_seq);
        }
    }
}

/// Updates the status banner text on an active region lock.
pub fn set_lock_status_text(text: &str) {
    if let Ok(mut st) = rt().state.lock() {
        st.status_text = clip_status(text);
        st.status_version += 1;
    }
}

/// Deactivates the region lock overlay and clears the input-lock hook state.
pub fn unlock_region() {
    if let Ok(mut st) = rt().state.lock() {
        st.locked = false;
        st.follow_window = false;
        st.status_text.clear();
        st.status_version += 1;
    }
    EmergencyAndLockHook::clear_input_lock();
}

/// Returns the current region lock state snapshot.
pub fn get_lock_state() -> RegionLockState {
    let now = Instant::now();
    let Ok(mut st) = rt().state.lock() else {
        return RegionLockState {
            active: false,
            policy: "soft".into(),
            target_hwnd: 0,
            ttl_remaining_ms: 0,
            blocked_events: EmergencyAndLockHook::blocked_event_count(),
            exclude_from_capture: false,
            status_text: String::new(),
            follow_window: false,
            bounds: None,
        };
    };

    if st.locked && (EmergencyAndLockHook::is_emergency_stopped() || now >= st.unlock_at) {
        st.locked = false;
        EmergencyAndLockHook::clear_input_lock();
    }

    let ttl_rem = if st.locked {
        st.unlock_at.saturating_duration_since(now).as_millis() as u64
    } else {
        0
    };

    RegionLockState {
        active: st.locked,
        policy: st.policy.clone(),
        target_hwnd: st.target_hwnd,
        ttl_remaining_ms: ttl_rem,
        blocked_events: EmergencyAndLockHook::blocked_event_count(),
        exclude_from_capture: st.exclude_from_capture,
        status_text: st.status_text.clone(),
        follow_window: st.follow_window,
        bounds: if st.locked && st.w > 0 && st.h > 0 {
            Some([st.x, st.y, st.w, st.h])
        } else {
            None
        },
    }
}

/// Displays a numbered topmost click-through arrow indicator at `(screen_x, screen_y)`.
pub fn show_arrow(id: i32, screen_x: i32, screen_y: i32, label: &str, ttl_ms: u64) {
    ensure_overlay_thread();
    let ttl = ttl_ms.max(250);
    if let Ok(mut st) = rt().state.lock() {
        st.arrows.insert(
            id,
            ArrowSlot {
                id,
                x: screen_x,
                y: screen_y,
                label: if label.is_empty() {
                    format!("#{id}")
                } else {
                    label.to_string()
                },
                expires_at: Instant::now() + Duration::from_millis(ttl),
            },
        );
    }
}

/// Clears a single arrow slot.
pub fn clear_arrow(id: i32) {
    if let Ok(mut st) = rt().state.lock() {
        st.arrows.remove(&id);
    }
}

/// Clears all active arrow overlays.
pub fn clear_all_arrows() {
    if let Ok(mut st) = rt().state.lock() {
        st.arrows.clear();
    }
}

fn clip_status(text: &str) -> String {
    let clean: String = text
        .chars()
        .map(|c| if c == '\r' || c == '\n' { ' ' } else { c })
        .collect::<String>()
        .trim()
        .to_string();
    if clean.chars().count() <= 64 {
        clean
    } else {
        let mut s: String = clean.chars().take(61).collect();
        s.push_str("...");
        s
    }
}

#[inline]
fn put_px_premul(buf: &mut [u8], w: i32, h: i32, x: i32, y: i32, r: u8, g: u8, b: u8, a: u8) {
    if x < 0 || y < 0 || x >= w || y >= h {
        return;
    }
    let off = ((y as usize) * (w as usize) + (x as usize)) * 4;
    let af = a as u16;
    buf[off] = ((b as u16 * af) / 255) as u8;
    buf[off + 1] = ((g as u16 * af) / 255) as u8;
    buf[off + 2] = ((r as u16 * af) / 255) as u8;
    buf[off + 3] = a;
}

#[allow(clippy::too_many_arguments)]
fn fill_rect_premul(
    buf: &mut [u8],
    bw: i32,
    bh: i32,
    rx: i32,
    ry: i32,
    rw: i32,
    rh: i32,
    r: u8,
    g: u8,
    b: u8,
    a: u8,
) {
    let x0 = rx.max(0);
    let y0 = ry.max(0);
    let x1 = (rx + rw).min(bw);
    let y1 = (ry + rh).min(bh);
    for y in y0..y1 {
        for x in x0..x1 {
            put_px_premul(buf, bw, bh, x, y, r, g, b, a);
        }
    }
}

fn draw_lock_hud(buf: &mut [u8], w: i32, h: i32, status_text: &str, flashing: bool) {
    // Subtle translucent dim backdrop (alpha 56/255 ~ 22%)
    fill_rect_premul(buf, w, h, 0, 0, w, h, 16, 22, 34, 56);

    let (br, bg, bb) = if flashing { (255, 59, 48) } else { (0, 229, 255) };
    // 3px crisp border
    fill_rect_premul(buf, w, h, 0, 0, w, 3, br, bg, bb, 235);
    fill_rect_premul(buf, w, h, 0, h - 3, w, 3, br, bg, bb, 235);
    fill_rect_premul(buf, w, h, 0, 0, 3, h, br, bg, bb, 235);
    fill_rect_premul(buf, w, h, w - 3, 0, 3, h, br, bg, bb, 235);

    let label = if flashing {
        "Region Locked - Esc to Stop".to_string()
    } else if status_text.is_empty() {
        "Z-Vision Active - Esc to Stop".to_string()
    } else {
        format!("Z-Vision - {status_text} - Esc to Stop")
    };

    let tw = (label.len() as i32) * 6;
    let pw = tw + 16;
    let ph = 15;
    if w > pw + 12 && h > ph + 12 {
        let px = ((w - pw) / 2).max(8);
        let py = 8;
        let (pr, pg, pb, pa) = if flashing {
            (180, 30, 30, 220)
        } else {
            (12, 24, 40, 220)
        };
        fill_rect_premul(buf, w, h, px, py, pw, ph, pr, pg, pb, pa);
        fill_rect_premul(buf, w, h, px, py, pw, 1, br, bg, bb, 255);
        fill_rect_premul(buf, w, h, px, py + ph - 1, pw, 1, br, bg, bb, 255);
        fill_rect_premul(buf, w, h, px, py, 1, ph, br, bg, bb, 255);
        fill_rect_premul(buf, w, h, px + pw - 1, py, 1, ph, br, bg, bb, 255);
        draw_text_5x7(buf, w, h, px + 8, py + 4, &label, 255, 255, 255);
    }
}

fn draw_arrow_marker(buf: &mut [u8], w: i32, h: i32, lx: i32, ly: i32, rgb: [u8; 3], label: &str) {
    // Simple crisp pointer triangle + stem
    for dy in 0..16 {
        let span = (dy / 2 + 1).min(12);
        for dx in 0..span {
            let is_edge = dx == 0 || dx == span - 1 || dy == 15;
            if is_edge {
                put_px_premul(buf, w, h, lx + dx, ly + dy, 20, 24, 32, 245);
            } else {
                put_px_premul(buf, w, h, lx + dx, ly + dy, rgb[0], rgb[1], rgb[2], 245);
            }
        }
    }
    let pw = (label.len() as i32) * 6 + 8;
    let ph = 13;
    let px = lx + 14;
    let py = ly + 10;
    fill_rect_premul(buf, w, h, px, py, pw, ph, 24, 28, 36, 235);
    fill_rect_premul(buf, w, h, px, py, pw, 1, rgb[0], rgb[1], rgb[2], 255);
    fill_rect_premul(buf, w, h, px, py + ph - 1, pw, 1, rgb[0], rgb[1], rgb[2], 255);
    fill_rect_premul(buf, w, h, px, py, 1, ph, rgb[0], rgb[1], rgb[2], 255);
    fill_rect_premul(buf, w, h, px + pw - 1, py, 1, ph, rgb[0], rgb[1], rgb[2], 255);
    draw_text_5x7(buf, w, h, px + 4, py + 3, label, 255, 255, 255);
}

fn draw_text_5x7(buf: &mut [u8], w: i32, h: i32, x: i32, y: i32, text: &str, r: u8, g: u8, b: u8) {
    let mut cx = x;
    for ch in text.bytes() {
        let g5 = glyph(ch);
        for (row, &bits) in g5.iter().enumerate() {
            for col in 0..5 {
                if (bits & (1 << (4 - col))) != 0 {
                    put_px_premul(buf, w, h, cx + col, y + row as i32, r, g, b, 255);
                }
            }
        }
        cx += 6;
    }
}

#[inline]
fn glyph(ch: u8) -> [u8; 7] {
    match ch.to_ascii_uppercase() {
        b'0' => [0x0E, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0E],
        b'1' => [0x04, 0x0C, 0x04, 0x04, 0x04, 0x04, 0x0E],
        b'2' => [0x0E, 0x11, 0x01, 0x02, 0x04, 0x08, 0x1F],
        b'3' => [0x1F, 0x02, 0x04, 0x02, 0x01, 0x11, 0x0E],
        b'4' => [0x02, 0x06, 0x0A, 0x12, 0x1F, 0x02, 0x02],
        b'5' => [0x1F, 0x10, 0x1E, 0x01, 0x01, 0x11, 0x0E],
        b'6' => [0x06, 0x08, 0x10, 0x1E, 0x11, 0x11, 0x0E],
        b'7' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x08, 0x08],
        b'8' => [0x0E, 0x11, 0x11, 0x0E, 0x11, 0x11, 0x0E],
        b'9' => [0x0E, 0x11, 0x11, 0x0F, 0x01, 0x02, 0x0C],
        b'A' => [0x0E, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        b'B' => [0x1E, 0x11, 0x11, 0x1E, 0x11, 0x11, 0x1E],
        b'C' => [0x0E, 0x11, 0x10, 0x10, 0x10, 0x11, 0x0E],
        b'D' => [0x1C, 0x12, 0x11, 0x11, 0x11, 0x12, 0x1C],
        b'E' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x1F],
        b'F' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x10],
        b'G' => [0x0E, 0x11, 0x10, 0x17, 0x11, 0x11, 0x0F],
        b'H' => [0x11, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        b'I' => [0x0E, 0x04, 0x04, 0x04, 0x04, 0x04, 0x0E],
        b'J' => [0x07, 0x02, 0x02, 0x02, 0x02, 0x12, 0x0C],
        b'K' => [0x11, 0x12, 0x14, 0x18, 0x14, 0x12, 0x11],
        b'L' => [0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x1F],
        b'M' => [0x11, 0x1B, 0x15, 0x15, 0x11, 0x11, 0x11],
        b'N' => [0x11, 0x19, 0x15, 0x13, 0x11, 0x11, 0x11],
        b'O' => [0x0E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        b'P' => [0x1E, 0x11, 0x11, 0x1E, 0x10, 0x10, 0x10],
        b'Q' => [0x0E, 0x11, 0x11, 0x11, 0x15, 0x12, 0x0D],
        b'R' => [0x1E, 0x11, 0x11, 0x1E, 0x14, 0x12, 0x11],
        b'S' => [0x0F, 0x10, 0x10, 0x0E, 0x01, 0x01, 0x1E],
        b'T' => [0x1F, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
        b'U' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        b'V' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x0A, 0x04],
        b'W' => [0x11, 0x11, 0x11, 0x15, 0x15, 0x1B, 0x11],
        b'X' => [0x11, 0x11, 0x0A, 0x04, 0x0A, 0x11, 0x11],
        b'Y' => [0x11, 0x11, 0x0A, 0x04, 0x04, 0x04, 0x04],
        b'Z' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x10, 0x1F],
        b'-' => [0x00, 0x00, 0x00, 0x1F, 0x00, 0x00, 0x00],
        b'#' => [0x0A, 0x0A, 0x1F, 0x0A, 0x1F, 0x0A, 0x0A],
        b'/' => [0x01, 0x02, 0x02, 0x04, 0x08, 0x08, 0x10],
        b':' => [0x00, 0x04, 0x04, 0x00, 0x04, 0x04, 0x00],
        b'.' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x06, 0x06],
        _ => [0x00; 7],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_overlay_lock_and_affinity() {
        lock_region([100, 100, 200, 150], 0, "soft", 3000, false, "test");
        let st = get_lock_state();
        assert!(st.active);
        assert!(st.exclude_from_capture);
        unlock_region();
    }
}
