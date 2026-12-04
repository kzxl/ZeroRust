//! 2D vector shape stroke primitives (`bezier`, `ellipse`, `rect`, `polygon`).

/// Generates screen-space polyline strokes for geometric primitives (`bezier`, `ellipse`, `rect`, `polygon`).
pub fn build_shape_strokes(
    shape: &str,
    points: &[[i32; 2]],
    rect: Option<[i32; 4]>,
    fill: bool,
    segments: usize,
    fill_spacing: i32,
) -> Result<Vec<Vec<[i32; 2]>>, String> {
    let kind = shape.trim().to_ascii_lowercase();
    let spacing = if fill_spacing > 0 { fill_spacing } else { 4 }.max(2);
    let mut strokes = Vec::new();

    match kind.as_str() {
        "bezier" => {
            if points.len() < 3 {
                return Err("invalid_argument: bezier shape requires >= 3 control points".into());
            }
            let segs = if segments > 0 { segments } else { 24 }.clamp(8, 120);
            let mut curve = vec![points[0]];
            let mut idx = 0usize;
            while idx + 3 < points.len() {
                append_cubic(&mut curve, points[idx], points[idx + 1], points[idx + 2], points[idx + 3], segs);
                idx += 3;
            }
            let rem = points.len() - 1 - idx;
            if rem == 2 {
                append_quadratic(&mut curve, points[idx], points[idx + 1], points[idx + 2], segs);
            } else if rem == 1 {
                curve.push(points[idx + 1]);
            }
            strokes.push(curve);
            Ok(strokes)
        }
        "ellipse" => {
            let (rx, ry, rw, rh) = resolve_bounds(rect, points);
            if rw < 2 || rh < 2 {
                return Err(
                    "invalid_argument: ellipse requires rect or 2 points with width/height >= 2".into(),
                );
            }
            let segs = if segments > 0 { segments } else { 36 }.clamp(12, 120);
            let cx = rx as f64 + rw as f64 / 2.0;
            let cy = ry as f64 + rh as f64 / 2.0;
            let a = rw as f64 / 2.0;
            let b = rh as f64 / 2.0;

            let mut outline = Vec::with_capacity(segs + 1);
            for k in 0..=segs {
                let ang = (2.0 * std::f64::consts::PI * k as f64) / segs as f64;
                outline.push([
                    (cx + a * ang.cos()).round() as i32,
                    (cy + b * ang.sin()).round() as i32,
                ]);
            }
            strokes.push(outline);

            if fill {
                let mut y = ry + spacing;
                while y <= ry + rh - spacing {
                    let ny = (y as f64 - cy) / b;
                    if ny.abs() < 1.0 {
                        let dx = a * (1.0 - ny * ny).sqrt();
                        let x0 = (cx - dx).round() as i32;
                        let x1 = (cx + dx).round() as i32;
                        if x1 > x0 {
                            strokes.push(vec![[x0, y], [x1, y]]);
                        }
                    }
                    y += spacing;
                }
            }
            Ok(strokes)
        }
        "rect" => {
            let (rx, ry, rw, rh) = resolve_bounds(rect, points);
            if rw < 1 || rh < 1 {
                return Err("invalid_argument: rect requires rect [x,y,w,h] or 2 points".into());
            }
            strokes.push(vec![
                [rx, ry],
                [rx + rw, ry],
                [rx + rw, ry + rh],
                [rx, ry + rh],
                [rx, ry],
            ]);
            if fill && rw >= 3 {
                let mut y = ry + spacing;
                while y <= ry + rh - spacing {
                    strokes.push(vec![[rx + 1, y], [rx + rw - 1, y]]);
                    y += spacing;
                }
            }
            Ok(strokes)
        }
        "polygon" => {
            if points.len() < 3 {
                return Err("invalid_argument: polygon shape requires >= 3 points".into());
            }
            let mut poly = points.to_vec();
            poly.push(points[0]);
            strokes.push(poly);
            Ok(strokes)
        }
        _ => Err(format!("invalid_argument: unsupported shape '{shape}'")),
    }
}

fn resolve_bounds(rect: Option<[i32; 4]>, points: &[[i32; 2]]) -> (i32, i32, i32, i32) {
    if let Some([x, y, w, h]) = rect {
        return (x, y, w, h);
    }
    if points.len() >= 2 {
        let (x0, y0) = (points[0][0], points[0][1]);
        let (x1, y1) = (points[1][0], points[1][1]);
        return (x0.min(x1), y0.min(y1), (x1 - x0).abs(), (y1 - y0).abs());
    }
    (0, 0, 0, 0)
}

fn append_quadratic(out: &mut Vec<[i32; 2]>, p0: [i32; 2], p1: [i32; 2], p2: [i32; 2], segs: usize) {
    for s in 1..=segs {
        let t = s as f64 / segs as f64;
        let u = 1.0 - t;
        let x = (u * u * p0[0] as f64 + 2.0 * u * t * p1[0] as f64 + t * t * p2[0] as f64).round() as i32;
        let y = (u * u * p0[1] as f64 + 2.0 * u * t * p1[1] as f64 + t * t * p2[1] as f64).round() as i32;
        out.push([x, y]);
    }
}

fn append_cubic(
    out: &mut Vec<[i32; 2]>,
    p0: [i32; 2],
    p1: [i32; 2],
    p2: [i32; 2],
    p3: [i32; 2],
    segs: usize,
) {
    for s in 1..=segs {
        let t = s as f64 / segs as f64;
        let u = 1.0 - t;
        let u2 = u * u;
        let t2 = t * t;
        let x = (u2 * u * p0[0] as f64
            + 3.0 * u2 * t * p1[0] as f64
            + 3.0 * u * t2 * p2[0] as f64
            + t2 * t * p3[0] as f64)
            .round() as i32;
        let y = (u2 * u * p0[1] as f64
            + 3.0 * u2 * t * p1[1] as f64
            + 3.0 * u * t2 * p2[1] as f64
            + t2 * t * p3[1] as f64)
            .round() as i32;
        out.push([x, y]);
    }
}
