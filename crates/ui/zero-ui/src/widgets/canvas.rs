use zero_ui_core::{
    box_el, canvas_el, col, text, A11yRole, ActionId, CanvasPainter, Color, CursorKind, Element,
    ZTheme,
};

/// Declarative GPU 2D vector canvas backed by instanced SDF rendering (120fps).
pub fn z_canvas<F: FnOnce(&mut CanvasPainter)>(draw: F) -> Element {
    canvas_el(draw)
}

/// Industrial 240/270-degree circular gauge built with GPU SDF arc primitives and centered numeric readout.
pub fn z_radial_gauge(
    label: &str,
    value_text: &str,
    ratio: f32,
    size: f32,
    accent: Color,
    theme: &ZTheme,
) -> Element {
    let sz = size.max(48.0);
    let clamped = ratio.clamp(0.0, 1.0);
    let stroke_w = (sz * 0.085).clamp(4.0, 12.0);
    let radius = (sz * 0.5 - stroke_w - 2.0).max(8.0);
    let center = (sz * 0.5, sz * 0.5);
    let start_deg = 135.0;
    let total_sweep = 270.0;
    let active_sweep = total_sweep * clamped;
    let track_color = theme.border_default;

    let canvas = z_canvas(|p| {
        p.arc(center, radius, start_deg, total_sweep, stroke_w, track_color);
        if clamped > 0.002 {
            p.arc(center, radius, start_deg, active_sweep, stroke_w, accent);
            let end_rad = (start_deg + active_sweep).to_radians();
            let tip = (
                center.0 + radius * end_rad.cos(),
                center.1 + radius * end_rad.sin(),
            );
            p.circle_fill(tip, (stroke_w * 0.48).max(2.0), accent);
        }
    })
    .absolute()
    .top(0.0)
    .left(0.0)
    .w(sz)
    .h(sz);

    let mut overlay = col()
        .fill()
        .items_center()
        .justify_center()
        .gap(1.0)
        .child(
            text(value_text)
                .font_size((sz * 0.17).clamp(11.0, 22.0))
                .bold()
                .mono()
                .color(theme.text_primary),
        );
    if !label.is_empty() {
        overlay = overlay.child(
            text(label)
                .font_size((sz * 0.11).clamp(9.5, 13.0))
                .color(theme.text_muted),
        );
    }

    box_el()
        .w(sz)
        .h(sz)
        .no_shrink()
        .a11y_role(A11yRole::Group)
        .a11y_label(label)
        .a11y_value(value_text)
        .child(canvas)
        .child(overlay)
}

/// GPU-accelerated normalized line/area chart widget for real-time telemetry and metrics.
pub fn z_sparkline(
    samples: &[f32],
    width: f32,
    height: f32,
    color: Color,
    fill_area: bool,
    theme: &ZTheme,
) -> Element {
    let w = width.max(40.0);
    let h = height.max(24.0);
    let border = theme.border_subtle;
    let grid_line = theme.border_default.with_alpha(0.45);
    let bg = theme.bg_input;

    let canvas = z_canvas(|p| {
        let pad_x = 6.0;
        let pad_y = 5.0;
        let mid_y = h * 0.5;
        p.line((pad_x, mid_y), (w - pad_x, mid_y), 1.0, grid_line);

        if samples.len() >= 2 {
            let mut min_v = f32::INFINITY;
            let mut max_v = f32::NEG_INFINITY;
            for &s in samples {
                if s.is_finite() {
                    min_v = min_v.min(s);
                    max_v = max_v.max(s);
                }
            }
            if !min_v.is_finite() || !max_v.is_finite() {
                return;
            }
            let span = (max_v - min_v).max(1e-4);
            let inner_w = (w - pad_x * 2.0).max(1.0);
            let inner_h = (h - pad_y * 2.0).max(1.0);
            let last_idx = (samples.len() - 1) as f32;
            let mut pts = Vec::with_capacity(samples.len());
            for (i, &v) in samples.iter().enumerate() {
                let norm = ((v - min_v) / span).clamp(0.0, 1.0);
                let px = pad_x + (i as f32 / last_idx) * inner_w;
                let py = pad_y + (1.0 - norm) * inner_h;
                pts.push((px, py));
            }
            if fill_area {
                p.area_chart(&pts, h - pad_y, color.with_alpha(0.18), 1.8, color);
            } else {
                p.polyline(&pts, 1.8, color, false);
            }
            if let Some(&last) = pts.last() {
                p.circle_fill(last, 2.8, color);
            }
        }
    })
    .w(w)
    .h(h)
    .no_shrink()
    .rounded(theme.radius_md)
    .bg(bg)
    .border(1.0, border)
    .clip();

    canvas
}

