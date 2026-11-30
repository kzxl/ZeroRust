use accesskit::{Action, Node, NodeId, Rect, Role, Toggled, TreeId, TreeInfo, TreeUpdate};
use std::collections::HashMap;
use zero_ui_core::{A11yRole, A11ySnapshot, ActionId};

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

/// Converts a layout-resolved `A11ySnapshot` into an AccessKit `TreeUpdate` scaled to physical pixels.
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

    let mut nodes = Vec::with_capacity(snapshot.nodes.len());
    for item in &snapshot.nodes {
        let nid = NodeId(item.id);
        let mut node = Node::new(map_role(item.role));

        node.set_bounds(Rect {
            x0: item.bounds.x as f64 * s,
            y0: item.bounds.y as f64 * s,
            x1: (item.bounds.x + item.bounds.w) as f64 * s,
            y1: (item.bounds.y + item.bounds.h) as f64 * s,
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

        nodes.push((nid, node));
    }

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
