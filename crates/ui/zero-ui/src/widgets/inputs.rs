use zero_ui_core::{
    box_el, col, row, spacer, text, text_static, A11yRole, ActionId, Color, CursorKind, Element,
    Rect, ZTheme,
};

pub use super::text_input::{z_text_input, z_text_input_state, TextInputState};

pub fn z_checkbox(label: &str, checked: bool, action: ActionId, theme: &ZTheme) -> Element {
    let (box_bg, box_border) = if checked {
        (theme.primary_accent, theme.primary_accent)
    } else {
        (theme.bg_input, theme.border_default)
    };
    let check_glyph = if checked { "v" } else { "" };

    row()
        .h(26.0)
        .gap(8.0)
        .px(4.0)
        .rounded(5.0)
        .hover_bg(theme.bg_hover)
        .active_bg(theme.bg_active)
        .cursor(CursorKind::Pointer)
        .items_center()
        .a11y_role(A11yRole::CheckBox)
        .a11y_label(label)
        .a11y_toggled(checked)
        .on_click(action)
        .child(
            box_el()
                .w(16.0)
                .h(16.0)
                .rounded(4.0)
                .bg(box_bg)
                .border(1.0, box_border)
                .items_center()
                .justify_center()
                .child(
                    text(check_glyph)
                        .font_size(11.0)
                        .bold()
                        .mono()
                        .color(Color::hex(0xFFFFFF)),
                ),
        )
        .child(text(label).font_size(12.5).color(theme.text_primary))
}

pub fn z_switch(label: &str, checked: bool, action: ActionId, theme: &ZTheme) -> Element {
    let track_bg = if checked {
        theme.primary_accent
    } else {
        theme.bg_active
    };
    let mut track = row()
        .w(34.0)
        .h(18.0)
        .px(2.0)
        .rounded(9.0)
        .bg(track_bg)
        .items_center();

    let knob = box_el().w(14.0).h(14.0).rounded(7.0).bg(Color::hex(0xFFFFFF));
    if checked {
        track = track.child(spacer()).child(knob);
    } else {
        track = track.child(knob).child(spacer());
    }

    row()
        .h(26.0)
        .gap(8.0)
        .px(4.0)
        .rounded(5.0)
        .hover_bg(theme.bg_hover)
        .active_bg(theme.bg_active)
        .cursor(CursorKind::Pointer)
        .items_center()
        .a11y_role(A11yRole::Switch)
        .a11y_label(label)
        .a11y_toggled(checked)
        .on_click(action)
        .child(track)
        .child(text(label).font_size(12.5).color(theme.text_primary))
}

pub fn z_radio_group(
    options: &[(&str, ActionId)],
    selected_index: usize,
    theme: &ZTheme,
) -> Element {
    let mut list = col().gap(4.0);
    for (idx, (label, action)) in options.iter().enumerate() {
        let selected = idx == selected_index;
        let outer_border = if selected {
            theme.primary_accent
        } else {
            theme.border_default
        };
        let mut ring = box_el()
            .w(16.0)
            .h(16.0)
            .rounded(8.0)
            .bg(theme.bg_input)
            .border(1.0, outer_border)
            .items_center()
            .justify_center();
        if selected {
            ring = ring.child(box_el().w(8.0).h(8.0).rounded(4.0).bg(theme.primary_accent));
        }

        list = list.child(
            row()
                .h(24.0)
                .gap(8.0)
                .px(4.0)
                .rounded(5.0)
                .hover_bg(theme.bg_hover)
                .active_bg(theme.bg_active)
                .cursor(CursorKind::Pointer)
                .items_center()
                .a11y_role(A11yRole::RadioButton)
                .a11y_label(*label)
                .a11y_selected(selected)
                .on_click(*action)
                .child(ring)
                .child(text(*label).font_size(12.5).color(theme.text_primary)),
        );
    }
    list
}

#[inline]
pub fn slider_value_from_pointer(x: f32, rect: Rect, min: f32, max: f32) -> f32 {
    let w = rect.w.max(1.0);
    let ratio = ((x - rect.x) / w).clamp(0.0, 1.0);
    let lo = min.min(max);
    let hi = min.max(max);
    (min + (max - min) * ratio).clamp(lo, hi)
}

pub fn z_slider(
    label: &str,
    value: f32,
    min: f32,
    max: f32,
    dec_action: ActionId,
    inc_action: ActionId,
    theme: &ZTheme,
) -> Element {
    build_slider(label, value, min, max, None, dec_action, inc_action, theme)
}

#[allow(clippy::too_many_arguments)]
pub fn z_slider_draggable(
    label: &str,
    value: f32,
    min: f32,
    max: f32,
    track_action: ActionId,
    dec_action: ActionId,
    inc_action: ActionId,
    theme: &ZTheme,
) -> Element {
    build_slider(
        label,
        value,
        min,
        max,
        Some(track_action),
        dec_action,
        inc_action,
        theme,
    )
}

