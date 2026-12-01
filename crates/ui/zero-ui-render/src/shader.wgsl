struct Globals {
    screen_size: vec2<f32>,
    is_srgb: u32,
    _pad: u32,
};

@group(0) @binding(0)
var<uniform> globals: Globals;

// ============================================================
// Pipeline 1: Instanced SDF Rounded Rect + Border + Clip Rect
// ============================================================

struct QuadIn {
    @builtin(vertex_index) v_idx: u32,
    @location(0) rect: vec4<f32>,
    @location(1) bg_color: vec4<f32>,
    @location(2) border_color: vec4<f32>,
    @location(3) clip_rect: vec4<f32>,
    @location(4) params: vec4<f32>, // x = corner_radius, y = border_width, z = border_sides (bw>0) or shadow_blur (bw==0), w = clip_radius
    @location(5) bg_color_end: vec4<f32>,
    @location(6) grad_dir: vec2<f32>,
};

struct QuadOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) local_pos: vec2<f32>,
    @location(1) @interpolate(flat) half_size: vec2<f32>,
    @location(2) @interpolate(flat) bg_color: vec4<f32>,
    @location(3) @interpolate(flat) border_color: vec4<f32>,
    @location(4) @interpolate(flat) clip_rect: vec4<f32>,
    @location(5) @interpolate(flat) params: vec4<f32>,
    @location(6) screen_px: vec2<f32>,
    @location(7) @interpolate(flat) bg_color_end: vec4<f32>,
    @location(8) @interpolate(flat) grad_dir: vec2<f32>,
};

fn unit_corner(v_idx: u32) -> vec2<f32> {
    switch (v_idx) {
        case 0u: { return vec2<f32>(0.0, 0.0); }
        case 1u: { return vec2<f32>(1.0, 0.0); }
        case 2u: { return vec2<f32>(0.0, 1.0); }
        case 3u: { return vec2<f32>(1.0, 0.0); }
        case 4u: { return vec2<f32>(1.0, 1.0); }
        default: { return vec2<f32>(0.0, 1.0); }
    }
}

@vertex
fn vs_quad(in: QuadIn) -> QuadOut {
    let corner = unit_corner(in.v_idx);
    let px = in.rect.xy + corner * in.rect.zw;
    let ndc = vec2<f32>(
        (px.x / globals.screen_size.x) * 2.0 - 1.0,
        1.0 - (px.y / globals.screen_size.y) * 2.0
    );

    var out: QuadOut;
    out.pos = vec4<f32>(ndc, 0.0, 1.0);
    out.half_size = in.rect.zw * 0.5;
    out.local_pos = (corner - vec2<f32>(0.5, 0.5)) * in.rect.zw;
    out.bg_color = vec4<f32>(to_output_rgb(in.bg_color.rgb), in.bg_color.a);
    out.bg_color_end = vec4<f32>(to_output_rgb(in.bg_color_end.rgb), in.bg_color_end.a);
    out.grad_dir = in.grad_dir;
    out.border_color = vec4<f32>(to_output_rgb(in.border_color.rgb), in.border_color.a);
    out.clip_rect = in.clip_rect;
    out.params = in.params;
    out.screen_px = px;
    return out;
}

fn sd_rounded_box(p: vec2<f32>, b: vec2<f32>, r: f32) -> f32 {
    let q = abs(p) - b + vec2<f32>(r, r);
    return min(max(q.x, q.y), 0.0) + length(max(q, vec2<f32>(0.0, 0.0))) - r;
}

fn srgb_to_linear(c: vec3<f32>) -> vec3<f32> {
    let low = c / 12.92;
    let high = pow((c + vec3<f32>(0.055)) / 1.055, vec3<f32>(2.4));
    return select(low, high, c > vec3<f32>(0.04045));
}

fn to_output_rgb(c: vec3<f32>) -> vec3<f32> {
    if (globals.is_srgb != 0u) {
        return srgb_to_linear(c);
    }
    return c;
}

