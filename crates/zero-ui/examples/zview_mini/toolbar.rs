use crate::{
    ZViewMiniApp, ACT_NEXT_IMG, ACT_OPEN_FILE, ACT_PREV_IMG, ACT_TOGGLE_EXIF, ACT_ZOOM_100,
    ACT_ZOOM_FIT, ACT_ZOOM_IN, ACT_ZOOM_OUT,
};
use zero_ui::{
    row, spacer, z_badge, z_button_ghost, z_button_primary, z_divider_v, z_toggle_button, Element,
    UiContext,
};

impl ZViewMiniApp {
    pub(super) fn view_toolbar(&self, ctx: &UiContext) -> Element {
        let t = &ctx.theme;
        let zoom_str = format!("{:.0}%", self.viewport.zoom * 100.0);

        row()
            .w_full()
            .h(42.0)
            .px(10.0)
            .gap(6.0)
            .items_center()
            .bg(t.bg_card)
            .border(1.0, t.border_subtle)
            .child(z_button_primary("Open Image", ACT_OPEN_FILE, t))
            .child(z_divider_v(t))
            .child(z_button_ghost("Prev", ACT_PREV_IMG, t))
            .child(z_button_ghost("Next", ACT_NEXT_IMG, t))
            .child(z_divider_v(t))
            .child(z_button_ghost("Fit", ACT_ZOOM_FIT, t))
            .child(z_button_ghost("1:1", ACT_ZOOM_100, t))
            .child(z_button_ghost("-", ACT_ZOOM_OUT, t))
            .child(z_button_ghost("+", ACT_ZOOM_IN, t))
            .child(spacer())
            .child(z_badge(&zoom_str, t.bg_input, t.primary_accent))
            .child(z_divider_v(t))
            .child(z_toggle_button(
                "EXIF & Scope (I)",
                self.exif.open,
                ACT_TOGGLE_EXIF,
                t,
            ))
    }
}
