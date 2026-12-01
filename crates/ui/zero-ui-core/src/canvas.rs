use crate::draw::Rect;
use crate::theme::Color;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum VectorKind {
    Line = 0,
    Circle = 1,
    Arc = 2,
    Triangle = 3,
    QuadBezier = 4,
}

#[derive(Debug, Clone, Copy)]
pub struct VectorCmd {
    pub bounds: Rect,
    pub p0: [f32; 2],
    pub p1: [f32; 2],
    pub p2: [f32; 2],
    pub fill_color: Color,
    pub stroke_color: Color,
    pub stroke_width: f32,
    pub clip_rect: Rect,
    pub clip_radius: f32,
    pub kind: VectorKind,
}

#[derive(Debug, Clone)]
pub enum CanvasOp {
    Line {
        p0: (f32, f32),
        p1: (f32, f32),
        width: f32,
        color: Color,
    },
    Circle {
        center: (f32, f32),
        radius: f32,
        fill: Color,
        stroke_width: f32,
        stroke: Color,
    },
    Arc {
        center: (f32, f32),
        radius: f32,
        start_rad: f32,
        sweep_rad: f32,
        stroke_width: f32,
        stroke: Color,
    },
    Triangle {
        p0: (f32, f32),
        p1: (f32, f32),
        p2: (f32, f32),
        fill: Color,
        stroke_width: f32,
        stroke: Color,
    },
    QuadBezier {
        p0: (f32, f32),
        ctrl: (f32, f32),
        p2: (f32, f32),
        width: f32,
        color: Color,
    },
}

#[inline]
fn fade_color(mut c: Color, opacity: f32) -> Color {
    c.a *= opacity;
    c
}

