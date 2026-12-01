use super::{ArenaNode, UiTree};
use crate::a11y::A11yRole;
use crate::draw::{DrawList, ImageCmd, QuadCmd, Rect};
use crate::element::{ActionId, ElementKind, ImageFit};
use crate::style::{CursorKind, Overflow, PositionMode, BORDER_ALL};
use crate::theme::Color;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HitResult {
    pub action: Option<ActionId>,
    pub drag_action: Option<ActionId>,
    pub rect: Rect,
    pub cursor: CursorKind,
    pub disabled: bool,
}

#[inline]
fn compute_effective_z(node: &ArenaNode, parent_z: i16) -> i16 {
    let mut z = parent_z.max(node.style.z_index);
    if node.style.position == PositionMode::Absolute && node.style.z_index <= parent_z {
        z = parent_z.saturating_add(1);
    }
    z
}

#[inline]
fn child_layer_z(node: &ArenaNode, effective_z: i16) -> i16 {
    if matches!(node.kind, ElementKind::Image { .. }) && !node.children.is_empty() {
        effective_z.saturating_add(1)
    } else {
        effective_z
    }
}

impl UiTree {
    /// Collects visible interactive `on_click` action IDs in focus traversal order,
    /// scoping to the topmost active `focus_trap` modal when present.
    pub fn focusable_actions(&self) -> Vec<ActionId> {
        let mut out = Vec::new();
        if let Some(root) = self.root_idx {
            let mut trap: Option<(i16, usize)> = None;
            self.find_active_focus_trap(root, 0, &mut trap);
            let start_idx = trap.map(|(_, idx)| idx).unwrap_or(root);
            self.collect_focusable_node(start_idx, &mut out);
        }
        out
    }

    fn find_active_focus_trap(&self, idx: usize, parent_z: i16, best: &mut Option<(i16, usize)>) {
        let Some(node) = self.nodes.get(idx).and_then(|n| n.as_ref()) else {
            return;
        };
        let rect = self.rects[idx];
        if rect.w <= 0.0 || rect.h <= 0.0 {
            return;
        }
        let effective_z = compute_effective_z(node, parent_z);
        if node.focus_trap && best.is_none_or(|(bz, _)| effective_z >= bz) {
            *best = Some((effective_z, idx));
        }
        let child_z = child_layer_z(node, effective_z);
        for &c_idx in &node.children {
            self.find_active_focus_trap(c_idx, child_z, best);
        }
    }

    fn collect_focusable_node(&self, idx: usize, out: &mut Vec<ActionId>) {
        let Some(node) = self.nodes.get(idx).and_then(|n| n.as_ref()) else {
            return;
        };
        if node.disabled {
            return;
        }
        let rect = self.rects[idx];
        if rect.w <= 0.0 || rect.h <= 0.0 {
            return;
        }
        if let Some(action) = node.on_click {
            if !out.contains(&action) {
                out.push(action);
            }
        }
        for &c_idx in &node.children {
            self.collect_focusable_node(c_idx, out);
        }
    }

    pub fn action_rect(&self, action: ActionId) -> Option<Rect> {
        for (idx, slot) in self.nodes.iter().enumerate() {
            if let Some(node) = slot.as_ref() {
                if node.on_click == Some(action) || node.on_drag == Some(action) {
                    let r = self.rects[idx];
                    if r.w > 0.0 && r.h > 0.0 {
                        return Some(r);
                    }
                }
            }
        }
        None
    }

    pub fn is_text_input_action(&self, action: ActionId) -> bool {
        self.nodes.iter().flatten().any(|node| {
            node.on_click == Some(action)
                && node
                    .a11y
                    .as_ref()
                    .is_some_and(|a| a.role == Some(A11yRole::TextInput))
        })
    }

