use crate::widgets::icons::{z_icon, ZIcon};
use zero_ui_core::{
    box_el, col, row, spacer, text, A11yRole, ActionId, Color, CursorKind, Element, ZTheme,
    ZWidget,
};

/// Deep style token bag for `ZButton` covering solid/gradient fills, borders, text states, and elevation.
#[derive(Debug, Clone, Copy)]
pub struct ButtonStyle {
    pub height: f32,
    pub px: f32,
    pub gap: f32,
    pub corner_radius: f32,
    pub font_size: f32,
    pub bold: bool,
    pub bg: Color,
    pub bg_end: Option<Color>,
    pub gradient_angle_deg: f32,
    pub hover_bg: Option<Color>,
    pub active_bg: Option<Color>,
    pub fg: Color,
    pub hover_fg: Option<Color>,
    pub active_fg: Option<Color>,
    pub border_width: f32,
    pub border_color: Color,
    pub hover_border_color: Option<Color>,
    pub active_border_color: Option<Color>,
    pub focus_border_color: Option<Color>,
    pub focus_ring_color: Option<Color>,
    pub shadow_blur: f32,
    pub shadow_offset_y: f32,
    pub shadow_color: Color,
}

impl ButtonStyle {
    pub const fn primary(theme: &ZTheme) -> Self {
        Self {
            height: theme.control_height,
            px: 12.0,
            gap: 6.0,
            corner_radius: theme.radius_md,
            font_size: theme.font_size_md,
            bold: true,
            bg: theme.primary_accent,
            bg_end: None,
            gradient_angle_deg: 0.0,
            hover_bg: Some(theme.primary_accent.darken(0.88)),
            active_bg: Some(theme.primary_accent.darken(0.76)),
            fg: theme.selection_fg,
            hover_fg: None,
            active_fg: None,
            border_width: 0.0,
            border_color: Color::TRANSPARENT,
            hover_border_color: None,
            active_border_color: None,
            focus_border_color: None,
            focus_ring_color: Some(theme.focus_ring),
            shadow_blur: 0.0,
            shadow_offset_y: 0.0,
            shadow_color: Color::TRANSPARENT,
        }
    }

    pub const fn secondary(theme: &ZTheme) -> Self {
        Self {
            height: theme.control_height,
            px: 12.0,
            gap: 6.0,
            corner_radius: theme.radius_md,
            font_size: theme.font_size_md,
            bold: true,
            bg: theme.bg_card,
            bg_end: None,
            gradient_angle_deg: 0.0,
            hover_bg: Some(theme.bg_hover),
            active_bg: Some(theme.bg_active),
            fg: theme.text_primary,
            hover_fg: None,
            active_fg: None,
            border_width: 1.0,
            border_color: theme.border_default,
            hover_border_color: Some(theme.primary_accent),
            active_border_color: Some(theme.primary_accent),
            focus_border_color: Some(theme.primary_accent),
            focus_ring_color: Some(theme.focus_ring),
            shadow_blur: 0.0,
            shadow_offset_y: 0.0,
            shadow_color: Color::TRANSPARENT,
        }
    }

    pub const fn danger(theme: &ZTheme) -> Self {
        Self {
            height: theme.control_height,
            px: 12.0,
            gap: 6.0,
            corner_radius: theme.radius_md,
            font_size: theme.font_size_md,
            bold: true,
            bg: theme.danger,
            bg_end: None,
            gradient_angle_deg: 0.0,
            hover_bg: Some(theme.danger.darken(0.86)),
            active_bg: Some(theme.danger.darken(0.74)),
            fg: Color::hex(0xFFFFFF),
            hover_fg: None,
            active_fg: None,
            border_width: 0.0,
            border_color: Color::TRANSPARENT,
            hover_border_color: None,
            active_border_color: None,
            focus_border_color: None,
            focus_ring_color: Some(theme.danger.with_alpha(0.75)),
            shadow_blur: 0.0,
            shadow_offset_y: 0.0,
            shadow_color: Color::TRANSPARENT,
        }
    }

