use crate::theme::Color;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Length {
    Auto,
    Px(f32),
    Percent(f32),
}

impl Default for Length {
    fn default() -> Self {
        Self::Auto
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Edges {
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    pub left: f32,
}

impl Edges {
    pub const fn all(v: f32) -> Self {
        Self {
            top: v,
            right: v,
            bottom: v,
            left: v,
        }
    }

    pub const fn xy(x: f32, y: f32) -> Self {
        Self {
            top: y,
            right: x,
            bottom: y,
            left: x,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlexDir {
    Row,
    Column,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Align {
    Start,
    Center,
    End,
    Stretch,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Justify {
    Start,
    Center,
    End,
    SpaceBetween,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Overflow {
    Visible,
    Hidden,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PositionMode {
    Relative,
    Absolute,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CursorKind {
    #[default]
    Default,
    Pointer,
    Text,
    Grab,
    Grabbing,
    EwResize,
    NsResize,
    NotAllowed,
}

pub const BORDER_TOP: u8 = 1;
pub const BORDER_RIGHT: u8 = 2;
pub const BORDER_BOTTOM: u8 = 4;
pub const BORDER_LEFT: u8 = 8;
pub const BORDER_ALL: u8 = 0x0F;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DisplayMode {
    #[default]
    Flex,
    Grid,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FlexWrapMode {
    #[default]
    NoWrap,
    Wrap,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TextAlign {
    #[default]
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TextOverflow {
    #[default]
    Clip,
    Ellipsis,
}

#[derive(Debug, Clone)]
pub struct Style {
    pub display: DisplayMode,
    pub flex_wrap: FlexWrapMode,
    pub grid_cols: u16,
    pub direction: FlexDir,
    pub width: Length,
    pub height: Length,
    pub min_width: Length,
    pub min_height: Length,
    pub max_width: Length,
    pub max_height: Length,
    pub padding: Edges,
    pub margin: Edges,
    pub gap: f32,
    pub row_gap: Option<f32>,
    pub col_gap: Option<f32>,
    pub flex_grow: f32,
    pub flex_shrink: f32,
    pub align_items: Align,
    pub align_self: Option<Align>,
    pub justify_content: Justify,
    pub aspect_ratio: Option<f32>,
    pub overflow: Overflow,
    pub position: PositionMode,
    pub inset_top: Option<f32>,
    pub inset_right: Option<f32>,
    pub inset_bottom: Option<f32>,
    pub inset_left: Option<f32>,
    pub contain_layout: bool,
    pub bg: Color,
    pub bg_end: Option<Color>,
    pub bg_gradient_angle: f32,
    pub hover_bg: Option<Color>,
    pub active_bg: Option<Color>,
    pub cursor: Option<CursorKind>,
    pub border_width: f32,
    pub border_sides: u8,
    pub border_color: Color,
    pub hover_border_color: Option<Color>,
    pub active_border_color: Option<Color>,
    pub focus_border_color: Option<Color>,
    pub focus_ring_color: Option<Color>,
    pub corner_radius: f32,
    pub opacity: f32,
    pub shadow_blur: f32,
    pub shadow_offset_y: f32,
    pub shadow_color: Color,
    pub text_color: Color,
    pub hover_text_color: Option<Color>,
    pub active_text_color: Option<Color>,
    pub text_align: TextAlign,
    pub text_overflow: TextOverflow,
    pub font_size: f32,
    pub bold: bool,
    pub mono: bool,
    pub z_index: i16,
    pub scroll_x: f32,
    pub scroll_y: f32,
}

#[inline]
fn opt_f32_eq(a: Option<f32>, b: Option<f32>) -> bool {
    a.map(f32::to_bits) == b.map(f32::to_bits)
}

impl Style {
    /// Returns true when every layout-affecting property matches `other`, ignoring paint-only fields.
    #[inline]
    pub fn layout_eq(&self, other: &Self) -> bool {
        self.display == other.display
            && self.flex_wrap == other.flex_wrap
            && self.grid_cols == other.grid_cols
            && self.direction == other.direction
            && self.width == other.width
            && self.height == other.height
            && self.min_width == other.min_width
            && self.min_height == other.min_height
            && self.max_width == other.max_width
            && self.max_height == other.max_height
            && self.padding == other.padding
            && self.margin == other.margin
            && self.gap == other.gap
            && opt_f32_eq(self.row_gap, other.row_gap)
            && opt_f32_eq(self.col_gap, other.col_gap)
            && self.flex_grow.to_bits() == other.flex_grow.to_bits()
            && self.flex_shrink.to_bits() == other.flex_shrink.to_bits()
            && self.align_items == other.align_items
            && self.align_self == other.align_self
            && self.justify_content == other.justify_content
            && opt_f32_eq(self.aspect_ratio, other.aspect_ratio)
            && self.overflow == other.overflow
            && self.position == other.position
            && opt_f32_eq(self.inset_top, other.inset_top)
            && opt_f32_eq(self.inset_right, other.inset_right)
            && opt_f32_eq(self.inset_bottom, other.inset_bottom)
            && opt_f32_eq(self.inset_left, other.inset_left)
            && self.contain_layout == other.contain_layout
            && self.font_size.to_bits() == other.font_size.to_bits()
            && self.bold == other.bold
            && self.mono == other.mono
    }

    /// Returns true when scroll offsets match `other` (scroll changes skip Taffy layout).
    #[inline]
    pub fn scroll_eq(&self, other: &Self) -> bool {
        self.scroll_x.to_bits() == other.scroll_x.to_bits()
            && self.scroll_y.to_bits() == other.scroll_y.to_bits()
    }
}

impl Default for Style {
    fn default() -> Self {
        Self {
            display: DisplayMode::Flex,
            flex_wrap: FlexWrapMode::NoWrap,
            grid_cols: 0,
            direction: FlexDir::Column,
            width: Length::Auto,
            height: Length::Auto,
            min_width: Length::Auto,
            min_height: Length::Auto,
            max_width: Length::Auto,
            max_height: Length::Auto,
            padding: Edges::all(0.0),
            margin: Edges::all(0.0),
            gap: 0.0,
            row_gap: None,
            col_gap: None,
            flex_grow: 0.0,
            flex_shrink: 1.0,
            align_items: Align::Stretch,
            align_self: None,
            justify_content: Justify::Start,
            aspect_ratio: None,
            overflow: Overflow::Visible,
            position: PositionMode::Relative,
            inset_top: None,
            inset_right: None,
            inset_bottom: None,
            inset_left: None,
            contain_layout: false,
            bg: Color::TRANSPARENT,
            bg_end: None,
            bg_gradient_angle: 0.0,
            hover_bg: None,
            active_bg: None,
            cursor: None,
            border_width: 0.0,
            border_sides: BORDER_ALL,
            border_color: Color::TRANSPARENT,
            hover_border_color: None,
            active_border_color: None,
            focus_border_color: None,
            focus_ring_color: None,
            corner_radius: 0.0,
            opacity: 1.0,
            shadow_blur: 0.0,
            shadow_offset_y: 0.0,
            shadow_color: Color::TRANSPARENT,
            text_color: Color::hex(0x0F172A),
            hover_text_color: None,
            active_text_color: None,
            text_align: TextAlign::Left,
            text_overflow: TextOverflow::Clip,
            font_size: 13.0,
            bold: false,
            mono: false,
            z_index: 0,
            scroll_x: 0.0,
            scroll_y: 0.0,
        }
    }
}
