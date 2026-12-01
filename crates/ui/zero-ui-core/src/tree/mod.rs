mod a11y_snapshot;
mod paint;

pub use paint::{compute_image_rect, HitResult};

use crate::a11y::A11yProps;
use crate::custom_paint::{CustomPainter, HitRegion};
use crate::draw::Rect;
use crate::element::{ActionId, Element, ElementKind};
use crate::style::{
    Align, DisplayMode, FlexDir, FlexWrapMode, Justify, Length, Overflow, PositionMode, Style,
};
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
    pub partial_relayouts: usize,
    pub layout_skipped: bool,
}

pub(super) struct ArenaNode {
    pub(super) style: Style,
    pub(super) kind: ElementKind,
    pub(super) on_click: Option<ActionId>,
    pub(super) on_drag: Option<ActionId>,
    pub(super) children: Vec<usize>,
    pub(super) taffy_id: NodeId,
    pub(super) last_measured: Option<(f32, f32)>,
    pub(super) memo_key: Option<u64>,
    pub(super) a11y: Option<Box<A11yProps>>,
    pub(super) stop_pointer: bool,
    pub(super) focus_trap: bool,
    pub(super) disabled: bool,
    pub(super) portal: bool,
    pub(super) has_portal: bool,
    pub(super) custom_paint: Option<CustomPainter>,
    pub(super) hit_region: Option<HitRegion>,
}

/// Incremental retained-arena UI tree backed by `taffy` Flexbox layout, viewport culling, and layered hit-testing.
pub struct UiTree {
    pub(super) nodes: Vec<Option<ArenaNode>>,
    pub(super) rects: Vec<Rect>,
    pub(super) free_slots: Vec<usize>,
    pub(super) live_count: usize,
    pub(super) root_idx: Option<usize>,
    pub(super) taffy: TaffyTree<usize>,
    pub(super) last_viewport: (f32, f32),
    pub(super) last_stats: ReconcileStats,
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

        let mut dirty_boundaries: Vec<usize> = Vec::new();
        let mut scroll_only_roots: Vec<usize> = Vec::new();
        let (root_idx, root_dirty) = if let Some(existing_root) = self.root_idx {
            let dirty = self.reconcile_node(
                existing_root,
                root,
                measurer,
                &mut stats,
                &mut dirty_boundaries,
                &mut scroll_only_roots,
            );
            (existing_root, dirty)
        } else {
            let idx = self.insert_element(root, measurer, &mut stats);
            self.root_idx = Some(idx);
            (idx, true)
        };

        let viewport_changed =
            (vw - self.last_viewport.0).abs() > 0.01 || (vh - self.last_viewport.1).abs() > 0.01;

        if !root_dirty && !viewport_changed && dirty_boundaries.is_empty() {
            if !scroll_only_roots.is_empty() {
                scroll_only_roots.sort_unstable();
                scroll_only_roots.dedup();
                for &s_idx in &scroll_only_roots {
                    if self.nodes.get(s_idx).and_then(|n| n.as_ref()).is_some() {
                        let s_rect = self.rects[s_idx];
                        self.flatten_rects_from_boundary(s_idx, s_rect);
                    }
                }
            }
            stats.layout_skipped = true;
            self.last_stats = stats;
            return;
        }

