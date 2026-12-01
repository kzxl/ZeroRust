use zero_ui_core::{
    box_el, col, row, spacer, text, text_static, A11yRole, ActionId, Color, CursorKind, Element,
    Rect, ZTheme,
};

pub fn z_divider_v(theme: &ZTheme) -> Element {
    box_el().w(1.0).h(18.0).bg(theme.border_subtle)
}

pub fn z_divider_h(theme: &ZTheme) -> Element {
    box_el().w_full().h(1.0).bg(theme.border_subtle)
}

pub fn z_card(title: Option<&str>, subtitle: Option<&str>, theme: &ZTheme) -> Element {
    let mut card = col()
        .p(12.0)
        .gap(8.0)
        .rounded(8.0)
        .bg(theme.bg_card)
        .border(1.0, theme.border_subtle);

    if title.is_some() || subtitle.is_some() {
        let mut header = col().gap(2.0);
        if let Some(t) = title {
            header = header.child(text(t).font_size(13.0).bold().color(theme.text_primary));
        }
        if let Some(s) = subtitle {
            header = header.child(text(s).font_size(11.5).color(theme.text_muted));
        }
        card = card.child(header).child(z_divider_h(theme));
    }

    card
}

pub fn z_tabs(tabs: &[(&str, ActionId)], active_index: usize, theme: &ZTheme) -> Element {
    let mut bar = row()
        .w_full()
        .h(34.0)
        .px(8.0)
        .gap(4.0)
        .bg(theme.bg_card)
        .border_bottom(1.0, theme.border_subtle)
        .a11y_role(A11yRole::TabList)
        .items_center();

    for (idx, (label, action)) in tabs.iter().enumerate() {
        let active = idx == active_index;
        bar = bar.child(
            col()
                .h(32.0)
                .px(10.0)
                .justify_between()
                .items_center()
                .hover_bg(theme.bg_hover)
                .a11y_role(A11yRole::Tab)
                .a11y_label(*label)
                .a11y_selected(active)
                .on_click(*action)
                .child(box_el().h(2.0))
                .child(
                    text(*label)
                        .font_size(12.5)
                        .when(active, |t| t.bold().color(theme.primary_accent))
                        .when(!active, |t| t.color(theme.text_secondary)),
                )
                .child(
                    box_el().w_full().h(2.0).bg(if active {
                        theme.primary_accent
                    } else {
                        Color::TRANSPARENT
                    }),
                ),
        );
    }

    bar
}

pub fn z_sidebar_item(
    label: &str,
    count: Option<usize>,
    active: bool,
    action: ActionId,
    theme: &ZTheme,
) -> Element {
    let (bg, border, fg) = if active {
        (theme.selection_bg, theme.primary_accent, theme.primary_accent)
    } else {
        (Color::TRANSPARENT, Color::TRANSPARENT, theme.text_primary)
    };

    let mut item = row()
        .w_full()
        .h(30.0)
        .px(10.0)
        .gap(8.0)
        .rounded(6.0)
        .bg(bg)
        .hover_bg(theme.bg_hover)
        .border(1.0, border)
        .items_center()
        .a11y_role(A11yRole::ListItem)
        .a11y_label(label)
        .a11y_selected(active)
        .on_click(action)
        .child(
            box_el().w(6.0).h(6.0).rounded(3.0).bg(if active {
                theme.primary_accent
            } else {
                theme.text_muted
            }),
        )
        .child(
            text(label)
                .font_size(12.5)
                .when(active, |t| t.bold())
                .color(fg),
        )
        .child(spacer());

    if let Some(n) = count {
        item = item.child(
            text(n.to_string())
                .font_size(11.0)
                .mono()
                .color(theme.text_muted),
        );
    }

    item
}

pub fn z_breadcrumb(segments: &[(&str, Option<ActionId>)], theme: &ZTheme) -> Element {
    let mut bar = row().gap(6.0).items_center();
    let total = segments.len();
    for (idx, (label, action)) in segments.iter().enumerate() {
        let is_last = idx + 1 == total;
        let mut node = text(*label)
            .font_size(12.0)
            .when(is_last, |t| t.bold().color(theme.text_primary))
            .when(!is_last, |t| t.color(theme.text_secondary));
        if let Some(act) = action {
            node = node.on_click(*act);
        }
        bar = bar.child(node);
        if !is_last {
            bar = bar.child(text_static("/").font_size(11.5).mono().color(theme.text_muted));
        }
    }
    bar
}