#[allow(clippy::too_many_arguments)]
fn build_slider(
    label: &str,
    value: f32,
    min: f32,
    max: f32,
    track_action: Option<ActionId>,
    dec_action: ActionId,
    inc_action: ActionId,
    theme: &ZTheme,
) -> Element {
    let span = (max - min).abs().max(0.0001);
    let ratio = ((value - min) / span).clamp(0.0, 1.0);
    let track_w = 140.0;
    let fill_w = (track_w * ratio).max(4.0);
    let thumb_left = ((track_w - 14.0) * ratio).clamp(0.0, track_w - 14.0);

    let bar = row()
        .w(track_w)
        .h(8.0)
        .rounded(4.0)
        .bg(theme.bg_input)
        .border(1.0, theme.border_subtle)
        .clip()
        .items_center()
        .child(box_el().w(fill_w).h(8.0).bg(theme.primary_accent));

    let mut track = box_el()
        .w(track_w)
        .h(18.0)
        .items_center()
        .justify_center()
        .child(bar);

    if let Some(act) = track_action {
        track = track
            .on_drag(act)
            .on_click(act)
            .cursor(CursorKind::Pointer)
            .child(
                box_el()
                    .absolute()
                    .top(2.0)
                    .left(thumb_left)
                    .w(14.0)
                    .h(14.0)
                    .rounded(7.0)
                    .bg(theme.bg_card)
                    .border(2.0, theme.primary_accent),
            );
    }

    col()
        .gap(5.0)
        .a11y_role(A11yRole::Slider)
        .a11y_label(label)
        .a11y_numeric(value as f64)
        .child(
            row()
                .w_full()
                .justify_between()
                .items_center()
                .child(text(label).font_size(12.0).color(theme.text_secondary))
                .child(
                    text(format!("{value:.0}"))
                        .font_size(12.0)
                        .bold()
                        .mono()
                        .color(theme.text_primary),
                ),
        )
        .child(
            row()
                .gap(6.0)
                .items_center()
                .child(
                    box_el()
                        .w(24.0)
                        .h(24.0)
                        .rounded(5.0)
                        .bg(theme.bg_card)
                        .hover_bg(theme.bg_hover)
                        .active_bg(theme.bg_active)
                        .cursor(CursorKind::Pointer)
                        .border(1.0, theme.border_subtle)
                        .items_center()
                        .justify_center()
                        .on_click(dec_action)
                        .child(text_static("-").font_size(12.0).bold().mono().color(theme.text_primary)),
                )
                .child(track)
                .child(
                    box_el()
                        .w(24.0)
                        .h(24.0)
                        .rounded(5.0)
                        .bg(theme.bg_card)
                        .hover_bg(theme.bg_hover)
                        .active_bg(theme.bg_active)
                        .cursor(CursorKind::Pointer)
                        .border(1.0, theme.border_subtle)
                        .items_center()
                        .justify_center()
                        .on_click(inc_action)
                        .child(text_static("+").font_size(12.0).bold().mono().color(theme.text_primary)),
                ),
        )
}

pub fn z_select(
    label: &str,
    current: &str,
    expanded: bool,
    toggle_action: ActionId,
    options: &[(&str, ActionId)],
    theme: &ZTheme,
) -> Element {
    let mut wrap = col().gap(4.0);
    if !label.is_empty() {
        wrap = wrap.child(text(label).font_size(11.5).color(theme.text_secondary));
    }

    wrap = wrap.child(
        row()
            .h(30.0)
            .px(10.0)
            .rounded(6.0)
            .bg(theme.bg_input)
            .hover_bg(theme.bg_hover)
            .active_bg(theme.bg_active)
            .cursor(CursorKind::Pointer)
            .border(
                1.0,
                if expanded {
                    theme.primary_accent
                } else {
                    theme.border_default
                },
            )
            .justify_between()
            .items_center()
            .a11y_role(A11yRole::ComboBox)
            .a11y_label(if label.is_empty() { current } else { label })
            .a11y_value(current)
            .on_click(toggle_action)
            .child(text(current).font_size(12.5).color(theme.text_primary))
            .child(
                text_static(if expanded { "^" } else { "v" })
                    .font_size(11.0)
                    .mono()
                    .color(theme.text_muted),
            ),
    );

    if expanded {
        let popup_top = if label.is_empty() { 34.0 } else { 52.0 };
        let mut menu = col()
            .absolute()
            .top(popup_top)
            .left(0.0)
            .w_full()
            .p(4.0)
            .gap(2.0)
            .rounded(6.0)
            .bg(theme.bg_card)
            .border(1.0, theme.border_default)
            .z_index(40);

        for (opt, action) in options {
            let selected = *opt == current;
            menu = menu.child(
                row()
                    .h(26.0)
                    .px(8.0)
                    .rounded(4.0)
                    .bg(if selected {
                        theme.selection_bg
                    } else {
                        Color::TRANSPARENT
                    })
                    .hover_bg(theme.bg_hover)
                    .items_center()
                    .a11y_role(A11yRole::ListItem)
                    .a11y_label(*opt)
                    .a11y_selected(selected)
                    .on_click(*action)
                    .child(
                        text(*opt)
                            .font_size(12.0)
                            .when(selected, |t| t.bold().color(theme.primary_accent))
                            .when(!selected, |t| t.color(theme.text_primary)),
                    ),
            );
        }
        wrap = wrap.child(menu);
    }

    wrap
}
