use crate::a11y::{A11yProps, A11yRole};
use crate::canvas::{CanvasOp, CanvasPainter};
use crate::custom_paint::{CustomHitTest, CustomPainter, HitRegion, PaintCtx, ZWidget};
use crate::draw::{ImageHandle, Rect};
use crate::style::{
    Align, CursorKind, DisplayMode, Edges, FlexDir, FlexWrapMode, Justify, Length, Overflow,
    PositionMode, Style, TextAlign, TextOverflow, BORDER_ALL, BORDER_BOTTOM, BORDER_LEFT,
    BORDER_RIGHT, BORDER_TOP,
};
use crate::theme::{Color, ZTheme};
use std::borrow::Cow;

pub type ActionId = u64;

/// Compile-time deterministic non-zero `ActionId` using 64-bit FNV-1a over `tag`.
#[inline]
pub const fn action_id(tag: &str) -> ActionId {
    let bytes = tag.as_bytes();
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut i = 0;
    while i < bytes.len() {
        h ^= bytes[i] as u64;
        h = h.wrapping_mul(0x0100_0000_01b3);
        i += 1;
    }
    if h == 0 {
        1
    } else {
        h
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageFit {
    Contain,
    ContainTight,
    Cover,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum ChannelMode {
    #[default]
    Rgba = 0,
    Red = 1,
    Green = 2,
    Blue = 3,
    Alpha = 4,
    Luma = 5,
}

impl ChannelMode {
    #[inline]
    pub const fn cycle(self) -> Self {
        match self {
            Self::Rgba => Self::Red,
            Self::Red => Self::Green,
            Self::Green => Self::Blue,
            Self::Blue => Self::Alpha,
            Self::Alpha => Self::Luma,
            Self::Luma => Self::Rgba,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ImageTransform {
    pub quarter_turns: u8,
    pub flip_h: bool,
    pub flip_v: bool,
    pub nearest: bool,
    pub pixel_grid: bool,
    pub checkerboard: bool,
    pub channel: ChannelMode,
}

impl ImageTransform {
    #[inline]
    pub fn rotate_cw(&mut self) {
        self.quarter_turns = (self.quarter_turns + 1) & 3;
    }

    #[inline]
    pub fn rotate_ccw(&mut self) {
        self.quarter_turns = (self.quarter_turns + 3) & 3;
    }

    #[inline]
    pub fn toggle_flip_h(&mut self) {
        self.flip_h = !self.flip_h;
    }

    #[inline]
    pub fn toggle_flip_v(&mut self) {
        self.flip_v = !self.flip_v;
    }

    #[inline]
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    #[inline]
    pub const fn effective_size(&self, size: (u32, u32)) -> (u32, u32) {
        if (self.quarter_turns & 1) == 1 {
            (size.1, size.0)
        } else {
            size
        }
    }

    #[inline]
    pub const fn to_shader_flags(&self) -> u32 {
        ((self.quarter_turns as u32 & 3) << 1)
            | ((self.flip_h as u32) << 3)
            | ((self.flip_v as u32) << 4)
            | ((self.nearest as u32) << 5)
            | ((self.pixel_grid as u32) << 6)
            | ((self.checkerboard as u32) << 7)
            | (((self.channel as u32) & 7) << 8)
    }
}

#[derive(Debug, Clone)]
pub enum ElementKind {
    Container,
    Text(Cow<'static, str>),
    Image {
        handle: ImageHandle,
        fit: ImageFit,
        zoom: f32,
        pan: (f32, f32),
        img_size: (u32, u32),
        transform: ImageTransform,
    },
    Canvas(Vec<CanvasOp>),
    MemoReuse(u64),
}

/// Declarative Flutter-style Parent–Child node with flat style chaining (GPUI/Tailwind style).
#[derive(Debug, Clone)]
pub struct Element {
    pub id: Option<ActionId>,
    pub style: Style,
    pub kind: ElementKind,
    pub children: Vec<Element>,
    pub on_click: Option<ActionId>,
    pub on_drag: Option<ActionId>,
    pub tag: Option<&'static str>,
    pub memo_key: Option<u64>,
    pub a11y: Option<Box<A11yProps>>,
    pub stop_pointer: bool,
    pub focus_trap: bool,
    pub disabled: bool,
    pub portal: bool,
    pub custom_paint: Option<CustomPainter>,
    pub hit_region: Option<HitRegion>,
}

impl Element {
    pub fn new(kind: ElementKind) -> Self {
        Self {
            id: None,
            style: Style::default(),
            kind,
            children: Vec::new(),
            on_click: None,
            on_drag: None,
            tag: None,
            memo_key: None,
            a11y: None,
            stop_pointer: false,
            focus_trap: false,
            disabled: false,
            portal: false,
            custom_paint: None,
            hit_region: None,
        }
    }

    pub fn custom_paint<F: Fn(&mut PaintCtx<'_>) + Send + Sync + 'static>(mut self, f: F) -> Self {
        self.custom_paint = Some(CustomPainter::new(f));
        self
    }

    pub fn hit_region(mut self, region: HitRegion) -> Self {
        self.hit_region = Some(region);
        self
    }

    pub fn hit_circle(mut self) -> Self {
        self.hit_region = Some(HitRegion::Circle);
        self
    }

    pub fn hit_ring(mut self, inner_ratio: f32) -> Self {
        self.hit_region = Some(HitRegion::Ring { inner_ratio });
        self
    }

    pub fn hit_rounded(mut self, radius: f32) -> Self {
        self.hit_region = Some(HitRegion::RoundedRect(radius));
        self
    }

    pub fn hit_test_fn<F: Fn(f32, f32, Rect) -> bool + Send + Sync + 'static>(
        mut self,
        f: F,
    ) -> Self {
        self.hit_region = Some(HitRegion::Custom(CustomHitTest::new(f)));
        self
    }

    pub fn child_widget<W: ZWidget>(self, widget: W, theme: &ZTheme) -> Self {
        self.child(widget.render(theme))
    }

    pub fn p(mut self, v: f32) -> Self {
        self.style.padding = Edges::all(v);
        self
    }

    pub fn px(mut self, x: f32) -> Self {
        self.style.padding.left = x;
        self.style.padding.right = x;
        self
    }

    pub fn py(mut self, y: f32) -> Self {
        self.style.padding.top = y;
        self.style.padding.bottom = y;
        self
    }

    pub fn m(mut self, v: f32) -> Self {
        self.style.margin = Edges::all(v);
        self
    }

    pub fn gap(mut self, g: f32) -> Self {
        self.style.gap = g;
        self
    }

    pub fn row_gap(mut self, g: f32) -> Self {
        self.style.row_gap = Some(g);
        self
    }

    pub fn col_gap(mut self, g: f32) -> Self {
        self.style.col_gap = Some(g);
        self
    }

    pub fn flex_wrap(mut self) -> Self {
        self.style.flex_wrap = FlexWrapMode::Wrap;
        self
    }

    pub fn grid_cols(mut self, cols: u16) -> Self {
        self.style.display = DisplayMode::Grid;
        self.style.grid_cols = cols.max(1);
        self
    }

    pub fn align_self(mut self, align: Align) -> Self {
        self.style.align_self = Some(align);
        self
    }

    pub fn aspect_ratio(mut self, ratio: f32) -> Self {
        self.style.aspect_ratio = Some(ratio.max(0.01));
        self
    }

    pub fn w(mut self, w: f32) -> Self {
        self.style.width = Length::Px(w);
        self
    }

    pub fn h(mut self, h: f32) -> Self {
        self.style.height = Length::Px(h);
        self
    }

    pub fn min_w(mut self, w: f32) -> Self {
        self.style.min_width = Length::Px(w);
        self
    }

    pub fn min_h(mut self, h: f32) -> Self {
        self.style.min_height = Length::Px(h);
        self
    }

    pub fn max_w(mut self, w: f32) -> Self {
        self.style.max_width = Length::Px(w);
        self
    }

    pub fn max_h(mut self, h: f32) -> Self {
        self.style.max_height = Length::Px(h);
        self
    }

    pub fn w_full(mut self) -> Self {
        self.style.width = Length::Percent(1.0);
        self
    }

    pub fn h_full(mut self) -> Self {
        self.style.height = Length::Percent(1.0);
        self
    }

    pub fn fill(mut self) -> Self {
        self.style.width = Length::Percent(1.0);
        self.style.height = Length::Percent(1.0);
        self
    }

    pub fn flex_1(mut self) -> Self {
        self.style.flex_grow = 1.0;
        self.style.flex_shrink = 1.0;
        self
    }

    pub fn no_shrink(mut self) -> Self {
        self.style.flex_shrink = 0.0;
        self
    }

    pub fn bg(mut self, c: Color) -> Self {
        self.style.bg = c;
        self
    }

    pub fn hover_bg(mut self, c: Color) -> Self {
        self.style.hover_bg = Some(c);
        self
    }

    pub fn active_bg(mut self, c: Color) -> Self {
        self.style.active_bg = Some(c);
        self
    }

    pub fn cursor(mut self, c: CursorKind) -> Self {
        self.style.cursor = Some(c);
        self
    }

    pub fn border(mut self, width: f32, color: Color) -> Self {
        self.style.border_width = width;
        self.style.border_sides = BORDER_ALL;
        self.style.border_color = color;
        self
    }

    pub fn border_top(mut self, width: f32, color: Color) -> Self {
        self.style.border_width = width;
        self.style.border_sides = BORDER_TOP;
        self.style.border_color = color;
        self
    }

    pub fn border_right(mut self, width: f32, color: Color) -> Self {
        self.style.border_width = width;
        self.style.border_sides = BORDER_RIGHT;
        self.style.border_color = color;
        self
    }

    pub fn border_bottom(mut self, width: f32, color: Color) -> Self {
        self.style.border_width = width;
        self.style.border_sides = BORDER_BOTTOM;
        self.style.border_color = color;
        self
    }

    pub fn border_left(mut self, width: f32, color: Color) -> Self {
        self.style.border_width = width;
        self.style.border_sides = BORDER_LEFT;
        self.style.border_color = color;
        self
    }

    pub fn opacity(mut self, a: f32) -> Self {
        self.style.opacity = a.clamp(0.0, 1.0);
        self
    }

    pub fn shadow(mut self, blur: f32, offset_y: f32, color: Color) -> Self {
        self.style.shadow_blur = blur.max(0.0);
        self.style.shadow_offset_y = offset_y;
        self.style.shadow_color = color;
        self
    }

    pub fn elevation_overlay(self, is_dark: bool) -> Self {
        let color = if is_dark {
            Color::rgba_u8(0, 0, 0, 110)
        } else {
            Color::rgba_u8(15, 23, 42, 42)
        };
        self.shadow(14.0, 4.0, color)
    }

    pub fn text_left(mut self) -> Self {
        self.style.text_align = TextAlign::Left;
        self
    }

    pub fn text_center(mut self) -> Self {
        self.style.text_align = TextAlign::Center;
        self
    }

    pub fn text_right(mut self) -> Self {
        self.style.text_align = TextAlign::Right;
        self
    }

    pub fn truncate(mut self) -> Self {
        self.style.text_overflow = TextOverflow::Ellipsis;
        self
    }

    pub fn rounded(mut self, radius: f32) -> Self {
        self.style.corner_radius = radius;
        self
    }

    pub fn color(mut self, c: Color) -> Self {
        self.style.text_color = c;
        self
    }

    pub fn font_size(mut self, size: f32) -> Self {
        self.style.font_size = size;
        self
    }

    pub fn bold(mut self) -> Self {
        self.style.bold = true;
        self
    }

    pub fn mono(mut self) -> Self {
        self.style.mono = true;
        self
    }

    pub fn items_center(mut self) -> Self {
        self.style.align_items = Align::Center;
        self
    }

    pub fn items_start(mut self) -> Self {
        self.style.align_items = Align::Start;
        self
    }

    pub fn items_end(mut self) -> Self {
        self.style.align_items = Align::End;
        self
    }

    pub fn justify_center(mut self) -> Self {
        self.style.justify_content = Justify::Center;
        self
    }

    pub fn justify_between(mut self) -> Self {
        self.style.justify_content = Justify::SpaceBetween;
        self
    }

    pub fn justify_end(mut self) -> Self {
        self.style.justify_content = Justify::End;
        self
    }

    pub fn clip(mut self) -> Self {
        self.style.overflow = Overflow::Hidden;
        self
    }

    pub fn on_click(mut self, action: ActionId) -> Self {
        self.on_click = Some(action);
        self.id = Some(action);
        self
    }

    pub fn on_drag(mut self, action: ActionId) -> Self {
        self.on_drag = Some(action);
        if self.id.is_none() {
            self.id = Some(action);
        }
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn tag(mut self, tag: &'static str) -> Self {
        self.tag = Some(tag);
        self
    }

    pub fn z_index(mut self, z: i16) -> Self {
        self.style.z_index = z;
        self
    }

    pub fn scroll_x(mut self, offset_x: f32) -> Self {
        self.style.scroll_x = offset_x.max(0.0);
        self
    }

    pub fn scroll_y(mut self, offset_y: f32) -> Self {
        self.style.scroll_y = offset_y.max(0.0);
        self
    }

    pub fn stop_pointer(mut self) -> Self {
        self.stop_pointer = true;
        self
    }

    pub fn focus_trap(mut self) -> Self {
        self.focus_trap = true;
        self
    }

    pub fn portal(mut self) -> Self {
        self.portal = true;
        self
    }

    pub fn bg_gradient(mut self, start: Color, end: Color, angle_deg: f32) -> Self {
        self.style.bg = start;
        self.style.bg_end = Some(end);
        self.style.bg_gradient_angle = angle_deg.to_radians();
        self
    }

    pub fn hover_border(mut self, c: Color) -> Self {
        self.style.hover_border_color = Some(c);
        self
    }

    pub fn active_border(mut self, c: Color) -> Self {
        self.style.active_border_color = Some(c);
        self
    }

    pub fn focus_border(mut self, c: Color) -> Self {
        self.style.focus_border_color = Some(c);
        self
    }

    pub fn focus_ring(mut self, c: Color) -> Self {
        self.style.focus_ring_color = Some(c);
        self
    }

    pub fn hover_color(mut self, c: Color) -> Self {
        self.style.hover_text_color = Some(c);
        self
    }

    pub fn active_color(mut self, c: Color) -> Self {
        self.style.active_text_color = Some(c);
        self
    }

    pub fn apply<F: FnOnce(Self) -> Self>(self, f: F) -> Self {
        f(self)
    }

    pub fn zoom_pan(mut self, zoom: f32, pan_x: f32, pan_y: f32) -> Self {
        if let ElementKind::Image {
            zoom: ref mut z,
            pan: ref mut p,
            ..
        } = self.kind
        {
            *z = zoom;
            *p = (pan_x, pan_y);
        }
        self
    }

    pub fn image_transform(mut self, transform: ImageTransform) -> Self {
        if let ElementKind::Image {
            transform: ref mut t,
            ..
        } = self.kind
        {
            *t = transform;
        }
        self
    }

    pub fn fit(mut self, fit: ImageFit) -> Self {
        if let ElementKind::Image {
            fit: ref mut f,
            ..
        } = self.kind
        {
            *f = fit;
        }
        self
    }

    pub fn child(mut self, child: Element) -> Self {
        self.children.push(child);
        self
    }

    pub fn children<I>(mut self, iter: I) -> Self
    where
        I: IntoIterator<Item = Element>,
    {
        self.children.extend(iter);
        self
    }

    pub fn when<F>(self, cond: bool, f: F) -> Self
    where
        F: FnOnce(Self) -> Self,
    {
        if cond {
            f(self)
        } else {
            self
        }
    }

    pub fn memo(mut self, key: u64) -> Self {
        self.memo_key = Some(key);
        self
    }

    pub fn absolute(mut self) -> Self {
        self.style.position = PositionMode::Absolute;
        self
    }

    pub fn top(mut self, v: f32) -> Self {
        self.style.inset_top = Some(v);
        self
    }

    pub fn right(mut self, v: f32) -> Self {
        self.style.inset_right = Some(v);
        self
    }

    pub fn bottom(mut self, v: f32) -> Self {
        self.style.inset_bottom = Some(v);
        self
    }

    pub fn left(mut self, v: f32) -> Self {
        self.style.inset_left = Some(v);
        self
    }

    pub fn contain_layout(mut self) -> Self {
        self.style.contain_layout = true;
        self
    }

    #[inline]
    fn a11y_mut(&mut self) -> &mut A11yProps {
        self.a11y.get_or_insert_with(|| Box::new(A11yProps::default()))
    }

    pub fn a11y_role(mut self, role: A11yRole) -> Self {
        self.a11y_mut().role = Some(role);
        self
    }

    pub fn a11y_label(mut self, label: impl Into<String>) -> Self {
        self.a11y_mut().label = Some(label.into());
        self
    }

    pub fn a11y_value(mut self, value: impl Into<String>) -> Self {
        self.a11y_mut().value = Some(value.into());
        self
    }

    pub fn a11y_toggled(mut self, checked: bool) -> Self {
        self.a11y_mut().toggled = Some(checked);
        self
    }

    pub fn a11y_selected(mut self, selected: bool) -> Self {
        self.a11y_mut().selected = Some(selected);
        self
    }

    pub fn a11y_focused(mut self, focused: bool) -> Self {
        self.a11y_mut().focused = focused;
        self
    }

    pub fn a11y_numeric(mut self, value: f64) -> Self {
        self.a11y_mut().numeric_value = Some(value);
        self
    }
}

#[inline]
pub fn reuse_memo(key: u64) -> Element {
    Element::new(ElementKind::MemoReuse(key)).memo(key)
}

#[inline]
pub fn col() -> Element {
    let mut el = Element::new(ElementKind::Container);
    el.style.direction = FlexDir::Column;
    el
}

#[inline]
pub fn row() -> Element {
    let mut el = Element::new(ElementKind::Container);
    el.style.direction = FlexDir::Row;
    el
}

#[inline]
pub fn box_el() -> Element {
    Element::new(ElementKind::Container)
}

#[inline]
pub fn grid(cols: u16) -> Element {
    Element::new(ElementKind::Container).grid_cols(cols)
}

#[inline]
pub fn text(s: impl Into<String>) -> Element {
    let mut el = Element::new(ElementKind::Text(Cow::Owned(s.into())));
    el.style.flex_shrink = 0.0;
    el
}

/// Zero-allocation text node for compile-time `'static` labels.
#[inline]
pub fn text_static(s: &'static str) -> Element {
    let mut el = Element::new(ElementKind::Text(Cow::Borrowed(s)));
    el.style.flex_shrink = 0.0;
    el
}

#[inline]
pub fn spacer() -> Element {
    let mut el = Element::new(ElementKind::Container);
    el.style.flex_grow = 1.0;
    el.style.flex_shrink = 1.0;
    el
}

#[inline]
pub fn image_el(handle: ImageHandle, img_w: u32, img_h: u32) -> Element {
    Element::new(ElementKind::Image {
        handle,
        fit: ImageFit::Contain,
        zoom: 1.0,
        pan: (0.0, 0.0),
        img_size: (img_w, img_h),
        transform: ImageTransform::default(),
    })
}

#[inline]
pub fn canvas_el<F: FnOnce(&mut CanvasPainter)>(draw: F) -> Element {
    let mut painter = CanvasPainter::new();
    draw(&mut painter);
    Element::new(ElementKind::Canvas(painter.finish()))
}