@fragment
fn fs_quad(in: QuadOut) -> @location(0) vec4<f32> {
    let r = min(in.params.x, min(in.half_size.x, in.half_size.y));
    let bw = in.params.y;
    let dist = sd_rounded_box(in.local_pos, in.half_size, r);
    // Compute derivatives in uniform control flow before any discard.
    let aa = max(fwidth(dist), 0.75);
    let outer_alpha = 1.0 - smoothstep(-aa * 0.5, aa * 0.5, dist);

    let c = in.clip_rect;
    if (in.screen_px.x < c.x || in.screen_px.y < c.y ||
        in.screen_px.x > c.x + c.z || in.screen_px.y > c.y + c.w) {
        discard;
    }

    var clip_alpha = 1.0;
    let clip_r = in.params.w;
    if (clip_r > 0.01) {
        let clip_half = c.zw * 0.5;
        let clip_center = c.xy + clip_half;
        let cr = min(clip_r, min(clip_half.x, clip_half.y));
        let cdist = sd_rounded_box(in.screen_px - clip_center, clip_half, cr);
        clip_alpha = 1.0 - smoothstep(-aa * 0.5, aa * 0.5, cdist);
        if (clip_alpha <= 0.001) {
            discard;
        }
    }

    if (bw <= 0.0001 && in.params.z > 0.01) {
        let blur = in.params.z;
        let inner_half = max(in.half_size - vec2<f32>(blur * 2.0), vec2<f32>(1.0));
        let sr = min(r, min(inner_half.x, inner_half.y));
        let sdist = sd_rounded_box(in.local_pos, inner_half, sr);
        let sigma = max(blur * 0.5, 1.0);
        let d_pos = max(sdist, 0.0);
        let shadow_a = exp(-(d_pos * d_pos) / (2.0 * sigma * sigma)) * (1.0 - smoothstep(blur * 1.4, blur * 2.0, sdist));
        let final_a = in.bg_color.a * shadow_a * clip_alpha;
        if (final_a <= 0.001) {
            discard;
        }
        return vec4<f32>(in.bg_color.rgb, final_a);
    }

    var fill_color = in.bg_color;
    if (abs(in.grad_dir.x) + abs(in.grad_dir.y) > 0.001) {
        let norm_p = in.local_pos / max(in.half_size * 2.0, vec2<f32>(1.0, 1.0));
        let t = clamp(dot(norm_p, in.grad_dir) + 0.5, 0.0, 1.0);
        fill_color = mix(in.bg_color, in.bg_color_end, t);
    }

    var color = fill_color;
    if (bw > 0.0 && in.border_color.a > 0.001) {
        let sides = u32(round(in.params.z));
        if (sides == 0u || sides >= 15u) {
            let inner_t = smoothstep(-bw - aa * 0.5, -bw + aa * 0.5, dist);
            color = mix(fill_color, in.border_color, inner_t);
        } else {
            let d_top = in.local_pos.y + in.half_size.y;
            let d_right = in.half_size.x - in.local_pos.x;
            let d_bottom = in.half_size.y - in.local_pos.y;
            let d_left = in.local_pos.x + in.half_size.x;
            var edge_t = 0.0;
            if ((sides & 1u) != 0u) {
                edge_t = max(edge_t, 1.0 - smoothstep(bw - aa * 0.5, bw + aa * 0.5, d_top));
            }
            if ((sides & 2u) != 0u) {
                edge_t = max(edge_t, 1.0 - smoothstep(bw - aa * 0.5, bw + aa * 0.5, d_right));
            }
            if ((sides & 4u) != 0u) {
                edge_t = max(edge_t, 1.0 - smoothstep(bw - aa * 0.5, bw + aa * 0.5, d_bottom));
            }
            if ((sides & 8u) != 0u) {
                edge_t = max(edge_t, 1.0 - smoothstep(bw - aa * 0.5, bw + aa * 0.5, d_left));
            }
            color = mix(fill_color, in.border_color, edge_t);
        }
    }

    color.a *= outer_alpha * clip_alpha;
    if (color.a <= 0.001) {
        discard;
    }
    return color;
}

// ============================================================
// Pipeline 2: Instanced Textured Quad (Images & Texture Effects)
// ============================================================

@group(1) @binding(0)
var t_diffuse: texture_2d<f32>;
@group(1) @binding(1)
var s_diffuse: sampler;

struct TexIn {
    @builtin(vertex_index) v_idx: u32,
    @location(0) rect: vec4<f32>,
    @location(1) uv_rect: vec4<f32>,
    @location(2) tint: vec4<f32>,
    @location(3) clip_rect: vec4<f32>,
    @location(4) mode: u32, // bit0: 0=image 1=glyph, bits1..2: rot90, bit3: flipH, bit4: flipV, bit5: nearest, bit6: grid
    @location(5) tex_size: vec2<u32>,
    @location(6) clip_radius: f32,
};

