use accesskit::{Action, Node, NodeId, Rect, Role, Toggled, TreeId, TreeInfo, TreeUpdate};
use std::collections::HashMap;
use zero_ui_core::{A11yRole, A11ySnapshot, A11ySnapshotNode, ActionId};

/// Translates `A11yRole` from `zero-ui-core` to the matching AccessKit semantic role.
#[inline]
pub fn map_role(role: A11yRole) -> Role {
    match role {
        A11yRole::Window => Role::Window,
        A11yRole::Group => Role::Group,
        A11yRole::Button => Role::Button,
        A11yRole::TextInput => Role::TextInput,
        A11yRole::CheckBox => Role::CheckBox,
        A11yRole::Switch => Role::Switch,
        A11yRole::RadioButton => Role::RadioButton,
        A11yRole::Tab => Role::Tab,
        A11yRole::TabList => Role::TabList,
        A11yRole::Slider => Role::Slider,
        A11yRole::ComboBox => Role::ComboBox,
        A11yRole::ListItem => Role::ListItem,
        A11yRole::Label => Role::Label,
        A11yRole::Image => Role::Image,
        A11yRole::ScrollView => Role::ScrollView,
    }
}

fn build_accesskit_node(
    item: &A11ySnapshotNode,
    scale_factor: f64,
    action_map: &mut HashMap<NodeId, ActionId>,
) -> (NodeId, Node) {
    let nid = NodeId(item.id);
    let mut node = Node::new(map_role(item.role));

    node.set_bounds(Rect {
        x0: item.bounds.x as f64 * scale_factor,
        y0: item.bounds.y as f64 * scale_factor,
        x1: (item.bounds.x + item.bounds.w) as f64 * scale_factor,
        y1: (item.bounds.y + item.bounds.h) as f64 * scale_factor,
    });

    if let Some(ref label) = item.label {
        node.set_label(label.clone());
    }
    if let Some(ref val) = item.value {
        node.set_value(val.clone());
    }
    if let Some(checked) = item.toggled {
        node.set_toggled(if checked {
            Toggled::True
        } else {
            Toggled::False
        });
    }
    if let Some(selected) = item.selected {
        node.set_selected(selected);
    }
    if let Some(num) = item.numeric_value {
        node.set_numeric_value(num);
    }
    if item.disabled {
        node.set_disabled();
    }
    if !item.children.is_empty() {
        node.set_children(item.children.iter().copied().map(NodeId).collect::<Vec<_>>());
    }
    if let Some(action) = item.action {
        action_map.insert(nid, action);
        node.add_action(Action::Click);
        node.add_action(Action::Focus);
        if item.role == A11yRole::TextInput {
            node.add_action(Action::SetValue);
        }
    }

    (nid, node)
}

/// Converts a layout-resolved `A11ySnapshot` into a full AccessKit `TreeUpdate` scaled to physical pixels.
pub fn snapshot_to_tree_update(
    snapshot: &A11ySnapshot,
    scale_factor: f64,
    action_map: &mut HashMap<NodeId, ActionId>,
) -> TreeUpdate {
    action_map.clear();
    let s = if scale_factor.is_finite() && scale_factor > 0.0 {
        scale_factor
    } else {
        1.0
    };

    let nodes = snapshot
        .nodes
        .iter()
        .map(|item| build_accesskit_node(item, s, action_map))
        .collect();

    let mut tree_info = TreeInfo::new(NodeId(snapshot.root_id));
    tree_info.toolkit_name = Some("ZeroUI".to_string());
    tree_info.toolkit_version = Some(env!("CARGO_PKG_VERSION").to_string());

    TreeUpdate {
        nodes,
        tree: Some(tree_info),
        tree_id: TreeId::ROOT,
        focus: NodeId(snapshot.focus_id),
    }
}

/// Incremental UIA tree differ that emits only changed/added nodes after initial tree activation.
#[derive(Default)]
pub struct A11yDiffCache {
    prev_nodes: HashMap<u64, A11ySnapshotNode>,
    initialized: bool,
    last_focus: u64,
}

impl A11yDiffCache {
    pub fn reset(&mut self) {
        self.prev_nodes.clear();
        self.initialized = false;
        self.last_focus = 0;
    }

    pub fn diff_to_tree_update(
        &mut self,
        snapshot: &A11ySnapshot,
        scale_factor: f64,
        action_map: &mut HashMap<NodeId, ActionId>,
    ) -> Option<TreeUpdate> {
        if !self.initialized {
            let update = snapshot_to_tree_update(snapshot, scale_factor, action_map);
            self.prev_nodes.clear();
            for item in &snapshot.nodes {
                self.prev_nodes.insert(item.id, item.clone());
            }
            self.last_focus = snapshot.focus_id;
            self.initialized = true;
            return Some(update);
        }

        let s = if scale_factor.is_finite() && scale_factor > 0.0 {
            scale_factor
        } else {
            1.0
        };

        action_map.clear();
        let mut changed_nodes = Vec::new();
        for item in &snapshot.nodes {
            if let Some(action) = item.action {
                action_map.insert(NodeId(item.id), action);
            }
            let unchanged = self.prev_nodes.get(&item.id) == Some(item);
            if !unchanged {
                changed_nodes.push(build_accesskit_node(item, s, action_map));
            }
        }

        if changed_nodes.is_empty() && snapshot.focus_id == self.last_focus {
            return None;
        }

        self.prev_nodes.clear();
        for item in &snapshot.nodes {
            self.prev_nodes.insert(item.id, item.clone());
        }
        self.last_focus = snapshot.focus_id;

        Some(TreeUpdate {
            nodes: changed_nodes,
            tree: None,
            tree_id: TreeId::ROOT,
            focus: NodeId(snapshot.focus_id),
        })
    }
}