/// Interactive draggable rotary dial knob with normalized value `0.0..=1.0`.
pub fn z_knob(
    label: &str,
    value_norm: f32,
    size: f32,
    action: ActionId,
    theme: &ZTheme,
) -> Element {
    let sz = size.max(40.0);
    let val = value_norm.clamp(0.0, 1.0);
    let center = (sz * 0.5, sz * 0.5);
    let outer_r = (sz * 0.5 - 5.0).max(10.0);
    let inner_r = (outer_r * 0.64).max(6.0);
    let start_deg = 135.0;
    let total_sweep = 270.0;
    let cur_deg = start_deg + total_sweep * val;
    let cur_rad = cur_deg.to_radians();
    let accent = theme.primary_accent;
    let track = theme.border_default;
    let knob_fill = theme.bg_card;
    let knob_border = theme.border_default;

    let dial = z_canvas(|p| {
        p.arc(center, outer_r, start_deg, total_sweep, 3.0, track);
        if val > 0.002 {
            p.arc(center, outer_r, start_deg, total_sweep * val, 3.0, accent);
        }
        p.circle(center, inner_r, knob_fill, 1.2, knob_border);
        let p_in = (
            center.0 + inner_r * 0.25 * cur_rad.cos(),
            center.1 + inner_r * 0.25 * cur_rad.sin(),
        );
        let p_out = (
            center.0 + (inner_r - 2.0) * cur_rad.cos(),
            center.1 + (inner_r - 2.0) * cur_rad.sin(),
        );
        p.line(p_in, p_out, 2.2, accent);
    })
    .w(sz)
    .h(sz)
    .no_shrink()
    .hit_circle()
    .cursor(CursorKind::Pointer)
    .a11y_role(A11yRole::Slider)
    .a11y_label(label)
    .a11y_numeric(val as f64)
    .on_drag(action);

    if label.is_empty() {
        dial
    } else {
        col()
            .items_center()
            .gap(4.0)
            .child(dial)
            .child(text(label).font_size(theme.font_size_sm).color(theme.text_muted))
    }
}

/// Responsive flex-width sparkline chart powered by `Element::custom_paint` that adapts to computed Taffy layout bounds.
pub fn z_sparkline_auto(
    samples: Vec<f32>,
    height: f32,
    color: Color,
    fill_area: bool,
    theme: &ZTheme,
) -> Element {
    let h = height.max(24.0);
    let grid_line = theme.border_default.with_alpha(0.45);
    let hover_color = color.lighten(0.18);

    box_el()
        .w_full()
        .h(h)
        .rounded(theme.radius_md)
        .bg(theme.bg_input)
        .border(1.0, theme.border_subtle)
        .hover_border(theme.primary_accent)
        .clip()
        .custom_paint(move |ctx| {
            let w = ctx.rect.w;
            let ch = ctx.rect.h;
            if w <= 12.0 || ch <= 12.0 {
                return;
            }
            let pad_x = 6.0;
            let pad_y = 5.0;
            ctx.line((pad_x, ch * 0.5), (w - pad_x, ch * 0.5), 1.0, grid_line);
            if samples.len() < 2 {
                return;
            }
            let mut min_v = f32::INFINITY;
            let mut max_v = f32::NEG_INFINITY;
            for &s in &samples {
                if s.is_finite() {
                    min_v = min_v.min(s);
                    max_v = max_v.max(s);
                }
            }
            if !min_v.is_finite() || !max_v.is_finite() {
                return;
            }
            let span = (max_v - min_v).max(1e-4);
            let inner_w = (w - pad_x * 2.0).max(1.0);
            let inner_h = (ch - pad_y * 2.0).max(1.0);
            let last_idx = (samples.len() - 1) as f32;
            let line_col = if ctx.is_hovered { hover_color } else { color };

            let mut pts = Vec::with_capacity(samples.len());
            for (i, &v) in samples.iter().enumerate() {
                let norm = ((v - min_v) / span).clamp(0.0, 1.0);
                pts.push((
                    pad_x + (i as f32 / last_idx) * inner_w,
                    pad_y + (1.0 - norm) * inner_h,
                ));
            }
            if fill_area {
                ctx.area_chart(&pts, ch - pad_y, line_col.with_alpha(0.18), 1.8, line_col);
            } else {
                ctx.polyline(&pts, 1.8, line_col, false);
            }
            if let Some(&last) = pts.last() {
                ctx.circle_fill(last, if ctx.is_hovered { 3.5 } else { 2.8 }, line_col);
            }
        })
}

/// Multi-segment GPU SDF donut chart with ring-exact non-rectangular hit-testing.
pub fn z_donut_chart(
    slices: Vec<(f32, Color)>,
    size: f32,
    thickness: f32,
    action: Option<ActionId>,
    theme: &ZTheme,
) -> Element {
    let sz = size.max(48.0);
    let sw = thickness.clamp(4.0, sz * 0.42);
    let outer_r = (sz * 0.5).max(1.0);
    let inner_ratio = ((outer_r - sw) / outer_r).clamp(0.1, 0.92);
    let track_color = theme.border_subtle;

    let mut el = box_el()
        .w(sz)
        .h(sz)
        .no_shrink()
        .hit_ring(inner_ratio)
        .a11y_role(A11yRole::Group)
        .a11y_label("Donut Chart")
        .custom_paint(move |ctx| {
            let c = (ctx.rect.w * 0.5, ctx.rect.h * 0.5);
            let r = (ctx.rect.w.min(ctx.rect.h) * 0.5 - sw * 0.5 - 1.5).max(4.0);
            ctx.arc(c, r, 0.0, 360.0, sw, track_color);

            let total: f32 = slices
                .iter()
                .map(|(v, _)| if v.is_finite() && *v > 0.0 { *v } else { 0.0 })
                .sum();
            if total <= 1e-5 {
                return;
            }
            let gap_deg = if slices.len() > 1 { 2.0 } else { 0.0 };
            let mut start_deg = -90.0f32;
            for &(val, col) in &slices {
                if !val.is_finite() || val <= 0.0 {
                    continue;
                }
                let raw_sweep = (val / total) * 360.0;
                let sweep = (raw_sweep - gap_deg).max(0.5);
                let eff_w = if ctx.is_hovered { sw + 1.5 } else { sw };
                ctx.arc(c, r, start_deg, sweep, eff_w, col);
                start_deg += raw_sweep;
            }
        });

    if let Some(act) = action {
        el = el.cursor(CursorKind::Pointer).on_click(act);
    }
    el
}