struct TexOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) @interpolate(flat) tint: vec4<f32>,
    @location(2) @interpolate(flat) clip_rect: vec4<f32>,
    @location(3) screen_px: vec2<f32>,
    @location(4) @interpolate(flat) mode: u32,
    @location(5) @interpolate(flat) tex_size: vec2<u32>,
    @location(6) @interpolate(flat) clip_radius: f32,
    @location(7) @interpolate(flat) raw_lum: f32,
};

fn transform_image_corner(corner: vec2<f32>, mode: u32) -> vec2<f32> {
    var c = corner;
    if ((mode & 8u) != 0u) {
        c.x = 1.0 - c.x;
    }
    if ((mode & 16u) != 0u) {
        c.y = 1.0 - c.y;
    }
    let turns = (mode >> 1u) & 3u;
    switch (turns) {
        case 1u: { return vec2<f32>(c.y, 1.0 - c.x); }
        case 2u: { return vec2<f32>(1.0 - c.x, 1.0 - c.y); }
        case 3u: { return vec2<f32>(1.0 - c.y, c.x); }
        default: { return c; }
    }
}

@vertex
fn vs_tex(in: TexIn) -> TexOut {
    let corner = unit_corner(in.v_idx);
    let px = in.rect.xy + corner * in.rect.zw;
    let ndc = vec2<f32>(
        (px.x / globals.screen_size.x) * 2.0 - 1.0,
        1.0 - (px.y / globals.screen_size.y) * 2.0
    );

    var uv_corner = corner;
    if ((in.mode & 1u) == 0u) {
        uv_corner = transform_image_corner(corner, in.mode);
    }

    var out: TexOut;
    out.pos = vec4<f32>(ndc, 0.0, 1.0);
    out.uv = mix(in.uv_rect.xy, in.uv_rect.zw, uv_corner);
    out.tint = vec4<f32>(to_output_rgb(in.tint.rgb), in.tint.a);
    out.clip_rect = in.clip_rect;
    out.screen_px = px;
    out.mode = in.mode;
    out.tex_size = in.tex_size;
    out.clip_radius = in.clip_radius;
    out.raw_lum = dot(in.tint.rgb, vec3<f32>(0.299, 0.587, 0.114));
    return out;
}

@fragment
fn fs_tex(in: TexOut) -> @location(0) vec4<f32> {
    let tsize = vec2<f32>(f32(max(in.tex_size.x, 1u)), f32(max(in.tex_size.y, 1u)));
    let texel_pos = in.uv * tsize;
    let ddx = fwidth(texel_pos.x);
    let ddy = fwidth(texel_pos.y);
    let px_per_texel = 1.0 / max(max(ddx, ddy), 0.0001);

    var sample_uv = in.uv;
    if ((in.mode & 1u) == 0u && (in.mode & 32u) != 0u) {
        sample_uv = (floor(texel_pos) + vec2<f32>(0.5, 0.5)) / tsize;
    }

    // Sample with implicit LOD in uniform control flow before any discard.
    let texel = textureSample(t_diffuse, s_diffuse, sample_uv);

    let c = in.clip_rect;
    if (in.screen_px.x < c.x || in.screen_px.y < c.y ||
        in.screen_px.x > c.x + c.z || in.screen_px.y > c.y + c.w) {
        discard;
    }

    var clip_alpha = 1.0;
    if (in.clip_radius > 0.01) {
        let clip_half = c.zw * 0.5;
        let clip_center = c.xy + clip_half;
        let cr = min(in.clip_radius, min(clip_half.x, clip_half.y));
        let cdist = sd_rounded_box(in.screen_px - clip_center, clip_half, cr);
        clip_alpha = 1.0 - smoothstep(-0.75, 0.75, cdist);
        if (clip_alpha <= 0.001) {
            discard;
        }
    }

    var out_color = texel * in.tint;
    if ((in.mode & 1u) != 0u) {
        // Fallback glyph path using 1-byte `R8Unorm` coverage in `.r`.
        var cov = texel.r;
        if (globals.is_srgb != 0u) {
            let gamma = mix(0.62, 1.24, in.raw_lum);
            cov = pow(cov, gamma);
        }
        out_color = vec4<f32>(in.tint.rgb, cov * in.tint.a);
    } else {
        let ch = (in.mode >> 8u) & 7u;
        if (ch == 0u) {
            if ((in.mode & 128u) != 0u) {
                let cell = vec2<i32>(floor(in.screen_px / 12.0));
                let odd = ((cell.x + cell.y) & 1) != 0;
                let cb = select(0.20, 0.30, odd);
                let cb_out = to_output_rgb(vec3<f32>(cb, cb, cb));
                out_color = vec4<f32>(mix(cb_out, out_color.rgb, out_color.a), 1.0);
            }
        } else if (ch == 1u) {
            out_color = vec4<f32>(vec3<f32>(out_color.r), 1.0);
        } else if (ch == 2u) {
            out_color = vec4<f32>(vec3<f32>(out_color.g), 1.0);
        } else if (ch == 3u) {
            out_color = vec4<f32>(vec3<f32>(out_color.b), 1.0);
        } else if (ch == 4u) {
            out_color = vec4<f32>(to_output_rgb(vec3<f32>(out_color.a)), 1.0);
        } else if (ch == 5u) {
            let luma = dot(out_color.rgb, vec3<f32>(0.2126, 0.7152, 0.0722));
            out_color = vec4<f32>(vec3<f32>(luma), 1.0);
        }
        if ((in.mode & 64u) != 0u && px_per_texel >= 6.0) {
            let f = fract(texel_pos);
            let d = min(min(f.x, 1.0 - f.x), min(f.y, 1.0 - f.y)) * px_per_texel;
            if (d < 0.75) {
                out_color = vec4<f32>(mix(out_color.rgb, vec3<f32>(0.5, 0.5, 0.5), 0.38), out_color.a);
            }
        }
    }
    out_color.a *= clip_alpha;
    if (out_color.a <= 0.001) {
        discard;
    }
    return out_color;
}

