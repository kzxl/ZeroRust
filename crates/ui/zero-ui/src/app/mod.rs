pub(crate) mod runner;

use std::path::PathBuf;
use std::sync::Arc;
use winit::event_loop::EventLoopProxy;
use winit::keyboard::KeyCode;
use zero_image::{DecodedImage, PixelBuffer};
use zero_ui_core::{
    ActionId, DrawList, Element, ImageHandle, Rect, TextMeasurer, UiTree, ZTheme,
};
use zero_ui_render::{GpuInitTimings, RenderTimings, TextEngine};

#[derive(Debug, Clone, Copy, Default)]
pub struct StartupProfile {
    pub font_init_ms: f64,
    pub window_create_ms: f64,
    pub gpu_init_ms: f64,
    pub gpu_init_detail: GpuInitTimings,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct FrameProfile {
    pub view_ms: f64,
    pub layout_ms: f64,
    pub collect_ms: f64,
    pub render: RenderTimings,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct KeyModifiers {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    pub super_key: bool,
}

#[derive(Debug, Clone)]
pub enum AppEvent {
    Click(ActionId),
    RightClick {
        action: Option<ActionId>,
        x: f32,
        y: f32,
    },
    DoubleClick {
        action: Option<ActionId>,
        x: f32,
        y: f32,
    },
    PointerDown {
        action: ActionId,
        x: f32,
        y: f32,
        rect: Rect,
    },
    PointerDrag {
        action: ActionId,
        x: f32,
        y: f32,
        dx: f32,
        dy: f32,
        rect: Rect,
    },
    PointerUp {
        action: ActionId,
        x: f32,
        y: f32,
        rect: Rect,
    },
    KeyPress(KeyCode),
    TextInput(String),
    ImePreedit {
        text: String,
        cursor: Option<(usize, usize)>,
    },
    ImeCommit(String),
    MouseWheel { delta_y: f32, x: f32, y: f32 },
    MouseDrag { dx: f32, dy: f32 },
    MouseMove { x: f32, y: f32 },
    DroppedFile(PathBuf),
    ScaleFactorChanged(f32),
    ThemeChanged { is_dark: bool },
    Tick { dt_secs: f32 },
    FrameRendered { frame_index: u64, frame_ms: f64 },
    Wake,
}

#[derive(Clone, Default)]
pub struct UiWaker {
    proxy: Option<EventLoopProxy<runner::UserEvent>>,
}

impl UiWaker {
    pub fn wake(&self) {
        if let Some(ref proxy) = self.proxy {
            let _ = proxy.send_event(runner::UserEvent::Wake);
        }
    }
}

pub(super) enum UploadPixels {
    Owned(Vec<u8>),
    SharedDecoded(Arc<DecodedImage>),
    SharedBuffer(Arc<PixelBuffer>),
}

impl UploadPixels {
    #[inline]
    pub(super) fn as_slice(&self) -> &[u8] {
        match self {
            Self::Owned(v) => v.as_slice(),
            Self::SharedDecoded(d) => d.buffer.bgra_pixels.as_slice(),
            Self::SharedBuffer(b) => b.bgra_pixels.as_slice(),
        }
    }
}

pub(super) struct PendingUpload {
    pub(super) handle: ImageHandle,
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) pixels: UploadPixels,
}

pub struct UiContext {
    pub theme: ZTheme,
    pub fps: f32,
    pub node_count: usize,
    pub culled_count: usize,
    pub inspector_enabled: bool,
    pub continuous_redraw: bool,
    pub present_mode: &'static str,
    pub modifiers: KeyModifiers,
    pub focused_action: Option<ActionId>,
    pub startup_profile: StartupProfile,
    pub last_frame_profile: FrameProfile,
    pub window_size: (f32, f32),
    pub scale_factor: f32,
    pub cursor_pos: (f32, f32),
    pub track_mouse_move: bool,
    pub fullscreen: bool,
    pub maximized: bool,
    pub(super) should_exit: bool,
    next_handle_id: u64,
    pub(super) pending_uploads: Vec<PendingUpload>,
    pub(super) pending_removals: Vec<ImageHandle>,
    pub(super) pending_title: Option<String>,
    pub(super) pending_fullscreen: Option<bool>,
    pub(super) pending_minimized: bool,
    pub(super) pending_maximized: Option<bool>,
    pub(super) pending_drag_window: bool,
    pub(super) pending_redraw_at: Option<std::time::Instant>,
    pub(super) waker: UiWaker,
}

impl Default for UiContext {
    fn default() -> Self {
        Self::new(ZTheme::clean_light())
    }
}

impl UiContext {
    pub fn new(theme: ZTheme) -> Self {
        Self {
            theme,
            fps: 0.0,
            node_count: 0,
            culled_count: 0,
            inspector_enabled: false,
            continuous_redraw: false,
            present_mode: "None",
            modifiers: KeyModifiers::default(),
            focused_action: None,
            startup_profile: StartupProfile::default(),
            last_frame_profile: FrameProfile::default(),
            window_size: (1280.0, 800.0),
            scale_factor: 1.0,
            cursor_pos: (0.0, 0.0),
            track_mouse_move: false,
            fullscreen: false,
            maximized: false,
            should_exit: false,
            next_handle_id: 1,
            pending_uploads: Vec::new(),
            pending_removals: Vec::new(),
            pending_title: None,
            pending_fullscreen: None,
            pending_minimized: false,
            pending_maximized: None,
            pending_drag_window: false,
            pending_redraw_at: None,
            waker: UiWaker::default(),
        }
    }

