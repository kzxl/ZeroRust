use super::{AppEvent, FrameProfile, KeyModifiers, RunOptions, UiContext, ZApplication};
use crate::a11y::A11yDiffCache;
use accesskit::{Action, ActionData, NodeId as A11yNodeId};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;
use winit::application::ApplicationHandler;
use winit::event::{ElementState, Ime, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop, EventLoopProxy};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{Window, WindowId};
use zero_ui_core::{ActionId, DrawList, Rect, UiTree, ZTheme};
use zero_ui_render::{GpuPreInit, GpuRenderer, RenderTimings, TextEngine};

pub(super) enum UserEvent {
    AccessKit(accesskit_winit::Event),
    Wake,
}

impl From<accesskit_winit::Event> for UserEvent {
    fn from(event: accesskit_winit::Event) -> Self {
        Self::AccessKit(event)
    }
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
    gpu_preinit: Option<std::thread::JoinHandle<Option<GpuPreInit>>>,
    text_engine: Option<TextEngine>,
    font_loader: Option<std::thread::JoinHandle<TextEngine>>,
    event_proxy: EventLoopProxy<UserEvent>,
    accesskit: Option<accesskit_winit::Adapter>,
    a11y_active: bool,
    a11y_dirty: bool,
    last_a11y_publish: Option<Instant>,
    a11y_diff: A11yDiffCache,
    a11y_action_map: HashMap<A11yNodeId, ActionId>,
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
    fn publish_a11y_tree(&mut self) {
        if !self.a11y_active {
            return;
        }
        let scale = self.window.as_ref().map(|w| w.scale_factor()).unwrap_or(1.0);
        let snap = self
            .tree
            .build_a11y_snapshot_with_focus(&self.title, self.ctx.focused_action);
        let update = self
            .a11y_diff
            .diff_to_tree_update(&snap, scale, &mut self.a11y_action_map);
        if let (Some(update), Some(ref mut a11y)) = (update, &mut self.accesskit) {
            a11y.update_if_active(move || update);
        }
        self.a11y_dirty = false;
        self.last_a11y_publish = Some(Instant::now());
    }

    fn cycle_focus(&mut self, backwards: bool) {
        let focusables = self.tree.focusable_actions();
        if focusables.is_empty() {
            self.ctx.focused_action = None;
            return;
        }
        let next = match self
            .ctx
            .focused_action
            .and_then(|cur| focusables.iter().position(|&id| id == cur))
        {
            None => {
                if backwards {
                    focusables[focusables.len() - 1]
                } else {
                    focusables[0]
                }
            }
            Some(pos) => {
                let len = focusables.len();
                let idx = if backwards {
                    (pos + len - 1) % len
                } else {
                    (pos + 1) % len
                };
                focusables[idx]
            }
        };
        self.ctx.focused_action = Some(next);
    }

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
                gpu.upload_bgra_with_handle(u.handle, u.width, u.height, u.pixels.as_slice());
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

impl<A: ZApplication> ApplicationHandler<UserEvent> for RunnerState<A> {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        // Keep window hidden until AccessKit adapter attaches (required by `accesskit_winit`).
        let attrs = Window::default_attributes()
            .with_title(&self.title)
            .with_visible(false)
            .with_inner_size(winit::dpi::LogicalSize::new(
                self.init_width,
                self.init_height,
            ));

