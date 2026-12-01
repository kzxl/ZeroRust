use crate::draw::Rect;
use crate::element::ActionId;

/// Toolkit-agnostic semantic accessibility role stored cleanly in `zero-ui-core`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum A11yRole {
    Window,
    Group,
    Button,
    TextInput,
    CheckBox,
    Switch,
    RadioButton,
    Tab,
    TabList,
    Slider,
    ComboBox,
    ListItem,
    Label,
    Image,
    ScrollView,
}

impl A11yRole {
    /// Atomic interactive controls swallow decorative inner `Text` leaves into their label
    /// instead of emitting duplicate child UIA nodes.
    #[inline]
    pub const fn is_atomic_interactive(self) -> bool {
        matches!(
            self,
            Self::Button
                | Self::TextInput
                | Self::CheckBox
                | Self::Switch
                | Self::RadioButton
                | Self::Tab
                | Self::Slider
                | Self::ListItem
        )
    }
}

/// Optional semantic metadata attached lazily via `Box<A11yProps>` on `Element`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct A11yProps {
    pub role: Option<A11yRole>,
    pub label: Option<String>,
    pub value: Option<String>,
    pub toggled: Option<bool>,
    pub selected: Option<bool>,
    pub focused: bool,
    pub disabled: bool,
    pub numeric_value: Option<f64>,
}

/// Flattened, layout-resolved accessibility node snapshot in logical coordinates.
#[derive(Debug, Clone, PartialEq)]
pub struct A11ySnapshotNode {
    pub id: u64,
    pub role: A11yRole,
    pub label: Option<String>,
    pub value: Option<String>,
    pub toggled: Option<bool>,
    pub selected: Option<bool>,
    pub focused: bool,
    pub disabled: bool,
    pub numeric_value: Option<f64>,
    pub bounds: Rect,
    pub action: Option<ActionId>,
    pub children: Vec<u64>,
}

/// Complete pruned accessibility snapshot rooted at `root_id` (`0`).
#[derive(Debug, Clone, PartialEq)]
pub struct A11ySnapshot {
    pub root_id: u64,
    pub focus_id: u64,
    pub nodes: Vec<A11ySnapshotNode>,
}
