use crate::draw::{DrawList, ImageCmd, QuadCmd, Rect, TextCmd};
use crate::element::{ActionId, Element, ElementKind, ImageFit};
use crate::style::{Align, FlexDir, Justify, Length, Overflow, Style};
use crate::theme::Color;
use taffy::prelude::*;

pub trait TextMeasurer {
    fn measure(
        &mut self,
        text: &str,
        font_size: f32,
        bold: bool,
        mono: bool,
        max_width: Option<f32>,
    ) -> (f32, f32);
}

#[derive(Default)]
pub struct SimpleTextMeasurer;

impl TextMeasurer for SimpleTextMeasurer {
    fn measure(
        &mut self,
        text: &str,
        font_size: f32,
        _bold: bool,
        mono: bool,
        _max_width: Option<f32>,
    ) -> (f32, f32) {
        let char_w = if mono { font_size * 0.60 } else { font_size * 0.54 };
        let w = (text.chars().count() as f32 * char_w).max(1.0);
        let h = (font_size * 1.35).ceil();
        (w, h)
    }
}

struct ArenaNode {
    style: Style,
    kind: ElementKind,
    on_click: Option<ActionId>,
    children: Vec<usize>,
    taffy_id: NodeId,
}

/// Flat Arena UI Tree powered by `taffy` Flexbox layout, viewport culling, and reverse-order hit-testing.
pub struct UiTree {
    nodes: Vec<ArenaNode>,
    rects: Vec<Rect>,
    root_idx: Option<usize>,
    taffy: TaffyTree<usize>,
}

impl Default for UiTree {
    fn default() -> Self {
        Self::new()
    }
}

