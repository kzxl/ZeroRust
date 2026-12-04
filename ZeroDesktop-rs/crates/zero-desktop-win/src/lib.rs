//! Native Windows desktop automation building blocks:
//! - `uia`: Dedicated MTA COM `IUIAutomation` tree & pattern engine
//! - `ocr`: Zero-copy WinRT `Windows.Media.Ocr` via `IMemoryBufferByteAccess`
//! - `overlay`: Raw Win32 `UpdateLayeredWindow` HUDs (`RegionLockOverlay` & `ArrowOverlay`)
//! - `window`: Window enumeration, DWM bounds, Per-Monitor DPI, launch & management
//! - `geometry`: 2D vector shape stroke primitives

pub mod geometry;
pub mod ocr;
pub mod overlay;
pub mod uia;
pub mod window;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_geometry_primitives() {
        let rect_strokes = geometry::build_shape_strokes("rect", &[], Some([10, 20, 40, 20]), true, 0, 5)
            .expect("rect strokes");
        assert!(!rect_strokes.is_empty());
        assert_eq!(rect_strokes[0].len(), 5);

        let bez = geometry::build_shape_strokes(
            "bezier",
            &[[0, 0], [10, 20], [30, 20], [40, 0]],
            None,
            false,
            12,
            4,
        )
        .expect("bezier strokes");
        assert_eq!(bez[0].len(), 13);
    }

    #[test]
    fn test_monitors_and_uia_live_window() {
        window::enable_dpi_awareness();
        let mons = window::get_monitors();
        assert!(!mons.is_empty(), "Expected at least one monitor");

        // Create a temporary live window so UIA + window_info work even in empty exebox desktop
        let (tx, rx) = std::sync::mpsc::channel::<isize>();
        let handle = std::thread::spawn(move || unsafe {
            use windows::core::w;
            use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
            use windows::Win32::UI::WindowsAndMessaging::{
                CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW,
                PostQuitMessage, RegisterClassW, ShowWindow, TranslateMessage, MSG,
                SW_SHOWNOACTIVATE, WM_CLOSE, WM_DESTROY, WNDCLASSW, WS_CAPTION,
                WS_EX_TOOLWINDOW, WS_OVERLAPPEDWINDOW,
            };

            unsafe extern "system" fn proc(
                hwnd: HWND,
                msg: u32,
                wp: WPARAM,
                lp: LPARAM,
            ) -> LRESULT {
                match msg {
                    WM_CLOSE => {
                        let _ = DestroyWindow(hwnd);
                        LRESULT(0)
                    }
                    WM_DESTROY => {
                        PostQuitMessage(0);
                        LRESULT(0)
                    }
                    _ => DefWindowProcW(hwnd, msg, wp, lp),
                }
            }

            let cls = w!("ZeroDesktopTestWnd");
            let wc = WNDCLASSW {
                lpfnWndProc: Some(proc),
                lpszClassName: cls,
                ..Default::default()
            };
            let _ = RegisterClassW(&wc);
            let hwnd = CreateWindowExW(
                WS_EX_TOOLWINDOW,
                cls,
                w!("ZeroDesktopWinTest"),
                WS_OVERLAPPEDWINDOW | WS_CAPTION,
                50,
                50,
                320,
                200,
                None,
                None,
                None,
                None,
            )
            .expect("CreateWindowExW");
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            let _ = tx.send(hwnd.0 as isize);

            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        });

        let hwnd = rx.recv().expect("recv hwnd");
        std::thread::sleep(std::time::Duration::from_millis(30));

        let list = window::list_windows(false, "ZeroDesktopWinTest");
        assert!(list.iter().any(|w| w.hwnd == hwnd));

        let nodes = uia::snapshot_window(hwnd, 40, "", false);
        let hash = uia::compute_tree_hash(&nodes);
        assert_eq!(hash.len(), 16);

        // Test overlay lock -> status -> unlock cleanly
        overlay::lock_region([50, 50, 320, 200], hwnd, "soft", 5000, false, "Testing");
        let st = overlay::get_lock_state();
        assert!(st.active);
        assert_eq!(st.status_text, "Testing");
        overlay::set_lock_status_text("Updated");
        assert_eq!(overlay::get_lock_state().status_text, "Updated");
        overlay::unlock_region();
        assert!(!overlay::get_lock_state().active);

        // Test WinRT OCR zero-copy invocation (gracefully passes whether lang pack installed or not)
        let bgra = vec![255u8; 64 * 32 * 4];
        let ocr_out = ocr::run_winrt_ocr_bgra32(&bgra, 64 * 4, 64, 32, "", 0, 0);
        if ocr::is_winrt_ocr_available() {
            assert!(ocr_out.available);
        }

        unsafe {
            let _ = windows::Win32::UI::WindowsAndMessaging::PostMessageW(
                Some(windows::Win32::Foundation::HWND(hwnd as *mut core::ffi::c_void)),
                windows::Win32::UI::WindowsAndMessaging::WM_CLOSE,
                windows::Win32::Foundation::WPARAM(0),
                windows::Win32::Foundation::LPARAM(0),
            );
        }
        let _ = handle.join();
    }
}