    pub fn waker(&self) -> UiWaker {
        self.waker.clone()
    }

    pub fn set_continuous_redraw(&mut self, enabled: bool) {
        self.continuous_redraw = enabled;
    }

    /// Schedules a `Tick` + redraw after `delay` via `ControlFlow::WaitUntil` (0% idle CPU/GPU).
    pub fn request_redraw_after(&mut self, delay: std::time::Duration) {
        let target = std::time::Instant::now() + delay;
        self.pending_redraw_at = Some(match self.pending_redraw_at {
            Some(prev) => prev.min(target),
            None => target,
        });
    }

    pub fn set_track_mouse_move(&mut self, enabled: bool) {
        self.track_mouse_move = enabled;
    }

    pub fn set_fullscreen(&mut self, enabled: bool) {
        self.fullscreen = enabled;
        self.pending_fullscreen = Some(enabled);
    }

    pub fn toggle_fullscreen(&mut self) {
        self.set_fullscreen(!self.fullscreen);
    }

    pub fn set_minimized(&mut self) {
        self.pending_minimized = true;
    }

    pub fn set_maximized(&mut self, maximized: bool) {
        self.maximized = maximized;
        self.pending_maximized = Some(maximized);
    }

    pub fn toggle_maximized(&mut self) {
        self.set_maximized(!self.maximized);
    }

    pub fn start_window_drag(&mut self) {
        self.pending_drag_window = true;
    }

    pub fn set_focus(&mut self, action: Option<ActionId>) {
        self.focused_action = action;
    }

    #[inline]
    pub fn is_focused(&self, action: ActionId) -> bool {
        self.focused_action == Some(action)
    }

    pub fn request_exit(&mut self) {
        self.should_exit = true;
    }

    pub fn upload_image(&mut self, buffer: &PixelBuffer) -> ImageHandle {
        let handle = ImageHandle(self.next_handle_id);
        self.next_handle_id += 1;
        self.pending_uploads.push(PendingUpload {
            handle,
            width: buffer.width,
            height: buffer.height,
            pixels: UploadPixels::Owned(buffer.bgra_pixels.clone()),
        });
        handle
    }

    /// Zero-copy GPU upload directly from a shared [`DecodedImage`] buffer.
    pub fn upload_decoded_arc(&mut self, decoded: Arc<DecodedImage>) -> ImageHandle {
        let handle = ImageHandle(self.next_handle_id);
        self.next_handle_id += 1;
        self.pending_uploads.push(PendingUpload {
            handle,
            width: decoded.buffer.width,
            height: decoded.buffer.height,
            pixels: UploadPixels::SharedDecoded(decoded),
        });
        handle
    }

    /// Zero-copy GPU upload directly from a shared [`PixelBuffer`].
    pub fn upload_buffer_arc(&mut self, buffer: Arc<PixelBuffer>) -> ImageHandle {
        let handle = ImageHandle(self.next_handle_id);
        self.next_handle_id += 1;
        self.pending_uploads.push(PendingUpload {
            handle,
            width: buffer.width,
            height: buffer.height,
            pixels: UploadPixels::SharedBuffer(buffer),
        });
        handle
    }

