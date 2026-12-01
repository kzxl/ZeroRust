use super::UiTree;
use crate::draw::{DrawList, ImageCmd, QuadCmd, Rect};
use crate::element::{ActionId, ElementKind, ImageFit};
use crate::style::Overflow;
use crate::theme::Color;

impl UiTree {
    /// Collects visible interactive `on_click` action IDs in focus traversal order.
    pub fn focusable_actions(&self) -> Vec<ActionId> {
        let mut out = Vec::new();
        if let Some(root) = self.root_idx {
            self.collect_focusable_node(root, &mut out);
        }
        out
    }

    fn collect_focusable_node(&self, idx: usize, out: &mut Vec<ActionId>) {
        let Some(node) = self.nodes.get(idx).and_then(|n| n.as_ref()) else {
            return;
        };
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

    /// Topmost interactive node hit-test prioritizing highest `z_index`, then reverse paint order.
    pub fn hit_test(&self, x: f32, y: f32) -> Option<ActionId> {
        let root = self.root_idx?;
        let mut best: Option<(i16, ActionId)> = None;
        self.hit_test_node(root, x, y, 0, &mut best);
        best.map(|(_, action)| action)
    }

    fn hit_test_node(
        &self,
        idx: usize,
        x: f32,
        y: f32,
        parent_z: i16,
        best: &mut Option<(i16, ActionId)>,
    ) {
        let Some(node) = self.nodes[idx].as_ref() else {
            return;
        };
        let rect = self.rects[idx];
        if node.style.overflow == Overflow::Hidden && !rect.contains(x, y) {
            return;
        }

        let effective_z = parent_z.max(node.style.z_index);
        for &c_idx in node.children.iter().rev() {
            self.hit_test_node(c_idx, x, y, effective_z, best);
        }

        if rect.contains(x, y) {
            if let Some(action) = node.on_click {
                let replace = match *best {
                    None => true,
                    Some((bz, _)) => effective_z > bz,
                };
                if replace {
                    *best = Some((effective_z, action));
                }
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
        self.collect_draw_list_with_focus(
            viewport,
            hovered_action,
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
        out.clear();
        out.node_count = self.live_count;
        if let Some(root) = self.root_idx {
            self.collect_node(
                root,
                viewport,
                0,
                hovered_action,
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
        clip: Rect,
        parent_z: i16,
        hovered_action: Option<ActionId>,
        focused_action: Option<ActionId>,
        focus_ring_color: Color,
        inspector_enabled: bool,
        out: &mut DrawList,
    ) {
        let Some(node) = self.nodes[idx].as_ref() else {
            return;
        };
        let rect = self.rects[idx];

        // Viewport culling: skip entire invisible subtrees
        if rect.w <= 0.0 || rect.h <= 0.0 || !rect.intersects(&clip) {
            out.culled_count += 1;
            return;
        }

        let effective_z = parent_z.max(node.style.z_index);
        let next_clip = if node.style.overflow == Overflow::Hidden {
            rect.intersect(&clip)
        } else {
            clip
        };

        let is_hovered = matches!(
            (node.on_click, hovered_action),
            (Some(a), Some(b)) if a == b
        );
        let bg = if is_hovered {
            node.style.hover_bg.unwrap_or(node.style.bg)
        } else {
            node.style.bg
        };

        if bg.a > 0.001 || (node.style.border_width > 0.0 && node.style.border_color.a > 0.001) {
            out.push_quad(
                QuadCmd {
                    rect,
                    bg_color: bg,
                    border_color: node.style.border_color,
                    corner_radius: node.style.corner_radius,
                    border_width: node.style.border_width,
                    clip_rect: clip,
                },
                effective_z,
            );
        }

        match &node.kind {
            ElementKind::Container | ElementKind::MemoReuse(_) => {}
            ElementKind::Text(s) => {
                if !s.is_empty() {
                    out.push_text(
                        rect,
                        s,
                        node.style.text_color,
                        node.style.font_size,
                        node.style.bold,
                        node.style.mono,
                        clip,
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
                    out.push_image(
                        ImageCmd {
                            rect: target_rect,
                            handle: *handle,
                            tint: Color::rgb_u8(255, 255, 255),
                            uv_rect: [0.0, 0.0, 1.0, 1.0],
                            clip_rect: next_clip,
                            transform_flags: transform.to_shader_flags(),
                            tex_size: [img_size.0, img_size.1],
                        },
                        effective_z,
                    );
                }
            }
        }

        if matches!((node.on_click, focused_action), (Some(a), Some(b)) if a == b)
            && focus_ring_color.a > 0.001
        {
            out.push_quad(
                QuadCmd {
                    rect: Rect::new(rect.x - 1.0, rect.y - 1.0, rect.w + 2.0, rect.h + 2.0),
                    bg_color: Color::TRANSPARENT,
                    border_color: focus_ring_color,
                    corner_radius: node.style.corner_radius + 1.0,
                    border_width: 2.0,
                    clip_rect: clip,
                },
                effective_z,
            );
        }

        if inspector_enabled {
            out.wireframes.push(QuadCmd {
                rect,
                bg_color: Color::TRANSPARENT,
                border_color: Color::rgba_u8(56, 189, 248, 130),
                corner_radius: 0.0,
                border_width: 1.0,
                clip_rect: clip,
            });
        }

        for &c_idx in &node.children {
            self.collect_node(
                c_idx,
                next_clip,
                effective_z,
                hovered_action,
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
