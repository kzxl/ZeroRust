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
    scroll_offset_from_pointer, slider_value_from_pointer, splitter_size_from_pointer, z_alert,
    z_badge, z_breadcrumb, z_button_danger, z_button_ghost, z_button_primary, z_button_secondary,
    z_canvas, z_card, z_checkbox, z_context_menu, z_data_grid, z_data_grid_row,
    z_data_grid_row_cells, z_divider_h, z_divider_v, z_donut_chart, z_empty_state,
    z_error_state, z_histogram_bars, z_icon, z_icon_button, z_knob, z_kpi_card, z_list_item,
    z_modal, z_progress_bar, z_radial_gauge, z_radio_group, z_scroll_view,
    z_scroll_view_interactive, z_segmented_control, z_select, z_sidebar_item, z_skeleton_rows,
    z_slider, z_slider_draggable, z_sparkline, z_sparkline_auto, z_splitter_h, z_splitter_v,
    z_status_pill, z_switch, z_table_row, z_tabs,
    z_text_input, z_text_input_state, z_text_input_styled, z_textarea, z_toast, z_toggle_button,
    z_tooltip, z_tree_view, z_tree_view_custom, z_virtual_table, z_window_titlebar, ButtonStyle,
    CardStyle, DataGridColumn, DataGridConfig, InputStyle, MenuItem, SortDirection, StatusTone,
    TableColumn, TextAreaLayout, TextAreaState, TextInputState, TreeNodeItem, ZButton, ZCard, ZIcon,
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

    #[test]
    fn p7_enterprise_widgets_and_table_cell_truncation_width_layout_cleanly() {
        let theme = ZTheme::obsidian_dark();
        let grid_cols = [
            DataGridColumn {
                title: "SKU",
                width: Some(80.0),
                mono: true,
                align: TextAlign::Left,
                sort_action: Some(action_id("grid.sort.sku")),
            },
            DataGridColumn {
                title: "Description",
                width: None,
                mono: false,
                align: TextAlign::Left,
                sort_action: None,
            },
            DataGridColumn {
                title: "Qty",
                width: Some(60.0),
                mono: true,
                align: TextAlign::Right,
                sort_action: Some(action_id("grid.sort.qty")),
            },
        ];
        let cfg = DataGridConfig {
            total_rows: 100,
            scroll_row: 0,
            visible_rows: 4,
            row_height: 26.0,
            sort_col: Some((2, SortDirection::Desc)),
            zebra: false,
            scroll_track_action: Some(action_id("grid.scroll")),
        };

        let tree_items = [
            TreeNodeItem {
                label: "Controller",
                depth: 0,
                expanded: true,
                has_children: true,
                selected: false,
                badge: Some("2"),
                toggle_action: Some(action_id("tree.toggle.0")),
                select_action: action_id("tree.sel.0"),
            },
            TreeNodeItem {
                label: "Axis-1 Servo",
                depth: 1,
                expanded: false,
                has_children: false,
                selected: true,
                badge: None,
                toggle_action: None,
                select_action: action_id("tree.sel.1"),
            },
        ];

        let menu_items = [
            Some(MenuItem {
                label: "Copy Value",
                shortcut: Some("Ctrl+C"),
                action: action_id("menu.copy"),
                danger: false,
                disabled: false,
            }),
            None,
            Some(MenuItem {
                label: "Archive Row",
                shortcut: Some("Del"),
                action: action_id("menu.archive"),
                danger: true,
                disabled: false,
            }),
        ];

        let root = col()
            .w(800.0)
            .h(600.0)
            .p(12.0)
            .gap(8.0)
            .child(
                row()
                    .w_full()
                    .h(260.0)
                    .gap(4.0)
                    .child(box_el().w(220.0).h_full().child(z_tree_view(&tree_items, &theme)))
                    .child(z_splitter_v(action_id("split.v"), &theme))
                    .child(z_data_grid(&grid_cols, &cfg, &theme, |idx, striped| {
                        z_data_grid_row(
                            &[
                                ("SKU-0001", Some(80.0), true, TextAlign::Left),
                                (
                                    "Very long industrial controller product description for truncation",
                                    None,
                                    false,
                                    TextAlign::Left,
                                ),
                                ("42", Some(60.0), true, TextAlign::Right),
                            ],
                            idx == 0,
                            striped,
                            26.0,
                            Some(1000 + idx as u64),
                            &theme,
                        )
                    })),
            )
            .child(z_splitter_h(action_id("split.h"), &theme))
            .child(z_error_state(
                "Connection lost",
                "PLC gateway timed out after 3000ms.",
                Some(("Retry", action_id("err.retry"))),
                &theme,
            ))
            .child(z_toast(
                "Saved",
                "Configuration synced.",
                StatusTone::Success,
                Some(action_id("toast.close")),
                &theme,
            ))
            .child(z_tooltip("Zoom to Fit (F)", 120.0, 40.0, (800.0, 600.0), &theme))
            .child(z_context_menu(
                &menu_items,
                750.0,
                560.0,
                (800.0, 600.0),
                action_id("menu.close"),
                &theme,
            ));

        let mut tree = UiTree::new();
        let mut measurer = SimpleTextMeasurer;
        tree.build_and_layout(root, 800.0, 600.0, &mut measurer);

        let mut dl = DrawList::default();
        tree.collect_draw_list(Rect::new(0.0, 0.0, 800.0, 600.0), None, false, &mut dl);
        assert!(!dl.quads.is_empty());
        assert!(!dl.texts.is_empty());

        let long_cell = dl
            .texts
            .iter()
            .find(|t| t.text.starts_with("Very long industrial"))
            .expect("long description cell emitted");
        assert!(
            long_cell.rect.w < 420.0 && long_cell.text_overflow == TextOverflow::Ellipsis,
            "cell text must receive constrained column width for ellipsis, got w={}",
            long_cell.rect.w
        );

        let qty_cell = dl
            .texts
            .iter()
            .find(|t| t.text == "42")
            .expect("qty cell emitted");
        assert_eq!(qty_cell.text_align, TextAlign::Right);
        assert!((qty_cell.rect.w - 60.0).abs() < 0.5);

        assert!((splitter_size_from_pointer(50.0, 0.0, 160.0, 420.0) - 160.0).abs() < 0.01);
        assert!((splitter_size_from_pointer(280.0, 0.0, 160.0, 420.0) - 280.0).abs() < 0.01);
        assert!((splitter_size_from_pointer(900.0, 0.0, 160.0, 420.0) - 420.0).abs() < 0.01);
    }

    #[test]
    fn text_input_horizontal_scroll_tracks_caret_beyond_viewport() {
        let mut st = TextInputState::default();
        st.visible_chars = 8;
        st.set_focused(true);
        st.handle_event(
            &AppEvent::TextInput("abcdefghijklmno".to_string()),
            KeyModifiers::default(),
        );
        assert!(st.scroll_chars > 0);
        let prev_scroll = st.scroll_chars;

        // Moving caret back to Home resets horizontal scroll to 0.
        st.handle_event(
            &AppEvent::KeyPress(winit::keyboard::KeyCode::Home),
            KeyModifiers::default(),
        );
        assert_eq!(st.scroll_chars, 0);

        // Moving back to End restores scrolled offset cleanly.
        st.handle_event(
            &AppEvent::KeyPress(winit::keyboard::KeyCode::End),
            KeyModifiers::default(),
        );
        assert_eq!(st.scroll_chars, prev_scroll);
    }

    #[test]
    fn text_area_multiline_enter_arrow_up_down_selection_and_undo_work() {
        let mut ta = TextAreaState::default();
        ta.set_focused(true);
        ta.handle_event(
            &AppEvent::TextInput("alpha".to_string()),
            KeyModifiers::default(),
        );
        ta.handle_event(
            &AppEvent::KeyPress(winit::keyboard::KeyCode::Enter),
            KeyModifiers::default(),
        );
        ta.handle_event(
            &AppEvent::TextInput("beta".to_string()),
            KeyModifiers::default(),
        );
        assert_eq!(ta.value, "alpha\nbeta");
        assert_eq!(ta.line_count(), 2);
        assert_eq!(ta.line_col(), (2, 5));

        // ArrowUp keeps column alignment (clamped to end of line 1 -> col 6 after "alpha" wait: len 5 -> col 5).
        ta.handle_event(
            &AppEvent::KeyPress(winit::keyboard::KeyCode::ArrowUp),
            KeyModifiers::default(),
        );
        assert_eq!(ta.line_col().0, 1);

        // Shift+ArrowDown extends selection back onto line 2.
        ta.handle_event(
            &AppEvent::KeyPress(winit::keyboard::KeyCode::ArrowDown),
            KeyModifiers {
                shift: true,
                ..Default::default()
            },
        );
        assert!(ta.selected_text().is_some());

        // Undo reverts the last TextInput ("beta") cleanly.
        assert!(ta.undo());
        assert_eq!(ta.value, "alpha\n");
    }

    #[test]
    fn window_titlebar_and_textarea_layout_cleanly() {
        let theme = ZTheme::obsidian_dark();
        let mut ta = TextAreaState::default();
        ta.value = "line1\nline2\nline3\nline4\nline5".to_string();
        ta.set_focused(true);
        ta.scroll_by(-1, 3);
        assert_eq!(ta.scroll_line, 1);

        let root = col()
            .w(800.0)
            .h(480.0)
            .child(z_window_titlebar(
                "ZeroUI Frameless",
                action_id("p8.drag"),
                action_id("p8.min"),
                action_id("p8.max"),
                action_id("p8.close"),
                false,
                &theme,
            ))
            .child(z_textarea(&ta, "Notes", 3, action_id("p8.ta"), &theme));

        let mut tree = UiTree::new();
        let mut measurer = SimpleTextMeasurer;
        tree.build_and_layout(root, 800.0, 480.0, &mut measurer);

        let mut dl = DrawList::default();
        tree.collect_draw_list(Rect::new(0.0, 0.0, 800.0, 480.0), None, false, &mut dl);
        assert!(!dl.quads.is_empty());
        assert!(!dl.texts.is_empty());
    }

    #[test]
    fn c1_custom_builders_styled_input_and_data_slots_layout_cleanly() {
        let theme = ZTheme::obsidian_dark().with_density(Density::Compact);
        let cols = [
            DataGridColumn {
                title: "Node",
                width: Some(120.0),
                mono: true,
                align: TextAlign::Left,
                sort_action: None,
            },
            DataGridColumn {
                title: "Status",
                width: None,
                mono: false,
                align: TextAlign::Left,
                sort_action: None,
            },
        ];

        let mut input = TextInputState::default();
        input.value = "search".to_string();
        input.set_focused(true);

        let tree_items = [TreeNodeItem {
            label: "Camera #1",
            depth: 0,
            expanded: true,
            has_children: false,
            selected: true,
            badge: Some("OK"),
            toggle_action: None,
            select_action: action_id("c1.tree_select"),
        }];

        let root = ZCard::new(&theme)
            .title("Custom Station")
            .subtitle("Compact Density + Slots")
            .header_action(
                ZButton::new("Deploy", action_id("c1.deploy"), &theme)
                    .icon_left(ZIcon::Plus)
                    .gradient(Color::hex(0x0EA5E9), Color::hex(0x6366F1), 90.0)
                    .build(),
            )
            .child(z_text_input_styled(
                &input,
                "Filter",
                action_id("c1.input"),
                Some(z_icon(ZIcon::Search, 12.0, theme.text_muted)),
                Some(z_badge("Ctrl+F", theme.selection_bg, theme.primary_accent)),
                &InputStyle::standard(&theme),
                &theme,
            ))
            .child(z_data_grid_row_cells(
                &cols,
                false,
                true,
                28.0,
                Some(action_id("c1.row")),
                &theme,
                |ci, _| match ci {
                    0 => text("PLC-01").mono().color(theme.text_primary),
                    _ => z_status_pill("ONLINE", StatusTone::Success, &theme),
                },
            ))
            .child(z_tree_view_custom(&tree_items, &theme, |item| {
                row()
                    .flex_1()
                    .gap(6.0)
                    .items_center()
                    .child(text(item.label).color(theme.text_primary))
                    .child(z_badge("CAM", theme.bg_input, theme.text_secondary))
            }))
            .footer(
                ZButton::new("Close", action_id("c1.close"), &theme)
                    .variant_ghost(&theme)
                    .build(),
            )
            .build();

        let mut ui = UiTree::new();
        let mut measurer = SimpleTextMeasurer;
        ui.build_and_layout(root, 640.0, 480.0, &mut measurer);

        let mut dl = DrawList::default();
        ui.collect_draw_list(Rect::new(0.0, 0.0, 640.0, 480.0), None, false, &mut dl);
        assert!(!dl.quads.is_empty());
        assert!(!dl.texts.is_empty());
    }

    #[test]
    fn c2_canvas_gauge_sparkline_and_knob_layout_and_emit_vectors() {
        let theme = ZTheme::obsidian_dark();
        let samples = [12.0, 18.0, 15.0, 29.0, 42.0, 38.0, 55.0];
        let root = col()
            .w(500.0)
            .h(300.0)
            .gap(12.0)
            .p(12.0)
            .child(z_radial_gauge("CPU", "74%", 0.74, 96.0, theme.primary_accent, &theme))
            .child(z_sparkline(&samples, 220.0, 56.0, theme.success, true, &theme))
            .child(z_knob("Gain", 0.65, 56.0, action_id("c2.knob"), &theme))
            .child(
                z_canvas(|p| {
                    p.cubic_bezier((0.0, 20.0), (20.0, 0.0), (60.0, 40.0), (80.0, 20.0), 2.0, theme.warning);
                })
                .w(100.0)
                .h(40.0),
            );

        let mut tree = UiTree::new();
        let mut measurer = SimpleTextMeasurer;
        tree.build_and_layout(root, 500.0, 300.0, &mut measurer);

        let mut dl = DrawList::default();
        tree.collect_draw_list(Rect::new(0.0, 0.0, 500.0, 300.0), None, false, &mut dl);
        assert!(dl.vectors.len() >= 25, "expected gauge + sparkline + knob + bezier vectors");
        assert!(!dl.texts.is_empty());
    }

    #[test]
    fn c3_responsive_sparkline_donut_knob_circle_hit_and_zwidget_trait_work() {
        let theme = ZTheme::obsidian_dark();
        let knob_act = action_id("c3.knob");
        let donut_act = action_id("c3.donut");
        let btn_act = action_id("c3.btn");

        let root = col()
            .w(400.0)
            .h(300.0)
            .child(
                row()
                    .w_full()
                    .h(100.0)
                    .child(z_knob("", 0.5, 80.0, knob_act, &theme))
                    .child(z_donut_chart(
                        vec![(60.0, theme.primary_accent), (40.0, theme.success)],
                        100.0,
                        20.0,
                        Some(donut_act),
                        &theme,
                    )),
            )
            .child(z_sparkline_auto(
                vec![5.0, 15.0, 10.0, 30.0],
                60.0,
                theme.primary_accent,
                true,
                &theme,
            ))
            .child_widget(ZButton::new("Save", btn_act, &theme), &theme);

        let mut tree = UiTree::new();
        let mut measurer = SimpleTextMeasurer;
        tree.build_and_layout(root, 400.0, 300.0, &mut measurer);

        // Knob [0..80, 0..80] with circular hit region: corner misses, center hits drag action.
        assert_eq!(tree.hit_test_detail(2.0, 2.0), None);
        assert_eq!(
            tree.hit_test_detail(40.0, 40.0).and_then(|h| h.drag_action),
            Some(knob_act)
        );

        // Donut [80..180, 0..100] with ring hit region: center hole misses, annulus hits click action.
        assert_eq!(tree.hit_test(130.0, 50.0), None);
        assert_eq!(tree.hit_test(170.0, 50.0), Some(donut_act));

        let mut dl = DrawList::default();
        tree.collect_draw_list(Rect::new(0.0, 0.0, 400.0, 300.0), None, false, &mut dl);
        assert!(dl.vectors.len() >= 10);
        assert!(!dl.quads.is_empty());
        assert!(!dl.texts.is_empty());
    }

    #[test]
    fn remove_image_cancels_unflushed_pending_upload_without_vram_leak() {
        let mut ctx = UiContext::new(ZTheme::obsidian_dark());
        let buf = zero_image::PixelBuffer {
            width: 2,
            height: 2,
            stride: 8,
            bgra_pixels: vec![0u8; 16],
        };
        let handle = ctx.upload_image(&buf);
        assert_eq!(ctx.pending_uploads.len(), 1);
        ctx.remove_image(handle);
        assert!(ctx.pending_uploads.is_empty());
        assert!(ctx.pending_removals.is_empty());
    }

    #[test]
    fn unidentified_unicode_and_named_keys_route_cleanly_for_ime() {
        use winit::keyboard::{Key, NamedKey};

        let none = KeyModifiers::default();
        let shift = KeyModifiers {
            shift: true,
            ..Default::default()
        };
        let ctrl = KeyModifiers {
            ctrl: true,
            ..Default::default()
        };
        let alt_gr = KeyModifiers {
            ctrl: true,
            alt: true,
            ..Default::default()
        };

        assert_eq!(
            app::runner::extract_printable_text(
                &Key::Character("á".into()),
                Some("á"),
                none,
                true,
            ),
            Some("á".to_string())
        );
        assert_eq!(
            app::runner::extract_printable_text(
                &Key::Character("ế".into()),
                None,
                none,
                true,
            ),
            Some("ế".to_string())
        );
        assert_eq!(
            app::runner::extract_printable_text(
                &Key::Character("Đ".into()),
                Some("Đ"),
                shift,
                true,
            ),
            Some("Đ".to_string())
        );
        assert_eq!(
            app::runner::extract_printable_text(
                &Key::Character("a".into()),
                Some("a"),
                ctrl,
                true,
            ),
            None
        );
        assert_eq!(
            app::runner::extract_printable_text(
                &Key::Character("€".into()),
                Some("€"),
                alt_gr,
                true,
            ),
            Some("€".to_string())
        );
        assert_eq!(
            app::runner::map_named_key_fallback(&Key::Named(NamedKey::Backspace)),
            Some(KeyCode::Backspace)
        );
    }

    #[test]
    fn text_area_handles_unikey_vietnamese_sequence_and_mid_string_editing() {
        let mut ta = TextAreaState::default();
        ta.set_focused(true);
        let none = KeyModifiers::default();

        // Simulate Telex "tieesng" via UniKey: t, i, e, (e -> BS + ê), n, g, (s -> BSx3 + ếng)
        for s in ["t", "i", "e"] {
            ta.handle_event(&AppEvent::TextInput(s.to_string()), none);
        }
        ta.handle_event(&AppEvent::KeyPress(KeyCode::Backspace), none);
        ta.handle_event(&AppEvent::TextInput("ê".to_string()), none);
        for s in ["n", "g"] {
            ta.handle_event(&AppEvent::TextInput(s.to_string()), none);
        }
        for _ in 0..3 {
            ta.handle_event(&AppEvent::KeyPress(KeyCode::Backspace), none);
        }
        for s in ["ế", "n", "g"] {
            ta.handle_event(&AppEvent::TextInput(s.to_string()), none);
        }
        assert_eq!(ta.value, "tiếng");

        // Move cursor into the middle ("ti" | "ếng") and insert + delete cleanly at UTF-8 boundary.
        ta.handle_event(&AppEvent::KeyPress(KeyCode::Home), none);
        ta.handle_event(&AppEvent::KeyPress(KeyCode::ArrowRight), none);
        ta.handle_event(&AppEvent::KeyPress(KeyCode::ArrowRight), none);
        ta.handle_event(&AppEvent::TextInput("ệ".to_string()), none);
        assert_eq!(ta.value, "tiệếng");
        ta.handle_event(&AppEvent::KeyPress(KeyCode::Backspace), none);
        assert_eq!(ta.value, "tiếng");
    }

    #[test]
    fn text_area_pointer_click_drag_double_click_and_ctrl_word_ops_work() {
        let mut ta = TextAreaState::default();
        ta.value = "SELECT Id\nFROM Tiếng_Việt\nORDER BY Id".to_string();
        let layout = TextAreaLayout {
            left_pad: 44.0,
            top_pad: 8.0,
            line_step: 19.0,
            char_width: 7.0,
            visible_lines: 4,
            footer_height: 20.0,
        };
        let rect = Rect::new(10.0, 20.0, 400.0, 140.0);
        let none = KeyModifiers::default();
        let ctrl = KeyModifiers {
            ctrl: true,
            ..Default::default()
        };

        // Click on line 2 ("FROM Tiếng_Việt"), after "FROM Ti" (char index 7 -> x = 10 + 44 + 7*7 = 103, y = 20 + 8 + 19 + 5 = 52).
        ta.handle_event_for_action_with_layout(
            99,
            &AppEvent::PointerDown {
                action: 99,
                x: 103.0,
                y: 52.0,
                rect,
            },
            none,
            layout,
        );
        assert!(ta.focused);
        assert_eq!(ta.line_col(), (2, 8));

        // Double click selects the Vietnamese identifier "Tiếng_Việt".
        ta.handle_event_for_action_with_layout(
            99,
            &AppEvent::DoubleClick {
                action: Some(99),
                x: 103.0,
                y: 52.0,
            },
            none,
            layout,
        );
        assert_eq!(ta.selected_text(), Some("Tiếng_Việt"));

        // Drag from line 1 col 7 ("Id") to line 2 col 4 ("FROM").
        ta.handle_event_for_action_with_layout(
            99,
            &AppEvent::PointerDown {
                action: 99,
                x: 10.0 + 44.0 + 7.0 * 7.0,
                y: 20.0 + 8.0 + 5.0,
                rect,
            },
            none,
            layout,
        );
        ta.handle_event_for_action_with_layout(
            99,
            &AppEvent::PointerDrag {
                action: 99,
                x: 10.0 + 44.0 + 4.0 * 7.0,
                y: 52.0,
                dx: 0.0,
                dy: 20.0,
                rect,
            },
            none,
            layout,
        );
        assert_eq!(ta.selected_text(), Some("Id\nFROM"));

        // Click below last line clamps cleanly to end of buffer, then Ctrl+ArrowLeft + Ctrl+Backspace works.
        ta.handle_event_for_action_with_layout(
            99,
            &AppEvent::PointerDown {
                action: 99,
                x: 120.0,
                y: 130.0,
                rect,
            },
            none,
            layout,
        );
        assert_eq!(ta.cursor, ta.value.len());
        ta.handle_event(&AppEvent::KeyPress(KeyCode::ArrowLeft), ctrl);
        assert_eq!(&ta.value[ta.cursor..], "Id");
        ta.handle_event(&AppEvent::KeyPress(KeyCode::Backspace), ctrl);
        assert_eq!(ta.value, "SELECT Id\nFROM Tiếng_Việt\nORDER Id");
    }
}
