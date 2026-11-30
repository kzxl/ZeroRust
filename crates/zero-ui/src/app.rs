use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;
use winit::application::ApplicationHandler;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{Window, WindowId};
use zero_image::PixelBuffer;
use zero_ui_core::{
    ActionId, DrawList, Element, ImageHandle, Rect, TextMeasurer, UiTree, ZTheme,
};
use zero_ui_render::{GpuRenderer, TextEngine};

#[derive(Debug, Clone)]
pub enum AppEvent {
    Click(ActionId),
    KeyPress(KeyCode),
    TextInput(String),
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
    text_engine: TextEngine,
    tree: UiTree,
    draw_list: DrawList,
    cursor_pos: (f32, f32),
    hovered_action: Option<ActionId>,
    dragging: bool,
    last_drag_pos: (f32, f32),
    last_frame_at: Instant,
    frame_index: u64,
}

impl<A: ZApplication> RunnerState<A> {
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

        match event_loop.create_window(attrs) {
            Ok(win) => {
                let win = Arc::new(win);
                let phys = win.inner_size();
                match GpuRenderer::new_with_vsync(win.clone(), phys.width, phys.height, self.vsync)
                {
                    Ok(gpu) => {
                        self.ctx.present_mode = gpu.present_mode_name();
                        self.gpu = Some(gpu);
                    }
                    Err(err) => eprintln!("[ZeroUI] GPU init failed: {err}"),
                }
                win.focus_window();
                self.window = Some(win);
                self.app.on_init(&mut self.ctx);
                self.flush_gpu_resources();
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
                    self.request_redraw();
                } else {
                    let new_hover = self.tree.hit_test(lx, ly);
                    if new_hover != self.hovered_action {
                        self.hovered_action = new_hover;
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
                self.request_redraw();
            }
            WindowEvent::DroppedFile(path) => {
                self.app
                    .update(AppEvent::DroppedFile(path), &mut self.ctx);
                self.flush_gpu_resources();
                self.request_redraw();
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if event.state == ElementState::Pressed {
                    if let PhysicalKey::Code(code) = event.physical_key {
                        if code == KeyCode::F12 {
                            self.ctx.inspector_enabled = !self.ctx.inspector_enabled;
                        } else {
                            self.app.update(AppEvent::KeyPress(code), &mut self.ctx);
                            if let Some(txt) = &event.text {
                                let printable: String =
                                    txt.chars().filter(|c| !c.is_control()).collect();
                                if !printable.is_empty() {
                                    self.app
                                        .update(AppEvent::TextInput(printable), &mut self.ctx);
                                }
                            }
                            self.flush_gpu_resources();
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

                let root = self.app.view(&self.ctx);
                self.tree
                    .build_and_layout(root, lw, lh, &mut self.text_engine);
                self.tree.collect_draw_list(
                    Rect::new(0.0, 0.0, lw, lh),
                    self.hovered_action,
                    self.ctx.inspector_enabled,
                    &mut self.draw_list,
                );
                self.ctx.node_count = self.draw_list.node_count;
                self.ctx.culled_count = self.draw_list.culled_count;

                if let Some(ref mut gpu) = self.gpu {
                    if let Err(err) = gpu.render(
                        &self.draw_list,
                        &mut self.text_engine,
                        self.ctx.theme.bg_primary,
                        scale,
                    ) {
                        eprintln!("[ZeroUI] Frame render failed: {err}");
                    }
                }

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
    let event_loop = EventLoop::new().map_err(|e| format!("EventLoop error: {e}"))?;
    let mut state = RunnerState {
        title: opts.title,
        init_width: opts.width,
        init_height: opts.height,
        vsync: opts.vsync,
        app,
        ctx: UiContext::new(ZTheme::clean_light()),
        window: None,
        gpu: None,
        text_engine: TextEngine::new(),
        tree: UiTree::new(),
        draw_list: DrawList::default(),
        cursor_pos: (0.0, 0.0),
        hovered_action: None,
        dragging: false,
        last_drag_pos: (0.0, 0.0),
        last_frame_at: Instant::now(),
        frame_index: 0,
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
