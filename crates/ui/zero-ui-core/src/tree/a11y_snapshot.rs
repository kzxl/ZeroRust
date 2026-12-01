use super::UiTree;
use crate::a11y::{A11yRole, A11ySnapshot, A11ySnapshotNode};
use crate::draw::Rect;
use crate::element::{ActionId, ElementKind};

impl UiTree {
    /// Builds a pruned semantic accessibility snapshot on demand (0.00 ms cost when inactive).
    pub fn build_a11y_snapshot(&self, window_title: &str) -> A11ySnapshot {
        self.build_a11y_snapshot_with_focus(window_title, None)
    }

    pub fn build_a11y_snapshot_with_focus(
        &self,
        window_title: &str,
        focused_action: Option<ActionId>,
    ) -> A11ySnapshot {
        let mut nodes = Vec::new();
        nodes.push(A11ySnapshotNode {
            id: 0,
            role: A11yRole::Window,
            label: Some(window_title.to_string()),
            value: None,
            toggled: None,
            selected: None,
            focused: false,
            disabled: false,
            numeric_value: None,
            bounds: Rect::new(
                0.0,
                0.0,
                self.last_viewport.0.max(0.0),
                self.last_viewport.1.max(0.0),
            ),
            action: None,
            children: Vec::new(),
        });

        let mut focus_id: Option<u64> = None;
        let root_children = if let Some(root_idx) = self.root_idx {
            self.collect_a11y_node(root_idx, focused_action, false, &mut nodes, &mut focus_id)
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
        focused_action: Option<ActionId>,
        parent_disabled: bool,
        out: &mut Vec<A11ySnapshotNode>,
        focus_id: &mut Option<u64>,
    ) -> Vec<u64> {
        let Some(node) = self.nodes.get(idx).and_then(|n| n.as_ref()) else {
            return Vec::new();
        };

        let a11y_ref = node.a11y.as_deref();
        let eff_disabled = parent_disabled || node.disabled || a11y_ref.is_some_and(|a| a.disabled);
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
                hoisted.extend(self.collect_a11y_node(
                    c_idx,
                    focused_action,
                    eff_disabled,
                    out,
                    focus_id,
                ));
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

        let explicit_focused = a11y_ref.is_some_and(|a| a.focused);
        let action_focused =
            !eff_disabled && matches!((node.on_click, focused_action), (Some(a), Some(b)) if a == b);
        let id = (idx as u64) + 1;
        let slot = out.len();
        out.push(A11ySnapshotNode {
            id,
            role,
            label,
            value: a11y_ref.and_then(|a| a.value.clone()),
            toggled: a11y_ref.and_then(|a| a.toggled),
            selected: a11y_ref.and_then(|a| a.selected),
            focused: explicit_focused || action_focused,
            disabled: eff_disabled,
            numeric_value: a11y_ref.and_then(|a| a.numeric_value),
            bounds: self.rects[idx],
            action: if eff_disabled { None } else { node.on_click },
            children: Vec::new(),
        });

        if explicit_focused || (action_focused && focus_id.is_none()) {
            *focus_id = Some(id);
        }

        if !role.is_atomic_interactive() {
            let mut children_ids = Vec::new();
            for &c_idx in &node.children {
                children_ids.extend(self.collect_a11y_node(
                    c_idx,
                    focused_action,
                    eff_disabled,
                    out,
                    focus_id,
                ));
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
