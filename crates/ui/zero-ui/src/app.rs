use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;
use winit::application::ApplicationHandler;
use winit::event::{ElementState, Ime, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{Window, WindowId};
use zero_image::PixelBuffer;
use zero_ui_core::{
    ActionId, DrawList, Element, ImageHandle, Rect, TextMeasurer, UiTree, ZTheme,
};
use zero_ui_render::{GpuRenderer, RenderTimings, TextEngine};

#[derive(Debug, Clone, Copy, Default)]
pub struct StartupProfile {
    pub font_init_ms: f64,
    pub window_create_ms: f64,
    pub gpu_init_ms: f64,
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
    KeyPress(KeyCode),
    TextInput(String),
    ImePreedit {
        text: String,
        cursor: Option<(usize, usize)>,
    },
    ImeCommit(String),
    MouseWheel { delta_y: f32, x: f32, y: f32 },
    MouseDrag { dx: f32, dy: f32 },
    DroppedFile(PathBuf),
    FrameRendered { frame_index: u64, frame_ms: f64 },
}

struct PendingUpload {
    handle: ImageHandle,
    width: u32,
    height: u32,
    bgra: Vec<u8>,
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
    pub startup_profile: StartupProfile,
    pub last_frame_profile: FrameProfile,
    should_exit: bool,
    next_handle_id: u64,
    pending_uploads: Vec<PendingUpload>,
    pending_removals: Vec<ImageHandle>,
    pending_title: Option<String>,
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
            startup_profile: StartupProfile::default(),
            last_frame_profile: FrameProfile::default(),
            should_exit: false,
            next_handle_id: 1,
            pending_uploads: Vec::new(),
            pending_removals: Vec::new(),
            pending_title: None,
        }
    }

    pub fn set_continuous_redraw(&mut self, enabled: bool) {
        self.continuous_redraw = enabled;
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
            bgra: buffer.bgra_pixels.clone(),
        });
        handle
    }

    pub fn remove_image(&mut self, handle: ImageHandle) {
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
}

pub trait ZApplication {
    fn on_init(&mut self, _ctx: &mut UiContext) {}
    fn update(&mut self, event: AppEvent, ctx: &mut UiContext);
    fn view(&self, ctx: &UiContext) -> Element;
}

struct RunnerState<A: ZApplication> {
    title: String,
    init_width: u32,
    init_height: u32,
    vsync: bool,
    app: A,
    ctx: UiContext,
    window: Option<Arc<Window>>,
    gpu: Option<GpuRenderer>,
    text_engine: Option<TextEngine>,
    font_loader: Option<std::thread::JoinHandle<TextEngine>>,
    tree: UiTree,
    draw_list: DrawList,
    cursor_pos: (f32, f32),
    hovered_action: Option<ActionId>,
    dragging: bool,
    last_drag_pos: (f32, f32),
    last_frame_at: Instant,
    frame_index: u64,
    layout_dirty: bool,
}

impl<A: ZApplication> RunnerState<A> {
    fn ensure_text_engine(&mut self) -> &mut TextEngine {
        if self.text_engine.is_none() {
            if let Some(handle) = self.font_loader.take() {
                let t_wait = Instant::now();
                let engine = handle.join().unwrap_or_else(|_| TextEngine::new());
                self.ctx.startup_profile.font_init_ms = t_wait.elapsed().as_secs_f64() * 1000.0;
                self.text_engine = Some(engine);
            } else {
                self.text_engine = Some(TextEngine::new());
            }
        }
        self.text_engine.as_mut().expect("text engine initialized")
    }
    fn flush_gpu_resources(&mut self) {
        if let Some(ref mut gpu) = self.gpu {
            for h in self.ctx.pending_removals.drain(..) {
                gpu.remove_image(h);
            }
            for u in self.ctx.pending_uploads.drain(..) {
                gpu.upload_bgra_with_handle(u.handle, u.width, u.height, &u.bgra);
            }
        }
        if let (Some(win), Some(t)) = (&self.window, self.ctx.pending_title.take()) {
            win.set_title(&t);
        }
    }

    fn request_redraw(&self) {
        if let Some(ref win) = self.window {
            win.request_redraw();
        }
    }
}

impl<A: ZApplication> ApplicationHandler for RunnerState<A> {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attrs = Window::default_attributes()
            .with_title(&self.title)
            .with_inner_size(winit::dpi::LogicalSize::new(
                self.init_width,
                self.init_height,
            ));

