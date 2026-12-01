use crate::canvas::{CanvasOp, CanvasPainter};
use crate::draw::{DrawList, QuadCmd, Rect};
use crate::element::Element;
use crate::style::{TextAlign, TextOverflow, BORDER_ALL};
use crate::theme::{Color, ZTheme};
use std::fmt;
use std::sync::Arc;

/// Immediate-mode drawing context passed to `Element::custom_paint` closures after Taffy layout.
pub struct PaintCtx<'a> {
    pub rect: Rect,
    pub clip_rect: Rect,
    pub clip_radius: f32,
    pub z_index: i16,
    pub opacity: f32,
    pub is_hovered: bool,
    pub is_pressed: bool,
    pub is_focused: bool,
    pub is_disabled: bool,
    draw_list: &'a mut DrawList,
}

impl<'a> PaintCtx<'a> {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        rect: Rect,
        clip_rect: Rect,
        clip_radius: f32,
        z_index: i16,
        opacity: f32,
        is_hovered: bool,
        is_pressed: bool,
        is_focused: bool,
        is_disabled: bool,
        draw_list: &'a mut DrawList,
    ) -> Self {
        Self {
            rect,
            clip_rect,
            clip_radius,
            z_index,
            opacity,
            is_hovered,
            is_pressed,
            is_focused,
            is_disabled,
            draw_list,
        }
    }

    #[inline]
    pub fn draw_list_mut(&mut self) -> &mut DrawList {
        self.draw_list
    }

    #[inline]
    fn to_world_rect(&self, local_rect: Rect) -> Rect {
        Rect::new(
            self.rect.x + local_rect.x,
            self.rect.y + local_rect.y,
            local_rect.w,
            local_rect.h,
        )
    }

    pub fn rect(&mut self, local_rect: Rect, bg: Color, corner_radius: f32) {
        self.rect_border(local_rect, bg, 0.0, Color::TRANSPARENT, corner_radius);
    }

    pub fn rect_gradient(
        &mut self,
        local_rect: Rect,
        start: Color,
        end: Color,
        angle_deg: f32,
        corner_radius: f32,
    ) {
        let mut s = start;
        let mut e = end;
        s.a *= self.opacity;
        e.a *= self.opacity;
        if s.a <= 0.001 && e.a <= 0.001 {
            return;
        }
        let world = self.to_world_rect(local_rect);
        if !world.intersects(&self.clip_rect) {
            return;
        }
        self.draw_list.push_quad(
            QuadCmd {
                rect: world,
                bg_color: s,
                bg_color_end: e,
                gradient_angle: angle_deg.to_radians(),
                border_color: Color::TRANSPARENT,
                corner_radius,
                border_width: 0.0,
                border_sides: 0,
                shadow_blur: 0.0,
                clip_rect: self.clip_rect,
                clip_radius: self.clip_radius,
            },
            self.z_index,
        );
    }

    pub fn rect_border(
        &mut self,
        local_rect: Rect,
        bg: Color,
        border_w: f32,
        border_color: Color,
        corner_radius: f32,
    ) {
        let mut bg_c = bg;
        let mut bd_c = border_color;
        bg_c.a *= self.opacity;
        bd_c.a *= self.opacity;
        if bg_c.a <= 0.001 && (border_w <= 0.0 || bd_c.a <= 0.001) {
            return;
        }
        let world = self.to_world_rect(local_rect);
        if !world.intersects(&self.clip_rect) {
            return;
        }
        self.draw_list.push_quad(
            QuadCmd {
                rect: world,
                bg_color: bg_c,
                bg_color_end: bg_c,
                gradient_angle: 0.0,
                border_color: bd_c,
                corner_radius,
                border_width: border_w.max(0.0),
                border_sides: if border_w > 0.0 { BORDER_ALL } else { 0 },
                shadow_blur: 0.0,
                clip_rect: self.clip_rect,
                clip_radius: self.clip_radius,
            },
            self.z_index,
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub fn text(
        &mut self,
        x: f32,
        y: f32,
        max_w: f32,
        text: &str,
        font_size: f32,
        color: Color,
        bold: bool,
        mono: bool,
    ) {
        self.text_aligned(
            Rect::new(x, y, max_w.max(1.0), (font_size * 1.4).ceil()),
            text,
            font_size,
            color,
            bold,
            mono,
            TextAlign::Left,
            TextOverflow::Clip,
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub fn text_aligned(
        &mut self,
        local_rect: Rect,
        text: &str,
        font_size: f32,
        color: Color,
        bold: bool,
        mono: bool,
        align: TextAlign,
        overflow: TextOverflow,
    ) {
        if text.is_empty() {
            return;
        }
        let mut c = color;
        c.a *= self.opacity;
        if c.a <= 0.001 {
            return;
        }
        let world = self.to_world_rect(local_rect);
        if !world.intersects(&self.clip_rect) {
            return;
        }
        self.draw_list.push_text_styled(
            world,
            text,
            c,
            font_size,
            bold,
            mono,
            align,
            overflow,
            self.clip_rect,
            self.clip_radius,
            self.z_index,
        );
    }

    #[inline]
    fn push_op(&mut self, op: CanvasOp) {
        if let Some(cmd) = op.to_vector_cmd(
            (self.rect.x, self.rect.y),
            self.clip_rect,
            self.clip_radius,
            self.opacity,
        ) {
            self.draw_list.push_vector(cmd, self.z_index);
        }
    }

    pub fn vectors<F: FnOnce(&mut CanvasPainter)>(&mut self, f: F) {
        let mut painter = CanvasPainter::new();
        f(&mut painter);
        let origin = (self.rect.x, self.rect.y);
        for op in painter.finish() {
            if let Some(cmd) =
                op.to_vector_cmd(origin, self.clip_rect, self.clip_radius, self.opacity)
            {
                self.draw_list.push_vector(cmd, self.z_index);
            }
        }
    }

    pub fn line(&mut self, p0: (f32, f32), p1: (f32, f32), width: f32, color: Color) {
        self.push_op(CanvasOp::Line {
            p0,
            p1,
            width,
            color,
        });
    }

    pub fn polyline(&mut self, points: &[(f32, f32)], width: f32, color: Color, closed: bool) {
        if points.len() < 2 {
            return;
        }
        for pair in points.windows(2) {
            self.line(pair[0], pair[1], width, color);
        }
        if closed && points.len() >= 3 {
            self.line(points[points.len() - 1], points[0], width, color);
        }
    }

    pub fn circle_fill(&mut self, center: (f32, f32), radius: f32, fill: Color) {
        self.circle(center, radius, fill, 0.0, Color::TRANSPARENT);
    }

    pub fn circle_stroke(&mut self, center: (f32, f32), radius: f32, width: f32, stroke: Color) {
        self.circle(center, radius, Color::TRANSPARENT, width, stroke);
    }

    pub fn circle(
        &mut self,
        center: (f32, f32),
        radius: f32,
        fill: Color,
        stroke_width: f32,
        stroke: Color,
    ) {
        self.push_op(CanvasOp::Circle {
            center,
            radius,
            fill,
            stroke_width,
            stroke,
        });
    }

    pub fn arc(
        &mut self,
        center: (f32, f32),
        radius: f32,
        start_deg: f32,
        sweep_deg: f32,
        stroke_width: f32,
        stroke: Color,
    ) {
        self.push_op(CanvasOp::Arc {
            center,
            radius,
            start_rad: start_deg.to_radians(),
            sweep_rad: sweep_deg.to_radians(),
            stroke_width,
            stroke,
        });
    }

    pub fn triangle(
        &mut self,
        p0: (f32, f32),
        p1: (f32, f32),
        p2: (f32, f32),
        fill: Color,
        stroke_width: f32,
        stroke: Color,
    ) {
        self.push_op(CanvasOp::Triangle {
            p0,
            p1,
            p2,
            fill,
            stroke_width,
            stroke,
        });
    }

    pub fn polygon_fill(&mut self, points: &[(f32, f32)], fill: Color) {
        if points.len() < 3 {
            return;
        }
        let anchor = points[0];
        for i in 1..(points.len() - 1) {
            self.triangle(anchor, points[i], points[i + 1], fill, 0.0, Color::TRANSPARENT);
        }
    }

    pub fn quad_bezier(
        &mut self,
        p0: (f32, f32),
        ctrl: (f32, f32),
        p2: (f32, f32),
        width: f32,
        color: Color,
    ) {
        self.push_op(CanvasOp::QuadBezier {
            p0,
            ctrl,
            p2,
            width,
            color,
        });
    }

    pub fn cubic_bezier(
        &mut self,
        p0: (f32, f32),
        c1: (f32, f32),
        c2: (f32, f32),
        p3: (f32, f32),
        width: f32,
        color: Color,
    ) {
        const SEGMENTS: usize = 16;
        let mut prev = p0;
        for step in 1..=SEGMENTS {
            let t = step as f32 / SEGMENTS as f32;
            let u = 1.0 - t;
            let uu = u * u;
            let tt = t * t;
            let w0 = uu * u;
            let w1 = 3.0 * uu * t;
            let w2 = 3.0 * u * tt;
            let w3 = tt * t;
            let pt = (
                w0 * p0.0 + w1 * c1.0 + w2 * c2.0 + w3 * p3.0,
                w0 * p0.1 + w1 * c1.1 + w2 * c2.1 + w3 * p3.1,
            );
            self.line(prev, pt, width, color);
            prev = pt;
        }
    }

    pub fn area_chart(
        &mut self,
        points: &[(f32, f32)],
        baseline_y: f32,
        fill: Color,
        stroke_width: f32,
        stroke: Color,
    ) {
        if points.len() < 2 {
            return;
        }
        if fill.a > 0.001 {
            for pair in points.windows(2) {
                let a = pair[0];
                let b = pair[1];
                let a0 = (a.0, baseline_y);
                let b0 = (b.0, baseline_y);
                self.triangle(a, b, b0, fill, 0.0, Color::TRANSPARENT);
                self.triangle(a, b0, a0, fill, 0.0, Color::TRANSPARENT);
            }
        }
        if stroke_width > 0.0 && stroke.a > 0.001 {
            self.polyline(points, stroke_width, stroke, false);
        }
    }
}

/// Shareable custom paint closure evaluated during draw-list collection after layout completes.
#[derive(Clone)]
pub struct CustomPainter(Arc<dyn Fn(&mut PaintCtx<'_>) + Send + Sync>);

impl CustomPainter {
    pub fn new<F: Fn(&mut PaintCtx<'_>) + Send + Sync + 'static>(f: F) -> Self {
        Self(Arc::new(f))
    }

    #[inline]
    pub fn paint(&self, ctx: &mut PaintCtx<'_>) {
        (self.0)(ctx);
    }
}

impl fmt::Debug for CustomPainter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "CustomPainter(<fn>)")
    }
}

/// Shareable predicate receiving `(local_x, local_y, bounds_rect)` for non-rectangular hit-testing.
#[derive(Clone)]
pub struct CustomHitTest(Arc<dyn Fn(f32, f32, Rect) -> bool + Send + Sync>);

impl CustomHitTest {
    pub fn new<F: Fn(f32, f32, Rect) -> bool + Send + Sync + 'static>(f: F) -> Self {
        Self(Arc::new(f))
    }

    #[inline]
    pub fn contains(&self, local_x: f32, local_y: f32, rect: Rect) -> bool {
        (self.0)(local_x, local_y, rect)
    }
}

impl fmt::Debug for CustomHitTest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "CustomHitTest(<fn>)")
    }
}

