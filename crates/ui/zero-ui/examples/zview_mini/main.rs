mod exif_drawer;
mod statusbar;
mod titlebar;
mod toolbar;
mod viewport;

use std::path::PathBuf;
use zero_ui::{
    col, row, run, run_headless_smoke_test, AppEvent, Element, KeyCode, UiContext, ZApplication,
    ZTheme,
};

pub const ACT_OPEN_FILE: u64 = 1;
pub const ACT_PREV_IMG: u64 = 2;
pub const ACT_NEXT_IMG: u64 = 3;
pub const ACT_ZOOM_IN: u64 = 4;
pub const ACT_ZOOM_OUT: u64 = 5;
pub const ACT_ZOOM_FIT: u64 = 6;
pub const ACT_ZOOM_100: u64 = 7;
pub const ACT_TOGGLE_EXIF: u64 = 8;
pub const ACT_TOGGLE_THEME: u64 = 9;
pub const ACT_TOGGLE_INSPECTOR: u64 = 10;

pub struct ZViewMiniApp {
    pub initial_path: Option<PathBuf>,
    pub viewport: viewport::ViewportState,
    pub exif: exif_drawer::ExifDrawerState,
}

impl ZViewMiniApp {
    pub fn new(initial_path: Option<PathBuf>) -> Self {
        Self {
            initial_path,
            viewport: viewport::ViewportState::default(),
            exif: exif_drawer::ExifDrawerState::default(),
        }
    }

    fn handle_action(&mut self, action: u64, ctx: &mut UiContext) {
        match action {
            ACT_OPEN_FILE => {
                if let Some(path) = ctx.open_image_dialog() {
                    self.open_path(&path, ctx);
                }
            }
            ACT_PREV_IMG => self.step_folder(-1, ctx),
            ACT_NEXT_IMG => self.step_folder(1, ctx),
            ACT_ZOOM_IN => self.viewport.zoom = (self.viewport.zoom * 1.25).min(16.0),
            ACT_ZOOM_OUT => self.viewport.zoom = (self.viewport.zoom * 0.8).max(0.05),
            ACT_ZOOM_FIT => {
                self.viewport.zoom = 1.0;
                self.viewport.pan = (0.0, 0.0);
            }
            ACT_ZOOM_100 => {
                self.viewport.zoom = 2.0;
                self.viewport.pan = (0.0, 0.0);
            }
            ACT_TOGGLE_EXIF => self.exif.open = !self.exif.open,
            ACT_TOGGLE_THEME => {
                ctx.theme = if ctx.theme.is_dark {
                    ZTheme::clean_light()
                } else {
                    ZTheme::obsidian_dark()
                };
            }
            ACT_TOGGLE_INSPECTOR => ctx.inspector_enabled = !ctx.inspector_enabled,
            _ => {}
        }
    }
}

impl ZApplication for ZViewMiniApp {
    fn on_init(&mut self, ctx: &mut UiContext) {
        if let Some(path) = self.initial_path.clone() {
            self.open_path(&path, ctx);
        }
    }

    fn update(&mut self, event: AppEvent, ctx: &mut UiContext) {
        match event {
            AppEvent::Click(id) => self.handle_action(id, ctx),
            AppEvent::DroppedFile(path) => self.open_path(&path, ctx),
            AppEvent::MouseWheel { delta_y, .. } => {
                if delta_y > 0.0 {
                    self.viewport.zoom = (self.viewport.zoom * 1.15).min(16.0);
                } else if delta_y < 0.0 {
                    self.viewport.zoom = (self.viewport.zoom * 0.87).max(0.05);
                }
            }
            AppEvent::MouseDrag { dx, dy } => {
                self.viewport.pan.0 += dx;
                self.viewport.pan.1 += dy;
            }
            AppEvent::DoubleClick { action: None, .. } => {
                if (self.viewport.zoom - 1.0).abs() < 0.05 {
                    self.handle_action(ACT_ZOOM_100, ctx);
                } else {
                    self.handle_action(ACT_ZOOM_FIT, ctx);
                }
            }
            AppEvent::KeyPress(key) => match key {
                KeyCode::ArrowRight | KeyCode::Space => self.step_folder(1, ctx),
                KeyCode::ArrowLeft | KeyCode::Backspace => self.step_folder(-1, ctx),
                KeyCode::KeyF => self.handle_action(ACT_ZOOM_FIT, ctx),
                KeyCode::KeyI => self.handle_action(ACT_TOGGLE_EXIF, ctx),
                KeyCode::KeyT => self.handle_action(ACT_TOGGLE_THEME, ctx),
                KeyCode::Equal => self.handle_action(ACT_ZOOM_IN, ctx),
                KeyCode::Minus => self.handle_action(ACT_ZOOM_OUT, ctx),
                _ => {}
            },
            _ => {}
        }
    }

    fn view(&self, ctx: &UiContext) -> Element {
        let t = &ctx.theme;
        col()
            .fill()
            .bg(t.bg_primary)
            .child(self.view_titlebar(ctx))
            .child(self.view_toolbar(ctx))
            .child(
                row()
                    .flex_1()
                    .w_full()
                    .child(self.view_viewport(ctx))
                    .when(self.exif.open, |r| r.child(self.view_exif_drawer(ctx))),
            )
            .child(self.view_statusbar(ctx))
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let smoke_test = args.iter().any(|a| a == "--smoke-test");
    let path_arg = args.iter().find(|a| !a.starts_with("--")).map(PathBuf::from);

    let mut app = ZViewMiniApp::new(path_arg.clone());

    if smoke_test {
        let mut ctx = UiContext::new(ZTheme::obsidian_dark());
        if let Some(ref p) = path_arg {
            app.open_path(p, &mut ctx);
        }
        app.exif.open = true;
        let (nodes, quads, texts, imgs) = run_headless_smoke_test(&app, &ctx, 1280.0, 800.0);
        println!(
            "zview_mini smoke-test OK: nodes={nodes}, quads={quads}, texts={texts}, images={imgs}, loaded={}",
            app.viewport.image_handle.is_some()
        );
        assert!(nodes > 10 && quads > 3 && texts > 3);
        return;
    }

    if let Err(e) = run("ZView Mini — ZeroUI Rust GPU", 1280, 800, app) {
        eprintln!("Failed to launch zview_mini: {e}");
        std::process::exit(1);
    }
}
