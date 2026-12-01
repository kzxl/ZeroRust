use crate::widgets::buttons::z_button_secondary;
use crate::widgets::icons::{z_icon, ZIcon};
use zero_ui_core::{
    box_el, clamp_overlay_pos, col, row, text, A11yRole, ActionId, Color, CursorKind, Element,
    ZTheme,
};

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

/// Actionable error-state container (4-State Matrix) with cause message and optional Retry CTA.
pub fn z_error_state(
    title: &str,
    cause: &str,
    retry: Option<(&str, ActionId)>,
    theme: &ZTheme,
) -> Element {
    let mut wrap = col()
        .w_full()
        .p(20.0)
        .gap(8.0)
        .rounded(8.0)
        .bg(theme.bg_card)
        .border(1.0, theme.danger)
        .items_center()
        .justify_center()
        .a11y_role(A11yRole::Group)
        .a11y_label(title)
        .child(
            row()
                .gap(6.0)
                .items_center()
                .child(z_icon(ZIcon::AlertTriangle, 14.0, theme.semantic_danger_fg()))
                .child(
                    text(title)
                        .font_size(13.5)
                        .bold()
                        .color(theme.semantic_danger_fg()),
                ),
        )
        .child(
            text(cause)
                .font_size(12.0)
                .color(theme.text_secondary)
                .text_center(),
        );

    if let Some((label, action)) = retry {
        wrap = wrap.child(z_button_secondary(label, action, theme));
    }

    wrap
}

/// Floating elevated toast notification rendered at `z_index(90)`.
pub fn z_toast(
    title: &str,
    message: &str,
    tone: StatusTone,
    dismiss_action: Option<ActionId>,
    theme: &ZTheme,
) -> Element {
    let (_, border, fg) = tone_colors(tone, theme);
    let mut card = row()
        .w(320.0)
        .p(10.0)
        .gap(10.0)
        .rounded(8.0)
        .bg(theme.bg_card)
        .border(1.0, border)
        .elevation_overlay(theme.is_dark)
        .z_index(90)
        .items_start()
        .child(box_el().w(3.0).h(30.0).rounded(1.5).bg(fg))
        .child(
            col()
                .flex_1()
                .gap(2.0)
                .child(text(title).font_size(12.5).bold().color(theme.text_primary))
                .child(text(message).font_size(11.5).color(theme.text_secondary)),
        );

    if let Some(act) = dismiss_action {
        card = card.child(
            box_el()
                .w(20.0)
                .h(20.0)
                .rounded(4.0)
                .hover_bg(theme.bg_hover)
                .active_bg(theme.bg_active)
                .cursor(CursorKind::Pointer)
                .items_center()
                .justify_center()
                .a11y_role(A11yRole::Button)
                .a11y_label("Dismiss")
                .on_click(act)
                .child(z_icon(ZIcon::Close, 10.0, theme.text_muted)),
        );
    }

    card
}

/// Viewport-clamped floating tooltip rendered at `z_index(80)`.
pub fn z_tooltip(
    label: &str,
    anchor_x: f32,
    anchor_y: f32,
    viewport: (f32, f32),
    theme: &ZTheme,
) -> Element {
    let est_w = (label.chars().count() as f32 * 6.8 + 16.0).clamp(48.0, 280.0);
    let est_h = 26.0;
    let (cx, cy) = clamp_overlay_pos(anchor_x, anchor_y + 18.0, est_w, est_h, viewport.0, viewport.1);

    box_el()
        .absolute()
        .left(cx)
        .top(cy)
        .max_w(280.0)
        .px(8.0)
        .py(4.0)
        .rounded(5.0)
        .bg(theme.bg_card)
        .border(1.0, theme.border_default)
        .elevation_overlay(theme.is_dark)
        .z_index(80)
        .child(
            text(label)
                .font_size(11.5)
                .color(theme.text_primary)
                .truncate(),
        )
}
