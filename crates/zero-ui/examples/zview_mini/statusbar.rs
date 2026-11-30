use crate::ZViewMiniApp;
use zero_ui::{row, spacer, text, z_badge, Element, UiContext};

impl ZViewMiniApp {
    pub(super) fn view_statusbar(&self, ctx: &UiContext) -> Element {
        let t = &ctx.theme;
        let left = match &self.viewport.metadata {
            Some(m) => format!(
                "{} x {} ({})  ·  {}  ·  {:.2} ms",
                m.pixel_width,
                m.pixel_height,
                m.aspect_ratio,
                m.file_size_formatted,
                m.decode_latency_ms
            ),
            None => "Ready — Drop any image file".to_string(),
        };

        let telemetry = format!(
            "Nodes: {} (Culled: {})  ·  {:.0} FPS",
            ctx.node_count, ctx.culled_count, ctx.fps
        );

        row()
            .w_full()
            .h(26.0)
            .px(12.0)
            .gap(10.0)
            .items_center()
            .bg(t.bg_card)
            .border(1.0, t.border_subtle)
            .child(text(left).font_size(11.0).mono().color(t.text_secondary))
            .child(spacer())
            .child(text(telemetry).font_size(11.0).mono().color(t.text_muted))
            .child(z_badge("wgpu SDF", t.bg_input, t.primary_accent))
    }
}
