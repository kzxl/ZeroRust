pub mod draw;
pub mod element;
pub mod style;
pub mod theme;
pub mod tree;

pub use draw::{DrawList, ImageCmd, ImageHandle, QuadCmd, Rect, TextCmd};
pub use element::{
    box_el, col, image_el, reuse_memo, row, spacer, text, ActionId, Element, ElementKind, ImageFit,
};
pub use style::{Align, Edges, FlexDir, Justify, Length, Overflow, Style};
pub use theme::{Color, ZTheme};
pub use tree::{compute_image_rect, ReconcileStats, SimpleTextMeasurer, TextMeasurer, UiTree};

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
}
