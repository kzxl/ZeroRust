pub mod app;
pub mod clipboard;
pub mod widgets;

pub use app::{
    run, run_headless_smoke_test, run_with_options, AppEvent, FrameProfile, KeyModifiers,
    RunOptions, StartupProfile, UiContext, ZApplication,
};
pub use widgets::{
    z_alert, z_badge, z_breadcrumb, z_button_danger, z_button_ghost, z_button_primary,
    z_button_secondary, z_card, z_checkbox, z_divider_h, z_divider_v, z_empty_state,
    z_histogram_bars, z_icon_button, z_kpi_card, z_list_item, z_progress_bar, z_radio_group,
    z_scroll_view, z_segmented_control, z_select, z_sidebar_item, z_skeleton_rows, z_slider,
    z_status_pill, z_switch, z_table_row, z_tabs, z_text_input, z_text_input_state,
    z_toggle_button, z_virtual_table, StatusTone, TableColumn, TextInputState,
};
pub use winit::keyboard::KeyCode;
pub use zero_ui_core::*;
pub use zero_ui_render::{GpuRenderer, RenderTimings, TextEngine};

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
}
