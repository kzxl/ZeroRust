pub mod draw;
pub mod element;
pub mod style;
pub mod theme;
pub mod tree;

pub use draw::{DrawList, ImageCmd, ImageHandle, QuadCmd, Rect, TextCmd};
pub use element::{box_el, col, image_el, row, spacer, text, ActionId, Element, ElementKind, ImageFit};
pub use style::{Align, Edges, FlexDir, Justify, Length, Overflow, Style};
pub use theme::{Color, ZTheme};
pub use tree::{compute_image_rect, SimpleTextMeasurer, TextMeasurer, UiTree};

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
}