#[inline]
pub fn scroll_offset_from_pointer(
    y: f32,
    track_rect: Rect,
    viewport_h: f32,
    content_h: f32,
) -> f32 {
    let vh = viewport_h.max(32.0);
    let ch = content_h.max(vh);
    let max_scroll = (ch - vh).max(0.0);
    if max_scroll <= 0.5 || track_rect.h <= 1.0 {
        return 0.0;
    }
    let ratio = ((y - track_rect.y) / track_rect.h).clamp(0.0, 1.0);
    (max_scroll * ratio).clamp(0.0, max_scroll)
}

/// Clipped scrollable viewport with proportional scrollbar thumb indicator.
pub fn z_scroll_view(
    viewport_height: f32,
    content_height: f32,
    scroll_y: f32,
    content: Element,
    theme: &ZTheme,
) -> Element {
    build_scroll_view(viewport_height, content_height, scroll_y, None, content, theme)
}

/// Clipped scrollable viewport with interactive draggable scrollbar track.
pub fn z_scroll_view_interactive(
    viewport_height: f32,
    content_height: f32,
    scroll_y: f32,
    track_action: ActionId,
    content: Element,
    theme: &ZTheme,
) -> Element {
    build_scroll_view(
        viewport_height,
        content_height,
        scroll_y,
        Some(track_action),
        content,
        theme,
    )
}

fn build_scroll_view(
    viewport_height: f32,
    content_height: f32,
    scroll_y: f32,
    track_action: Option<ActionId>,
    content: Element,
    theme: &ZTheme,
) -> Element {
    let vh = viewport_height.max(32.0);
    let ch = content_height.max(vh);
    let max_scroll = (ch - vh).max(0.0);
    let clamped_scroll = scroll_y.clamp(0.0, max_scroll);
    let has_overflow = max_scroll > 0.5;

    let thumb_ratio = (vh / ch).clamp(0.08, 1.0);
    let thumb_h = (vh * thumb_ratio).max(18.0);
    let track_rem = (vh - thumb_h).max(0.0);
    let offset_ratio = if max_scroll > 0.0 {
        clamped_scroll / max_scroll
    } else {
        0.0
    };
    let thumb_top = track_rem * offset_ratio;

    let mut track = col()
        .w(8.0)
        .h(vh)
        .p(1.0)
        .rounded(4.0)
        .bg(theme.bg_input);
    if let Some(act) = track_action {
        track = track
            .on_drag(act)
            .on_click(act)
            .cursor(CursorKind::Pointer);
    }
    if has_overflow {
        if thumb_top > 0.5 {
            track = track.child(box_el().w(6.0).h(thumb_top));
        }
        track = track.child(box_el().w(6.0).h(thumb_h).rounded(3.0).bg(theme.border_default));
    }

    let inner_col = col()
        .flex_1()
        .h(vh)
        .clip()
        .scroll_y(clamped_scroll)
        .child(content);
    let mut wrap = row()
        .w_full()
        .h(vh)
        .gap(6.0)
        .clip()
        .a11y_role(A11yRole::ScrollView)
        .child(inner_col);
    if has_overflow {
        wrap = wrap.child(track);
    }
    wrap
}

/// Centered modal overlay floating at `z_index(100)` via `PositionMode::Absolute`.
pub fn z_modal(
    title: &str,
    body: Element,
    footer: Element,
    backdrop_action: ActionId,
    theme: &ZTheme,
) -> Element {
    let dialog = col()
        .w(440.0)
        .p(16.0)
        .gap(12.0)
        .rounded(10.0)
        .bg(theme.bg_card)
        .border(1.0, theme.border_default)
        .elevation_overlay(theme.is_dark)
        .z_index(101)
        .stop_pointer()
        .focus_trap()
        .a11y_role(A11yRole::Group)
        .a11y_label(title)
        .child(text(title).font_size(15.0).bold().color(theme.text_primary))
        .child(z_divider_h(theme))
        .child(body)
        .child(
            row()
                .w_full()
                .justify_end()
                .gap(8.0)
                .items_center()
                .child(footer),
        );

    box_el()
        .absolute()
        .top(0.0)
        .left(0.0)
        .fill()
        .z_index(100)
        .stop_pointer()
        .bg(Color::rgba_u8(15, 23, 42, 128))
        .items_center()
        .justify_center()
        .on_click(backdrop_action)
        .child(dialog)
}