    pub const fn ghost(theme: &ZTheme) -> Self {
        Self {
            height: theme.control_height,
            px: 10.0,
            gap: 6.0,
            corner_radius: theme.radius_md,
            font_size: theme.font_size_md,
            bold: false,
            bg: Color::TRANSPARENT,
            bg_end: None,
            gradient_angle_deg: 0.0,
            hover_bg: Some(theme.bg_hover),
            active_bg: Some(theme.bg_active),
            fg: theme.text_primary,
            hover_fg: None,
            active_fg: None,
            border_width: 1.0,
            border_color: Color::TRANSPARENT,
            hover_border_color: Some(theme.border_subtle),
            active_border_color: Some(theme.border_default),
            focus_border_color: Some(theme.primary_accent),
            focus_ring_color: Some(theme.focus_ring),
            shadow_blur: 0.0,
            shadow_offset_y: 0.0,
            shadow_color: Color::TRANSPARENT,
        }
    }

    pub const fn subtle(theme: &ZTheme) -> Self {
        Self {
            height: theme.control_height,
            px: 10.0,
            gap: 6.0,
            corner_radius: theme.radius_md,
            font_size: theme.font_size_md,
            bold: true,
            bg: theme.selection_bg,
            bg_end: None,
            gradient_angle_deg: 0.0,
            hover_bg: Some(theme.bg_hover),
            active_bg: Some(theme.bg_active),
            fg: theme.primary_accent,
            hover_fg: None,
            active_fg: None,
            border_width: 1.0,
            border_color: theme.primary_accent.with_alpha(0.35),
            hover_border_color: Some(theme.primary_accent),
            active_border_color: Some(theme.primary_accent),
            focus_border_color: Some(theme.primary_accent),
            focus_ring_color: Some(theme.focus_ring),
            shadow_blur: 0.0,
            shadow_offset_y: 0.0,
            shadow_color: Color::TRANSPARENT,
        }
    }
}

/// Customizable button builder supporting icons, leading/trailing slots, gradients, and deep state styles.
pub struct ZButton<'a> {
    label: &'a str,
    action: ActionId,
    style: ButtonStyle,
    icon_left: Option<ZIcon>,
    icon_right: Option<ZIcon>,
    leading: Option<Element>,
    trailing: Option<Element>,
    disabled: bool,
    full_width: bool,
}

impl<'a> ZButton<'a> {
    pub fn new(label: &'a str, action: ActionId, theme: &ZTheme) -> Self {
        Self {
            label,
            action,
            style: ButtonStyle::primary(theme),
            icon_left: None,
            icon_right: None,
            leading: None,
            trailing: None,
            disabled: false,
            full_width: false,
        }
    }

    pub fn style(mut self, style: ButtonStyle) -> Self {
        self.style = style;
        self
    }

    pub fn with_style<F: FnOnce(&mut ButtonStyle)>(mut self, f: F) -> Self {
        f(&mut self.style);
        self
    }

    pub fn variant_secondary(mut self, theme: &ZTheme) -> Self {
        self.style = ButtonStyle::secondary(theme);
        self
    }

    pub fn variant_danger(mut self, theme: &ZTheme) -> Self {
        self.style = ButtonStyle::danger(theme);
        self
    }

    pub fn variant_ghost(mut self, theme: &ZTheme) -> Self {
        self.style = ButtonStyle::ghost(theme);
        self
    }

    pub fn variant_subtle(mut self, theme: &ZTheme) -> Self {
        self.style = ButtonStyle::subtle(theme);
        self
    }

    pub fn icon_left(mut self, icon: ZIcon) -> Self {
        self.icon_left = Some(icon);
        self
    }

    pub fn icon_right(mut self, icon: ZIcon) -> Self {
        self.icon_right = Some(icon);
        self
    }

    pub fn leading(mut self, el: Element) -> Self {
        self.leading = Some(el);
        self
    }

