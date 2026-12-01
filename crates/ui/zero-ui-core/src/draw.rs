use crate::canvas::VectorCmd;
use crate::style::{TextAlign, TextOverflow};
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
    pub bg_color_end: Color,
    pub gradient_angle: f32,
    pub border_color: Color,
    pub corner_radius: f32,
    pub border_width: f32,
    pub border_sides: u8,
    pub shadow_blur: f32,
    pub clip_rect: Rect,
    pub clip_radius: f32,
}

#[derive(Debug, Clone)]
pub struct TextCmd {
    pub rect: Rect,
    pub text: String,
    pub color: Color,
    pub font_size: f32,
    pub bold: bool,
    pub mono: bool,
    pub text_align: TextAlign,
    pub text_overflow: TextOverflow,
    pub clip_rect: Rect,
    pub clip_radius: f32,
}

#[derive(Debug, Clone)]
pub struct ImageCmd {
    pub rect: Rect,
    pub handle: ImageHandle,
    pub tint: Color,
    pub uv_rect: [f32; 4],
    pub clip_rect: Rect,
    pub clip_radius: f32,
    pub transform_flags: u32,
    pub tex_size: [u32; 2],
}

#[derive(Debug, Default)]
pub struct DrawList {
    pub quads: Vec<QuadCmd>,
    pub texts: Vec<TextCmd>,
    pub images: Vec<ImageCmd>,
    pub vectors: Vec<VectorCmd>,
    pub wireframes: Vec<QuadCmd>,
    pub quad_layers: Vec<i16>,
    pub text_layers: Vec<i16>,
    pub image_layers: Vec<i16>,
    pub vector_layers: Vec<i16>,
    pub has_layers: bool,
    pub node_count: usize,
    pub culled_count: usize,
    text_pool: Vec<String>,
}

impl DrawList {
    pub fn clear(&mut self) {
        self.quads.clear();
        self.quad_layers.clear();
        for mut cmd in self.texts.drain(..) {
            if self.text_pool.len() < 4096 {
                cmd.text.clear();
                self.text_pool.push(cmd.text);
            }
        }
        self.text_layers.clear();
        self.images.clear();
        self.image_layers.clear();
        self.vectors.clear();
        self.vector_layers.clear();
        self.wireframes.clear();
        self.has_layers = false;
        self.node_count = 0;
        self.culled_count = 0;
    }

    #[inline]
    pub fn push_vector(&mut self, cmd: VectorCmd, z: i16) {
        if z != 0 {
            self.has_layers = true;
        }
        self.vectors.push(cmd);
        self.vector_layers.push(z);
    }

    #[inline]
    pub fn push_quad(&mut self, cmd: QuadCmd, z: i16) {
        if z != 0 {
            self.has_layers = true;
        }
        self.quads.push(cmd);
        self.quad_layers.push(z);
    }

    #[inline]
    #[allow(clippy::too_many_arguments)]
    pub fn push_text(
        &mut self,
        rect: Rect,
        src_text: &str,
        color: Color,
        font_size: f32,
        bold: bool,
        mono: bool,
        clip_rect: Rect,
        z: i16,
    ) {
        self.push_text_styled(
            rect,
            src_text,
            color,
            font_size,
            bold,
            mono,
            TextAlign::Left,
            TextOverflow::Clip,
            clip_rect,
            0.0,
            z,
        );
    }

    #[inline]
    #[allow(clippy::too_many_arguments)]
    pub fn push_text_styled(
        &mut self,
        rect: Rect,
        src_text: &str,
        color: Color,
        font_size: f32,
        bold: bool,
        mono: bool,
        text_align: TextAlign,
        text_overflow: TextOverflow,
        clip_rect: Rect,
        clip_radius: f32,
        z: i16,
    ) {
        if z != 0 {
            self.has_layers = true;
        }
        let mut s = self.text_pool.pop().unwrap_or_default();
        s.push_str(src_text);
        self.texts.push(TextCmd {
            rect,
            text: s,
            color,
            font_size,
            bold,
            mono,
            text_align,
            text_overflow,
            clip_rect,
            clip_radius,
        });
        self.text_layers.push(z);
    }

    #[inline]
    pub fn push_image(&mut self, cmd: ImageCmd, z: i16) {
        if z != 0 {
            self.has_layers = true;
        }
        self.images.push(cmd);
        self.image_layers.push(z);
    }
}