        if root_dirty || viewport_changed {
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
                    measure_taffy_leaf(known_dims, avail_space, node_ctx.as_deref(), nodes_ref, measurer)
                },
            );
            self.flatten_rects(root_idx, 0.0, 0.0);
        } else {
            dirty_boundaries.sort_unstable();
            dirty_boundaries.dedup();
            stats.partial_relayouts = dirty_boundaries.len();
            for &b_idx in &dirty_boundaries {
                let Some(b_node) = self.nodes[b_idx].as_ref() else {
                    continue;
                };
                let b_taffy = b_node.taffy_id;
                let b_rect = self.rects[b_idx];
                let avail = Size {
                    width: AvailableSpace::Definite(b_rect.w.max(1.0)),
                    height: AvailableSpace::Definite(b_rect.h.max(1.0)),
                };
                let nodes_ref = &self.nodes;
                let _ = self.taffy.compute_layout_with_measure(
                    b_taffy,
                    avail,
                    |known_dims, avail_space, _node_id, node_ctx, _style| {
                        measure_taffy_leaf(known_dims, avail_space, node_ctx.as_deref(), nodes_ref, measurer)
                    },
                );
                self.flatten_rects_from_boundary(b_idx, b_rect);
            }
            if !scroll_only_roots.is_empty() {
                scroll_only_roots.sort_unstable();
                scroll_only_roots.dedup();
                for &s_idx in &scroll_only_roots {
                    if !dirty_boundaries.contains(&s_idx)
                        && self.nodes.get(s_idx).and_then(|n| n.as_ref()).is_some()
                    {
                        let s_rect = self.rects[s_idx];
                        self.flatten_rects_from_boundary(s_idx, s_rect);
                    }
                }
            }
        }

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
        let is_portal = el.portal;
        self.nodes[idx] = Some(ArenaNode {
            style: el.style,
            kind: el.kind,
            on_click: el.on_click,
            on_drag: el.on_drag,
            children: Vec::with_capacity(el.children.len()),
            taffy_id,
            last_measured: measured,
            memo_key,
            a11y: el.a11y,
            stop_pointer: el.stop_pointer,
            focus_trap: el.focus_trap,
            disabled: el.disabled,
            portal: is_portal,
            has_portal: is_portal,
            custom_paint: el.custom_paint,
            hit_region: el.hit_region,
        });
        self.live_count += 1;
        stats.created_nodes += 1;
        stats.layout_dirty_nodes += 1;

        if has_children {
            let mut child_taffy_ids = Vec::with_capacity(el.children.len());
            let mut child_indices = Vec::with_capacity(el.children.len());
            let mut any_child_portal = false;
            for child in el.children {
                let c_idx = self.insert_element(child, measurer, stats);
                let c_node = self.nodes[c_idx].as_ref().unwrap();
                let c_taffy = c_node.taffy_id;
                any_child_portal |= c_node.has_portal;
                child_taffy_ids.push(c_taffy);
                child_indices.push(c_idx);
            }
            let _ = self.taffy.set_children(taffy_id, &child_taffy_ids);
            let node_mut = self.nodes[idx].as_mut().unwrap();
            node_mut.children = child_indices;
            node_mut.has_portal = is_portal || any_child_portal;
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
        dirty_boundaries: &mut Vec<usize>,
        scroll_only_roots: &mut Vec<usize>,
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

        let (taffy_id, self_dirty, old_children_len) = {
            let node = self.nodes[idx].as_mut().expect("reconcile node exists");
            let mut node_dirty = false;

            let layout_style_changed = !node.style.layout_eq(&el.style);
            let scroll_changed = !node.style.scroll_eq(&el.style);
            let font_changed = node.style.font_size.to_bits() != el.style.font_size.to_bits()
                || node.style.bold != el.style.bold
                || node.style.mono != el.style.mono;

            if layout_style_changed {
                let _ = self
                    .taffy
                    .set_style(node.taffy_id, to_taffy_style(&el.style));
                node_dirty = true;
            } else if scroll_changed {
                scroll_only_roots.push(idx);
            }
            node.style = el.style;
            node.on_click = el.on_click;
            node.on_drag = el.on_drag;
            node.memo_key = el.memo_key;
            node.a11y = el.a11y;
            node.stop_pointer = el.stop_pointer;
            node.focus_trap = el.focus_trap;
            node.disabled = el.disabled;
            node.portal = el.portal;
            node.custom_paint = el.custom_paint;
            node.hit_region = el.hit_region;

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
                        let cur_w = self.rects[idx].w;
                        let may_wrap = cur_w <= 0.0
                            || node.last_measured.is_none_or(|m| m.0 > cur_w + 1.0)
                            || new_m.0 > cur_w + 1.0;
                        if may_wrap || node.last_measured != Some(new_m) {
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
                        transform,
                    },
                    ElementKind::Image {
                        handle: nh,
                        fit: nf,
                        zoom: nz,
                        pan: np,
                        img_size: ns,
                        transform: nt,
                    },
                ) => {
                    *handle = nh;
                    *fit = nf;
                    *zoom = nz;
                    *pan = np;
                    *img_size = ns;
                    *transform = nt;
                }
                (ElementKind::Container, ElementKind::Container) => {}
                (ElementKind::Canvas(old_ops), ElementKind::Canvas(new_ops)) => {
                    *old_ops = new_ops;
                }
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
        let mut inner_dirty = false;

        for pos in 0..common {
            let child_el = iter.next().unwrap();
            let c_idx = self.nodes[idx].as_ref().unwrap().children[pos];
            if self.reconcile_node(
                c_idx,
                child_el,
                measurer,
                stats,
                dirty_boundaries,
                scroll_only_roots,
            ) {
                inner_dirty = true;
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
            inner_dirty = true;
            stats.layout_dirty_nodes += 1;
        }

        let any_child_portal = self.nodes[idx]
            .as_ref()
            .unwrap()
            .children
            .iter()
            .any(|&c_idx| self.nodes[c_idx].as_ref().is_some_and(|c| c.has_portal));
        if let Some(node_mut) = self.nodes[idx].as_mut() {
            node_mut.has_portal = node_mut.portal || any_child_portal;
        }

        if !self_dirty && inner_dirty {
            let is_boundary = self.nodes[idx]
                .as_ref()
                .is_some_and(|n| is_relayout_boundary(n, self.rects[idx]));
            if is_boundary {
                dirty_boundaries.push(idx);
                return false;
            }
        }

        self_dirty || inner_dirty
    }

    fn flatten_rects(&mut self, idx: usize, parent_x: f32, parent_y: f32) {
        let (taffy_id, scroll_x, scroll_y, child_count) = {
            let node = self.nodes[idx].as_ref().expect("flatten node exists");
            (
                node.taffy_id,
                node.style.scroll_x,
                node.style.scroll_y,
                node.children.len(),
            )
        };
        let layout = self.taffy.layout(taffy_id).copied().unwrap_or_default();
        let abs = Rect {
            x: parent_x + layout.location.x,
            y: parent_y + layout.location.y,
            w: layout.size.width,
            h: layout.size.height,
        };
        self.rects[idx] = abs;

        let child_origin_x = abs.x - scroll_x;
        let child_origin_y = abs.y - scroll_y;
        for c in 0..child_count {
            let c_idx = self.nodes[idx].as_ref().unwrap().children[c];
            self.flatten_rects(c_idx, child_origin_x, child_origin_y);
        }
    }

    fn flatten_rects_from_boundary(&mut self, idx: usize, boundary_rect: Rect) {
        let (scroll_x, scroll_y, child_count) = {
            let node = self.nodes[idx].as_ref().expect("boundary node exists");
            (node.style.scroll_x, node.style.scroll_y, node.children.len())
        };
        self.rects[idx] = boundary_rect;
        let child_origin_x = boundary_rect.x - scroll_x;
        let child_origin_y = boundary_rect.y - scroll_y;
        for c in 0..child_count {
            let c_idx = self.nodes[idx].as_ref().unwrap().children[c];
            self.flatten_rects(c_idx, child_origin_x, child_origin_y);
        }
    }
}

