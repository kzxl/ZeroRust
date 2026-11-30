use crate::{ZViewMiniApp, ACT_OPEN_FILE};
use std::path::{Path, PathBuf};
use zero_image::{
    decode_file, scan_directory, HistogramData, ImageMetadata, SortBy, SortDirection,
};
use zero_ui::{
    box_el, col, image_el, text, z_button_primary, Element, ImageHandle, UiContext,
};

pub struct ViewportState {
    pub image_handle: Option<ImageHandle>,
    pub image_size: (u32, u32),
    pub metadata: Option<ImageMetadata>,
    pub histogram: Option<HistogramData>,
    pub error_msg: Option<String>,
    pub zoom: f32,
    pub pan: (f32, f32),
    pub folder_files: Vec<PathBuf>,
    pub folder_index: usize,
}

impl Default for ViewportState {
    fn default() -> Self {
        Self {
            image_handle: None,
            image_size: (0, 0),
            metadata: None,
            histogram: None,
            error_msg: None,
            zoom: 1.0,
            pan: (0.0, 0.0),
            folder_files: Vec::new(),
            folder_index: 0,
        }
    }
}

impl ZViewMiniApp {
    pub(super) fn open_path(&mut self, path: &Path, ctx: &mut UiContext) {
        if let Some(parent) = path.parent() {
            let entries = scan_directory(parent, SortBy::Name, SortDirection::Ascending);
            self.viewport.folder_files = entries.into_iter().map(|e| PathBuf::from(e.file_path)).collect();
            self.viewport.folder_index = self
                .viewport
                .folder_files
                .iter()
                .position(|p| p == path)
                .unwrap_or(0);
        }
        self.load_single_file(path, ctx);
    }

    pub(super) fn step_folder(&mut self, delta: isize, ctx: &mut UiContext) {
        let len = self.viewport.folder_files.len();
        if len <= 1 {
            return;
        }
        let next = ((self.viewport.folder_index as isize + delta).rem_euclid(len as isize)) as usize;
        self.viewport.folder_index = next;
        let path = self.viewport.folder_files[next].clone();
        self.load_single_file(&path, ctx);
    }

    fn load_single_file(&mut self, path: &Path, ctx: &mut UiContext) {
        if let Some(old) = self.viewport.image_handle.take() {
            ctx.remove_image(old);
        }
        self.viewport.error_msg = None;
        self.viewport.zoom = 1.0;
        self.viewport.pan = (0.0, 0.0);

        match decode_file(path, true, true) {
            Ok(decoded) => {
                let handle = ctx.upload_image(&decoded.buffer);
                self.viewport.image_size = (decoded.buffer.width, decoded.buffer.height);
                self.viewport.image_handle = Some(handle);
                ctx.set_title(format!("{} — ZView Rust", decoded.metadata.file_name));
                self.viewport.metadata = Some(decoded.metadata);
                self.viewport.histogram = decoded.histogram;
            }
            Err(e) => {
                self.viewport.error_msg = Some(e.to_string());
                self.viewport.metadata = None;
                self.viewport.histogram = None;
            }
        }
    }

    pub(super) fn view_viewport(&self, ctx: &UiContext) -> Element {
        let t = &ctx.theme;
        if let Some(handle) = self.viewport.image_handle {
            return box_el()
                .flex_1()
                .h_full()
                .clip()
                .bg(t.bg_primary)
                .child(
                    image_el(handle, self.viewport.image_size.0, self.viewport.image_size.1)
                        .fill()
                        .zoom_pan(
                            self.viewport.zoom,
                            self.viewport.pan.0,
                            self.viewport.pan.1,
                        ),
                );
        }

        if let Some(ref err) = self.viewport.error_msg {
            return box_el()
                .flex_1()
                .h_full()
                .items_center()
                .justify_center()
                .child(
                    col()
                        .w(420.0)
                        .p(24.0)
                        .gap(12.0)
                        .rounded(10.0)
                        .bg(t.bg_card)
                        .border(1.0, t.danger)
                        .items_center()
                        .child(text("Unable to decode image").font_size(15.0).bold().color(t.danger))
                        .child(text(err.clone()).font_size(12.0).color(t.text_secondary))
                        .child(z_button_primary("Open Another Image", ACT_OPEN_FILE, t)),
                );
        }

        box_el()
            .flex_1()
            .h_full()
            .items_center()
            .justify_center()
            .child(
                col()
                    .w(460.0)
                    .p(28.0)
                    .gap(12.0)
                    .rounded(12.0)
                    .bg(t.bg_card)
                    .border(1.0, t.border_default)
                    .items_center()
                    .child(
                        text("ZView Mini — ZeroUI Pure Rust")
                            .font_size(16.0)
                            .bold()
                            .color(t.text_primary),
                    )
                    .child(
                        text("Drag & drop an image or click Open Image (36+ formats via zero-image)")
                            .font_size(12.0)
                            .color(t.text_secondary),
                    )
                    .child(z_button_primary("Open Image", ACT_OPEN_FILE, t)),
            )
    }
}