        let t_win = Instant::now();
        match event_loop.create_window(attrs) {
            Ok(win) => {
                self.ctx.startup_profile.window_create_ms = t_win.elapsed().as_secs_f64() * 1000.0;
                let win = Arc::new(win);
                self.accesskit = Some(accesskit_winit::Adapter::with_event_loop_proxy(
                    event_loop,
                    &win,
                    self.event_proxy.clone(),
                ));

                let phys = win.inner_size();
                let t_gpu = Instant::now();
                let preinit = self
                    .gpu_preinit
                    .take()
                    .and_then(|h| h.join().ok().flatten());
                match GpuRenderer::from_preinit(
                    preinit,
                    win.clone(),
                    phys.width,
                    phys.height,
                    self.vsync,
                ) {
                    Ok(gpu) => {
                        self.ctx.startup_profile.gpu_init_ms =
                            t_gpu.elapsed().as_secs_f64() * 1000.0;
                        self.ctx.startup_profile.gpu_init_detail = gpu.init_timings();
                        self.ctx.present_mode = gpu.present_mode_name();
                        self.gpu = Some(gpu);
                    }
                    Err(err) => eprintln!("[ZeroUI] GPU init failed: {err}"),
                }
                let _ = self.ensure_text_engine();
                win.set_ime_allowed(true);
                win.set_visible(true);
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

    fn user_event(&mut self, _event_loop: &ActiveEventLoop, event: UserEvent) {
        let ak = match event {
            UserEvent::AccessKit(ak) => ak,
            UserEvent::Wake => {
                self.app.update(AppEvent::Wake, &mut self.ctx);
                self.flush_gpu_resources();
                self.layout_dirty = true;
                self.a11y_dirty = true;
                self.request_redraw();
                return;
            }
        };
        match ak.window_event {
            accesskit_winit::WindowEvent::InitialTreeRequested => {
                self.a11y_active = true;
                self.a11y_dirty = true;
                self.a11y_diff.reset();
                if self.tree.node_count() > 0 {
                    self.publish_a11y_tree();
                } else {
                    self.request_redraw();
                }
            }
            accesskit_winit::WindowEvent::ActionRequested(req) => {
                if let Some(&action_id) = self.a11y_action_map.get(&req.target_node) {
                    self.ctx.focused_action = Some(action_id);
                    match req.action {
                        Action::Click | Action::Focus => {
                            self.app.update(AppEvent::Click(action_id), &mut self.ctx);
                        }
                        Action::SetValue => {
                            self.app.update(AppEvent::Click(action_id), &mut self.ctx);
                            if let Some(ActionData::Value(val)) = req.data {
                                self.app.update(
                                    AppEvent::ImeCommit(val.into_string()),
                                    &mut self.ctx,
                                );
                            }
                        }
                        _ => {}
                    }
                    self.flush_gpu_resources();
                    self.layout_dirty = true;
                    self.a11y_dirty = true;
                    self.request_redraw();
                }
            }
            accesskit_winit::WindowEvent::AccessibilityDeactivated => {
                self.a11y_active = false;
                self.a11y_dirty = false;
                self.a11y_diff.reset();
                self.a11y_action_map.clear();
            }
        }
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
        if let (Some(ref win), Some(ref mut a11y)) = (&self.window, &mut self.accesskit) {
            a11y.process_event(win, &event);
        }
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => {
                if let Some(ref mut gpu) = self.gpu {
                    gpu.resize(size.width, size.height);
                }
                let scale = self
                    .window
                    .as_ref()
                    .map(|w| w.scale_factor() as f32)
                    .unwrap_or(1.0);
                self.ctx.window_size = (size.width as f32 / scale, size.height as f32 / scale);
                self.layout_dirty = true;
                self.a11y_dirty = true;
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
                self.ctx.cursor_pos = (lx, ly);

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
                    let hover_changed = new_hover != self.hovered_action;
                    self.hovered_action = new_hover;
                    if self.ctx.track_mouse_move {
                        self.app
                            .update(AppEvent::MouseMove { x: lx, y: ly }, &mut self.ctx);
                        self.layout_dirty = true;
                        self.request_redraw();
                    } else if hover_changed {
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
                                self.ctx.focused_action = Some(action);
                                self.app.update(AppEvent::Click(action), &mut self.ctx);
                                self.flush_gpu_resources();
                                self.layout_dirty = true;
                                self.a11y_dirty = true;
                                self.request_redraw();
                            } else {
                                self.ctx.focused_action = None;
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
                self.a11y_dirty = true;
                self.request_redraw();
            }
            WindowEvent::DroppedFile(path) => {
                self.app
                    .update(AppEvent::DroppedFile(path), &mut self.ctx);
                self.flush_gpu_resources();
                self.layout_dirty = true;
                self.a11y_dirty = true;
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
                    self.a11y_dirty = true;
                    self.request_redraw();
                }
                Ime::Commit(text) => {
                    self.app.update(AppEvent::ImeCommit(text), &mut self.ctx);
                    self.layout_dirty = true;
                    self.a11y_dirty = true;
                    self.request_redraw();
                }
                Ime::Enabled | Ime::Disabled => {}
            },
            WindowEvent::KeyboardInput { event, .. } => {
                if event.state == ElementState::Pressed {
                    if let PhysicalKey::Code(code) = event.physical_key {
                        if code == KeyCode::F12 {
                            self.ctx.inspector_enabled = !self.ctx.inspector_enabled;
                        } else if code == KeyCode::Tab {
                            self.cycle_focus(self.ctx.modifiers.shift);
                            self.a11y_dirty = true;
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
                            self.a11y_dirty = true;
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
                self.ctx.window_size = (lw, lh);
                let _ = self.ensure_text_engine();
                let text_engine = self.text_engine.as_mut().expect("text engine initialized");
                text_engine.set_scale_factor(scale);

                let mut view_ms = 0.0;
                let mut layout_ms = 0.0;
                let rebuilt =
                    self.layout_dirty || self.ctx.continuous_redraw || self.tree.node_count() == 0;
                if rebuilt {
                    let t_view = Instant::now();
                    let root = self.app.view(&self.ctx);
                    view_ms = t_view.elapsed().as_secs_f64() * 1000.0;

                    let t_layout = Instant::now();
                    self.tree.build_and_layout(root, lw, lh, text_engine);
                    layout_ms = t_layout.elapsed().as_secs_f64() * 1000.0;
                    self.layout_dirty = false;
                }

                let t_collect = Instant::now();
                self.tree.collect_draw_list_with_focus(
                    Rect::new(0.0, 0.0, lw, lh),
                    self.hovered_action,
                    self.ctx.focused_action,
                    self.ctx.theme.primary_accent,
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
                let a11y_due = self.a11y_dirty
                    || (rebuilt
                        && self
                            .last_a11y_publish
                            .is_none_or(|t| t.elapsed() >= std::time::Duration::from_millis(500)));
                if self.a11y_active && a11y_due {
                    self.publish_a11y_tree();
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

pub(super) fn run_app_loop<A: ZApplication + 'static>(opts: RunOptions, app: A) -> Result<(), String> {
    // Load system font DB and warm Vulkan/Primary adapter/device/pipeline cache off-thread.
    let font_loader = Some(std::thread::spawn(TextEngine::new));
    let gpu_preinit = Some(std::thread::spawn(GpuPreInit::start));
    let event_loop = EventLoop::<UserEvent>::with_user_event()
        .build()
        .map_err(|e| format!("EventLoop error: {e}"))?;
    let event_proxy = event_loop.create_proxy();
    let mut ctx = UiContext::new(ZTheme::clean_light());
    ctx.window_size = (opts.width as f32, opts.height as f32);
    ctx.waker = super::UiWaker {
        proxy: Some(event_proxy.clone()),
    };
    let mut state = RunnerState {
        title: opts.title,
        init_width: opts.width,
        init_height: opts.height,
        vsync: opts.vsync,
        app,
        ctx,
        window: None,
        gpu: None,
        gpu_preinit,
        text_engine: None,
        font_loader,
        event_proxy,
        accesskit: None,
        a11y_active: false,
        a11y_dirty: false,
        last_a11y_publish: None,
        a11y_diff: A11yDiffCache::default(),
        a11y_action_map: HashMap::new(),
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