impl UiTree {
    pub fn new() -> Self {
        Self {
            nodes: Vec::with_capacity(128),
            rects: Vec::with_capacity(128),
            root_idx: None,
            taffy: TaffyTree::new(),
        }
    }

    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }

    pub fn build_and_layout(
        &mut self,
        root: Element,
        viewport_w: f32,
        viewport_h: f32,
        measurer: &mut dyn TextMeasurer,
    ) {
        self.nodes.clear();
        self.rects.clear();
        self.taffy.clear();

        let root_idx = self.insert_element(root);
        self.root_idx = Some(root_idx);
        self.rects.resize(self.nodes.len(), Rect::default());

        let root_taffy = self.nodes[root_idx].taffy_id;
        let avail = Size {
            width: AvailableSpace::Definite(viewport_w.max(1.0)),
            height: AvailableSpace::Definite(viewport_h.max(1.0)),
        };

        let nodes_ref = &self.nodes;
        let _ = self.taffy.compute_layout_with_measure(
            root_taffy,
            avail,
            |known_dims, avail_space, _node_id, node_ctx, _style| {
                if let (Some(w), Some(h)) = (known_dims.width, known_dims.height) {
                    return Size {
                        width: w,
                        height: h,
                    };
                }
                let Some(idx_ref) = node_ctx else {
                    return Size::ZERO;
                };
                let idx = *idx_ref;
                match &nodes_ref[idx].kind {
                    ElementKind::Text(txt) => {
                        let st = &nodes_ref[idx].style;
                        let max_w = match (known_dims.width, avail_space.width) {
                            (Some(w), _) => Some(w),
                            (None, AvailableSpace::Definite(w)) => Some(w),
                            _ => None,
                        };
                        let (mw, mh) = measurer.measure(txt, st.font_size, st.bold, st.mono, max_w);
                        Size {
                            width: known_dims.width.unwrap_or(mw),
                            height: known_dims.height.unwrap_or(mh),
                        }
                    }
                    _ => Size::ZERO,
                }
            },
        );

        self.flatten_rects(root_idx, 0.0, 0.0);
    }

    fn insert_element(&mut self, el: Element) -> usize {
        let idx = self.nodes.len();
        let taffy_style = to_taffy_style(&el.style);
        let taffy_id = self
            .taffy
            .new_leaf_with_context(taffy_style, idx)
            .expect("taffy leaf");

        let has_children = !el.children.is_empty();
        self.nodes.push(ArenaNode {
            style: el.style,
            kind: el.kind,
            on_click: el.on_click,
            children: Vec::with_capacity(el.children.len()),
            taffy_id,
        });

        if has_children {
            let mut child_taffy_ids = Vec::with_capacity(el.children.len());
            let mut child_indices = Vec::with_capacity(el.children.len());
            for child in el.children {
                let c_idx = self.insert_element(child);
                child_taffy_ids.push(self.nodes[c_idx].taffy_id);
                child_indices.push(c_idx);
            }
            let _ = self.taffy.set_children(taffy_id, &child_taffy_ids);
            self.nodes[idx].children = child_indices;
        }

        idx
    }

    fn flatten_rects(&mut self, idx: usize, parent_x: f32, parent_y: f32) {
        let layout = self
            .taffy
            .layout(self.nodes[idx].taffy_id)
            .copied()
            .unwrap_or_default();
        let abs = Rect {
            x: parent_x + layout.location.x,
            y: parent_y + layout.location.y,
            w: layout.size.width,
            h: layout.size.height,
        };
        self.rects[idx] = abs;

        let child_count = self.nodes[idx].children.len();
        for c in 0..child_count {
            let c_idx = self.nodes[idx].children[c];
            self.flatten_rects(c_idx, abs.x, abs.y);
        }
    }

    /// Topmost interactive node hit-test in reverse paint order.
    pub fn hit_test(&self, x: f32, y: f32) -> Option<ActionId> {
        let root = self.root_idx?;
        self.hit_test_node(root, x, y)
    }

    fn hit_test_node(&self, idx: usize, x: f32, y: f32) -> Option<ActionId> {
        let rect = self.rects[idx];
        if self.nodes[idx].style.overflow == Overflow::Hidden && !rect.contains(x, y) {
            return None;
        }

        for &c_idx in self.nodes[idx].children.iter().rev() {
            if let Some(hit) = self.hit_test_node(c_idx, x, y) {
                return Some(hit);
            }
        }

        if rect.contains(x, y) {
            if let Some(action) = self.nodes[idx].on_click {
                return Some(action);
            }
        }
        None
    }

    pub fn collect_draw_list(
        &self,
        viewport: Rect,
        hovered_action: Option<ActionId>,
        inspector_enabled: bool,
        out: &mut DrawList,
    ) {
        out.clear();
        out.node_count = self.nodes.len();
        if let Some(root) = self.root_idx {
            self.collect_node(root, viewport, hovered_action, inspector_enabled, out);
        }
    }

    fn collect_node(
        &self,
        idx: usize,
        clip: Rect,
        hovered_action: Option<ActionId>,
        inspector_enabled: bool,
        out: &mut DrawList,
    ) {
        let node = &self.nodes[idx];
        let rect = self.rects[idx];

        // Viewport culling: skip entire invisible subtrees
        if rect.w <= 0.0 || rect.h <= 0.0 || !rect.intersects(&clip) {
            out.culled_count += 1;
            return;
        }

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
            out.quads.push(QuadCmd {
                rect,
                bg_color: bg,
                border_color: node.style.border_color,
                corner_radius: node.style.corner_radius,
                border_width: node.style.border_width,
                clip_rect: clip,
            });
        }

        match &node.kind {
            ElementKind::Container => {}
            ElementKind::Text(s) => {
                if !s.is_empty() {
                    out.texts.push(TextCmd {
                        rect,
                        text: s.clone(),
                        color: node.style.text_color,
                        font_size: node.style.font_size,
                        bold: node.style.bold,
                        mono: node.style.mono,
                        clip_rect: clip,
                    });
                }
            }
            ElementKind::Image {
                handle,
                fit,
                zoom,
                pan,
                img_size,
            } => {
                let target_rect = compute_image_rect(rect, *img_size, *fit, *zoom, *pan);
                if target_rect.intersects(&next_clip) {
                    out.images.push(ImageCmd {
                        rect: target_rect,
                        handle: *handle,
                        tint: Color::rgb_u8(255, 255, 255),
                        uv_rect: [0.0, 0.0, 1.0, 1.0],
                        clip_rect: next_clip,
                    });
                }
            }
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
            self.collect_node(c_idx, next_clip, hovered_action, inspector_enabled, out);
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

fn to_dim(len: Length) -> Dimension {
    match len {
        Length::Auto => Dimension::Auto,
        Length::Px(v) => Dimension::Length(v),
        Length::Percent(p) => Dimension::Percent(p),
    }
}

fn to_taffy_style(st: &Style) -> taffy::Style {
    taffy::Style {
        display: Display::Flex,
        flex_direction: match st.direction {
            FlexDir::Row => FlexDirection::Row,
            FlexDir::Column => FlexDirection::Column,
        },
        align_items: Some(match st.align_items {
            Align::Start => AlignItems::FlexStart,
            Align::Center => AlignItems::Center,
            Align::End => AlignItems::FlexEnd,
            Align::Stretch => AlignItems::Stretch,
        }),
        justify_content: Some(match st.justify_content {
            Justify::Start => JustifyContent::FlexStart,
            Justify::Center => JustifyContent::Center,
            Justify::End => JustifyContent::FlexEnd,
            Justify::SpaceBetween => JustifyContent::SpaceBetween,
        }),
        size: Size {
            width: to_dim(st.width),
            height: to_dim(st.height),
        },
        min_size: Size {
            width: to_dim(st.min_width),
            height: to_dim(st.min_height),
        },
        max_size: Size {
            width: to_dim(st.max_width),
            height: to_dim(st.max_height),
        },
        padding: taffy::Rect {
            top: LengthPercentage::Length(st.padding.top),
            right: LengthPercentage::Length(st.padding.right),
            bottom: LengthPercentage::Length(st.padding.bottom),
            left: LengthPercentage::Length(st.padding.left),
        },
        margin: taffy::Rect {
            top: LengthPercentageAuto::Length(st.margin.top),
            right: LengthPercentageAuto::Length(st.margin.right),
            bottom: LengthPercentageAuto::Length(st.margin.bottom),
            left: LengthPercentageAuto::Length(st.margin.left),
        },
        gap: Size {
            width: LengthPercentage::Length(st.gap),
            height: LengthPercentage::Length(st.gap),
        },
        flex_grow: st.flex_grow,
        flex_shrink: st.flex_shrink,
        overflow: taffy::Point {
            x: match st.overflow {
                Overflow::Visible => taffy::Overflow::Visible,
                Overflow::Hidden => taffy::Overflow::Hidden,
            },
            y: match st.overflow {
                Overflow::Visible => taffy::Overflow::Visible,
                Overflow::Hidden => taffy::Overflow::Hidden,
            },
        },
        ..Default::default()
    }
}
