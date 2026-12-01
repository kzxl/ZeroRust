use crate::widgets::feedback::{tone_colors, z_empty_state, z_status_pill, StatusTone};
use crate::widgets::icons::{z_icon, ZIcon};
use zero_ui_core::{
    box_el, col, row, spacer, text, A11yRole, ActionId, Color, CursorKind, Element, TextAlign,
    ZTheme,
};

#[derive(Debug, Clone, Copy)]
pub struct TableColumn<'a> {
    pub title: &'a str,
    pub width: Option<f32>,
    pub mono: bool,
}

pub fn z_kpi_card(
    label: &str,
    value: &str,
    delta: &str,
    tone: StatusTone,
    theme: &ZTheme,
) -> Element {
    col()
        .flex_1()
        .p(10.0)
        .gap(5.0)
        .rounded(8.0)
        .bg(theme.bg_card)
        .border(1.0, theme.border_subtle)
        .child(text(label).font_size(11.5).color(theme.text_muted))
        .child(
            row()
                .w_full()
                .justify_between()
                .items_center()
                .child(
                    text(value)
                        .font_size(18.0)
                        .bold()
                        .mono()
                        .color(theme.text_primary),
                )
                .child(z_status_pill(delta, tone, theme)),
        )
}

pub fn z_progress_bar(label: &str, ratio: f32, tone: StatusTone, theme: &ZTheme) -> Element {
    let clamped = ratio.clamp(0.0, 1.0);
    let (_, _, accent) = tone_colors(tone, theme);
    let pct_text = format!("{:.0}%", clamped * 100.0);

    col()
        .w_full()
        .gap(4.0)
        .when(!label.is_empty(), |c| {
            c.child(
                row()
                    .w_full()
                    .justify_between()
                    .child(text(label).font_size(11.5).color(theme.text_secondary))
                    .child(text(pct_text).font_size(11.5).mono().color(theme.text_muted)),
            )
        })
        .child({
            let mut track = row()
                .w_full()
                .h(8.0)
                .contain_layout()
                .rounded(4.0)
                .bg(theme.bg_input)
                .border(1.0, theme.border_subtle)
                .clip();
            if clamped > 0.001 {
                let mut fill = box_el().h(8.0).bg(accent);
                fill.style.flex_grow = clamped;
                track = track.child(fill);
                if clamped < 0.999 {
                    let mut rest = box_el().h(8.0);
                    rest.style.flex_grow = 1.0 - clamped;
                    track = track.child(rest);
                }
            }
            track
        })
}

pub fn z_list_item(
    title: &str,
    subtitle: &str,
    right_meta: &str,
    selected: bool,
    action: ActionId,
    theme: &ZTheme,
) -> Element {
    row()
        .w_full()
        .px(10.0)
        .py(7.0)
        .gap(8.0)
        .rounded(6.0)
        .bg(if selected {
            theme.selection_bg
        } else {
            Color::TRANSPARENT
        })
        .hover_bg(theme.bg_hover)
        .active_bg(theme.bg_active)
        .cursor(CursorKind::Pointer)
        .border(
            1.0,
            if selected {
                theme.primary_accent
            } else {
                Color::TRANSPARENT
            },
        )
        .items_center()
        .on_click(action)
        .child(
            col()
                .flex_1()
                .min_w(0.0)
                .gap(2.0)
                .child(
                    text(title)
                        .font_size(12.5)
                        .bold()
                        .truncate()
                        .color(theme.text_primary),
                )
                .child(
                    text(subtitle)
                        .font_size(11.5)
                        .truncate()
                        .color(theme.text_muted),
                ),
        )
        .child(
            text(right_meta)
                .font_size(11.5)
                .mono()
                .color(theme.text_secondary),
        )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortDirection {
    Asc,
    Desc,
}

#[derive(Debug, Clone, Copy)]
pub struct DataGridColumn<'a> {
    pub title: &'a str,
    pub width: Option<f32>,
    pub mono: bool,
    pub align: TextAlign,
    pub sort_action: Option<ActionId>,
}

#[derive(Debug, Clone, Copy)]
pub struct DataGridConfig {
    pub total_rows: usize,
    pub scroll_row: usize,
    pub visible_rows: usize,
    pub row_height: f32,
    pub sort_col: Option<(usize, SortDirection)>,
    pub zebra: bool,
    pub scroll_track_action: Option<ActionId>,
}

