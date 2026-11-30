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

#[derive(Debug, Clone)]
pub struct Style {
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
    pub flex_grow: f32,
    pub flex_shrink: f32,
    pub align_items: Align,
    pub justify_content: Justify,
    pub overflow: Overflow,
    pub bg: Color,
    pub hover_bg: Option<Color>,
    pub border_width: f32,
    pub border_color: Color,
    pub corner_radius: f32,
    pub text_color: Color,
    pub font_size: f32,
    pub bold: bool,
    pub mono: bool,
}

impl Default for Style {
    fn default() -> Self {
        Self {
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
            flex_grow: 0.0,
            flex_shrink: 1.0,
            align_items: Align::Stretch,
            justify_content: Justify::Start,
            overflow: Overflow::Visible,
            bg: Color::TRANSPARENT,
            hover_bg: None,
            border_width: 0.0,
            border_color: Color::TRANSPARENT,
            corner_radius: 0.0,
            text_color: Color::hex(0x0F172A),
            font_size: 13.0,
            bold: false,
            mono: false,
        }
    }
}