    pub fn trailing(mut self, el: Element) -> Self {
        self.trailing = Some(el);
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn full_width(mut self) -> Self {
        self.full_width = true;
        self
    }

    pub fn height(mut self, h: f32) -> Self {
        self.style.height = h;
        self
    }

    pub fn rounded(mut self, r: f32) -> Self {
        self.style.corner_radius = r;
        self
    }

    pub fn gradient(mut self, start: Color, end: Color, angle_deg: f32) -> Self {
        self.style.bg = start;
        self.style.bg_end = Some(end);
        self.style.gradient_angle_deg = angle_deg;
        self
    }

    pub fn build(self) -> Element {
        let s = self.style;
        let icon_sz = (s.font_size + 1.0).clamp(11.0, 18.0);

        let mut root = row()
            .h(s.height)
            .px(s.px)
            .gap(s.gap)
            .rounded(s.corner_radius)
            .items_center()
            .justify_center()
            .cursor(CursorKind::Pointer)
            .a11y_role(A11yRole::Button)
            .a11y_label(self.label)
            .disabled(self.disabled)
            .on_click(self.action);

        if self.full_width {
            root = root.w_full();
        }
        if let Some(end) = s.bg_end {
            root = root.bg_gradient(s.bg, end, s.gradient_angle_deg);
        } else {
            root = root.bg(s.bg);
        }
        if let Some(hb) = s.hover_bg {
            root = root.hover_bg(hb);
        }
        if let Some(ab) = s.active_bg {
            root = root.active_bg(ab);
        }
        if s.border_width > 0.0 {
            root = root.border(s.border_width, s.border_color);
        }
        if let Some(hbc) = s.hover_border_color {
            root = root.hover_border(hbc);
        }
        if let Some(abc) = s.active_border_color {
            root = root.active_border(abc);
        }
        if let Some(fbc) = s.focus_border_color {
            root = root.focus_border(fbc);
        }
        if let Some(frc) = s.focus_ring_color {
            root = root.focus_ring(frc);
        }
        if s.shadow_blur > 0.0 && s.shadow_color.a > 0.001 {
            root = root.shadow(s.shadow_blur, s.shadow_offset_y, s.shadow_color);
        }

        if let Some(lead) = self.leading {
            root = root.child(lead);
        } else if let Some(ico) = self.icon_left {
            root = root.child(z_icon(ico, icon_sz, s.fg));
        }

        if !self.label.is_empty() {
            let mut lbl = text(self.label).font_size(s.font_size).color(s.fg);
            if s.bold {
                lbl = lbl.bold();
            }
            if let Some(hfg) = s.hover_fg {
                lbl = lbl.hover_color(hfg);
            }
            if let Some(afg) = s.active_fg {
                lbl = lbl.active_color(afg);
            }
            root = root.child(lbl);
        }

        if let Some(trail) = self.trailing {
            root = root.child(trail);
        } else if let Some(ico) = self.icon_right {
            root = root.child(z_icon(ico, icon_sz, s.fg));
        }

        root
    }
}

impl From<ZButton<'_>> for Element {
    fn from(btn: ZButton<'_>) -> Self {
        btn.build()
    }
}

/// Deep style token bag for `ZCard`.
#[derive(Debug, Clone, Copy)]
pub struct CardStyle {
    pub bg: Color,
    pub bg_end: Option<Color>,
    pub gradient_angle_deg: f32,
    pub border_width: f32,
    pub border_color: Color,
    pub corner_radius: f32,
    pub padding: f32,
    pub gap: f32,
    pub header_gap: f32,
    pub title_color: Color,
    pub subtitle_color: Color,
    pub shadow_blur: f32,
    pub shadow_offset_y: f32,
    pub shadow_color: Color,
}

impl CardStyle {
    pub const fn standard(theme: &ZTheme) -> Self {
        Self {
            bg: theme.bg_card,
            bg_end: None,
            gradient_angle_deg: 0.0,
            border_width: 1.0,
            border_color: theme.border_subtle,
            corner_radius: theme.radius_lg,
            padding: 12.0,
            gap: 8.0,
            header_gap: 2.0,
            title_color: theme.text_primary,
            subtitle_color: theme.text_muted,
            shadow_blur: 0.0,
            shadow_offset_y: 0.0,
            shadow_color: Color::TRANSPARENT,
        }
    }