impl Default for DataGridConfig {
    fn default() -> Self {
        Self {
            total_rows: 0,
            scroll_row: 0,
            visible_rows: 16,
            row_height: 26.0,
            sort_col: None,
            zebra: false,
            scroll_track_action: None,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct TreeNodeItem<'a> {
    pub label: &'a str,
    pub depth: u16,
    pub expanded: bool,
    pub has_children: bool,
    pub selected: bool,
    pub badge: Option<&'a str>,
    pub toggle_action: Option<ActionId>,
    pub select_action: ActionId,
}

fn align_text(el: Element, align: TextAlign) -> Element {
    match align {
        TextAlign::Left => el.text_left(),
        TextAlign::Center => el.text_center(),
        TextAlign::Right => el.text_right(),
    }
}

fn render_row_cells(
    cells: &[(&str, Option<f32>, bool, TextAlign)],
    selected: bool,
    striped: bool,
    row_height: f32,
    action: Option<ActionId>,
    theme: &ZTheme,
) -> Element {
    let bg = if selected {
        theme.selection_bg
    } else if striped {
        theme.bg_input
    } else {
        theme.bg_card
    };

    let mut r = row()
        .w_full()
        .h(row_height)
        .px(10.0)
        .gap(8.0)
        .bg(bg)
        .hover_bg(theme.bg_hover)
        .border_bottom(1.0, theme.border_subtle)
        .items_center()
        .clip();

    if let Some(act) = action {
        r = r
            .active_bg(theme.bg_active)
            .cursor(CursorKind::Pointer)
            .on_click(act);
    }

    for &(val, width, mono, align) in cells {
        let label = align_text(
            text(val)
                .font_size(12.0)
                .w_full()
                .truncate()
                .when(mono, |t| t.mono())
                .color(if selected {
                    theme.primary_accent
                } else {
                    theme.text_primary
                }),
            align,
        );
        let cell = match width {
            Some(w) => row().w(w).no_shrink().clip().items_center().child(label),
            None => row().flex_1().min_w(0.0).clip().items_center().child(label),
        };
        r = r.child(cell);
    }

    r
}

pub fn z_table_row(
    cells: &[(&str, Option<f32>, bool)],
    selected: bool,
    striped: bool,
    row_height: f32,
    action: Option<ActionId>,
    theme: &ZTheme,
) -> Element {
    let mapped: Vec<(&str, Option<f32>, bool, TextAlign)> = cells
        .iter()
        .map(|&(v, w, m)| (v, w, m, TextAlign::Left))
        .collect();
    render_row_cells(&mapped, selected, striped, row_height, action, theme)
}

pub fn z_data_grid_row(
    cells: &[(&str, Option<f32>, bool, TextAlign)],
    selected: bool,
    striped: bool,
    row_height: f32,
    action: Option<ActionId>,
    theme: &ZTheme,
) -> Element {
    render_row_cells(cells, selected, striped, row_height, action, theme)
}

/// Virtualized data grid: materializes only `[scroll_row .. scroll_row + visible_rows]`, keeping DOM node count O(1) even at 100k+ rows.
pub fn z_virtual_table<F>(
    columns: &[TableColumn<'_>],
    total_rows: usize,
    scroll_row: usize,
    visible_rows: usize,
    row_height: f32,
    theme: &ZTheme,
    render_row: F,
) -> Element
where
    F: Fn(usize, bool) -> Element,
{
    let mapped: Vec<DataGridColumn<'_>> = columns
        .iter()
        .map(|c| DataGridColumn {
            title: c.title,
            width: c.width,
            mono: c.mono,
            align: TextAlign::Left,
            sort_action: None,
        })
        .collect();
    let cfg = DataGridConfig {
        total_rows,
        scroll_row,
        visible_rows,
        row_height,
        sort_col: None,
        zebra: true,
        scroll_track_action: None,
    };
    z_data_grid(&mapped, &cfg, theme, render_row)
}

/// Enterprise virtualized DataGrid with sortable columns, aligned headers, 4-state empty handling, and optional draggable scrollbar.
pub fn z_data_grid<F>(
    columns: &[DataGridColumn<'_>],
    cfg: &DataGridConfig,
    theme: &ZTheme,
    render_row: F,
) -> Element
where
    F: Fn(usize, bool) -> Element,
{
    let mut header = row()
        .w_full()
        .h(28.0)
        .px(10.0)
        .gap(8.0)
        .bg(theme.bg_input)
        .border_bottom(1.0, theme.border_subtle)
        .items_center();

    for (idx, col_def) in columns.iter().enumerate() {
        let is_sorted = cfg.sort_col.filter(|(c, _)| *c == idx);
        let title = align_text(
            text(col_def.title)
                .font_size(11.5)
                .bold()
                .truncate()
                .when(!is_sorted.is_some(), |t| t.flex_1())
                .when(col_def.mono, |t| t.mono())
                .color(if is_sorted.is_some() {
                    theme.primary_accent
                } else {
                    theme.text_secondary
                }),
            col_def.align,
        );
        let mut cell = match col_def.width {
            Some(w) => row()
                .w(w)
                .no_shrink()
                .h(24.0)
                .gap(4.0)
                .clip()
                .items_center()
                .child(title),
            None => row()
                .flex_1()
                .min_w(0.0)
                .h(24.0)
                .gap(4.0)
                .clip()
                .items_center()
                .child(title),
        };
        if let Some((_, dir)) = is_sorted {
            cell = cell.child(z_icon(
                match dir {
                    SortDirection::Asc => ZIcon::ChevronUp,
                    SortDirection::Desc => ZIcon::ChevronDown,
                },
                10.0,
                theme.primary_accent,
            ));
        }
        if let Some(act) = col_def.sort_action {
            cell = cell
                .px(4.0)
                .rounded(4.0)
                .hover_bg(theme.bg_hover)
                .active_bg(theme.bg_active)
                .cursor(CursorKind::Pointer)
                .on_click(act);
        }
        header = header.child(cell);
    }

    let max_start = cfg.total_rows.saturating_sub(cfg.visible_rows);
    let start = cfg.scroll_row.min(max_start);
    let end = (start + cfg.visible_rows).min(cfg.total_rows);

    let mut body = col().flex_1().min_w(0.0).clip();
    if cfg.total_rows == 0 {
        body = body.p(12.0).child(z_empty_state(
            "No records",
            "Adjust filters or search criteria to display rows.",
            None,
            theme,
        ));
    } else {
        for idx in start..end {
            body = body.child(render_row(idx, cfg.zebra && idx % 2 == 1));
        }
    }

    let mut body_wrap = row().w_full().flex_1().clip().child(body);
    if cfg.total_rows > cfg.visible_rows && cfg.visible_rows > 0 {
        let vis_h = (cfg.visible_rows as f32 * cfg.row_height).max(64.0);
        let thumb_ratio = (cfg.visible_rows as f32 / cfg.total_rows as f32).clamp(0.08, 1.0);
        let thumb_h = (vis_h * thumb_ratio).max(18.0);
        let offset_ratio = if max_start > 0 {
            start as f32 / max_start as f32
        } else {
            0.0
        };
        let thumb_top = (vis_h - thumb_h).max(0.0) * offset_ratio;

        let mut track = col()
            .w(10.0)
            .h_full()
            .p(2.0)
            .bg(theme.bg_input)
            .border_left(1.0, theme.border_subtle);
        if let Some(act) = cfg.scroll_track_action {
            track = track
                .on_drag(act)
                .on_click(act)
                .cursor(CursorKind::Pointer);
        }
        if thumb_top > 0.5 {
            track = track.child(box_el().w(6.0).h(thumb_top));
        }
        track = track.child(
            box_el()
                .w(6.0)
                .h(thumb_h)
                .rounded(3.0)
                .bg(theme.border_default),
        );
        body_wrap = body_wrap.child(track);
    }

    let footer = row()
        .w_full()
        .h(24.0)
        .px(10.0)
        .bg(theme.bg_input)
        .border_top(1.0, theme.border_subtle)
        .items_center()
        .justify_between()
        .child(
            text(if cfg.total_rows == 0 {
                "Rows 0 / 0".to_string()
            } else {
                format!("Showing rows {}..{} of {}", start + 1, end, cfg.total_rows)
            })
            .font_size(11.0)
            .mono()
            .color(theme.text_muted),
        )
        .child(spacer())
        .child(
            text(format!("{} materialized", end.saturating_sub(start)))
                .font_size(11.0)
                .mono()
                .color(theme.primary_accent),
        );

    col()
        .w_full()
        .flex_1()
        .rounded(8.0)
        .bg(theme.bg_card)
        .border(1.0, theme.border_default)
        .clip()
        .child(header)
        .child(body_wrap)
        .child(footer)
}

/// Renders a single virtualized DataGrid row with custom widget slots per column.
pub fn z_data_grid_row_cells<F>(
    columns: &[DataGridColumn<'_>],
    striped: bool,
    selected: bool,
    row_height: f32,
    row_action: Option<ActionId>,
    theme: &ZTheme,
    render_cell: F,
) -> Element
where
    F: Fn(usize, &DataGridColumn<'_>) -> Element,
{
    let bg = if selected {
        theme.selection_bg
    } else if striped {
        theme.bg_input
    } else {
        theme.bg_card
    };

    let mut r = row()
        .w_full()
        .h(row_height)
        .px(10.0)
        .gap(8.0)
        .bg(bg)
        .hover_bg(theme.bg_hover)
        .border_bottom(1.0, theme.border_subtle)
        .items_center()
        .clip();

    if let Some(act) = row_action {
        r = r
            .active_bg(theme.bg_active)
            .cursor(CursorKind::Pointer)
            .on_click(act);
    }

    for (idx, col_def) in columns.iter().enumerate() {
        let cell_el = render_cell(idx, col_def);
        let cell = match col_def.width {
            Some(w) => row().w(w).no_shrink().clip().items_center().child(cell_el),
            None => row().flex_1().min_w(0.0).clip().items_center().child(cell_el),
        };
        r = r.child(cell);
    }

    r
}

/// Hierarchical indented tree list allowing custom row content slots while keeping indentation, toggle chevron, and a11y.
pub fn z_tree_view_custom<F>(
    items: &[TreeNodeItem<'_>],
    theme: &ZTheme,
    render_content: F,
) -> Element
where
    F: Fn(&TreeNodeItem<'_>) -> Element,
{
    let mut list = col().w_full().gap(2.0);
    for item in items {
        let mut r = row()
            .w_full()
            .h(26.0)
            .px(8.0)
            .gap(4.0)
            .rounded(5.0)
            .bg(if item.selected {
                theme.selection_bg
            } else {
                Color::TRANSPARENT
            })
            .hover_bg(theme.bg_hover)
            .active_bg(theme.bg_active)
            .cursor(CursorKind::Pointer)
            .items_center()
            .a11y_role(A11yRole::ListItem)
            .a11y_label(item.label)
            .a11y_selected(item.selected)
            .on_click(item.select_action);

        if item.depth > 0 {
            r = r.child(box_el().w(item.depth as f32 * 14.0).no_shrink());
        }

        let mut chevron = box_el()
            .w(16.0)
            .h(16.0)
            .rounded(3.0)
            .items_center()
            .justify_center();
        if item.has_children {
            chevron = chevron.child(z_icon(
                if item.expanded {
                    ZIcon::ChevronDown
                } else {
                    ZIcon::ChevronRight
                },
                11.0,
                theme.text_muted,
            ));
            if let Some(t_act) = item.toggle_action {
                chevron = chevron
                    .hover_bg(theme.bg_active)
                    .cursor(CursorKind::Pointer)
                    .on_click(t_act);
            }
        }
        r = r.child(chevron).child(render_content(item));

        list = list.child(r);
    }
    list
}

/// Hierarchical indented tree list for file browsers, BOMs, and hardware device trees.
pub fn z_tree_view(items: &[TreeNodeItem<'_>], theme: &ZTheme) -> Element {
    z_tree_view_custom(items, theme, |item| {
        let mut content = row().flex_1().min_w(0.0).gap(4.0).items_center().child(
            text(item.label)
                .font_size(12.5)
                .flex_1()
                .truncate()
                .when(item.selected, |t| t.bold().color(theme.primary_accent))
                .when(!item.selected, |t| t.color(theme.text_primary)),
        );
        if let Some(b) = item.badge {
            content = content.child(text(b).font_size(11.0).mono().color(theme.text_muted));
        }
        content
    })
}

/// 48-bar GPU histogram scope widget built purely from `row()` + `box_el()`.
pub fn z_histogram_bars(luma_bins: &[i32; 256], height: f32, theme: &ZTheme) -> Element {
    const BARS: usize = 48;
    let group_size = 256 / BARS;
    let mut sampled = [0i32; BARS];
    let mut peak = 1i32;

    for (i, bar) in sampled.iter_mut().enumerate() {
        let start = i * group_size;
        let end = ((i + 1) * group_size).min(256);
        let sum: i32 = luma_bins[start..end].iter().sum();
        *bar = sum;
        if sum > peak {
            peak = sum;
        }
    }

    let mut r = row()
        .w_full()
        .h(height)
        .p(6.0)
        .gap(2.0)
        .rounded(6.0)
        .bg(theme.bg_input)
        .border(1.0, theme.border_subtle)
        .items_end();

    let inner_h = (height - 12.0).max(10.0);
    for val in sampled {
        let ratio = (val as f32 / peak as f32).clamp(0.05, 1.0);
        let bar_h = (inner_h * ratio).max(2.0);
        r = r.child(
            box_el()
                .flex_1()
                .h(bar_h)
                .rounded(1.5)
                .bg(theme.primary_accent),
        );
    }
    r
}
