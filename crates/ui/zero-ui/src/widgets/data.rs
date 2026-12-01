use crate::widgets::feedback::{tone_colors, z_status_pill, StatusTone};
use zero_ui_core::{box_el, col, row, spacer, text, ActionId, Color, Element, ZTheme};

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
                .gap(2.0)
                .child(text(title).font_size(12.5).bold().color(theme.text_primary))
                .child(text(subtitle).font_size(11.5).color(theme.text_muted)),
        )
        .child(
            text(right_meta)
                .font_size(11.5)
                .mono()
                .color(theme.text_secondary),
        )
}

pub fn z_table_row(
    cells: &[(&str, Option<f32>, bool)],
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
        r = r.on_click(act);
    }

    for (val, width, mono) in cells {
        let label = text(*val)
            .font_size(12.0)
            .truncate()
            .when(*mono, |t| t.mono())
            .color(if selected {
                theme.primary_accent
            } else {
                theme.text_primary
            });
        let cell = match width {
            Some(w) => box_el().w(*w).clip().items_center().child(label),
            None => box_el().flex_1().clip().items_center().child(label),
        };
        r = r.child(cell);
    }

    r
}

/// Virtualized data grid: materializes only `[scroll_row .. scroll_row + visible_rows]`, keeping DOM node count O(1) even at 100k+ rows.
pub fn z_virtual_table<F>(
    columns: &[TableColumn<'_>],
    total_rows: usize,
    scroll_row: usize,
    visible_rows: usize,
    _row_height: f32,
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

    for col_def in columns {
        let title = text(col_def.title)
            .font_size(11.5)
            .bold()
            .when(col_def.mono, |t| t.mono())
            .color(theme.text_secondary);
        let cell = match col_def.width {
            Some(w) => box_el().w(w).clip().items_center().child(title),
            None => box_el().flex_1().clip().items_center().child(title),
        };
        header = header.child(cell);
    }

    let max_start = total_rows.saturating_sub(visible_rows);
    let start = scroll_row.min(max_start);
    let end = (start + visible_rows).min(total_rows);

    let mut body = col().w_full().flex_1().clip();
    for idx in start..end {
        body = body.child(render_row(idx, idx % 2 == 1));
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
            text(if total_rows == 0 {
                "Rows 0 / 0".to_string()
            } else {
                format!("Showing rows {}..{} of {}", start + 1, end, total_rows)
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
        .child(body)
        .child(footer)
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