// ============================================================
// Pipeline 3: Dedicated Crisp Glyph Atlas Pipeline (Zero fwidth, Early Discard)
// ============================================================

struct GlyphIn {
    @builtin(vertex_index) v_idx: u32,
    @location(0) rect: vec4<f32>,
    @location(1) uv_rect: vec4<f32>,
    @location(2) tint: vec4<f32>,
    @location(3) clip_rect: vec4<f32>,
    @location(6) clip_radius: f32,
};

struct GlyphOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) @interpolate(flat) tint: vec4<f32>,
    @location(2) @interpolate(flat) clip_rect: vec4<f32>,
    @location(3) screen_px: vec2<f32>,
    @location(4) @interpolate(flat) clip_radius: f32,
    @location(5) @interpolate(flat) gamma: f32,
};

@vertex
fn vs_glyph(in: GlyphIn) -> GlyphOut {
    let corner = unit_corner(in.v_idx);
    let px = in.rect.xy + corner * in.rect.zw;
    let ndc = vec2<f32>(
        (px.x / globals.screen_size.x) * 2.0 - 1.0,
        1.0 - (px.y / globals.screen_size.y) * 2.0
    );
    let lum = dot(in.tint.rgb, vec3<f32>(0.299, 0.587, 0.114));

    var out: GlyphOut;
    out.pos = vec4<f32>(ndc, 0.0, 1.0);
    out.uv = mix(in.uv_rect.xy, in.uv_rect.zw, corner);
    out.tint = vec4<f32>(to_output_rgb(in.tint.rgb), in.tint.a);
    out.clip_rect = in.clip_rect;
    out.screen_px = px;
    out.clip_radius = in.clip_radius;
    // Dual-polarity perceptual compensation in linear framebuffer blending:
    // dark ink gets lower gamma (stem weight preserved); light ink gets >1 gamma (no white halation/bloat).
    out.gamma = select(1.0, mix(0.62, 1.24, lum), globals.is_srgb != 0u);
    return out;
}

@fragment
fn fs_glyph(in: GlyphOut) -> @location(0) vec4<f32> {
    let c = in.clip_rect;
    if (in.screen_px.x < c.x || in.screen_px.y < c.y ||
        in.screen_px.x > c.x + c.z || in.screen_px.y > c.y + c.w) {
        discard;
    }

    let raw_cov = textureSampleLevel(t_diffuse, s_diffuse, in.uv, 0.0).r;
    if (raw_cov <= 0.001) {
        discard;
    }

    var cov = select(raw_cov, pow(raw_cov, in.gamma), abs(in.gamma - 1.0) > 0.001);
    if (in.clip_radius > 0.01) {
        let clip_half = c.zw * 0.5;
        let clip_center = c.xy + clip_half;
        let cr = min(in.clip_radius, min(clip_half.x, clip_half.y));
        let cdist = sd_rounded_box(in.screen_px - clip_center, clip_half, cr);
        cov *= 1.0 - smoothstep(-0.75, 0.75, cdist);
        if (cov <= 0.001) {
            discard;
        }
    }

    let final_a = cov * in.tint.a;
    if (final_a <= 0.001) {
        discard;
    }
    return vec4<f32>(in.tint.rgb, final_a);
}

