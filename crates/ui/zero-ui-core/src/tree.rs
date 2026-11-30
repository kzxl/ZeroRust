use crate::a11y::{A11yProps, A11yRole, A11ySnapshot, A11ySnapshotNode};
use crate::draw::{DrawList, ImageCmd, QuadCmd, Rect};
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

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ReconcileStats {
    pub reused_nodes: usize,
    pub created_nodes: usize,
    pub removed_nodes: usize,
    pub layout_dirty_nodes: usize,
    pub memo_skipped_subtrees: usize,
    pub layout_skipped: bool,
}

struct ArenaNode {
    style: Style,
    kind: ElementKind,
    on_click: Option<ActionId>,
    children: Vec<usize>,
    taffy_id: NodeId,
    last_measured: Option<(f32, f32)>,
    memo_key: Option<u64>,
    a11y: Option<Box<A11yProps>>,
}

/// Incremental retained-arena UI tree backed by `taffy` Flexbox layout, viewport culling, and layered hit-testing.
pub struct UiTree {
    nodes: Vec<Option<ArenaNode>>,
    rects: Vec<Rect>,
    free_slots: Vec<usize>,
    live_count: usize,
    root_idx: Option<usize>,
    taffy: TaffyTree<usize>,
    last_viewport: (f32, f32),
    last_stats: ReconcileStats,
}

impl Default for UiTree {
    fn default() -> Self {
        Self::new()
    }
}

impl UiTree {
    pub fn new() -> Self {
        Self {
            nodes: Vec::with_capacity(256),
            rects: Vec::with_capacity(256),
            free_slots: Vec::new(),
            live_count: 0,
            root_idx: None,
            taffy: TaffyTree::new(),
            last_viewport: (-1.0, -1.0),
            last_stats: ReconcileStats::default(),
        }
    }

    pub fn node_count(&self) -> usize {
        self.live_count
    }

    pub fn last_reconcile_stats(&self) -> ReconcileStats {
        self.last_stats
    }

