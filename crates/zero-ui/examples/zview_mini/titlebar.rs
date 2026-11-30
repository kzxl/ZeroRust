use crate::{ZViewMiniApp, ACT_TOGGLE_INSPECTOR, ACT_TOGGLE_THEME};
use zero_ui::{row, spacer, text, z_badge, z_button_ghost, z_toggle_button, Element, UiContext};

impl ZViewMiniApp {
    pub(super) fn view_titlebar(&self, ctx: &UiContext) -> Element {
        let t = &ctx.theme;
        let title = self
            .viewport
            .metadata
            .as_ref()
            .map(|m| {
                if self.viewport.folder_files.is_empty() {
                    format!("{} — ZView Rust", m.file_name)
                } else {
                    format!(
                        "{} ({}/{}) — ZView Rust",
                        m.file_name,
                        self.viewport.folder_index + 1,
                        self.viewport.folder_files.len()
                    )
                }
            })
            .unwrap_or_else(|| "ZView Mini — Pure Rust GPU Workstation".to_string());

        row()
            .w_full()
            .h(38.0)
            .px(12.0)
            .gap(8.0)
            .items_center()
            .bg(t.bg_card)
            .border(1.0, t.border_subtle)
            .child(z_badge("ZEROUI RUST", t.primary_accent, t.selection_fg))
            .child(text(title).font_size(12.0).bold().color(t.text_primary))
            .child(spacer())
            .child(z_toggle_button(
                "F12 Inspector",
                ctx.inspector_enabled,
                ACT_TOGGLE_INSPECTOR,
                t,
            ))
            .child(z_button_ghost(
                if t.is_dark { "Light" } else { "Dark" },
                ACT_TOGGLE_THEME,
                t,
            ))
    }
}
