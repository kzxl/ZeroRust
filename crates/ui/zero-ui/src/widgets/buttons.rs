use zero_ui_core::{box_el, row, text, A11yRole, ActionId, Color, CursorKind, Element, ZTheme};

fn darken(c: Color, factor: f32) -> Color {
    Color {
        r: (c.r * factor).clamp(0.0, 1.0),
        g: (c.g * factor).clamp(0.0, 1.0),
        b: (c.b * factor).clamp(0.0, 1.0),
        a: c.a,
    }
}

pub fn z_button_primary(label: &str, action: ActionId, theme: &ZTheme) -> Element {
    box_el()
        .h(28.0)
        .px(12.0)
        .rounded(6.0)
        .bg(theme.primary_accent)
        .hover_bg(darken(theme.primary_accent, 0.88))
        .active_bg(darken(theme.primary_accent, 0.76))
        .cursor(CursorKind::Pointer)
        .items_center()
        .justify_center()
        .a11y_role(A11yRole::Button)
        .a11y_label(label)
        .on_click(action)
        .child(
            text(label)
                .font_size(12.0)
                .bold()
                .color(theme.selection_fg),
        )
}

pub fn z_button_secondary(label: &str, action: ActionId, theme: &ZTheme) -> Element {
    box_el()
        .h(28.0)
        .px(12.0)
        .rounded(6.0)
        .bg(theme.bg_card)
        .hover_bg(theme.bg_hover)
        .active_bg(theme.bg_active)
        .cursor(CursorKind::Pointer)
        .border(1.0, theme.border_default)
        .items_center()
        .justify_center()
        .a11y_role(A11yRole::Button)
        .a11y_label(label)
        .on_click(action)
        .child(text(label).font_size(12.0).bold().color(theme.text_primary))
}

pub fn z_button_danger(label: &str, action: ActionId, theme: &ZTheme) -> Element {
    box_el()
        .h(28.0)
        .px(12.0)
        .rounded(6.0)
        .bg(theme.danger)
        .hover_bg(darken(theme.danger, 0.86))
        .active_bg(darken(theme.danger, 0.74))
        .cursor(CursorKind::Pointer)
        .items_center()
        .justify_center()
        .a11y_role(A11yRole::Button)
        .a11y_label(label)
        .on_click(action)
        .child(
            text(label)
                .font_size(12.0)
                .bold()
                .color(Color::hex(0xFFFFFF)),
        )
}

pub fn z_button_ghost(label: &str, action: ActionId, theme: &ZTheme) -> Element {
    box_el()
        .h(28.0)
        .px(10.0)
        .rounded(6.0)
        .bg(Color::TRANSPARENT)
        .hover_bg(theme.bg_hover)
        .active_bg(theme.bg_active)
        .cursor(CursorKind::Pointer)
        .border(1.0, Color::TRANSPARENT)
        .items_center()
        .justify_center()
        .a11y_role(A11yRole::Button)
        .a11y_label(label)
        .on_click(action)
        .child(text(label).font_size(12.0).color(theme.text_primary))
}

pub fn z_toggle_button(label: &str, active: bool, action: ActionId, theme: &ZTheme) -> Element {
    let (bg, border, fg) = if active {
        (theme.selection_bg, theme.primary_accent, theme.primary_accent)
    } else {
        (Color::TRANSPARENT, theme.border_subtle, theme.text_primary)
    };
    box_el()
        .h(28.0)
        .px(10.0)
        .rounded(6.0)
        .bg(bg)
        .hover_bg(theme.bg_hover)
        .active_bg(theme.bg_active)
        .cursor(CursorKind::Pointer)
        .border(1.0, border)
        .items_center()
        .justify_center()
        .a11y_role(A11yRole::Button)
        .a11y_label(label)
        .a11y_toggled(active)
        .on_click(action)
        .child(text(label).font_size(12.0).bold().color(fg))
}

pub fn z_icon_button(symbol: &str, active: bool, action: ActionId, theme: &ZTheme) -> Element {
    let (bg, border, fg) = if active {
        (theme.selection_bg, theme.primary_accent, theme.primary_accent)
    } else {
        (theme.bg_card, theme.border_subtle, theme.text_primary)
    };
    box_el()
        .w(28.0)
        .h(28.0)
        .rounded(6.0)
        .bg(bg)
        .hover_bg(theme.bg_hover)
        .active_bg(theme.bg_active)
        .cursor(CursorKind::Pointer)
        .border(1.0, border)
        .items_center()
        .justify_center()
        .a11y_role(A11yRole::Button)
        .a11y_label(symbol)
        .a11y_toggled(active)
        .on_click(action)
        .child(text(symbol).font_size(13.0).bold().mono().color(fg))
}

pub fn z_segmented_control(
    items: &[(&str, ActionId)],
    active_index: usize,
    theme: &ZTheme,
) -> Element {
    let mut wrap = row()
        .p(2.0)
        .gap(2.0)
        .rounded(6.0)
        .bg(theme.bg_input)
        .border(1.0, theme.border_subtle)
        .a11y_role(A11yRole::TabList)
        .items_center();

    for (idx, (label, action)) in items.iter().enumerate() {
        let active = idx == active_index;
        let (bg, fg) = if active {
            (theme.bg_card, theme.text_primary)
        } else {
            (Color::TRANSPARENT, theme.text_secondary)
        };
        let border = if active {
            theme.border_subtle
        } else {
            Color::TRANSPARENT
        };
        wrap = wrap.child(
            box_el()
                .h(24.0)
                .px(10.0)
                .rounded(4.0)
                .bg(bg)
                .hover_bg(theme.bg_hover)
                .active_bg(theme.bg_active)
                .cursor(CursorKind::Pointer)
                .border(1.0, border)
                .items_center()
                .justify_center()
                .a11y_role(A11yRole::Tab)
                .a11y_label(*label)
                .a11y_selected(active)
                .on_click(*action)
                .child(
                    text(*label)
                        .font_size(12.0)
                        .when(active, |t| t.bold())
                        .color(fg),
                ),
        );
    }
    wrap
}