// ============================================================
// Pipeline 4: Instanced 2D SDF Vector Canvas (Line, Circle, Arc, Triangle, QuadBezier)
// ============================================================

struct VectorIn {
    @builtin(vertex_index) v_idx: u32,
    @location(0) bounds: vec4<f32>,
    @location(1) p01: vec4<f32>,
    @location(2) p2_params: vec4<f32>, // xy = p2, z = stroke_width, w = clip_radius
    @location(3) fill_color: vec4<f32>,
    @location(4) stroke_color: vec4<f32>,
    @location(5) clip_rect: vec4<f32>,
    @location(6) kind: u32,
};

struct VectorOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) screen_px: vec2<f32>,
    @location(1) @interpolate(flat) p01: vec4<f32>,
    @location(2) @interpolate(flat) p2_params: vec4<f32>,
    @location(3) @interpolate(flat) fill_color: vec4<f32>,
    @location(4) @interpolate(flat) stroke_color: vec4<f32>,
    @location(5) @interpolate(flat) clip_rect: vec4<f32>,
    @location(6) @interpolate(flat) kind: u32,
};

@vertex
fn vs_vector(in: VectorIn) -> VectorOut {
    let corner = unit_corner(in.v_idx);
    let px = in.bounds.xy + corner * in.bounds.zw;
    let ndc = vec2<f32>(
        (px.x / globals.screen_size.x) * 2.0 - 1.0,
        1.0 - (px.y / globals.screen_size.y) * 2.0
    );

    var out: VectorOut;
    out.pos = vec4<f32>(ndc, 0.0, 1.0);
    out.screen_px = px;
    out.p01 = in.p01;
    out.p2_params = in.p2_params;
    out.fill_color = vec4<f32>(to_output_rgb(in.fill_color.rgb), in.fill_color.a);
    out.stroke_color = vec4<f32>(to_output_rgb(in.stroke_color.rgb), in.stroke_color.a);
    out.clip_rect = in.clip_rect;
    out.kind = in.kind;
    return out;
}

fn sd_segment(p: vec2<f32>, a: vec2<f32>, b: vec2<f32>) -> f32 {
    let pa = p - a;
    let ba = b - a;
    let denom = max(dot(ba, ba), 0.00001);
    let h = clamp(dot(pa, ba) / denom, 0.0, 1.0);
    return length(pa - ba * h);
}

fn sd_arc_centered(p: vec2<f32>, mid_angle: f32, half_ap: f32, r: f32, half_thick: f32) -> f32 {
    if (half_ap >= 3.140) {
        return abs(length(p) - r) - half_thick;
    }
    let u = vec2<f32>(cos(mid_angle), sin(mid_angle));
    let x_sym = abs(p.x * (-u.y) + p.y * u.x);
    let y_sym = dot(p, u);
    let sc = vec2<f32>(sin(half_ap), cos(half_ap));
    if (sc.y * x_sym > sc.x * y_sym) {
        return length(vec2<f32>(x_sym, y_sym) - sc * r) - half_thick;
    }
    return abs(length(vec2<f32>(x_sym, y_sym)) - r) - half_thick;
}

fn sd_triangle(p: vec2<f32>, p0: vec2<f32>, p1: vec2<f32>, p2: vec2<f32>) -> f32 {
    let e0 = p1 - p0;
    let e1 = p2 - p1;
    let e2 = p0 - p2;
    let v0 = p - p0;
    let v1 = p - p1;
    let v2 = p - p2;
    let pq0 = v0 - e0 * clamp(dot(v0, e0) / max(dot(e0, e0), 0.00001), 0.0, 1.0);
    let pq1 = v1 - e1 * clamp(dot(v1, e1) / max(dot(e1, e1), 0.00001), 0.0, 1.0);
    let pq2 = v2 - e2 * clamp(dot(v2, e2) / max(dot(e2, e2), 0.00001), 0.0, 1.0);
    let s = sign(e0.x * e2.y - e0.y * e2.x);
    let d0 = vec2<f32>(dot(pq0, pq0), s * (v0.x * e0.y - v0.y * e0.x));
    let d1 = vec2<f32>(dot(pq1, pq1), s * (v1.x * e1.y - v1.y * e1.x));
    let d2 = vec2<f32>(dot(pq2, pq2), s * (v2.x * e2.y - v2.y * e2.x));
    let d = min(min(d0, d1), d2);
    return -sqrt(d.x) * sign(d.y);
}