#[inline]
fn is_relayout_boundary(node: &ArenaNode, rect: Rect) -> bool {
    matches!(node.kind, ElementKind::Container)
        && rect.w > 0.0
        && rect.h > 0.0
        && (node.style.contain_layout
            || (matches!(node.style.width, Length::Px(_))
                && matches!(node.style.height, Length::Px(_))))
}

fn measure_taffy_leaf(
    known_dims: Size<Option<f32>>,
    avail_space: Size<AvailableSpace>,
    node_ctx: Option<&usize>,
    nodes_ref: &[Option<ArenaNode>],
    measurer: &mut dyn TextMeasurer,
) -> Size<f32> {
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
}

fn to_dim(len: Length) -> Dimension {
    match len {
        Length::Auto => Dimension::Auto,
        Length::Px(v) => Dimension::Length(v),
        Length::Percent(p) => Dimension::Percent(p),
    }
}

fn to_inset(v: Option<f32>) -> LengthPercentageAuto {
    match v {
        Some(px) => LengthPercentageAuto::Length(px),
        None => LengthPercentageAuto::Auto,
    }
}

fn to_align(a: Align) -> AlignItems {
    match a {
        Align::Start => AlignItems::FlexStart,
        Align::Center => AlignItems::Center,
        Align::End => AlignItems::FlexEnd,
        Align::Stretch => AlignItems::Stretch,
    }
}

fn to_taffy_style(st: &Style) -> taffy::Style {
    let is_grid = st.display == DisplayMode::Grid || st.grid_cols > 0;
    let gap_x = st.col_gap.unwrap_or(st.gap);
    let gap_y = st.row_gap.unwrap_or(st.gap);
    taffy::Style {
        display: if is_grid { Display::Grid } else { Display::Flex },
        flex_wrap: match st.flex_wrap {
            FlexWrapMode::NoWrap => FlexWrap::NoWrap,
            FlexWrapMode::Wrap => FlexWrap::Wrap,
        },
        grid_template_columns: if is_grid && st.grid_cols > 0 {
            vec![fr(1.0_f32); st.grid_cols as usize]
        } else {
            Vec::new()
        },
        position: match st.position {
            PositionMode::Relative => taffy::Position::Relative,
            PositionMode::Absolute => taffy::Position::Absolute,
        },
        inset: taffy::Rect {
            top: to_inset(st.inset_top),
            right: to_inset(st.inset_right),
            bottom: to_inset(st.inset_bottom),
            left: to_inset(st.inset_left),
        },
        flex_direction: match st.direction {
            FlexDir::Row => FlexDirection::Row,
            FlexDir::Column => FlexDirection::Column,
        },
        align_items: Some(to_align(st.align_items)),
        align_self: st.align_self.map(to_align),
        justify_content: Some(match st.justify_content {
            Justify::Start => JustifyContent::FlexStart,
            Justify::Center => JustifyContent::Center,
            Justify::End => JustifyContent::FlexEnd,
            Justify::SpaceBetween => JustifyContent::SpaceBetween,
        }),
        aspect_ratio: st.aspect_ratio,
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
            width: LengthPercentage::Length(gap_x),
            height: LengthPercentage::Length(gap_y),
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