    pub fn build_and_layout(
        &mut self,
        root: Element,
        viewport_w: f32,
        viewport_h: f32,
        measurer: &mut dyn TextMeasurer,
    ) {
        let vw = viewport_w.max(1.0);
        let vh = viewport_h.max(1.0);
        let mut stats = ReconcileStats::default();

        let (root_idx, any_dirty) = if let Some(existing_root) = self.root_idx {
            let dirty = self.reconcile_node(existing_root, root, measurer, &mut stats);
            (existing_root, dirty)
        } else {
            let idx = self.insert_element(root, measurer, &mut stats);
            self.root_idx = Some(idx);
            (idx, true)
        };

        let viewport_changed =
            (vw - self.last_viewport.0).abs() > 0.01 || (vh - self.last_viewport.1).abs() > 0.01;

        if !any_dirty && !viewport_changed {
            stats.layout_skipped = true;
            self.last_stats = stats;
            return;
        }

        let root_taffy = self.nodes[root_idx]
            .as_ref()
            .expect("root node present")
            .taffy_id;
        let avail = Size {
            width: AvailableSpace::Definite(vw),
            height: AvailableSpace::Definite(vh),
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
                let Some(node) = nodes_ref.get(idx).and_then(|n| n.as_ref()) else {
                    return Size::ZERO;
                };
                match &node.kind {
                    ElementKind::Text(txt) => {
                        let st = &node.style;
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
        self.last_viewport = (vw, vh);
        self.last_stats = stats;
    }

    fn alloc_slot(&mut self) -> usize {
        if let Some(slot) = self.free_slots.pop() {
            slot
        } else {
            let slot = self.nodes.len();
            self.nodes.push(None);
            self.rects.push(Rect::default());
            slot
        }
    }

    fn insert_element(
        &mut self,
        el: Element,
        measurer: &mut dyn TextMeasurer,
        stats: &mut ReconcileStats,
    ) -> usize {
        let idx = self.alloc_slot();
        let taffy_style = to_taffy_style(&el.style);
        let taffy_id = self
            .taffy
            .new_leaf_with_context(taffy_style, idx)
            .expect("taffy leaf");

        let measured = match &el.kind {
            ElementKind::Text(txt) => {
                Some(measurer.measure(txt, el.style.font_size, el.style.bold, el.style.mono, None))
            }
            _ => None,
        };

        let has_children = !el.children.is_empty();
        let memo_key = el.memo_key;
        self.nodes[idx] = Some(ArenaNode {
            style: el.style,
            kind: el.kind,
            on_click: el.on_click,
            children: Vec::with_capacity(el.children.len()),
            taffy_id,
            last_measured: measured,
            memo_key,
            a11y: el.a11y,
        });
        self.live_count += 1;
        stats.created_nodes += 1;
        stats.layout_dirty_nodes += 1;

        if has_children {
            let mut child_taffy_ids = Vec::with_capacity(el.children.len());
            let mut child_indices = Vec::with_capacity(el.children.len());
            for child in el.children {
                let c_idx = self.insert_element(child, measurer, stats);
                let c_taffy = self.nodes[c_idx].as_ref().unwrap().taffy_id;
                child_taffy_ids.push(c_taffy);
                child_indices.push(c_idx);
            }
            let _ = self.taffy.set_children(taffy_id, &child_taffy_ids);
            self.nodes[idx].as_mut().unwrap().children = child_indices;
        }

        idx
    }

    fn remove_subtree(&mut self, idx: usize, stats: &mut ReconcileStats) {
        let Some(mut node) = self.nodes[idx].take() else {
            return;
        };
        for c_idx in node.children.drain(..) {
            self.remove_subtree(c_idx, stats);
        }
        let _ = self.taffy.remove(node.taffy_id);
        self.free_slots.push(idx);
        self.live_count = self.live_count.saturating_sub(1);
        stats.removed_nodes += 1;
    }

    fn reconcile_node(
        &mut self,
        idx: usize,
        mut el: Element,
        measurer: &mut dyn TextMeasurer,
        stats: &mut ReconcileStats,
    ) -> bool {
        if let Some(new_key) = el.memo_key {
            if self.nodes[idx].as_ref().and_then(|n| n.memo_key) == Some(new_key) {
                stats.reused_nodes += 1;
                stats.memo_skipped_subtrees += 1;
                return false;
            }
        }
        stats.reused_nodes += 1;
        let new_children = std::mem::take(&mut el.children);

        let (taffy_id, mut dirty, old_children_len) = {
            let node = self.nodes[idx].as_mut().expect("reconcile node exists");
            let mut node_dirty = false;

            let layout_style_changed = !node.style.layout_eq(&el.style);
            let font_changed = node.style.font_size.to_bits() != el.style.font_size.to_bits()
                || node.style.bold != el.style.bold
                || node.style.mono != el.style.mono;

            if layout_style_changed {
                let _ = self
                    .taffy
                    .set_style(node.taffy_id, to_taffy_style(&el.style));
                node_dirty = true;
            }
            node.style = el.style;
            node.on_click = el.on_click;
            node.memo_key = el.memo_key;
            node.a11y = el.a11y;

            match (&mut node.kind, el.kind) {
                (ElementKind::Text(old_txt), ElementKind::Text(new_txt)) => {
                    if *old_txt != new_txt || font_changed {
                        let new_m = measurer.measure(
                            &new_txt,
                            node.style.font_size,
                            node.style.bold,
                            node.style.mono,
                            None,
                        );
                        *old_txt = new_txt;
                        if node.last_measured != Some(new_m) {
                            node.last_measured = Some(new_m);
                            let _ = self.taffy.mark_dirty(node.taffy_id);
                            node_dirty = true;
                        }
                    }
                }
                (old_kind, ElementKind::Text(new_txt)) => {
                    let new_m = measurer.measure(
                        &new_txt,
                        node.style.font_size,
                        node.style.bold,
                        node.style.mono,
                        None,
                    );
                    *old_kind = ElementKind::Text(new_txt);
                    node.last_measured = Some(new_m);
                    let _ = self.taffy.mark_dirty(node.taffy_id);
                    node_dirty = true;
                }
                (
                    ElementKind::Image {
                        handle,
                        fit,
                        zoom,
                        pan,
                        img_size,
                    },
                    ElementKind::Image {
                        handle: nh,
                        fit: nf,
                        zoom: nz,
                        pan: np,
                        img_size: ns,
                    },
                ) => {
                    *handle = nh;
                    *fit = nf;
                    *zoom = nz;
                    *pan = np;
                    *img_size = ns;
                }
                (ElementKind::Container, ElementKind::Container) => {}
                (old_kind, new_kind) => {
                    *old_kind = new_kind;
                    node.last_measured = None;
                    let _ = self.taffy.mark_dirty(node.taffy_id);
                    node_dirty = true;
                }
            }

            if node_dirty {
                stats.layout_dirty_nodes += 1;
            }
            (node.taffy_id, node_dirty, node.children.len())
        };

        let new_len = new_children.len();
        let common = old_children_len.min(new_len);
        let mut iter = new_children.into_iter();

        for pos in 0..common {
            let child_el = iter.next().unwrap();
            let c_idx = self.nodes[idx].as_ref().unwrap().children[pos];
            if self.reconcile_node(c_idx, child_el, measurer, stats) {
                dirty = true;
            }
        }

        if new_len != old_children_len {
            if new_len > old_children_len {
                let mut added_indices = Vec::with_capacity(new_len - old_children_len);
                for extra_el in iter {
                    let c_idx = self.insert_element(extra_el, measurer, stats);
                    added_indices.push(c_idx);
                }
                self.nodes[idx]
                    .as_mut()
                    .unwrap()
                    .children
                    .extend(added_indices);
            } else {
                let removed: Vec<usize> = self.nodes[idx]
                    .as_mut()
                    .unwrap()
                    .children
                    .drain(new_len..)
                    .collect();
                for r_idx in removed {
                    self.remove_subtree(r_idx, stats);
                }
            }

            let child_taffy_ids: Vec<NodeId> = self.nodes[idx]
                .as_ref()
                .unwrap()
                .children
                .iter()
                .map(|&c_idx| self.nodes[c_idx].as_ref().unwrap().taffy_id)
                .collect();
            let _ = self.taffy.set_children(taffy_id, &child_taffy_ids);
            dirty = true;
            stats.layout_dirty_nodes += 1;
        }

        dirty
    }

    fn flatten_rects(&mut self, idx: usize, parent_x: f32, parent_y: f32) {
        let (taffy_id, scroll_y, child_count) = {
            let node = self.nodes[idx].as_ref().expect("flatten node exists");
            (node.taffy_id, node.style.scroll_y, node.children.len())
        };
        let layout = self.taffy.layout(taffy_id).copied().unwrap_or_default();
        let abs = Rect {
            x: parent_x + layout.location.x,
            y: parent_y + layout.location.y,
            w: layout.size.width,
            h: layout.size.height,
        };
        self.rects[idx] = abs;

        let child_origin_y = abs.y - scroll_y;
        for c in 0..child_count {
            let c_idx = self.nodes[idx].as_ref().unwrap().children[c];
            self.flatten_rects(c_idx, abs.x, child_origin_y);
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
        out.clear();
        out.node_count = self.live_count;
        if let Some(root) = self.root_idx {
            self.collect_node(root, viewport, 0, hovered_action, inspector_enabled, out);
        }
    }

    fn collect_node(
        &self,
        idx: usize,
        clip: Rect,
        parent_z: i16,
        hovered_action: Option<ActionId>,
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
            } => {
                let target_rect = compute_image_rect(rect, *img_size, *fit, *zoom, *pan);
                if target_rect.intersects(&next_clip) {
                    out.push_image(
                        ImageCmd {
                            rect: target_rect,
                            handle: *handle,
                            tint: Color::rgb_u8(255, 255, 255),
                            uv_rect: [0.0, 0.0, 1.0, 1.0],
                            clip_rect: next_clip,
                        },
                        effective_z,
                    );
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
            self.collect_node(
                c_idx,
                next_clip,
                effective_z,
                hovered_action,
                inspector_enabled,
                out,
            );
        }
    }

    /// Builds a pruned semantic accessibility snapshot on demand (0.00 ms cost when inactive).
    pub fn build_a11y_snapshot(&self, window_title: &str) -> A11ySnapshot {
        let mut nodes = Vec::new();
        nodes.push(A11ySnapshotNode {
            id: 0,
            role: A11yRole::Window,
            label: Some(window_title.to_string()),
            value: None,
            toggled: None,
            selected: None,
            focused: false,
            numeric_value: None,
            bounds: Rect::new(0.0, 0.0, self.last_viewport.0.max(0.0), self.last_viewport.1.max(0.0)),
            action: None,
            children: Vec::new(),
        });

        let mut focus_id: Option<u64> = None;
        let root_children = if let Some(root_idx) = self.root_idx {
            self.collect_a11y_node(root_idx, &mut nodes, &mut focus_id)
        } else {
            Vec::new()
        };
        nodes[0].children = root_children;

        A11ySnapshot {
            root_id: 0,
            focus_id: focus_id.unwrap_or(0),
            nodes,
        }
    }

    fn collect_a11y_node(
        &self,
        idx: usize,
        out: &mut Vec<A11ySnapshotNode>,
        focus_id: &mut Option<u64>,
    ) -> Vec<u64> {
        let Some(node) = self.nodes.get(idx).and_then(|n| n.as_ref()) else {
            return Vec::new();
        };

        let a11y_ref = node.a11y.as_deref();
        let inferred_role = a11y_ref.and_then(|a| a.role).or_else(|| {
            if node.on_click.is_some() {
                Some(A11yRole::Button)
            } else if matches!(node.kind, ElementKind::Text(_)) {
                Some(A11yRole::Label)
            } else if matches!(node.kind, ElementKind::Image { .. }) {
                Some(A11yRole::Image)
            } else if a11y_ref.is_some() {
                Some(A11yRole::Group)
            } else {
                None
            }
        });

        let Some(role) = inferred_role else {
            // Prune pure layout wrapper containers and hoist their semantic children.
            let mut hoisted = Vec::new();
            for &c_idx in &node.children {
                hoisted.extend(self.collect_a11y_node(c_idx, out, focus_id));
            }
            return hoisted;
        };

        let mut label = a11y_ref.and_then(|a| a.label.clone());
        if label.is_none() {
            if let ElementKind::Text(ref s) = node.kind {
                let trimmed = s.trim();
                if !trimmed.is_empty() {
                    label = Some(trimmed.to_string());
                }
            } else if role != A11yRole::ScrollView {
                let mut parts = Vec::new();
                self.collect_descendant_text(idx, &mut parts);
                if !parts.is_empty() {
                    label = Some(parts.join(" "));
                }
            }
        }

        // Skip unannotated whitespace/empty text leaves to keep Windows UIA crisp.
        if role == A11yRole::Label
            && a11y_ref.is_none()
            && node.on_click.is_none()
            && label.as_deref().is_none_or(|l| l.is_empty())
        {
            return Vec::new();
        }

        let id = (idx as u64) + 1;
        let slot = out.len();
        out.push(A11ySnapshotNode {
            id,
            role,
            label,
            value: a11y_ref.and_then(|a| a.value.clone()),
            toggled: a11y_ref.and_then(|a| a.toggled),
            selected: a11y_ref.and_then(|a| a.selected),
            focused: a11y_ref.is_some_and(|a| a.focused),
            numeric_value: a11y_ref.and_then(|a| a.numeric_value),
            bounds: self.rects[idx],
            action: node.on_click,
            children: Vec::new(),
        });

        if a11y_ref.is_some_and(|a| a.focused) && focus_id.is_none() {
            *focus_id = Some(id);
        }

        if !role.is_atomic_interactive() {
            let mut children_ids = Vec::new();
            for &c_idx in &node.children {
                children_ids.extend(self.collect_a11y_node(c_idx, out, focus_id));
            }
            out[slot].children = children_ids;
        }

        vec![id]
    }

    fn collect_descendant_text(&self, idx: usize, out: &mut Vec<String>) {
        let Some(node) = self.nodes.get(idx).and_then(|n| n.as_ref()) else {
            return;
        };
        if let ElementKind::Text(ref s) = node.kind {
            let trimmed = s.trim();
            if !trimmed.is_empty() {
                out.push(trimmed.to_string());
            }
        }
        for &c_idx in &node.children {
            self.collect_descendant_text(c_idx, out);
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