impl CanvasOp {
    /// Converts a local canvas operation into a clipped world-space `VectorCmd`.
    pub fn to_vector_cmd(
        &self,
        origin: (f32, f32),
        clip_rect: Rect,
        clip_radius: f32,
        opacity: f32,
    ) -> Option<VectorCmd> {
        let (ox, oy) = origin;
        match *self {
            Self::Line {
                p0,
                p1,
                width,
                color,
            } => {
                let stroke = fade_color(color, opacity);
                if width <= 0.0 || stroke.a <= 0.001 {
                    return None;
                }
                let ax = ox + p0.0;
                let ay = oy + p0.1;
                let bx = ox + p1.0;
                let by = oy + p1.1;
                let pad = width * 0.5 + 2.0;
                let min_x = ax.min(bx) - pad;
                let min_y = ay.min(by) - pad;
                let bounds = Rect::new(
                    min_x,
                    min_y,
                    (ax - bx).abs() + pad * 2.0,
                    (ay - by).abs() + pad * 2.0,
                );
                if !bounds.intersects(&clip_rect) {
                    return None;
                }
                Some(VectorCmd {
                    bounds,
                    p0: [ax, ay],
                    p1: [bx, by],
                    p2: [0.0, 0.0],
                    fill_color: Color::TRANSPARENT,
                    stroke_color: stroke,
                    stroke_width: width,
                    clip_rect,
                    clip_radius,
                    kind: VectorKind::Line,
                })
            }
            Self::Circle {
                center,
                radius,
                fill,
                stroke_width,
                stroke,
            } => {
                let f_col = fade_color(fill, opacity);
                let s_col = fade_color(stroke, opacity);
                let sw = stroke_width.max(0.0);
                if radius <= 0.0 || (f_col.a <= 0.001 && (sw <= 0.0 || s_col.a <= 0.001)) {
                    return None;
                }
                let cx = ox + center.0;
                let cy = oy + center.1;
                let pad = radius + sw * 0.5 + 2.0;
                let bounds = Rect::new(cx - pad, cy - pad, pad * 2.0, pad * 2.0);
                if !bounds.intersects(&clip_rect) {
                    return None;
                }
                Some(VectorCmd {
                    bounds,
                    p0: [cx, cy],
                    p1: [radius, 0.0],
                    p2: [0.0, 0.0],
                    fill_color: f_col,
                    stroke_color: s_col,
                    stroke_width: sw,
                    clip_rect,
                    clip_radius,
                    kind: VectorKind::Circle,
                })
            }
            Self::Arc {
                center,
                radius,
                start_rad,
                sweep_rad,
                stroke_width,
                stroke,
            } => {
                let s_col = fade_color(stroke, opacity);
                if radius <= 0.0
                    || stroke_width <= 0.0
                    || sweep_rad.abs() <= 0.0001
                    || s_col.a <= 0.001
                {
                    return None;
                }
                let cx = ox + center.0;
                let cy = oy + center.1;
                let pad = radius + stroke_width * 0.5 + 2.0;
                let bounds = Rect::new(cx - pad, cy - pad, pad * 2.0, pad * 2.0);
                if !bounds.intersects(&clip_rect) {
                    return None;
                }
                let mid_angle = start_rad + sweep_rad * 0.5;
                let half_aperture = (sweep_rad.abs() * 0.5).clamp(0.001, std::f32::consts::PI);
                Some(VectorCmd {
                    bounds,
                    p0: [cx, cy],
                    p1: [radius, mid_angle],
                    p2: [half_aperture, 0.0],
                    fill_color: Color::TRANSPARENT,
                    stroke_color: s_col,
                    stroke_width,
                    clip_rect,
                    clip_radius,
                    kind: VectorKind::Arc,
                })
            }
            Self::Triangle {
                p0,
                p1,
                p2,
                fill,
                stroke_width,
                stroke,
            } => {
                let f_col = fade_color(fill, opacity);
                let s_col = fade_color(stroke, opacity);
                let sw = stroke_width.max(0.0);
                if f_col.a <= 0.001 && (sw <= 0.0 || s_col.a <= 0.001) {
                    return None;
                }
                let ax = ox + p0.0;
                let ay = oy + p0.1;
                let bx = ox + p1.0;
                let by = oy + p1.1;
                let cx = ox + p2.0;
                let cy = oy + p2.1;
                let pad = sw * 0.5 + 2.0;
                let min_x = ax.min(bx).min(cx) - pad;
                let max_x = ax.max(bx).max(cx) + pad;
                let min_y = ay.min(by).min(cy) - pad;
                let max_y = ay.max(by).max(cy) + pad;
                let bounds = Rect::new(min_x, min_y, max_x - min_x, max_y - min_y);
                if !bounds.intersects(&clip_rect) {
                    return None;
                }
                Some(VectorCmd {
                    bounds,
                    p0: [ax, ay],
                    p1: [bx, by],
                    p2: [cx, cy],
                    fill_color: f_col,
                    stroke_color: s_col,
                    stroke_width: sw,
                    clip_rect,
                    clip_radius,
                    kind: VectorKind::Triangle,
                })
            }
            Self::QuadBezier {
                p0,
                ctrl,
                p2,
                width,
                color,
            } => {
                let stroke = fade_color(color, opacity);
                if width <= 0.0 || stroke.a <= 0.001 {
                    return None;
                }
                let ax = ox + p0.0;
                let ay = oy + p0.1;
                let cx = ox + ctrl.0;
                let cy = oy + ctrl.1;
                let bx = ox + p2.0;
                let by = oy + p2.1;
                let pad = width * 0.5 + 2.0;
                let min_x = ax.min(cx).min(bx) - pad;
                let max_x = ax.max(cx).max(bx) + pad;
                let min_y = ay.min(cy).min(by) - pad;
                let max_y = ay.max(cy).max(by) + pad;
                let bounds = Rect::new(min_x, min_y, max_x - min_x, max_y - min_y);
                if !bounds.intersects(&clip_rect) {
                    return None;
                }
                Some(VectorCmd {
                    bounds,
                    p0: [ax, ay],
                    p1: [cx, cy],
                    p2: [bx, by],
                    fill_color: Color::TRANSPARENT,
                    stroke_color: stroke,
                    stroke_width: width,
                    clip_rect,
                    clip_radius,
                    kind: VectorKind::QuadBezier,
                })
            }
        }
    }
}

/// Retained-free fluent builder recording GPU 2D SDF vector primitives in element-local coordinates.
#[derive(Debug, Default)]
pub struct CanvasPainter {
    ops: Vec<CanvasOp>,
}

impl CanvasPainter {
    pub fn new() -> Self {
        Self { ops: Vec::new() }
    }

    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            ops: Vec::with_capacity(capacity),
        }
    }

    pub fn finish(self) -> Vec<CanvasOp> {
        self.ops
    }

    pub fn ops(&self) -> &[CanvasOp] {
        &self.ops
    }

    pub fn line(&mut self, p0: (f32, f32), p1: (f32, f32), width: f32, color: Color) {
        self.ops.push(CanvasOp::Line {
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

    pub fn circle_stroke(
        &mut self,
        center: (f32, f32),
        radius: f32,
        width: f32,
        stroke: Color,
    ) {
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
        self.ops.push(CanvasOp::Circle {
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
        self.ops.push(CanvasOp::Arc {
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
        self.ops.push(CanvasOp::Triangle {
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
        self.ops.push(CanvasOp::QuadBezier {
            p0,
            ctrl,
            p2,
            width,
            color,
        });
    }

    /// Evaluates a cubic Bezier curve into smooth SDF polyline segments.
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

    /// Renders a filled area chart under `points` down to `baseline_y` plus an optional top stroke.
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

    pub fn rect_stroke(&mut self, x: f32, y: f32, w: f32, h: f32, stroke_width: f32, color: Color) {
        let pts = [(x, y), (x + w, y), (x + w, y + h), (x, y + h)];
        self.polyline(&pts, stroke_width, color, true);
    }
}