        let t_win = Instant::now();
        match event_loop.create_window(attrs) {
            Ok(win) => {
                self.ctx.startup_profile.window_create_ms = t_win.elapsed().as_secs_f64() * 1000.0;
                let win = Arc::new(win);
                let phys = win.inner_size();
                let t_gpu = Instant::now();
                match GpuRenderer::new_with_vsync(win.clone(), phys.width, phys.height, self.vsync)
                {
                    Ok(gpu) => {
                        self.ctx.startup_profile.gpu_init_ms =
                            t_gpu.elapsed().as_secs_f64() * 1000.0;
                        self.ctx.present_mode = gpu.present_mode_name();
                        self.gpu = Some(gpu);
                    }
                    Err(err) => eprintln!("[ZeroUI] GPU init failed: {err}"),
                }
                let _ = self.ensure_text_engine();
                win.set_ime_allowed(true);
                win.focus_window();
                self.window = Some(win);
                self.app.on_init(&mut self.ctx);
                self.flush_gpu_resources();
                self.layout_dirty = true;
                self.request_redraw();
            }
            Err(err) => eprintln!("[ZeroUI] Window creation failed: {err}"),
        }
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => {
                if let Some(ref mut gpu) = self.gpu {
                    gpu.resize(size.width, size.height);
                }
                self.layout_dirty = true;
                self.request_redraw();
            }
            WindowEvent::CursorMoved { position, .. } => {
                let scale = self
                    .window
                    .as_ref()
                    .map(|w| w.scale_factor() as f32)
                    .unwrap_or(1.0);
                let lx = position.x as f32 / scale;
                let ly = position.y as f32 / scale;
                self.cursor_pos = (lx, ly);

                if self.dragging {
                    let dx = lx - self.last_drag_pos.0;
                    let dy = ly - self.last_drag_pos.1;
                    self.last_drag_pos = (lx, ly);
                    self.app
                        .update(AppEvent::MouseDrag { dx, dy }, &mut self.ctx);
                    self.layout_dirty = true;
                    self.request_redraw();
                } else {
                    let new_hover = self.tree.hit_test(lx, ly);
                    if new_hover != self.hovered_action {
                        self.hovered_action = new_hover;
                        // Paint-only hover update: skip view() + Flexbox relayout.
                        self.request_redraw();
                    }
                }
            }
            WindowEvent::MouseInput { state, button, .. } => {
                if button == MouseButton::Left {
                    match state {
                        ElementState::Pressed => {
                            if let Some(action) =
                                self.tree.hit_test(self.cursor_pos.0, self.cursor_pos.1)
                            {
                                self.app.update(AppEvent::Click(action), &mut self.ctx);
                                self.flush_gpu_resources();
                                self.layout_dirty = true;
                                self.request_redraw();
                            } else {
                                self.dragging = true;
                                self.last_drag_pos = self.cursor_pos;
                            }
                        }
                        ElementState::Released => {
                            self.dragging = false;
                        }
                    }
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let dy = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(p) => (p.y as f32) / 32.0,
                };
                self.app.update(
                    AppEvent::MouseWheel {
                        delta_y: dy,
                        x: self.cursor_pos.0,
                        y: self.cursor_pos.1,
                    },
                    &mut self.ctx,
                );
                self.layout_dirty = true;
                self.request_redraw();
            }
            WindowEvent::DroppedFile(path) => {
                self.app
                    .update(AppEvent::DroppedFile(path), &mut self.ctx);
                self.flush_gpu_resources();
                self.layout_dirty = true;
                self.request_redraw();
            }
            WindowEvent::ModifiersChanged(mods) => {
                let s = mods.state();
                self.ctx.modifiers = KeyModifiers {
                    ctrl: s.control_key(),
                    shift: s.shift_key(),
                    alt: s.alt_key(),
                    super_key: s.super_key(),
                };
            }
            WindowEvent::Ime(ime) => match ime {
                Ime::Preedit(text, cursor) => {
                    self.app
                        .update(AppEvent::ImePreedit { text, cursor }, &mut self.ctx);
                    self.layout_dirty = true;
                    self.request_redraw();
                }
                Ime::Commit(text) => {
                    self.app.update(AppEvent::ImeCommit(text), &mut self.ctx);
                    self.layout_dirty = true;
                    self.request_redraw();
                }
                Ime::Enabled | Ime::Disabled => {}
            },
            WindowEvent::KeyboardInput { event, .. } => {
                if event.state == ElementState::Pressed {
                    if let PhysicalKey::Code(code) = event.physical_key {
                        if code == KeyCode::F12 {
                            self.ctx.inspector_enabled = !self.ctx.inspector_enabled;
                        } else {
                            self.app.update(AppEvent::KeyPress(code), &mut self.ctx);
                            if !self.ctx.modifiers.ctrl
                                && !self.ctx.modifiers.alt
                                && !self.ctx.modifiers.super_key
                            {
                                if let Some(txt) = &event.text {
                                    let printable: String =
                                        txt.chars().filter(|c| !c.is_control()).collect();
                                    if !printable.is_empty() {
                                        self.app
                                            .update(AppEvent::TextInput(printable), &mut self.ctx);
                                    }
                                }
                            }
                            self.flush_gpu_resources();
                            self.layout_dirty = true;
                        }
                        self.request_redraw();
                    }
                }
            }
            WindowEvent::RedrawRequested => {
                let frame_start = Instant::now();
                let dt = frame_start
                    .duration_since(self.last_frame_at)
                    .as_secs_f32()
                    .max(0.0001);
                self.last_frame_at = frame_start;
                self.ctx.fps = 1.0 / dt;

                self.flush_gpu_resources();

                let (lw, lh, scale) = if let Some(ref win) = self.window {
                    let s = win.scale_factor() as f32;
                    let sz = win.inner_size();
                    (sz.width as f32 / s, sz.height as f32 / s, s)
                } else {
                    (self.init_width as f32, self.init_height as f32, 1.0)
                };
                let _ = self.ensure_text_engine();
                let text_engine = self.text_engine.as_mut().expect("text engine initialized");
                text_engine.set_scale_factor(scale);

                let mut view_ms = 0.0;
                let mut layout_ms = 0.0;
                if self.layout_dirty || self.ctx.continuous_redraw || self.tree.node_count() == 0 {
                    let t_view = Instant::now();
                    let root = self.app.view(&self.ctx);
                    view_ms = t_view.elapsed().as_secs_f64() * 1000.0;

                    let t_layout = Instant::now();
                    self.tree.build_and_layout(root, lw, lh, text_engine);
                    layout_ms = t_layout.elapsed().as_secs_f64() * 1000.0;
                    self.layout_dirty = false;
                }

                let t_collect = Instant::now();
                self.tree.collect_draw_list(
                    Rect::new(0.0, 0.0, lw, lh),
                    self.hovered_action,
                    self.ctx.inspector_enabled,
                    &mut self.draw_list,
                );
                let collect_ms = t_collect.elapsed().as_secs_f64() * 1000.0;
                self.ctx.node_count = self.draw_list.node_count;
                self.ctx.culled_count = self.draw_list.culled_count;

                let mut render_timings = RenderTimings::default();
                if let Some(ref mut gpu) = self.gpu {
                    match gpu.render_profiled(
                        &self.draw_list,
                        text_engine,
                        self.ctx.theme.bg_primary,
                        scale,
                    ) {
                        Ok(t) => render_timings = t,
                        Err(err) => eprintln!("[ZeroUI] Frame render failed: {err}"),
                    }
                }
                self.ctx.last_frame_profile = FrameProfile {
                    view_ms,
                    layout_ms,
                    collect_ms,
                    render: render_timings,
                };

                self.frame_index += 1;
                let frame_ms = frame_start.elapsed().as_secs_f64() * 1000.0;
                self.app.update(
                    AppEvent::FrameRendered {
                        frame_index: self.frame_index,
                        frame_ms,
                    },
                    &mut self.ctx,
                );
                self.flush_gpu_resources();

                if self.ctx.should_exit {
                    if let Some(ref gpu) = self.gpu {
                        gpu.wait_idle();
                    }
                    event_loop.exit();
                } else if self.ctx.continuous_redraw {
                    self.request_redraw();
                }
            }
            _ => {}
        }
    }
}