    /// Detailed hit-test returning action, drag target, node bounds, cursor, and disabled state.
    pub fn hit_test_detail(&self, x: f32, y: f32) -> Option<HitResult> {
        let root = self.root_idx?;
        let mut best: Option<(i16, HitResult)> = None;
        self.hit_test_node(root, x, y, 0, false, false, &mut best);
        best.map(|(_, res)| res)
    }

    /// Topmost interactive node hit-test prioritizing highest `z_index`, then reverse paint order.
    pub fn hit_test(&self, x: f32, y: f32) -> Option<ActionId> {
        self.hit_test_detail(x, y)
            .and_then(|res| if res.disabled { None } else { res.action })
    }

    fn hit_test_node(
        &self,
        idx: usize,
        x: f32,
        y: f32,
        parent_z: i16,
        parent_disabled: bool,
        clipped_out: bool,
        best: &mut Option<(i16, HitResult)>,
    ) {
        let Some(node) = self.nodes[idx].as_ref() else {
            return;
        };
        let rect = self.rects[idx];
        let eff_clipped = if node.portal {
            false
        } else {
            clipped_out || (node.style.overflow == Overflow::Hidden && !rect.contains(x, y))
        };
        if eff_clipped && !node.has_portal {
            return;
        }

        let eff_disabled = parent_disabled || node.disabled;
        let mut effective_z = compute_effective_z(node, parent_z);
        if node.portal {
            effective_z = effective_z.max(50);
        }
        let child_z = child_layer_z(node, effective_z);
        for &c_idx in node.children.iter().rev() {
            if eff_clipped && !self.nodes[c_idx].as_ref().is_some_and(|c| c.has_portal) {
                continue;
            }
            self.hit_test_node(c_idx, x, y, child_z, eff_disabled, eff_clipped, best);
        }

        if !eff_clipped
            && node
                .hit_region
                .as_ref()
                .map_or_else(|| rect.contains(x, y), |region| region.contains(x, y, rect))
            && (node.on_click.is_some()
                || node.on_drag.is_some()
                || node.stop_pointer
                || node.style.cursor.is_some()
                || eff_disabled)
        {
            let replace = match *best {
                None => true,
                Some((bz, _)) => effective_z > bz,
            };
            if replace {
                let cursor = if eff_disabled {
                    CursorKind::NotAllowed
                } else {
                    node.style.cursor.unwrap_or_else(|| {
                        if node.on_click.is_some() || node.on_drag.is_some() {
                            CursorKind::Pointer
                        } else {
                            CursorKind::Default
                        }
                    })
                };
                *best = Some((
                    effective_z,
                    HitResult {
                        action: if eff_disabled { None } else { node.on_click },
                        drag_action: if eff_disabled { None } else { node.on_drag },
                        rect,
                        cursor,
                        disabled: eff_disabled,
                    },
                ));
            }
        }
    }

    pub fn collect_draw_list(
        &self,
        viewport: Rect,
        hovered_action: Option<ActionId>,
        inspector_enabled: bool,
        out: &mut DrawList,
    ) {
        self.collect_draw_list_with_state(
            viewport,
            hovered_action,
            None,
            None,
            Color::TRANSPARENT,
            inspector_enabled,
            out,
        );
    }

