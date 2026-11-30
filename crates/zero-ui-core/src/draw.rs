use crate::theme::Color;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ImageHandle(pub u64);

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    #[inline]
    pub fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x && py >= self.y && px <= self.x + self.w && py <= self.y + self.h
    }

    #[inline]
    pub fn intersects(&self, other: &Rect) -> bool {
        self.w > 0.0
            && self.h > 0.0
            && other.w > 0.0
            && other.h > 0.0
            && self.x < other.x + other.w
            && self.x + self.w > other.x
            && self.y < other.y + other.h
            && self.y + self.h > other.y
    }

    #[inline]
    pub fn intersect(&self, other: &Rect) -> Rect {
        let x0 = self.x.max(other.x);
        let y0 = self.y.max(other.y);
        let x1 = (self.x + self.w).min(other.x + other.w);
        let y1 = (self.y + self.h).min(other.y + other.h);
        Rect {
            x: x0,
            y: y0,
            w: (x1 - x0).max(0.0),
            h: (y1 - y0).max(0.0),
        }
    }
}

#[derive(Debug, Clone)]
pub struct QuadCmd {
    pub rect: Rect,
    pub bg_color: Color,
    pub border_color: Color,
    pub corner_radius: f32,
    pub border_width: f32,
    pub clip_rect: Rect,
}

#[derive(Debug, Clone)]
pub struct TextCmd {
    pub rect: Rect,
    pub text: String,
    pub color: Color,
    pub font_size: f32,
    pub bold: bool,
    pub mono: bool,
    pub clip_rect: Rect,
}

#[derive(Debug, Clone)]
pub struct ImageCmd {
    pub rect: Rect,
    pub handle: ImageHandle,
    pub tint: Color,
    pub uv_rect: [f32; 4],
    pub clip_rect: Rect,
}

#[derive(Debug, Default)]
pub struct DrawList {
    pub quads: Vec<QuadCmd>,
    pub texts: Vec<TextCmd>,
    pub images: Vec<ImageCmd>,
    pub wireframes: Vec<QuadCmd>,
    pub node_count: usize,
    pub culled_count: usize,
}

impl DrawList {
    pub fn clear(&mut self) {
        self.quads.clear();
        self.texts.clear();
        self.images.clear();
        self.wireframes.clear();
        self.node_count = 0;
        self.culled_count = 0;
    }
}