/// Hit-test geometry override for custom controls (circles, rotary dials, donut rings, rounded pills, polygons).
#[derive(Debug, Clone)]
pub enum HitRegion {
    Rect,
    Circle,
    Ring { inner_ratio: f32 },
    RoundedRect(f32),
    Custom(CustomHitTest),
}

impl HitRegion {
    pub fn contains(&self, x: f32, y: f32, rect: Rect) -> bool {
        if rect.w <= 0.0 || rect.h <= 0.0 || !rect.contains(x, y) {
            return false;
        }
        match self {
            Self::Rect => true,
            Self::Circle => {
                let rx = rect.w * 0.5;
                let ry = rect.h * 0.5;
                let dx = (x - (rect.x + rx)) / rx.max(1e-4);
                let dy = (y - (rect.y + ry)) / ry.max(1e-4);
                dx * dx + dy * dy <= 1.0
            }
            Self::Ring { inner_ratio } => {
                let rx = rect.w * 0.5;
                let ry = rect.h * 0.5;
                let dx = (x - (rect.x + rx)) / rx.max(1e-4);
                let dy = (y - (rect.y + ry)) / ry.max(1e-4);
                let d2 = dx * dx + dy * dy;
                let inner = inner_ratio.clamp(0.0, 0.99);
                d2 <= 1.0 && d2 >= inner * inner
            }
            Self::RoundedRect(radius) => {
                let r = radius.clamp(0.0, (rect.w * 0.5).min(rect.h * 0.5));
                if r <= 0.0 {
                    return true;
                }
                let cx = rect.x + rect.w * 0.5;
                let cy = rect.y + rect.h * 0.5;
                let qx = (x - cx).abs() - (rect.w * 0.5 - r);
                let qy = (y - cy).abs() - (rect.h * 0.5 - r);
                if qx > 0.0 && qy > 0.0 {
                    qx * qx + qy * qy <= r * r
                } else {
                    true
                }
            }
            Self::Custom(pred) => pred.contains(x - rect.x, y - rect.y, rect),
        }
    }
}

/// Composable widget contract allowing custom structs/builders to participate directly in `.child_widget(...)`.
pub trait ZWidget {
    fn render(self, theme: &ZTheme) -> Element;
}
