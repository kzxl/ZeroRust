pub mod a11y;
pub mod app;
pub mod clipboard;
pub mod widgets;

pub use a11y::A11yDiffCache;
pub use app::{
    run, run_headless_smoke_test, run_with_options, AppEvent, FrameProfile, KeyModifiers,
    RunOptions, StartupProfile, UiContext, UiWaker, ZApplication,
};
pub use widgets::{
    scroll_offset_from_pointer, slider_value_from_pointer, z_alert, z_badge, z_breadcrumb,
    z_button_danger, z_button_ghost, z_button_primary, z_button_secondary, z_card, z_checkbox,
    z_divider_h, z_divider_v, z_empty_state, z_histogram_bars, z_icon, z_icon_button, z_kpi_card,
    z_list_item, z_modal, z_progress_bar, z_radio_group, z_scroll_view, z_scroll_view_interactive,
    z_segmented_control, z_select, z_sidebar_item, z_skeleton_rows, z_slider, z_slider_draggable,
    z_status_pill, z_switch, z_table_row, z_tabs, z_text_input, z_text_input_state,
    z_toggle_button, z_virtual_table, StatusTone, TableColumn, TextInputState, ZIcon,
};
pub use winit::keyboard::KeyCode;
pub use zero_ui_core::*;
pub use zero_ui_render::{GpuInitTimings, GpuPreInit, GpuRenderer, RenderTimings, TextEngine};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_expanded_widgets_layout_cleanly() {
        let theme = ZTheme::clean_light();
        let cols = [
            TableColumn {
                title: "SKU",
                width: Some(110.0),
                mono: true,
            },
            TableColumn {
                title: "Name",
                width: None,
                mono: false,
            },
            TableColumn {
                title: "Qty",
                width: Some(70.0),
                mono: true,
            },
        ];

        let root = col()
            .fill()
            .p(12.0)
            .gap(8.0)
            .bg(theme.bg_primary)
            .child(z_tabs(&[("Controls", 1), ("Grid", 2), ("States", 3)], 0, &theme))
            .child(z_breadcrumb(&[("Home", Some(4)), ("Gallery", None)], &theme))
            .child(
                row()
                    .gap(8.0)
                    .child(z_button_primary("Save", 10, &theme))
                    .child(z_button_secondary("Export", 11, &theme))
                    .child(z_button_danger("Delete", 12, &theme))
                    .child(z_icon_button("+", true, 13, &theme))
                    .child(z_segmented_control(&[("A", 14), ("B", 15)], 0, &theme)),
            )
            .child(
                z_card(Some("Inputs"), Some("Interactive form"), &theme)
                    .child(z_text_input("hello", "Type...", true, 20, &theme))
                    .child(z_checkbox("Enable cache", true, 21, &theme))
                    .child(z_switch("Dark mode", false, 22, &theme))
                    .child(z_radio_group(&[("Option 1", 23), ("Option 2", 24)], 1, &theme))
                    .child(z_slider("Quality", 75.0, 0.0, 100.0, 25, 26, &theme))
                    .child(z_select(
                        "Region",
                        "ap-southeast-1",
                        true,
                        27,
                        &[("ap-southeast-1", 28), ("us-east-1", 29)],
                        &theme,
                    )),
            )
            .child(
                row()
                    .gap(8.0)
                    .child(z_kpi_card("Throughput", "12,480/s", "+8.2%", StatusTone::Success, &theme))
                    .child(z_progress_bar("Indexing", 0.65, StatusTone::Info, &theme)),
            )
            .child(z_list_item("Sensor #1", "Online", "2.1 ms", true, 30, &theme))
            .child(z_alert("Ready", "All checks healthy", StatusTone::Success, &theme))
            .child(z_empty_state("No alerts", "Create rule", Some(("New Rule", 31)), &theme))
            .child(z_skeleton_rows(2, &theme))
            .child(z_virtual_table(&cols, 3, 0, 3, 26.0, &theme, |idx, striped| {
                z_table_row(
                    &[
                        ("SKU-001", Some(110.0), true),
                        ("Servo Module", None, false),
                        ("42", Some(70.0), true),
                    ],
                    idx == 0,
                    striped,
                    26.0,
                    Some(1000 + idx as u64),
                    &theme,
                )
            }));

        let mut tree = UiTree::new();
        let mut text_engine = TextEngine::new();
        let mut draw_list = DrawList::default();
        tree.build_and_layout(root, 1280.0, 1200.0, &mut text_engine);
        tree.collect_draw_list(
            Rect::new(0.0, 0.0, 1280.0, 1200.0),
            None,
            false,
            &mut draw_list,
        );

        assert!(draw_list.node_count > 60);
        assert!(!draw_list.quads.is_empty());
        assert!(!draw_list.texts.is_empty());
    }

    #[test]
    fn virtual_table_caps_dom_nodes_for_10k_rows() {
        let theme = ZTheme::clean_light();
        let cols = [
            TableColumn {
                title: "SKU",
                width: Some(100.0),
                mono: true,
            },
            TableColumn {
                title: "Product",
                width: None,
                mono: false,
            },
            TableColumn {
                title: "Stock",
                width: Some(80.0),
                mono: true,
            },
        ];

        let root = col().fill().child(z_virtual_table(
            &cols,
            10_000,
            4_500,
            20,
            26.0,
            &theme,
            |idx, striped| {
                z_table_row(
                    &[
                        ("SKU-4500", Some(100.0), true),
                        ("ZeroDrive Servo", None, false),
                        ("120", Some(80.0), true),
                    ],
                    idx == 4_500,
                    striped,
                    26.0,
                    Some(idx as u64),
                    &theme,
                )
            },
        ));

        let mut tree = UiTree::new();
        let mut measurer = SimpleTextMeasurer;
        tree.build_and_layout(root, 1000.0, 700.0, &mut measurer);
        assert!(
            tree.node_count() < 250,
            "Virtual table should only materialize visible rows, got {} nodes",
            tree.node_count()
        );
    }

    #[test]
    fn text_input_state_handles_vietnamese_utf8_cursor_selection_and_ime() {
        let mut input = TextInputState::default();
        input.set_focused(true);

        let none = KeyModifiers::default();
        assert!(input.handle_event(&AppEvent::TextInput("Tiếng Việt".to_string()), none));
        assert_eq!(input.value, "Tiếng Việt");

        let shift = KeyModifiers {
            shift: true,
            ..Default::default()
        };
        for _ in 0..4 {
            assert!(!input.handle_event(&AppEvent::KeyPress(KeyCode::ArrowLeft), shift));
        }
        assert_eq!(input.selected_text(), Some("Việt"));

        assert!(!input.handle_event(
            &AppEvent::ImePreedit {
                text: "Ru".to_string(),
                cursor: Some((2, 2)),
            },
            none
        ));
        assert_eq!(input.preedit, "Ru");

        assert!(input.handle_event(&AppEvent::ImeCommit("Rust".to_string()), none));
        assert_eq!(input.value, "Tiếng Rust");
        assert!(input.preedit.is_empty());
    }

    #[test]
    fn text_input_state_ctrl_a_and_backspace_clears_safely() {
        let mut input = TextInputState::default();
        input.set_focused(true);
        input.insert_str("Bộ lọc ảnh");
        let ctrl = KeyModifiers {
            ctrl: true,
            ..Default::default()
        };
        assert!(!input.handle_event(&AppEvent::KeyPress(KeyCode::KeyA), ctrl));
        assert_eq!(input.selected_text(), Some("Bộ lọc ảnh"));
        assert!(input.handle_event(&AppEvent::KeyPress(KeyCode::Backspace), KeyModifiers::default()));
        assert_eq!(input.value, "");
        assert_eq!(input.cursor, 0);
    }

    #[test]
    fn accesskit_tree_update_maps_widgets_actions_and_dpi_bounds() {
        let theme = ZTheme::clean_light();
        let mut search = TextInputState::default();
        search.insert_str("EtherCAT");
        search.set_focused(true);

        let root = col()
            .w(500.0)
            .h(240.0)
            .p(12.0)
            .gap(8.0)
            .child(z_tabs(&[("Overview", 1), ("Grid", 2)], 0, &theme))
            .child(z_text_input_state(&search, "Filter SKU", 10, &theme))
            .child(
                row()
                    .gap(8.0)
                    .child(z_button_primary("Apply", 20, &theme))
                    .child(z_switch("Live", true, 21, &theme)),
            );

        let mut tree = UiTree::new();
        let mut measurer = SimpleTextMeasurer;
        tree.build_and_layout(root, 500.0, 240.0, &mut measurer);

        let snap = tree.build_a11y_snapshot("ZeroUI AccessKit Proof");
        let mut action_map = std::collections::HashMap::new();
        let update = a11y::snapshot_to_tree_update(&snap, 1.5, &mut action_map);

        assert_eq!(update.tree.as_ref().unwrap().root, accesskit::NodeId(0));
        assert_ne!(update.focus, accesskit::NodeId(0));
        assert!(action_map.values().any(|&a| a == 20));
        assert!(action_map.values().any(|&a| a == 21));

        let (_, btn_node) = update
            .nodes
            .iter()
            .find(|(nid, n)| n.role() == accesskit::Role::Button && action_map.get(nid) == Some(&20))
            .expect("Apply button mapped in TreeUpdate");
        assert_eq!(btn_node.label(), Some("Apply"));
        // Bounds must be scaled by 1.5x DPI factor (`z_button_primary` height = 28 -> 42 physical px).
        let b = btn_node.bounds().unwrap();
        assert!(((b.y1 - b.y0) - 42.0).abs() < 0.1);
        assert!(btn_node.supports_action(accesskit::Action::Click));

        let (input_id, input_node) = update
            .nodes
            .iter()
            .find(|(_, n)| n.role() == accesskit::Role::TextInput)
            .expect("TextInput mapped in TreeUpdate");
        assert_eq!(update.focus, *input_id);
        assert_eq!(input_node.value(), Some("EtherCAT"));
        assert!(input_node.supports_action(accesskit::Action::SetValue));
    }

    #[test]
    fn a11y_diff_cache_emits_only_changed_nodes_and_skips_clean_frames() {
        let theme = ZTheme::clean_light();
        let make_tree = |count: usize, focus: Option<ActionId>| {
            let root = col()
                .w(400.0)
                .h(200.0)
                .p(8.0)
                .gap(8.0)
                .child(z_button_primary(&format!("Clicks {count}"), 10, &theme))
                .child(z_button_secondary("Static", 11, &theme));
            let mut tree = UiTree::new();
            let mut measurer = SimpleTextMeasurer;
            tree.build_and_layout(root, 400.0, 200.0, &mut measurer);
            tree.build_a11y_snapshot_with_focus("Diff Proof", focus)
        };

        let mut cache = A11yDiffCache::default();
        let mut action_map = std::collections::HashMap::new();

        // First frame emits full initial tree (Window + 2 Buttons = 3 nodes, TreeInfo present).
        let snap1 = make_tree(0, Some(10));
        let u1 = cache
            .diff_to_tree_update(&snap1, 1.0, &mut action_map)
            .expect("initial update emitted");
        assert!(u1.tree.is_some());
        assert_eq!(u1.nodes.len(), 3);

        // Identical second frame produces None (zero UIA traffic).
        let snap2 = make_tree(0, Some(10));
        assert!(cache
            .diff_to_tree_update(&snap2, 1.0, &mut action_map)
            .is_none());

        // Mutating button #10 label emits ONLY button #10 (delta len == 1, tree == None).
        let snap3 = make_tree(1, Some(10));
        let u3 = cache
            .diff_to_tree_update(&snap3, 1.0, &mut action_map)
            .expect("delta update emitted");
        assert!(u3.tree.is_none());
        assert_eq!(u3.nodes.len(), 1);
        assert_eq!(u3.nodes[0].1.label(), Some("Clicks 1"));
    }

    #[test]
    fn text_input_word_navigation_undo_redo_and_password_guard() {
        let mut input = TextInputState::default();
        input.set_focused(true);
        let none = KeyModifiers::default();
        let ctrl = KeyModifiers {
            ctrl: true,
            ..Default::default()
        };

        assert!(input.handle_event(&AppEvent::TextInput("ZeroUI Rust Engine".to_string()), none));
        assert_eq!(input.cursor, input.value.len());

        // Ctrl+ArrowLeft jumps to start of "Engine", then Ctrl+Backspace deletes "Rust ".
        assert!(!input.handle_event(&AppEvent::KeyPress(KeyCode::ArrowLeft), ctrl));
        assert_eq!(&input.value[input.cursor..], "Engine");

        assert!(input.handle_event(&AppEvent::KeyPress(KeyCode::Backspace), ctrl));
        assert_eq!(input.value, "ZeroUI Engine");

        // Ctrl+Z undoes, Ctrl+Y redoes.
        assert!(input.handle_event(&AppEvent::KeyPress(KeyCode::KeyZ), ctrl));
        assert_eq!(input.value, "ZeroUI Rust Engine");
        assert!(input.handle_event(&AppEvent::KeyPress(KeyCode::KeyY), ctrl));
        assert_eq!(input.value, "ZeroUI Engine");

        // Password mode blocks Ctrl+X destructive cut/copy.
        input.password = true;
        input.anchor = Some(0);
        input.cursor = 6;
        assert!(!input.handle_event(&AppEvent::KeyPress(KeyCode::KeyX), ctrl));
        assert_eq!(input.value, "ZeroUI Engine");
    }

    #[test]
    fn slider_and_scroll_pointer_helpers_clamp_and_map_accurately() {
        let track = Rect::new(20.0, 10.0, 140.0, 18.0);
        assert!((slider_value_from_pointer(20.0, track, 0.0, 100.0) - 0.0).abs() < 0.01);
        assert!((slider_value_from_pointer(90.0, track, 0.0, 100.0) - 50.0).abs() < 0.01);
        assert!((slider_value_from_pointer(999.0, track, 0.0, 100.0) - 100.0).abs() < 0.01);

        let strack = Rect::new(0.0, 50.0, 8.0, 200.0);
        assert!((scroll_offset_from_pointer(50.0, strack, 200.0, 1000.0) - 0.0).abs() < 0.01);
        assert!((scroll_offset_from_pointer(150.0, strack, 200.0, 1000.0) - 400.0).abs() < 0.01);
        assert!((scroll_offset_from_pointer(999.0, strack, 200.0, 1000.0) - 800.0).abs() < 0.01);
    }

    #[test]
    fn text_input_pointer_click_drag_and_double_click_select_word() {
        let mut input = TextInputState::default();
        input.insert_str("Alpha Beta");
        let rect = Rect::new(0.0, 0.0, 200.0, 30.0);
        let none = KeyModifiers::default();

        // Click near index 2 ("Alpha"), then drag to end of "Alpha".
        input.handle_event_for_action(
            5,
            &AppEvent::PointerDown {
                action: 5,
                x: 24.0,
                y: 15.0,
                rect,
            },
            none,
        );
        assert!(input.focused);
        assert!(input.cursor > 0 && input.cursor < 5);

        input.handle_event_for_action(
            5,
            &AppEvent::PointerDrag {
                action: 5,
                x: 45.0,
                y: 15.0,
                dx: 21.0,
                dy: 0.0,
                rect,
            },
            none,
        );
        assert_eq!(input.selected_text(), Some("pha"));

        // Double click selects the whole word containing cursor ("Alpha").
        input.handle_event_for_action(
            5,
            &AppEvent::DoubleClick {
                action: Some(5),
                x: 24.0,
                y: 15.0,
            },
            none,
        );
        assert_eq!(input.selected_text(), Some("Alpha"));
    }

    #[test]
    fn clipboard_dib_codec_handles_32bit_24bit_and_gdi_alpha() {
        // 1) 2x2 BGRA roundtrip (bottom-up DIB)
        let src = vec![
            10, 20, 30, 255, 40, 50, 60, 128, // row 0 (top)
            70, 80, 90, 200, 100, 110, 120, 64, // row 1 (bottom)
        ];
        let dib = clipboard::encode_dib_bgra(2, 2, &src).unwrap();
        let (w, h, decoded) = clipboard::decode_dib_to_bgra(&dib).unwrap();
        assert_eq!((w, h), (2, 2));
        assert_eq!(decoded, src);

        // 2) All-zero 32-bit GDI alpha gets fixed to 255, and BI_BITFIELDS 12-byte mask offset works
        let mut bitfields = Vec::new();
        bitfields.extend_from_slice(&40u32.to_le_bytes());
        bitfields.extend_from_slice(&1i32.to_le_bytes());
        bitfields.extend_from_slice(&(-1i32).to_le_bytes()); // top-down
        bitfields.extend_from_slice(&1u16.to_le_bytes());
        bitfields.extend_from_slice(&32u16.to_le_bytes());
        bitfields.extend_from_slice(&3u32.to_le_bytes()); // BI_BITFIELDS
        bitfields.extend_from_slice(&4u32.to_le_bytes());
        bitfields.extend_from_slice(&[0u8; 16]);
        bitfields.extend_from_slice(&[0u8; 12]); // 3 DWORD color masks
        bitfields.extend_from_slice(&[5, 15, 25, 0]);
        assert_eq!(
            clipboard::decode_dib_to_bgra(&bitfields).unwrap(),
            (1, 1, vec![5, 15, 25, 255])
        );

        // 3) 24-bit 3x2 bottom-up with 4-byte row padding (3*3=9 -> stride=12)
        let mut dib24 = Vec::new();
        dib24.extend_from_slice(&40u32.to_le_bytes());
        dib24.extend_from_slice(&3i32.to_le_bytes());
        dib24.extend_from_slice(&2i32.to_le_bytes());
        dib24.extend_from_slice(&1u16.to_le_bytes());
        dib24.extend_from_slice(&24u16.to_le_bytes());
        dib24.extend_from_slice(&[0u8; 24]);
        // Bottom row (row 1): 3 pixels + 3 padding bytes
        dib24.extend_from_slice(&[1, 2, 3, 4, 5, 6, 7, 8, 9, 0, 0, 0]);
        // Top row (row 0): 3 pixels + 3 padding bytes
        dib24.extend_from_slice(&[10, 20, 30, 40, 50, 60, 70, 80, 90, 0, 0, 0]);
        let (w24, h24, out24) = clipboard::decode_dib_to_bgra(&dib24).unwrap();
        assert_eq!((w24, h24), (3, 2));
        assert_eq!(&out24[0..4], &[10, 20, 30, 255]);
        assert_eq!(&out24[12..16], &[1, 2, 3, 255]);
    }
}