    pub const fn elevated(theme: &ZTheme) -> Self {
        let mut s = Self::standard(theme);
        s.shadow_blur = 10.0;
        s.shadow_offset_y = 2.0;
        s.shadow_color = Color::rgba_u8(0, 0, 0, if theme.is_dark { 85 } else { 28 });
        s
    }
}

/// Customizable card container with header slot (`header_action`), body children, and `footer` slot.
pub struct ZCard<'a> {
    title: Option<&'a str>,
    subtitle: Option<&'a str>,
    header_action: Option<Element>,
    footer: Option<Element>,
    style: CardStyle,
    children: Vec<Element>,
    theme_border_subtle: Color,
}

impl<'a> ZCard<'a> {
    pub fn new(theme: &ZTheme) -> Self {
        Self {
            title: None,
            subtitle: None,
            header_action: None,
            footer: None,
            style: CardStyle::standard(theme),
            children: Vec::new(),
            theme_border_subtle: theme.border_subtle,
        }
    }

    pub fn title(mut self, title: &'a str) -> Self {
        self.title = Some(title);
        self
    }

    pub fn subtitle(mut self, subtitle: &'a str) -> Self {
        self.subtitle = Some(subtitle);
        self
    }

    pub fn header_action(mut self, el: Element) -> Self {
        self.header_action = Some(el);
        self
    }

    pub fn footer(mut self, el: Element) -> Self {
        self.footer = Some(el);
        self
    }

    pub fn style(mut self, style: CardStyle) -> Self {
        self.style = style;
        self
    }

    pub fn with_style<F: FnOnce(&mut CardStyle)>(mut self, f: F) -> Self {
        f(&mut self.style);
        self
    }

    pub fn child(mut self, el: Element) -> Self {
        self.children.push(el);
        self
    }

    pub fn children<I: IntoIterator<Item = Element>>(mut self, iter: I) -> Self {
        self.children.extend(iter);
        self
    }

    pub fn build(self) -> Element {
        let s = self.style;
        let mut card = col()
            .p(s.padding)
            .gap(s.gap)
            .rounded(s.corner_radius)
            .border(s.border_width, s.border_color);

        if let Some(end) = s.bg_end {
            card = card.bg_gradient(s.bg, end, s.gradient_angle_deg);
        } else {
            card = card.bg(s.bg);
        }
        if s.shadow_blur > 0.0 && s.shadow_color.a > 0.001 {
            card = card.shadow(s.shadow_blur, s.shadow_offset_y, s.shadow_color);
        }

        if self.title.is_some() || self.subtitle.is_some() || self.header_action.is_some() {
            let mut title_col = col().flex_1().min_w(0.0).gap(s.header_gap);
            if let Some(t) = self.title {
                title_col = title_col.child(text(t).font_size(13.0).bold().color(s.title_color));
            }
            if let Some(sub) = self.subtitle {
                title_col =
                    title_col.child(text(sub).font_size(11.5).color(s.subtitle_color));
            }
            let mut hdr = row().w_full().gap(8.0).items_center().child(title_col);
            if let Some(act) = self.header_action {
                hdr = hdr.child(spacer()).child(act);
            }
            card = card.child(hdr);
        }

        for ch in self.children {
            card = card.child(ch);
        }

        if let Some(foot) = self.footer {
            card = card
                .child(box_el().w_full().h(1.0).bg(self.theme_border_subtle))
                .child(foot);
        }

        card
    }
}

impl From<ZCard<'_>> for Element {
    fn from(card: ZCard<'_>) -> Self {
        card.build()
    }
}

impl ZWidget for ZButton<'_> {
    fn render(self, _theme: &ZTheme) -> Element {
        self.build()
    }
}

impl ZWidget for ZCard<'_> {
    fn render(self, _theme: &ZTheme) -> Element {
        self.build()
    }
}
