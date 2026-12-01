pub mod a11y;
pub mod anim;
pub mod canvas;
pub mod custom_paint;
pub mod draw;
pub mod element;
pub mod style;
pub mod theme;
pub mod tree;

pub use a11y::{A11yProps, A11yRole, A11ySnapshot, A11ySnapshotNode};
pub use anim::{clamp_overlay_pos, Spring, Tween};
pub use canvas::{CanvasOp, CanvasPainter, VectorCmd, VectorKind};
pub use custom_paint::{CustomHitTest, CustomPainter, HitRegion, PaintCtx, ZWidget};
pub use draw::{DrawList, ImageCmd, ImageHandle, QuadCmd, Rect, TextCmd};
pub use element::{
    action_id, box_el, canvas_el, col, grid, image_el, reuse_memo, row, spacer, text, text_static,
    ActionId, ChannelMode, Element, ElementKind, ImageFit, ImageTransform,
};
pub use style::{
    Align, CursorKind, DisplayMode, Edges, FlexDir, FlexWrapMode, Justify, Length, Overflow,
    PositionMode, Style, TextAlign, TextOverflow, BORDER_ALL, BORDER_BOTTOM, BORDER_LEFT,
    BORDER_RIGHT, BORDER_TOP,
};
pub use theme::{Color, Density, ZTheme};
pub use tree::{
    compute_image_rect, HitResult, ReconcileStats, SimpleTextMeasurer, TextMeasurer, UiTree,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_flex_row_and_hit_test_work() {
        let theme = ZTheme::clean_light();
        let root = col()
            .fill()
            .bg(theme.bg_primary)
            .child(
                row()
                    .h(40.0)
                    .px(12.0)
                    .gap(8.0)
                    .items_center()
                    .child(box_el().w(80.0).h(28.0).bg(theme.primary_accent).on_click(101))
                    .child(spacer())
                    .child(box_el().w(60.0).h(28.0).bg(theme.bg_card).on_click(102)),
            )
            .child(box_el().flex_1().bg(theme.bg_input));

        let mut tree = UiTree::new();
        let mut measurer = SimpleTextMeasurer;
        tree.build_and_layout(root, 800.0, 600.0, &mut measurer);

        assert_eq!(tree.node_count(), 6);
        assert_eq!(tree.hit_test(20.0, 20.0), Some(101));
        assert_eq!(tree.hit_test(760.0, 20.0), Some(102));
        assert_eq!(tree.hit_test(400.0, 300.0), None);
    }

    #[test]
    fn viewport_culling_skips_offscreen_nodes() {
        let theme = ZTheme::obsidian_dark();
        let root = col()
            .w(400.0)
            .h(100.0)
            .clip()
            .child(box_el().w(400.0).h(80.0).no_shrink().bg(theme.bg_card))
            .child(box_el().w(400.0).h(80.0).no_shrink().bg(theme.bg_card)) // y = 80..160 (partially visible)
            .child(box_el().w(400.0).h(80.0).no_shrink().bg(theme.bg_card)); // y = 160..240 (outside 100px viewport)

        let mut tree = UiTree::new();
        let mut measurer = SimpleTextMeasurer;
        tree.build_and_layout(root, 400.0, 100.0, &mut measurer);

        let mut dl = DrawList::default();
        tree.collect_draw_list(Rect::new(0.0, 0.0, 400.0, 100.0), None, false, &mut dl);
        assert_eq!(dl.culled_count, 1);
        assert_eq!(dl.quads.len(), 2);
    }

    #[test]
    fn image_aspect_fit_centers_and_scales_with_zoom() {
        let container = Rect::new(0.0, 0.0, 832.0, 632.0); // 800x600 after 16px pad
        let r = compute_image_rect(container, (1600, 800), ImageFit::Contain, 1.0, (0.0, 0.0));
        assert!((r.w - 800.0).abs() < 0.01);
        assert!((r.h - 400.0).abs() < 0.01);
        assert!((r.x - 16.0).abs() < 0.01);
        assert!((r.y - 116.0).abs() < 0.01);
    }

    #[test]
    fn incremental_reconcile_reuses_nodes_and_skips_clean_layout() {
        let build = |bg: Color| {
            col()
                .fill()
                .bg(bg)
                .child(
                    row()
                        .h(40.0)
                        .gap(8.0)
                        .child(box_el().w(80.0).h(28.0).bg(Color::hex(0x0284C7)))
                        .child(spacer())
                        .child(text("OK").mono()),
                )
                .child(box_el().flex_1().bg(Color::hex(0xFFFFFF)))
        };

        let mut tree = UiTree::new();
        let mut measurer = SimpleTextMeasurer;
        tree.build_and_layout(build(Color::hex(0xF8FAFC)), 800.0, 600.0, &mut measurer);
        assert_eq!(tree.last_reconcile_stats().created_nodes, 6);

        // Second frame changes only paint color (`bg`) — structure and layout stay identical.
        tree.build_and_layout(build(Color::hex(0x0D1117)), 800.0, 600.0, &mut measurer);
        let stats = tree.last_reconcile_stats();
        assert_eq!(stats.reused_nodes, 6);
        assert_eq!(stats.created_nodes, 0);
        assert_eq!(stats.removed_nodes, 0);
        assert!(stats.layout_skipped, "paint-only update must skip Taffy solver");
    }

    #[test]
    fn monospace_text_same_size_update_skips_taffy_layout() {
        let make = |sku: &str| {
            row()
                .w(300.0)
                .h(30.0)
                .child(text(sku).font_size(12.0).mono())
        };
        let mut tree = UiTree::new();
        let mut measurer = SimpleTextMeasurer;
        tree.build_and_layout(make("SKU-0001"), 400.0, 100.0, &mut measurer);
        tree.build_and_layout(make("SKU-9999"), 400.0, 100.0, &mut measurer);
        let stats = tree.last_reconcile_stats();
        assert!(
            stats.layout_skipped,
            "same-width monospace text update must not trigger Taffy solver"
        );

        let mut dl = DrawList::default();
        tree.collect_draw_list(Rect::new(0.0, 0.0, 400.0, 100.0), None, false, &mut dl);
        assert_eq!(dl.texts[0].text, "SKU-9999");
    }

    #[test]
    fn z_index_overlay_wins_hit_test_and_sets_draw_layers() {
        let root = row()
            .w(200.0)
            .h(40.0)
            .child(
                box_el()
                    .w(100.0)
                    .h(40.0)
                    .z_index(10)
                    .bg(Color::hex(0x0284C7))
                    .on_click(99),
            )
            .child(
                box_el()
                    .w(100.0)
                    .h(40.0)
                    .bg(Color::hex(0xFFFFFF))
                    .on_click(11),
            );

        let mut tree = UiTree::new();
        let mut measurer = SimpleTextMeasurer;
        tree.build_and_layout(root, 200.0, 40.0, &mut measurer);
        assert_eq!(tree.hit_test(50.0, 20.0), Some(99));

        let mut dl = DrawList::default();
        tree.collect_draw_list(Rect::new(0.0, 0.0, 200.0, 40.0), None, false, &mut dl);
        assert!(dl.has_layers);
        assert_eq!(dl.quad_layers[0], 10);
        assert_eq!(dl.quad_layers[1], 0);
    }

    #[test]
    fn memo_key_skips_entire_subtree_reconcile_and_updates_on_key_change() {
        let make_tree = |memo_ver: u64, branch_b: &str, reuse: bool| {
            let branch_a = if reuse {
                reuse_memo(memo_ver)
            } else {
                col()
                    .memo(memo_ver)
                    .child(text(format!("Static v{memo_ver}")).mono())
                    .child(box_el().w(40.0).h(12.0))
            };
            row()
                .w(400.0)
                .h(60.0)
                .child(branch_a)
                .child(text(branch_b).mono())
        };

        let mut tree = UiTree::new();
        let mut measurer = SimpleTextMeasurer;

        // Frame 1: builds branch A (3 nodes) + branch B (1 node) + root (1) = 5 nodes.
        tree.build_and_layout(make_tree(100, "Row-1", false), 400.0, 60.0, &mut measurer);
        assert_eq!(tree.node_count(), 5);

        // Frame 2: branch A passes reuse_memo(100) — must skip traversing its 2 children!
        tree.build_and_layout(make_tree(100, "Row-2", true), 400.0, 60.0, &mut measurer);
        let st2 = tree.last_reconcile_stats();
        assert_eq!(st2.memo_skipped_subtrees, 1);
        assert_eq!(st2.reused_nodes, 3); // root + memo branch A (short-circuited) + branch B

        let mut dl = DrawList::default();
        tree.collect_draw_list(Rect::new(0.0, 0.0, 400.0, 60.0), None, false, &mut dl);
        assert_eq!(dl.texts[0].text, "Static v100");
        assert_eq!(dl.texts[1].text, "Row-2");

        // Frame 3: bump memo key 100 -> 101 triggers full subtree update.
        tree.build_and_layout(make_tree(101, "Row-2", false), 400.0, 60.0, &mut measurer);
        let st3 = tree.last_reconcile_stats();
        assert_eq!(st3.memo_skipped_subtrees, 0);
        assert_eq!(st3.reused_nodes, 5);
        tree.collect_draw_list(Rect::new(0.0, 0.0, 400.0, 60.0), None, false, &mut dl);
        assert_eq!(dl.texts[0].text, "Static v101");
    }

    #[test]
    fn a11y_snapshot_prunes_wrappers_and_extracts_roles_and_focus() {
        let root = col()
            .w(400.0)
            .h(200.0)
            .child(
                box_el()
                    .w(120.0)
                    .h(32.0)
                    .on_click(10)
                    .child(text("Save Order")),
            )
            .child(
                box_el()
                    .w(200.0)
                    .h(30.0)
                    .a11y_role(A11yRole::TextInput)
                    .a11y_label("Search SKU")
                    .a11y_value("Servo-01")
                    .a11y_focused(true)
                    .on_click(11),
            )
            .child(
                row()
                    .w(150.0)
                    .h(26.0)
                    .a11y_role(A11yRole::CheckBox)
                    .a11y_label("Auto Cache")
                    .a11y_toggled(true)
                    .on_click(12),
            );

        let mut tree = UiTree::new();
        let mut measurer = SimpleTextMeasurer;
        tree.build_and_layout(root, 400.0, 200.0, &mut measurer);

        let snap = tree.build_a11y_snapshot("ZeroUI Test");
        assert_eq!(snap.root_id, 0);
        let win = snap.nodes.iter().find(|n| n.id == 0).unwrap();
        assert_eq!(win.role, A11yRole::Window);
        assert_eq!(win.label.as_deref(), Some("ZeroUI Test"));
        // Wrapper col() is pruned: window children directly list Button, TextInput, CheckBox.
        assert_eq!(win.children.len(), 3);

        let btn = snap
            .nodes
            .iter()
            .find(|n| n.role == A11yRole::Button)
            .unwrap();
        assert_eq!(btn.label.as_deref(), Some("Save Order"));
        assert_eq!(btn.action, Some(10));
        assert!(btn.bounds.w >= 120.0);

        let input = snap
            .nodes
            .iter()
            .find(|n| n.role == A11yRole::TextInput)
            .unwrap();
        assert_eq!(input.value.as_deref(), Some("Servo-01"));
        assert_eq!(snap.focus_id, input.id);

        let chk = snap
            .nodes
            .iter()
            .find(|n| n.role == A11yRole::CheckBox)
            .unwrap();
        assert_eq!(chk.toggled, Some(true));
        assert_eq!(chk.action, Some(12));
    }

    #[test]
    fn relayout_boundary_recomputes_only_dirty_fixed_subtree() {
        let make_ui = |fill_w: f32| {
            col()
                .w(400.0)
                .h(200.0)
                .gap(8.0)
                .child(
                    // Outer container has auto height, sibling stays untouched
                    row()
                        .w(400.0)
                        .h(30.0)
                        .child(text_static("Static Header")),
                )
                .child(
                    // Fixed Px x Px container acts as a relayout boundary
                    row()
                        .w(200.0)
                        .h(20.0)
                        .contain_layout()
                        .child(box_el().w(fill_w).h(20.0).bg(Color::hex(0x0284C7))),
                )
        };

        let mut tree = UiTree::new();
        let mut measurer = SimpleTextMeasurer;
        tree.build_and_layout(make_ui(60.0), 400.0, 200.0, &mut measurer);
        assert_eq!(tree.last_reconcile_stats().partial_relayouts, 0);

        // Mutating width inside the fixed boundary must NOT trigger full-tree relayout from root.
        tree.build_and_layout(make_ui(140.0), 400.0, 200.0, &mut measurer);
        let stats = tree.last_reconcile_stats();
        assert_eq!(stats.partial_relayouts, 1);
        assert!(!stats.layout_skipped);

        let mut dl = DrawList::default();
        tree.collect_draw_list(Rect::new(0.0, 0.0, 400.0, 200.0), None, false, &mut dl);
        assert_eq!(dl.quads.len(), 1);
        assert!((dl.quads[0].rect.w - 140.0).abs() < 0.01);
        assert!((dl.quads[0].rect.y - 38.0).abs() < 0.01);
    }

    #[test]
    fn absolute_positioning_and_focusable_order_work() {
        let root = col()
            .w(400.0)
            .h(300.0)
            .child(box_el().w(100.0).h(30.0).on_click(1))
            .child(box_el().w(100.0).h(30.0).on_click(2))
            .child(
                box_el()
                    .absolute()
                    .top(50.0)
                    .left(80.0)
                    .w(120.0)
                    .h(40.0)
                    .z_index(30)
                    .bg(Color::hex(0xFFFFFF))
                    .on_click(99),
            );

        let mut tree = UiTree::new();
        let mut measurer = SimpleTextMeasurer;
        tree.build_and_layout(root, 400.0, 300.0, &mut measurer);

        assert_eq!(tree.focusable_actions(), vec![1, 2, 99]);
        assert_eq!(tree.hit_test(100.0, 60.0), Some(99));

        let mut dl = DrawList::default();
        tree.collect_draw_list_with_focus(
            Rect::new(0.0, 0.0, 400.0, 300.0),
            None,
            Some(2),
            Color::hex(0x0284C7),
            false,
            &mut dl,
        );
        // 1 filled quad (99) + 1 focus ring quad (on action 2)
        assert_eq!(dl.quads.len(), 2);
        assert_eq!(dl.quads[0].border_width, 2.0);
        assert!((dl.quads[1].rect.x - 80.0).abs() < 0.01);
        assert!((dl.quads[1].rect.y - 50.0).abs() < 0.01);
    }

    #[test]
    fn scroll_offset_update_shifts_children_without_taffy_relayout() {
        let make = |sx: f32, sy: f32| {
            col()
                .w(300.0)
                .h(120.0)
                .clip()
                .scroll_x(sx)
                .scroll_y(sy)
                .child(box_el().w(400.0).h(60.0).no_shrink().bg(Color::hex(0x0284C7)))
        };

        let mut tree = UiTree::new();
        let mut measurer = SimpleTextMeasurer;
        tree.build_and_layout(make(0.0, 0.0), 300.0, 120.0, &mut measurer);

        tree.build_and_layout(make(15.0, 24.0), 300.0, 120.0, &mut measurer);
        let stats = tree.last_reconcile_stats();
        assert!(stats.layout_skipped, "scroll-only update must skip Taffy solver");

        let mut dl = DrawList::default();
        tree.collect_draw_list(Rect::new(0.0, 0.0, 300.0, 120.0), None, false, &mut dl);
        assert_eq!(dl.quads.len(), 1);
        assert!((dl.quads[0].rect.x - (-15.0)).abs() < 0.01);
        assert!((dl.quads[0].rect.y - (-24.0)).abs() < 0.01);
    }

    #[test]
    fn modal_stop_pointer_and_focus_trap_isolate_interaction() {
        let dialog = col()
            .w(200.0)
            .h(120.0)
            .z_index(101)
            .stop_pointer()
            .focus_trap()
            .child(box_el().w(80.0).h(30.0).on_click(91));

        let root = col()
            .w(400.0)
            .h(300.0)
            .child(box_el().w(100.0).h(30.0).on_click(1))
            .child(
                box_el()
                    .absolute()
                    .top(0.0)
                    .left(0.0)
                    .fill()
                    .z_index(100)
                    .stop_pointer()
                    .items_center()
                    .justify_center()
                    .on_click(90)
                    .child(dialog),
            );

        let mut tree = UiTree::new();
        let mut measurer = SimpleTextMeasurer;
        tree.build_and_layout(root, 400.0, 300.0, &mut measurer);

        // Dialog is centered at (100..300, 90..210); button at (100..180, 90..120).
        assert_eq!(tree.hit_test(120.0, 105.0), Some(91));
        assert_eq!(tree.hit_test(250.0, 170.0), None);
        assert_eq!(tree.hit_test(20.0, 15.0), Some(90));
        assert_eq!(tree.focusable_actions(), vec![91]);
    }

    #[test]
    fn wrapped_text_reconcile_marks_dirty_when_text_exceeds_bounds() {
        struct WrapMeasurer;
        impl TextMeasurer for WrapMeasurer {
            fn measure(
                &mut self,
                txt: &str,
                _font_size: f32,
                _bold: bool,
                _mono: bool,
                max_width: Option<f32>,
            ) -> (f32, f32) {
                let raw_w = (txt.chars().count() as f32 * 10.0).max(10.0);
                match max_width {
                    Some(mw) if raw_w > mw => {
                        let lines = (raw_w / mw.max(10.0)).ceil();
                        (mw, lines * 16.0)
                    }
                    _ => (raw_w, 16.0),
                }
            }
        }

        let make = |s: &str| col().w(100.0).child(text(s));
        let mut tree = UiTree::new();
        let mut measurer = WrapMeasurer;
        tree.build_and_layout(make("0123456789abcde"), 100.0, 200.0, &mut measurer);

        let mut dl1 = DrawList::default();
        tree.collect_draw_list(Rect::new(0.0, 0.0, 100.0, 200.0), None, false, &mut dl1);
        let h1 = dl1.texts[0].rect.h;
        assert!((h1 - 32.0).abs() < 0.01);

        tree.build_and_layout(
            make("0123456789abcdefghij0123456789"),
            100.0,
            200.0,
            &mut measurer,
        );
        assert!(!tree.last_reconcile_stats().layout_skipped);
        let mut dl2 = DrawList::default();
        tree.collect_draw_list(Rect::new(0.0, 0.0, 100.0, 200.0), None, false, &mut dl2);
        assert!(dl2.texts[0].rect.h > h1);
    }

    #[test]
    fn absolute_overlay_without_z_index_auto_promotes_layer() {
        let root = col()
            .w(200.0)
            .h(100.0)
            .child(box_el().w(100.0).h(30.0).bg(Color::hex(0xFFFFFF)))
            .child(
                box_el()
                    .absolute()
                    .top(10.0)
                    .left(10.0)
                    .w(50.0)
                    .h(20.0)
                    .bg(Color::hex(0x0284C7)),
            );

        let mut tree = UiTree::new();
        let mut measurer = SimpleTextMeasurer;
        tree.build_and_layout(root, 200.0, 100.0, &mut measurer);

        let mut dl = DrawList::default();
        tree.collect_draw_list(Rect::new(0.0, 0.0, 200.0, 100.0), None, false, &mut dl);
        assert!(dl.has_layers);
        assert_eq!(dl.quad_layers, vec![0, 1]);
    }

    #[test]
    fn disabled_element_blocks_hit_test_focus_and_sets_not_allowed_cursor() {
        let root = col()
            .w(300.0)
            .h(120.0)
            .gap(8.0)
            .child(
                box_el()
                    .w(120.0)
                    .h(32.0)
                    .disabled(true)
                    .bg(Color::hex(0x0284C7))
                    .on_click(10),
            )
            .child(box_el().w(120.0).h(32.0).on_click(11));

        let mut tree = UiTree::new();
        let mut measurer = SimpleTextMeasurer;
        tree.build_and_layout(root, 300.0, 120.0, &mut measurer);

        assert_eq!(tree.hit_test(40.0, 16.0), None);
        let detail = tree.hit_test_detail(40.0, 16.0).expect("disabled hit detail");
        assert!(detail.disabled);
        assert_eq!(detail.cursor, CursorKind::NotAllowed);
        assert_eq!(detail.action, None);
        assert_eq!(tree.focusable_actions(), vec![11]);

        let snap = tree.build_a11y_snapshot("Disabled Test");
        let disabled_btn = snap.nodes.iter().find(|n| n.disabled).expect("disabled a11y node");
        assert_eq!(disabled_btn.action, None);
    }

    #[test]
    fn drag_action_and_action_rect_resolve_cursor_and_bounds() {
        let root = col().w(300.0).h(120.0).p(10.0).child(
            box_el()
                .w(160.0)
                .h(20.0)
                .cursor(CursorKind::EwResize)
                .on_drag(77),
        );

        let mut tree = UiTree::new();
        let mut measurer = SimpleTextMeasurer;
        tree.build_and_layout(root, 300.0, 120.0, &mut measurer);

        let detail = tree.hit_test_detail(50.0, 20.0).expect("drag target hit");
        assert_eq!(detail.drag_action, Some(77));
        assert_eq!(detail.cursor, CursorKind::EwResize);

        let rect = tree.action_rect(77).expect("action rect resolved");
        assert!((rect.x - 10.0).abs() < 0.01);
        assert!((rect.y - 10.0).abs() < 0.01);
        assert!((rect.w - 160.0).abs() < 0.01);
        assert!((rect.h - 20.0).abs() < 0.01);
    }

    #[test]
    fn channel_mode_cycles_and_packs_shader_flags() {
        let mut t = ImageTransform::default();
        assert_eq!(t.channel, ChannelMode::Rgba);
        assert_eq!((t.to_shader_flags() >> 8) & 7, 0);

        let expected = [
            (ChannelMode::Red, 1),
            (ChannelMode::Green, 2),
            (ChannelMode::Blue, 3),
            (ChannelMode::Alpha, 4),
            (ChannelMode::Luma, 5),
            (ChannelMode::Rgba, 0),
        ];
        for (mode, bits) in expected {
            t.channel = t.channel.cycle();
            assert_eq!(t.channel, mode);
            assert_eq!((t.to_shader_flags() >> 8) & 7, bits);
        }
    }

    #[test]
    fn grid_and_flex_wrap_layout_arrange_children_into_columns_and_rows() {
        let mut tree = UiTree::new();
        let mut measurer = SimpleTextMeasurer;

        let g = grid(2)
            .w(210.0)
            .col_gap(10.0)
            .row_gap(10.0)
            .child(box_el().h(40.0).bg(Color::hex(0x0284C7)))
            .child(box_el().h(40.0).bg(Color::hex(0x0284C7)))
            .child(box_el().h(40.0).bg(Color::hex(0x0284C7)))
            .child(box_el().h(40.0).bg(Color::hex(0x0284C7)));
        tree.build_and_layout(g, 210.0, 200.0, &mut measurer);
        let mut dl = DrawList::default();
        tree.collect_draw_list(Rect::new(0.0, 0.0, 210.0, 200.0), None, false, &mut dl);
        assert_eq!(dl.quads.len(), 4);
        assert!((dl.quads[0].rect.x - 0.0).abs() < 0.5);
        assert!((dl.quads[1].rect.x - 110.0).abs() < 0.5);
        assert!((dl.quads[2].rect.x - 0.0).abs() < 0.5);
        assert!((dl.quads[2].rect.y - 50.0).abs() < 0.5);
        assert!((dl.quads[3].rect.x - 110.0).abs() < 0.5);
        assert!((dl.quads[3].rect.y - 50.0).abs() < 0.5);

        let w = row()
            .w(120.0)
            .h(100.0)
            .flex_wrap()
            .gap(10.0)
            .align_self(Align::Start)
            .child(box_el().w(50.0).h(30.0).no_shrink().bg(Color::hex(0x0284C7)))
            .child(box_el().w(50.0).h(30.0).no_shrink().bg(Color::hex(0x0284C7)))
            .child(box_el().w(50.0).h(30.0).no_shrink().bg(Color::hex(0x0284C7)));
        tree.build_and_layout(w, 120.0, 100.0, &mut measurer);
        tree.collect_draw_list(Rect::new(0.0, 0.0, 120.0, 100.0), None, false, &mut dl);
        assert_eq!(dl.quads.len(), 3);
        assert!((dl.quads[0].rect.y - 0.0).abs() < 0.5);
        assert!((dl.quads[1].rect.x - 60.0).abs() < 0.5);
        assert!(dl.quads[2].rect.y >= 35.0, "3rd wrapped child must move to row 2");
        assert!((dl.quads[2].rect.x - 0.0).abs() < 0.5);
    }

    #[test]
    fn shadow_per_side_border_opacity_and_rounded_clip_emit_commands() {
        let root = col()
            .w(200.0)
            .h(100.0)
            .clip()
            .rounded(8.0)
            .opacity(0.5)
            .child(
                box_el()
                    .w(100.0)
                    .h(40.0)
                    .bg(Color::hex(0xFFFFFF))
                    .border_bottom(1.0, Color::hex(0x000000))
                    .shadow(10.0, 2.0, Color::rgba_u8(0, 0, 0, 200)),
            );

        let mut tree = UiTree::new();
        let mut measurer = SimpleTextMeasurer;
        tree.build_and_layout(root, 200.0, 100.0, &mut measurer);

        let mut dl = DrawList::default();
        tree.collect_draw_list(Rect::new(0.0, 0.0, 200.0, 100.0), None, false, &mut dl);
        assert_eq!(dl.quads.len(), 2);
        assert!((dl.quads[0].shadow_blur - 10.0).abs() < 0.01);
        assert!((dl.quads[0].bg_color.a - (200.0 / 255.0) * 0.5).abs() < 0.02);
        assert_eq!(dl.quads[1].border_sides, BORDER_BOTTOM);
        assert!((dl.quads[1].bg_color.a - 0.5).abs() < 0.01);
        assert!((dl.quads[1].clip_radius - 8.0).abs() < 0.01);
    }

    #[test]
    fn action_id_is_const_deterministic_and_non_zero() {
        const A: ActionId = action_id("nav.home");
        const B: ActionId = action_id("nav.grid");
        assert_ne!(A, 0);
        assert_ne!(B, 0);
        assert_ne!(A, B);
        assert_eq!(A, action_id("nav.home"));
    }

    #[test]
    fn tween_and_spring_converge_and_settle_cleanly() {
        let mut tw = Tween::new(0.0, 0.2);
        assert!(tw.is_settled());
        tw.set_target(100.0);
        assert!(!tw.is_settled());
        for _ in 0..20 {
            tw.step(0.016);
        }
        assert!(tw.is_settled());
        assert!((tw.value() - 100.0).abs() < 0.01);

        let mut sp = Spring::snappy(0.0);
        sp.set_target(50.0);
        assert!(!sp.is_settled());
        for _ in 0..120 {
            sp.step(0.016);
        }
        assert!(sp.is_settled());
        assert!((sp.value() - 50.0).abs() < 0.01);
    }

    #[test]
    fn clamp_overlay_pos_keeps_popups_within_viewport_bounds() {
        let (x, y) = clamp_overlay_pos(1250.0, 780.0, 200.0, 140.0, 1280.0, 800.0);
        assert!((x - 1074.0).abs() < 0.01);
        assert!((y - 654.0).abs() < 0.01);

        let (lx, ly) = clamp_overlay_pos(-20.0, -10.0, 200.0, 140.0, 1280.0, 800.0);
        assert!((lx - 6.0).abs() < 0.01);
        assert!((ly - 6.0).abs() < 0.01);
    }

    #[test]
    fn portal_escapes_parent_clip_and_receives_hit_test_outside_scroll_bounds() {
        let mut tree = UiTree::new();
        let mut measurer = SimpleTextMeasurer;
        let clipped_action = action_id("p8.clipped_btn");
        let portal_action = action_id("p8.portal_btn");

        let root = col()
            .w(320.0)
            .h(240.0)
            .child(
                col()
                    .w(200.0)
                    .h(50.0)
                    .clip()
                    .child(
                        box_el()
                            .w(120.0)
                            .h(30.0)
                            .no_shrink()
                            .on_click(clipped_action),
                    )
                    .child(
                        box_el()
                            .w(120.0)
                            .h(30.0)
                            .no_shrink()
                            .bg(Color::rgb_u8(50, 90, 200))
                            .on_click(clipped_action),
                    )
                    .child(
                        box_el()
                            .absolute()
                            .left(10.0)
                            .top(80.0)
                            .w(140.0)
                            .h(36.0)
                            .portal()
                            .bg(Color::rgb_u8(20, 140, 220))
                            .on_click(portal_action),
                    ),
            );

        tree.build_and_layout(root, 320.0, 240.0, &mut measurer);

        // Non-portal overflowing child below h=50.0 is clipped out of hit-testing,
        // while the portal overlay at y=80..116 escapes the parent clip and hits.
        assert_eq!(tree.hit_test_detail(30.0, 95.0).and_then(|h| h.action), Some(portal_action));
        assert_eq!(tree.hit_test_detail(180.0, 45.0).and_then(|h| h.action), None);

        let mut dl = DrawList::default();
        tree.collect_draw_list(Rect::new(0.0, 0.0, 320.0, 240.0), None, false, &mut dl);
        let portal_quad = dl
            .quads
            .iter()
            .find(|q| q.bg_color == Color::rgb_u8(20, 140, 220))
            .expect("portal quad must be emitted");
        assert!((portal_quad.clip_rect.w - 320.0).abs() < 0.01);
        assert!((portal_quad.clip_rect.h - 240.0).abs() < 0.01);
    }

    #[test]
    fn rounded_image_and_clipped_text_propagate_clip_radius() {
        let mut tree = UiTree::new();
        let mut measurer = SimpleTextMeasurer;
        let root = col()
            .w(240.0)
            .h(180.0)
            .child(
                box_el()
                    .w(120.0)
                    .h(40.0)
                    .rounded(12.0)
                    .clip()
                    .child(text("Clipped").font_size(14.0)),
            )
            .child(
                image_el(ImageHandle(7), 64, 64)
                    .w(64.0)
                    .h(64.0)
                    .rounded(16.0),
            );

        tree.build_and_layout(root, 240.0, 180.0, &mut measurer);

        let mut dl = DrawList::default();
        tree.collect_draw_list(Rect::new(0.0, 0.0, 240.0, 180.0), None, false, &mut dl);
        assert_eq!(dl.texts.len(), 1);
        assert!((dl.texts[0].clip_radius - 12.0).abs() < 0.01);
        assert_eq!(dl.images.len(), 1);
        assert!((dl.images[0].clip_radius - 16.0).abs() < 0.01);
    }

    #[test]
    fn theme_density_accent_and_color_helpers_adjust_tokens() {
        let base = ZTheme::clean_light();
        assert!((base.control_height - 28.0).abs() < 0.01);

        let compact = base.with_density(Density::Compact);
        assert!((compact.control_height - 24.0).abs() < 0.01);
        assert!(compact.radius_md < base.radius_md);

        let touch = base.with_density(Density::Comfortable);
        assert!((touch.control_height - 34.0).abs() < 0.01);

        let accent = Color::hex(0x9333EA);
        let branded = touch.with_accent(accent).with_radius(2.0, 4.0, 6.0);
        assert_eq!(branded.primary_accent, accent);
        assert!((branded.focus_ring.a - 0.75).abs() < 0.01);
        assert!((branded.radius_lg - 6.0).abs() < 0.01);

        let mid = Color::rgb_u8(0, 0, 0).lerp(Color::rgb_u8(200, 100, 50), 0.5);
        assert!((mid.r - (100.0 / 255.0)).abs() < 0.01);
        assert!(Color::rgb_u8(200, 200, 200).darken(0.5).r < 0.5);
        assert!(Color::rgb_u8(0, 0, 0).lighten(0.5).r > 0.45);
    }

    #[test]
    fn state_styles_gradient_and_inherited_hover_text_color_emit_correctly() {
        let mut tree = UiTree::new();
        let mut measurer = SimpleTextMeasurer;
        let btn_act = action_id("c1.custom_btn");
        let start = Color::hex(0x2563EB);
        let end = Color::hex(0x7C3AED);
        let h_border = Color::hex(0xF59E0B);
        let f_border = Color::hex(0x10B981);
        let h_text = Color::hex(0xFEF08A);

        let root = col()
            .w(240.0)
            .h(120.0)
            .child(
                row()
                    .w(160.0)
                    .h(36.0)
                    .bg_gradient(start, end, 90.0)
                    .border(1.0, Color::hex(0x1E293B))
                    .hover_border(h_border)
                    .focus_border(f_border)
                    .focus_ring(f_border)
                    .on_click(btn_act)
                    .child(
                        text("Deploy")
                            .color(Color::hex(0xFFFFFF))
                            .hover_color(h_text),
                    ),
            );

        tree.build_and_layout(root, 240.0, 120.0, &mut measurer);

        let mut dl_idle = DrawList::default();
        tree.collect_draw_list(Rect::new(0.0, 0.0, 240.0, 120.0), None, false, &mut dl_idle);
        assert_eq!(dl_idle.quads[0].bg_color, start);
        assert_eq!(dl_idle.quads[0].bg_color_end, end);
        assert!((dl_idle.quads[0].gradient_angle - 90.0f32.to_radians()).abs() < 0.001);

        let mut dl_hover = DrawList::default();
        tree.collect_draw_list(
            Rect::new(0.0, 0.0, 240.0, 120.0),
            Some(btn_act),
            false,
            &mut dl_hover,
        );
        assert_eq!(dl_hover.quads[0].border_color, h_border);
        assert_eq!(dl_hover.texts[0].color, h_text);

        let mut dl_focus = DrawList::default();
        tree.collect_draw_list_with_focus(
            Rect::new(0.0, 0.0, 240.0, 120.0),
            None,
            Some(btn_act),
            Color::hex(0xFFFFFF),
            false,
            &mut dl_focus,
        );
        assert_eq!(dl_focus.quads[0].border_color, f_border);
        assert!(dl_focus
            .quads
            .iter()
            .any(|q| q.border_color == f_border && q.border_width == 2.0));
    }

    #[test]
    fn canvas_painter_emits_translated_vectors_and_skips_taffy_relayout_on_redraw() {
        let build_scene = |sweep: f32| {
            col().w(300.0).h(220.0).p(20.0).child(
                canvas_el(|p| {
                    p.line((0.0, 0.0), (80.0, 40.0), 2.0, Color::hex(0x38BDF8));
                    p.circle(
                        (50.0, 50.0),
                        20.0,
                        Color::hex(0x0EA5E9),
                        1.5,
                        Color::hex(0xFFFFFF),
                    );
                    p.arc((60.0, 60.0), 30.0, 135.0, sweep, 4.0, Color::hex(0x22C55E));
                    p.quad_bezier((10.0, 10.0), (40.0, 0.0), (80.0, 20.0), 2.0, Color::hex(0xF59E0B));
                    p.area_chart(
                        &[(0.0, 40.0), (20.0, 15.0), (40.0, 30.0)],
                        60.0,
                        Color::rgba_u8(56, 189, 248, 80),
                        1.5,
                        Color::hex(0x38BDF8),
                    );
                })
                .w(200.0)
                .h(140.0),
            )
        };

        let mut tree = UiTree::new();
        let mut measurer = SimpleTextMeasurer;
        tree.build_and_layout(build_scene(180.0), 300.0, 220.0, &mut measurer);

        let mut dl = DrawList::default();
        tree.collect_draw_list(Rect::new(0.0, 0.0, 300.0, 220.0), None, false, &mut dl);
        assert!(dl.vectors.len() >= 10);
        // Line coordinates are translated by parent padding (20.0, 20.0).
        assert_eq!(dl.vectors[0].kind, VectorKind::Line);
        assert!((dl.vectors[0].p0[0] - 20.0).abs() < 0.01);
        assert!((dl.vectors[0].p0[1] - 20.0).abs() < 0.01);
        assert_eq!(dl.vectors[1].kind, VectorKind::Circle);
        assert_eq!(dl.vectors[2].kind, VectorKind::Arc);
        assert_eq!(dl.vectors[3].kind, VectorKind::QuadBezier);

        // Mutating only canvas operations skips Taffy layout completely.
        tree.build_and_layout(build_scene(240.0), 300.0, 220.0, &mut measurer);
        assert!(tree.last_reconcile_stats().layout_skipped);
    }

    #[test]
    fn custom_paint_receives_computed_layout_rect_and_hover_state_without_relayout() {
        let act = action_id("c3.paint_btn");
        let make_root = |marker: f32| {
            row()
                .w(400.0)
                .h(100.0)
                .p(10.0)
                .child(box_el().w(80.0).h(80.0).no_shrink())
                .child(
                    box_el()
                        .flex_1()
                        .h(80.0)
                        .on_click(act)
                        .custom_paint(move |ctx| {
                            // Computed width = 400 - 20 (pad) - 80 = 300.0!
                            ctx.rect_gradient(
                                Rect::new(0.0, 0.0, ctx.rect.w, ctx.rect.h),
                                Color::hex(0x0EA5E9),
                                Color::hex(0x6366F1),
                                90.0,
                                6.0,
                            );
                            let line_col = if ctx.is_hovered {
                                Color::hex(0xFACC15)
                            } else {
                                Color::hex(0xFFFFFF)
                            };
                            ctx.line((0.0, marker), (ctx.rect.w, marker), 2.0, line_col);
                            ctx.text(8.0, 8.0, 120.0, "Custom", 12.0, line_col, true, false);
                        }),
                )
        };

        let mut tree = UiTree::new();
        let mut measurer = SimpleTextMeasurer;
        tree.build_and_layout(make_root(15.0), 400.0, 100.0, &mut measurer);

        let mut dl_idle = DrawList::default();
        tree.collect_draw_list(Rect::new(0.0, 0.0, 400.0, 100.0), None, false, &mut dl_idle);
        assert_eq!(dl_idle.quads.len(), 1);
        assert!((dl_idle.quads[0].rect.x - 90.0).abs() < 0.01);
        assert!((dl_idle.quads[0].rect.w - 300.0).abs() < 0.01);
        assert_eq!(dl_idle.vectors.len(), 1);
        assert!((dl_idle.vectors[0].p1[0] - 390.0).abs() < 0.01);
        assert_eq!(dl_idle.vectors[0].stroke_color, Color::hex(0xFFFFFF));
        assert_eq!(dl_idle.texts.len(), 1);

        let mut dl_hover = DrawList::default();
        tree.collect_draw_list(
            Rect::new(0.0, 0.0, 400.0, 100.0),
            Some(act),
            false,
            &mut dl_hover,
        );
        assert_eq!(dl_hover.vectors[0].stroke_color, Color::hex(0xFACC15));
        assert_eq!(dl_hover.texts[0].color, Color::hex(0xFACC15));

        tree.build_and_layout(make_root(25.0), 400.0, 100.0, &mut measurer);
        assert!(tree.last_reconcile_stats().layout_skipped);
    }

    #[test]
    fn non_rectangular_hit_regions_circle_ring_rounded_and_custom_work() {
        let a_circle = action_id("c3.circle");
        let a_ring = action_id("c3.ring");
        let a_round = action_id("c3.round");
        let a_custom = action_id("c3.tri");

        let root = row()
            .w(400.0)
            .h(100.0)
            .child(box_el().w(100.0).h(100.0).hit_circle().on_click(a_circle))
            .child(box_el().w(100.0).h(100.0).hit_ring(0.5).on_click(a_ring))
            .child(box_el().w(100.0).h(100.0).hit_rounded(25.0).on_click(a_round))
            .child(
                box_el()
                    .w(100.0)
                    .h(100.0)
                    .hit_test_fn(|lx, ly, r| lx + ly <= r.w) // upper-left triangle
                    .on_click(a_custom),
            );

        let mut tree = UiTree::new();
        let mut measurer = SimpleTextMeasurer;
        tree.build_and_layout(root, 400.0, 100.0, &mut measurer);

        // Circle [0..100, 0..100]: corner misses, center hits.
        assert_eq!(tree.hit_test(4.0, 4.0), None);
        assert_eq!(tree.hit_test(50.0, 50.0), Some(a_circle));

        // Ring [100..200, 0..100]: center hole misses, annulus hits.
        assert_eq!(tree.hit_test(150.0, 50.0), None);
        assert_eq!(tree.hit_test(185.0, 50.0), Some(a_ring));

        // RoundedRect(25) [200..300, 0..100]: extreme corner misses, edge midpoint hits.
        assert_eq!(tree.hit_test(202.0, 2.0), None);
        assert_eq!(tree.hit_test(250.0, 5.0), Some(a_round));

        // Custom triangle [300..400, 0..100]: upper-left hits, bottom-right misses.
        assert_eq!(tree.hit_test(320.0, 20.0), Some(a_custom));
        assert_eq!(tree.hit_test(380.0, 80.0), None);
    }
}
