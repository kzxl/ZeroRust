use zero_ui_core::{box_el, row, text, ActionId, Color, Element, ZTheme};

pub fn z_button_primary(label: &str, action: ActionId, theme: &ZTheme) -> Element {
    let hover = Color {
        r: (theme.primary_accent.r * 0.88).clamp(0.0, 1.0),
        g: (theme.primary_accent.g * 0.88).clamp(0.0, 1.0),
        b: (theme.primary_accent.b * 0.88).clamp(0.0, 1.0),
        a: 1.0,
    };
    box_el()
        .h(28.0)
        .px(12.0)
        .rounded(6.0)
        .bg(theme.primary_accent)
        .hover_bg(hover)
        .items_center()
        .justify_center()
        .on_click(action)
        .child(
            text(label)
                .font_size(12.0)
                .bold()
                .color(theme.selection_fg),
        )
}

pub fn z_button_ghost(label: &str, action: ActionId, theme: &ZTheme) -> Element {
    box_el()
        .h(28.0)
        .px(10.0)
        .rounded(6.0)
        .bg(Color::TRANSPARENT)
        .hover_bg(theme.bg_hover)
        .border(1.0, Color::TRANSPARENT)
        .items_center()
        .justify_center()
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
        .border(1.0, border)
        .items_center()
        .justify_center()
        .on_click(action)
        .child(text(label).font_size(12.0).bold().color(fg))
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

pub fn z_divider_v(theme: &ZTheme) -> Element {
    box_el().w(1.0).h(18.0).bg(theme.border_subtle)
}

pub fn z_divider_h(theme: &ZTheme) -> Element {
    box_el().w_full().h(1.0).bg(theme.border_subtle)
}

/// 48-bar GPU histogram scope widget built purely from `row()` + `box_el()`.
pub fn z_histogram_bars(luma_bins: &[i32; 256], height: f32, theme: &ZTheme) -> Element {
    const BARS: usize = 48;
    let group_size = 256 / BARS;
    let mut sampled = [0i32; BARS];
    let mut peak = 1i32;

    for (i, bar) in sampled.iter_mut().enumerate() {
        let start = i * group_size;
        let end = ((i + 1) * group_size).min(256);
        let sum: i32 = luma_bins[start..end].iter().sum();
        *bar = sum;
        if sum > peak {
            peak = sum;
        }
    }

    let mut r = row()
        .w_full()
        .h(height)
        .p(6.0)
        .gap(2.0)
        .rounded(6.0)
        .bg(theme.bg_input)
        .border(1.0, theme.border_subtle)
        .items_end();

    let inner_h = (height - 12.0).max(10.0);
    for val in sampled {
        let ratio = (val as f32 / peak as f32).clamp(0.05, 1.0);
        let bar_h = (inner_h * ratio).max(2.0);
        r = r.child(
            box_el()
                .flex_1()
                .h(bar_h)
                .rounded(1.5)
                .bg(theme.primary_accent),
        );
    }
    r
}