    pub fn collect_draw_list_with_focus(
        &self,
        viewport: Rect,
        hovered_action: Option<ActionId>,
        focused_action: Option<ActionId>,
        focus_ring_color: Color,
        inspector_enabled: bool,
        out: &mut DrawList,
    ) {
        self.collect_draw_list_with_state(
            viewport,
            hovered_action,
            None,
            focused_action,
            focus_ring_color,
            inspector_enabled,
            out,
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub fn collect_draw_list_with_state(
        &self,
        viewport: Rect,
        hovered_action: Option<ActionId>,
        pressed_action: Option<ActionId>,
        focused_action: Option<ActionId>,
        focus_ring_color: Color,
        inspector_enabled: bool,
        out: &mut DrawList,
    ) {
        out.clear();
        out.node_count = self.live_count;
        if let Some(root) = self.root_idx {
            self.collect_node(
                root,
                viewport,
                viewport,
                0.0,
                0,
                false,
                false,
                false,
                1.0,
                hovered_action,
                pressed_action,
                focused_action,
                focus_ring_color,
                inspector_enabled,
                out,
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn collect_node(
        &self,
        idx: usize,
        viewport: Rect,
        clip: Rect,
        clip_radius: f32,
        parent_z: i16,
        parent_disabled: bool,
        parent_hovered: bool,
        parent_pressed: bool,
        parent_opacity: f32,
        hovered_action: Option<ActionId>,
        pressed_action: Option<ActionId>,
        focused_action: Option<ActionId>,
        focus_ring_color: Color,
        inspector_enabled: bool,
        out: &mut DrawList,
    ) {
        let Some(node) = self.nodes[idx].as_ref() else {
            return;
        };
        let rect = self.rects[idx];

        let eff_disabled = parent_disabled || node.disabled;
        let eff_opacity = (parent_opacity
            * node.style.opacity
            * if eff_disabled { 0.55 } else { 1.0 })
        .clamp(0.0, 1.0);
        if eff_opacity <= 0.001 {
            return;
        }

        let (active_clip, active_clip_radius, effective_z) = if node.portal {
            (viewport, 0.0, compute_effective_z(node, parent_z).max(50))
        } else {
            (clip, clip_radius, compute_effective_z(node, parent_z))
        };
        let (next_clip, next_clip_radius) = if node.style.overflow == Overflow::Hidden {
            (rect.intersect(&active_clip), node.style.corner_radius)
        } else {
            (active_clip, active_clip_radius)
        };
        let child_z = child_layer_z(node, effective_z);

        // Viewport culling: skip invisible subtrees unless an ancestor holds a portal overlay.
        let visible = rect.w > 0.0 && rect.h > 0.0 && rect.intersects(&active_clip);
        if !visible {
            if !node.has_portal {
                out.culled_count += 1;
                return;
            }
            for &c_idx in &node.children {
                if self.nodes[c_idx].as_ref().is_some_and(|c| c.has_portal) {
                    self.collect_node(
                        c_idx,
                        viewport,
                        next_clip,
                        next_clip_radius,
                        child_z,
                        eff_disabled,
                        false,
                        false,
                        eff_opacity,
                        hovered_action,
                        pressed_action,
                        focused_action,
                        focus_ring_color,
                        inspector_enabled,
                        out,
                    );
                }
            }
            return;
        }

        let node_has_interaction = node.on_click.is_some() || node.on_drag.is_some();
        let is_pressed = !eff_disabled
            && if node_has_interaction {
                matches!((node.on_click, pressed_action), (Some(a), Some(b)) if a == b)
                    || matches!((node.on_drag, pressed_action), (Some(a), Some(b)) if a == b)
            } else {
                parent_pressed
            };
        let is_hovered = !eff_disabled
            && if node_has_interaction {
                matches!((node.on_click, hovered_action), (Some(a), Some(b)) if a == b)
                    || matches!((node.on_drag, hovered_action), (Some(a), Some(b)) if a == b)
            } else {
                parent_hovered
            };
        let is_focused = !eff_disabled
            && matches!((node.on_click, focused_action), (Some(a), Some(b)) if a == b);

        let (mut bg, mut bg_end, grad_angle) = if is_pressed {
            if let Some(ab) = node.style.active_bg {
                (ab, ab, 0.0)
            } else if let Some(hb) = node.style.hover_bg {
                (hb, hb, 0.0)
            } else {
                (
                    node.style.bg,
                    node.style.bg_end.unwrap_or(node.style.bg),
                    node.style.bg_gradient_angle,
                )
            }
        } else if is_hovered {
            if let Some(hb) = node.style.hover_bg {
                (hb, hb, 0.0)
            } else {
                (
                    node.style.bg,
                    node.style.bg_end.unwrap_or(node.style.bg),
                    node.style.bg_gradient_angle,
                )
            }
        } else {
            (
                node.style.bg,
                node.style.bg_end.unwrap_or(node.style.bg),
                node.style.bg_gradient_angle,
            )
        };

        let mut border_color = if is_pressed {
            node.style
                .active_border_color
                .or(node.style.hover_border_color)
                .unwrap_or(node.style.border_color)
        } else if is_hovered {
            node.style
                .hover_border_color
                .unwrap_or(node.style.border_color)
        } else if is_focused {
            node.style
                .focus_border_color
                .unwrap_or(node.style.border_color)
        } else {
            node.style.border_color
        };

        let mut text_color = if is_pressed {
            node.style
                .active_text_color
                .or(node.style.hover_text_color)
                .unwrap_or(node.style.text_color)
        } else if is_hovered {
            node.style
                .hover_text_color
                .unwrap_or(node.style.text_color)
        } else {
            node.style.text_color
        };

        bg.a *= eff_opacity;
        bg_end.a *= eff_opacity;
        border_color.a *= eff_opacity;
        text_color.a *= eff_opacity;

        if node.style.shadow_blur > 0.0 && node.style.shadow_color.a > 0.001 {
            let mut shadow_color = node.style.shadow_color;
            shadow_color.a *= eff_opacity;
            if shadow_color.a > 0.001 {
                let pad = node.style.shadow_blur * 2.0;
                out.push_quad(
                    QuadCmd {
                        rect: Rect::new(
                            rect.x - pad,
                            rect.y + node.style.shadow_offset_y - pad,
                            rect.w + pad * 2.0,
                            rect.h + pad * 2.0,
                        ),
                        bg_color: shadow_color,
                        bg_color_end: shadow_color,
                        gradient_angle: 0.0,
                        border_color: Color::TRANSPARENT,
                        corner_radius: node.style.corner_radius,
                        border_width: 0.0,
                        border_sides: 0,
                        shadow_blur: node.style.shadow_blur,
                        clip_rect: active_clip,
                        clip_radius: active_clip_radius,
                    },
                    effective_z,
                );
            }
        }

        if bg.a > 0.001
            || bg_end.a > 0.001
            || (node.style.border_width > 0.0
                && node.style.border_sides != 0
                && border_color.a > 0.001)
        {
            out.push_quad(
                QuadCmd {
                    rect,
                    bg_color: bg,
                    bg_color_end: bg_end,
                    gradient_angle: grad_angle,
                    border_color,
                    corner_radius: node.style.corner_radius,
                    border_width: node.style.border_width,
                    border_sides: node.style.border_sides,
                    shadow_blur: 0.0,
                    clip_rect: active_clip,
                    clip_radius: active_clip_radius,
                },
                effective_z,
            );
        }

        match &node.kind {
            ElementKind::Container | ElementKind::MemoReuse(_) => {}
            ElementKind::Text(s) => {
                if !s.is_empty() {
                    out.push_text_styled(
                        rect,
                        s,
                        text_color,
                        node.style.font_size,
                        node.style.bold,
                        node.style.mono,
                        node.style.text_align,
                        node.style.text_overflow,
                        active_clip,
                        active_clip_radius,
                        effective_z,
                    );
                }
            }
            ElementKind::Image {
                handle,
                fit,
                zoom,
                pan,
                img_size,
                transform,
            } => {
                let eff_size = transform.effective_size(*img_size);
                let target_rect = compute_image_rect(rect, eff_size, *fit, *zoom, *pan);
                if target_rect.intersects(&next_clip) {
                    let mut tint = Color::rgb_u8(255, 255, 255);
                    tint.a *= eff_opacity;
                    let (img_clip, img_clip_radius) = if node.style.corner_radius > 0.0 {
                        (target_rect.intersect(&next_clip), node.style.corner_radius)
                    } else {
                        (next_clip, next_clip_radius)
                    };
                    out.push_image(
                        ImageCmd {
                            rect: target_rect,
                            handle: *handle,
                            tint,
                            uv_rect: [0.0, 0.0, 1.0, 1.0],
                            clip_rect: img_clip,
                            clip_radius: img_clip_radius,
                            transform_flags: transform.to_shader_flags(),
                            tex_size: [img_size.0, img_size.1],
                        },
                        effective_z,
                    );
                }
            }
            ElementKind::Canvas(ops) => {
                for op in ops {
                    if let Some(cmd) =
                        op.to_vector_cmd((rect.x, rect.y), next_clip, next_clip_radius, eff_opacity)
                    {
                        out.push_vector(cmd, effective_z);
                    }
                }
            }
        }

        if let Some(ref painter) = node.custom_paint {
            let mut paint_ctx = crate::custom_paint::PaintCtx::new(
                rect,
                next_clip,
                next_clip_radius,
                effective_z,
                eff_opacity,
                is_hovered,
                is_pressed,
                is_focused,
                eff_disabled,
                out,
            );
            painter.paint(&mut paint_ctx);
        }

        let eff_focus_ring = node.style.focus_ring_color.unwrap_or(focus_ring_color);
        if is_focused && eff_focus_ring.a > 0.001 {
            out.push_quad(
                QuadCmd {
                    rect: Rect::new(rect.x - 1.0, rect.y - 1.0, rect.w + 2.0, rect.h + 2.0),
                    bg_color: Color::TRANSPARENT,
                    bg_color_end: Color::TRANSPARENT,
                    gradient_angle: 0.0,
                    border_color: eff_focus_ring,
                    corner_radius: node.style.corner_radius + 1.0,
                    border_width: 2.0,
                    border_sides: BORDER_ALL,
                    shadow_blur: 0.0,
                    clip_rect: active_clip,
                    clip_radius: active_clip_radius,
                },
                effective_z,
            );
        }

        if inspector_enabled {
            out.wireframes.push(QuadCmd {
                rect,
                bg_color: Color::TRANSPARENT,
                bg_color_end: Color::TRANSPARENT,
                gradient_angle: 0.0,
                border_color: Color::rgba_u8(56, 189, 248, 130),
                corner_radius: 0.0,
                border_width: 1.0,
                border_sides: BORDER_ALL,
                shadow_blur: 0.0,
                clip_rect: active_clip,
                clip_radius: 0.0,
            });
        }

        for &c_idx in &node.children {
            self.collect_node(
                c_idx,
                viewport,
                next_clip,
                next_clip_radius,
                child_z,
                eff_disabled,
                is_hovered,
                is_pressed,
                eff_opacity,
                hovered_action,
                pressed_action,
                focused_action,
                focus_ring_color,
                inspector_enabled,
                out,
            );
        }
    }
}

pub fn compute_image_rect(
    container: Rect,
    img_size: (u32, u32),
    fit: ImageFit,
    zoom: f32,
    pan: (f32, f32),
) -> Rect {
    let iw = img_size.0.max(1) as f32;
    let ih = img_size.1.max(1) as f32;
    let pad = 16.0;
    let cw = (container.w - pad * 2.0).max(1.0);
    let ch = (container.h - pad * 2.0).max(1.0);

    let base_scale = match fit {
        ImageFit::Contain => (cw / iw).min(ch / ih),
        ImageFit::ContainTight => (container.w / iw).min(container.h / ih),
        ImageFit::Cover => (container.w / iw).max(container.h / ih),
    };

    let scale = base_scale * zoom.max(0.02);
    let draw_w = iw * scale;
    let draw_h = ih * scale;
    let cx = container.x + container.w * 0.5 + pan.0;
    let cy = container.y + container.h * 0.5 + pan.1;

    Rect {
        x: cx - draw_w * 0.5,
        y: cy - draw_h * 0.5,
        w: draw_w,
        h: draw_h,
    }
}