    pub fn remove_image(&mut self, handle: ImageHandle) {
        if let Some(pos) = self.pending_uploads.iter().position(|u| u.handle == handle) {
            self.pending_uploads.swap_remove(pos);
            return;
        }
        self.pending_removals.push(handle);
    }

    pub fn set_title(&mut self, title: impl Into<String>) {
        self.pending_title = Some(title.into());
    }

    pub fn open_image_dialog(&self) -> Option<PathBuf> {
        rfd::FileDialog::new()
            .add_filter(
                "Supported Images",
                &[
                    "png", "jpg", "jpeg", "webp", "jxl", "svg", "psd", "qoi", "exr", "hdr", "bmp",
                    "gif", "tiff", "tga", "dds", "dng", "cr2", "cr3", "nef", "arw",
                ],
            )
            .pick_file()
    }

    pub fn open_file_dialog(&self, filter_name: &str, extensions: &[&str]) -> Option<PathBuf> {
        let mut dlg = rfd::FileDialog::new();
        if !extensions.is_empty() {
            dlg = dlg.add_filter(filter_name, extensions);
        }
        dlg.pick_file()
    }

    pub fn save_file_dialog(
        &self,
        default_name: &str,
        filter_name: &str,
        extensions: &[&str],
    ) -> Option<PathBuf> {
        let mut dlg = rfd::FileDialog::new();
        if !default_name.is_empty() {
            dlg = dlg.set_file_name(default_name);
        }
        if !extensions.is_empty() {
            dlg = dlg.add_filter(filter_name, extensions);
        }
        dlg.save_file()
    }

    pub fn pick_folder_dialog(&self) -> Option<PathBuf> {
        rfd::FileDialog::new().pick_folder()
    }
}

pub trait ZApplication {
    fn on_init(&mut self, _ctx: &mut UiContext) {}
    fn update(&mut self, event: AppEvent, ctx: &mut UiContext);
    fn view(&self, ctx: &UiContext) -> Element;
}

#[derive(Debug, Clone)]
pub struct RunOptions {
    pub title: String,
    pub width: u32,
    pub height: u32,
    pub vsync: bool,
    pub decorations: bool,
    pub resizable: bool,
}

impl Default for RunOptions {
    fn default() -> Self {
        Self {
            title: "ZeroUI App".to_string(),
            width: 1280,
            height: 800,
            vsync: true,
            decorations: true,
            resizable: true,
        }
    }
}

impl RunOptions {
    pub fn with_decorations(mut self, decorations: bool) -> Self {
        self.decorations = decorations;
        self
    }

    pub fn with_resizable(mut self, resizable: bool) -> Self {
        self.resizable = resizable;
        self
    }
}

pub fn run<A: ZApplication + 'static>(
    title: impl Into<String>,
    width: u32,
    height: u32,
    app: A,
) -> Result<(), String> {
    run_with_options(
        RunOptions {
            title: title.into(),
            width,
            height,
            vsync: true,
            ..Default::default()
        },
        app,
    )
}

pub fn run_with_options<A: ZApplication + 'static>(opts: RunOptions, app: A) -> Result<(), String> {
    runner::run_app_loop(opts, app)
}

/// Executes full layout + `cosmic-text` measurement + DrawList generation headlessly for CI/smoke tests.
pub fn run_headless_smoke_test<A: ZApplication>(
    app: &A,
    ctx: &UiContext,
    width: f32,
    height: f32,
) -> (usize, usize, usize, usize) {
    let mut text_engine = TextEngine::new();
    let mut tree = UiTree::new();
    let mut draw_list = DrawList::default();

    let root = app.view(ctx);
    let _ = text_engine.measure("ZView", 12.0, true, false, None);
    tree.build_and_layout(root, width, height, &mut text_engine);
    tree.collect_draw_list(
        Rect::new(0.0, 0.0, width, height),
        None,
        true,
        &mut draw_list,
    );
    (
        draw_list.node_count,
        draw_list.quads.len(),
        draw_list.texts.len(),
        draw_list.images.len(),
    )
}