fn sd_quad_bezier(pos: vec2<f32>, A: vec2<f32>, B: vec2<f32>, C: vec2<f32>) -> f32 {
    let a = B - A;
    let b = A - 2.0 * B + C;
    if (dot(b, b) < 0.0001) {
        return sd_segment(pos, A, C);
    }
    let c = a * 2.0;
    let d = A - pos;
    let kk = 1.0 / dot(b, b);
    let kx = kk * dot(a, b);
    let ky = kk * (2.0 * dot(a, a) + dot(d, b)) / 3.0;
    let kz = kk * dot(d, a);
    var res = 0.0;
    let p = ky - kx * kx;
    let p3 = p * p * p;
    let q = kx * (2.0 * kx * kx - 3.0 * ky) + kz;
    let h = q * q + 4.0 * p3;
    if (h >= 0.0) {
        let sh = sqrt(h);
        let x = (vec2<f32>(sh, -sh) - vec2<f32>(q)) * 0.5;
        let uv = sign(x) * pow(abs(x), vec2<f32>(1.0 / 3.0));
        let t = clamp(uv.x + uv.y - kx, 0.0, 1.0);
        let qv = d + (c + b * t) * t;
        res = dot(qv, qv);
    } else {
        let z = sqrt(max(-p, 0.00001));
        let v = acos(clamp(q / min(p * z * 2.0, -0.00001), -1.0, 1.0)) / 3.0;
        let m = cos(v);
        let n = sin(v) * 1.732050808;
        let t = clamp(vec3<f32>(m + m, -n - m, n - m) * z - vec3<f32>(kx), vec3<f32>(0.0), vec3<f32>(1.0));
        let qx = d + (c + b * t.x) * t.x;
        let qy = d + (c + b * t.y) * t.y;
        res = min(dot(qx, qx), dot(qy, qy));
    }
    return sqrt(res);
}

@fragment
fn fs_vector(in: VectorOut) -> @location(0) vec4<f32> {
    let c = in.clip_rect;
    if (in.screen_px.x < c.x || in.screen_px.y < c.y ||
        in.screen_px.x > c.x + c.z || in.screen_px.y > c.y + c.w) {
        discard;
    }

    var clip_alpha = 1.0;
    let clip_r = in.p2_params.w;
    if (clip_r > 0.01) {
        let clip_half = c.zw * 0.5;
        let clip_center = c.xy + clip_half;
        let cr = min(clip_r, min(clip_half.x, clip_half.y));
        let cdist = sd_rounded_box(in.screen_px - clip_center, clip_half, cr);
        clip_alpha = 1.0 - smoothstep(-0.75, 0.75, cdist);
        if (clip_alpha <= 0.001) {
            discard;
        }
    }

    let p = in.screen_px;
    let p0 = in.p01.xy;
    let p1 = in.p01.zw;
    let p2 = in.p2_params.xy;
    let half_sw = in.p2_params.z * 0.5;

    var d_fill = 10000.0;
    var d_stroke = 10000.0;

    switch (in.kind) {
        case 0u: {
            d_stroke = sd_segment(p, p0, p1) - half_sw;
        }
        case 1u: {
            d_fill = length(p - p0) - p1.x;
            d_stroke = abs(d_fill) - half_sw;
        }
        case 2u: {
            d_stroke = sd_arc_centered(p - p0, p1.y, p2.x, p1.x, half_sw);
        }
        case 3u: {
            d_fill = sd_triangle(p, p0, p1, p2);
            d_stroke = abs(d_fill) - half_sw;
        }
        default: {
            d_stroke = sd_quad_bezier(p, p0, p1, p2) - half_sw;
        }
    }

    let fill_a = (1.0 - smoothstep(-0.5, 0.5, d_fill)) * in.fill_color.a;
    let stroke_a = select(0.0, (1.0 - smoothstep(-0.5, 0.5, d_stroke)) * in.stroke_color.a, half_sw > 0.001);

    let out_a = stroke_a + fill_a * (1.0 - stroke_a);
    let final_a = out_a * clip_alpha;
    if (final_a <= 0.001) {
        discard;
    }
    let out_rgb = (in.stroke_color.rgb * stroke_a + in.fill_color.rgb * fill_a * (1.0 - stroke_a)) / max(out_a, 0.0001);
    return vec4<f32>(out_rgb, final_a);
}