#[derive(Debug, Clone)]
pub struct RunOptions {
    pub title: String,
    pub width: u32,
    pub height: u32,
    pub vsync: bool,
}

impl Default for RunOptions {
    fn default() -> Self {
        Self {
            title: "ZeroUI App".to_string(),
            width: 1280,
            height: 800,
            vsync: true,
        }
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
        },
        app,
    )
}

pub fn run_with_options<A: ZApplication + 'static>(opts: RunOptions, app: A) -> Result<(), String> {
    // Load system font database in parallel while the window and DX12/Vulkan device initialize.
    let font_loader = Some(std::thread::spawn(TextEngine::new));
    let event_loop = EventLoop::new().map_err(|e| format!("EventLoop error: {e}"))?;
    let ctx = UiContext::new(ZTheme::clean_light());
    let mut state = RunnerState {
        title: opts.title,
        init_width: opts.width,
        init_height: opts.height,
        vsync: opts.vsync,
        app,
        ctx,
        window: None,
        gpu: None,
        text_engine: None,
        font_loader,
        tree: UiTree::new(),
        draw_list: DrawList::default(),
        cursor_pos: (0.0, 0.0),
        hovered_action: None,
        dragging: false,
        last_drag_pos: (0.0, 0.0),
        last_frame_at: Instant::now(),
        frame_index: 0,
        layout_dirty: true,
    };
    event_loop
        .run_app(&mut state)
        .map_err(|e| format!("Run error: {e}"))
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
