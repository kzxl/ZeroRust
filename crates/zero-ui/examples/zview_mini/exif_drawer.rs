use crate::{ZViewMiniApp, ACT_TOGGLE_EXIF};
use zero_ui::{col, row, spacer, text, z_button_ghost, z_divider_h, z_histogram_bars, Element, UiContext};

pub struct ExifDrawerState {
    pub open: bool,
}

impl Default for ExifDrawerState {
    fn default() -> Self {
        Self { open: true }
    }
}

impl ZViewMiniApp {
    pub(super) fn view_exif_drawer(&self, ctx: &UiContext) -> Element {
        let t = &ctx.theme;
        let mut panel = col()
            .w(310.0)
            .h_full()
            .p(16.0)
            .gap(10.0)
            .bg(t.bg_card)
            .border(1.0, t.border_default)
            .child(
                row()
                    .w_full()
                    .items_center()
                    .child(
                        text("METADATA & HISTOGRAM")
                            .font_size(11.0)
                            .bold()
                            .color(t.primary_accent),
                    )
                    .child(spacer())
                    .child(z_button_ghost("Close", ACT_TOGGLE_EXIF, t)),
            )
            .child(z_divider_h(t));

        if let Some(ref hist) = self.viewport.histogram {
            panel = panel
                .child(z_histogram_bars(&hist.luminance_bins, 84.0, t))
                .child(
                    row()
                        .w_full()
                        .justify_between()
                        .child(
                            text(format!("Luma: {:.1}", hist.average_luminance))
                                .font_size(11.0)
                                .mono()
                                .color(t.text_secondary),
                        )
                        .child(
                            text(format!("Shd: {:.1}%", hist.shadow_clip_percent))
                                .font_size(11.0)
                                .mono()
                                .color(t.text_secondary),
                        )
                        .child(
                            text(format!("Hi: {:.1}%", hist.highlight_clip_percent))
                                .font_size(11.0)
                                .mono()
                                .color(t.text_secondary),
                        ),
                )
                .child(z_divider_h(t));
        }

        if let Some(ref m) = self.viewport.metadata {
            panel = panel
                .child(kv_row("File", &m.file_name, t))
                .child(kv_row(
                    "Resolution",
                    &format!("{} x {}", m.pixel_width, m.pixel_height),
                    t,
                ))
                .child(kv_row("Aspect", &m.aspect_ratio, t))
                .child(kv_row("Size", &m.file_size_formatted, t))
                .child(kv_row("Decoder", &m.decode_engine_info, t))
                .child(kv_row(
                    "Latency",
                    &format!("{:.2} ms", m.decode_latency_ms),
                    t,
                ));
            if m.has_exif {
                panel = panel
                    .child(z_divider_h(t))
                    .child(kv_row("Camera", &m.camera_model, t))
                    .child(kv_row("Lens", &m.lens_model, t))
                    .child(kv_row("ISO", &m.iso, t))
                    .child(kv_row("Aperture", &m.f_number, t))
                    .child(kv_row("Shutter", &m.exposure_time, t));
            }
        } else {
            panel = panel.child(
                text("No image loaded. Open a file to inspect EXIF & histogram.")
                    .font_size(12.0)
                    .color(t.text_muted),
            );
        }

        panel
    }
}

fn kv_row(label: &str, value: &str, t: &zero_ui::ZTheme) -> Element {
    let display = if value.is_empty() { "-" } else { value };
    row()
        .w_full()
        .justify_between()
        .gap(8.0)
        .child(text(label).font_size(11.0).color(t.text_muted))
        .child(
            text(display)
                .font_size(11.0)
                .mono()
                .bold()
                .color(t.text_primary),
        )
}
