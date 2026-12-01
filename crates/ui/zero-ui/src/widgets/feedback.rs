use crate::widgets::buttons::z_button_secondary;
use zero_ui_core::{box_el, col, row, text, ActionId, Color, Element, ZTheme};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusTone {
    Neutral,
    Info,
    Success,
    Warning,
    Danger,
}

pub(crate) fn tone_colors(tone: StatusTone, theme: &ZTheme) -> (Color, Color, Color) {
    match tone {
        StatusTone::Neutral => (theme.bg_input, theme.border_default, theme.text_secondary),
        StatusTone::Info => (theme.selection_bg, theme.primary_accent, theme.primary_accent),
        StatusTone::Success => (
            theme.success.with_alpha(0.14),
            theme.success,
            theme.semantic_success_fg(),
        ),
        StatusTone::Warning => (
            theme.warning.with_alpha(0.14),
            theme.warning,
            theme.semantic_warning_fg(),
        ),
        StatusTone::Danger => (
            theme.danger.with_alpha(0.14),
            theme.danger,
            theme.semantic_danger_fg(),
        ),
    }
}

pub fn z_badge(label: &str, bg: Color, fg: Color) -> Element {
    box_el()
        .px(8.0)
        .py(3.0)
        .rounded(4.0)
        .bg(bg)
        .items_center()
        .justify_center()
        .child(text(label).font_size(11.0).bold().mono().color(fg))
}

pub fn z_status_pill(label: &str, tone: StatusTone, theme: &ZTheme) -> Element {
    let (bg, border, fg) = tone_colors(tone, theme);
    box_el()
        .px(8.0)
        .py(3.0)
        .rounded(10.0)
        .bg(bg)
        .border(1.0, border)
        .items_center()
        .justify_center()
        .child(text(label).font_size(11.0).bold().mono().color(fg))
}

pub fn z_alert(title: &str, message: &str, tone: StatusTone, theme: &ZTheme) -> Element {
    let (bg, border, fg) = tone_colors(tone, theme);
    row()
        .w_full()
        .p(10.0)
        .gap(10.0)
        .rounded(6.0)
        .bg(bg)
        .border(1.0, border)
        .items_start()
        .child(box_el().w(4.0).h(32.0).rounded(2.0).bg(fg))
        .child(
            col()
                .flex_1()
                .gap(2.0)
                .child(text(title).font_size(12.5).bold().color(theme.text_primary))
                .child(text(message).font_size(12.0).color(theme.text_secondary)),
        )
}

pub fn z_empty_state(
    title: &str,
    hint: &str,
    cta: Option<(&str, ActionId)>,
    theme: &ZTheme,
) -> Element {
    let mut wrap = col()
        .w_full()
        .p(24.0)
        .gap(8.0)
        .rounded(8.0)
        .bg(theme.bg_card)
        .border(1.0, theme.border_subtle)
        .items_center()
        .justify_center()
        .child(text(title).font_size(14.0).bold().color(theme.text_primary))
        .child(text(hint).font_size(12.0).color(theme.text_muted));

    if let Some((label, action)) = cta {
        wrap = wrap.child(z_button_secondary(label, action, theme));
    }

    wrap
}

pub fn z_skeleton_rows(count: usize, theme: &ZTheme) -> Element {
    let mut list = col().w_full().gap(6.0);
    for i in 0..count {
        let w_ratio = match i % 3 {
            0 => 180.0,
            1 => 240.0,
            _ => 150.0,
        };
        list = list.child(
            row()
                .w_full()
                .h(28.0)
                .px(10.0)
                .gap(10.0)
                .rounded(5.0)
                .bg(theme.bg_card)
                .border(1.0, theme.border_subtle)
                .items_center()
                .child(box_el().w(64.0).h(10.0).rounded(3.0).bg(theme.bg_hover))
                .child(box_el().w(w_ratio).h(10.0).rounded(3.0).bg(theme.bg_input))
                .child(box_el().flex_1().h(10.0).rounded(3.0).bg(theme.bg_input)),
        );
    }
    list
}
