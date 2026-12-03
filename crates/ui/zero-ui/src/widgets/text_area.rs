use crate::app::{AppEvent, KeyModifiers};
use crate::clipboard;
use winit::keyboard::KeyCode;
use zero_ui_core::{
    box_el, col, row, spacer, text, A11yRole, ActionId, CursorKind, Element, Rect, ZTheme,
};

const MAX_UNDO_STEPS: usize = 64;

/// Hit-testing geometry for multi-line `TextAreaState` pointer interaction.
#[derive(Debug, Clone, Copy)]
pub struct TextAreaLayout {
    pub left_pad: f32,
    pub top_pad: f32,
    pub line_step: f32,
    pub char_width: f32,
    pub visible_lines: usize,
    pub footer_height: f32,
}

impl Default for TextAreaLayout {
    fn default() -> Self {
        Self {
            left_pad: 8.0,
            top_pad: 8.0,
            line_step: 19.0,
            char_width: 7.0,
            visible_lines: 6,
            footer_height: 20.0,
        }
    }
}

/// Stateful multi-line UTF-8 text editor with line/column navigation, pointer hit-testing, Shift selection, Undo/Redo, wheel scroll, and IME.
#[derive(Debug, Clone, Default)]
pub struct TextAreaState {
    pub value: String,
    pub cursor: usize,
    pub anchor: Option<usize>,
    pub focused: bool,
    pub preedit: String,
    pub scroll_line: usize,
    pub visible_lines: usize,
    undo_stack: Vec<(String, usize)>,
    redo_stack: Vec<(String, usize)>,
}

impl TextAreaState {
    #[inline]
    fn effective_visible_lines(&self) -> usize {
        if self.visible_lines == 0 {
            6
        } else {
            self.visible_lines.max(2)
        }
    }

    pub fn set_focused(&mut self, focused: bool) {
        self.focused = focused;
        if !focused {
            self.preedit.clear();
            self.anchor = None;
        } else {
            self.cursor = self.clamp_boundary(self.cursor);
        }
    }

    pub fn clear(&mut self) {
        if !self.value.is_empty() {
            self.push_undo();
        }
        self.value.clear();
        self.cursor = 0;
        self.anchor = None;
        self.preedit.clear();
        self.scroll_line = 0;
    }

    fn push_undo(&mut self) {
        if self.undo_stack.len() >= MAX_UNDO_STEPS {
            self.undo_stack.remove(0);
        }
        self.undo_stack.push((self.value.clone(), self.cursor));
        self.redo_stack.clear();
    }

    pub fn undo(&mut self) -> bool {
        let Some((prev_val, prev_cur)) = self.undo_stack.pop() else {
            return false;
        };
        self.redo_stack.push((self.value.clone(), self.cursor));
        self.value = prev_val;
        self.cursor = self.clamp_boundary(prev_cur);
        self.anchor = None;
        self.ensure_cursor_visible(self.effective_visible_lines());
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some((next_val, next_cur)) = self.redo_stack.pop() else {
            return false;
        };
        self.undo_stack.push((self.value.clone(), self.cursor));
        self.value = next_val;
        self.cursor = self.clamp_boundary(next_cur);
        self.anchor = None;
        self.ensure_cursor_visible(self.effective_visible_lines());
        true
    }

    #[inline]
    pub fn selected_range(&self) -> Option<(usize, usize)> {
        let a = self.anchor?;
        let c = self.clamp_boundary(self.cursor);
        let a = self.clamp_boundary(a);
        if a == c {
            None
        } else {
            Some((a.min(c), a.max(c)))
        }
    }

    pub fn selected_text(&self) -> Option<&str> {
        let (s, e) = self.selected_range()?;
        Some(&self.value[s..e])
    }

    pub fn insert_str(&mut self, s: &str) {
        self.push_undo();
        self.delete_selection();
        let pos = self.clamp_boundary(self.cursor);
        self.value.insert_str(pos, s);
        self.cursor = pos + s.len();
        self.anchor = None;
        self.ensure_cursor_visible(self.effective_visible_lines());
    }

    /// Maps logical pointer `(x, y)` inside `rect` to the nearest UTF-8 byte boundary.
    pub fn hit_byte_index(&self, x: f32, y: f32, rect: Rect, layout: TextAreaLayout) -> usize {
        let vis = layout.visible_lines.max(2);
        let total_lines = self.line_count();
        let start_line = self.scroll_line.min(total_lines.saturating_sub(vis));
        let vis_row = ((y - (rect.y + layout.top_pad)).max(0.0) / layout.line_step.max(1.0)).floor()
            as usize;
        let target_line = start_line + vis_row;
        if target_line >= total_lines {
            return self.value.len();
        }
        let char_pos = ((x - (rect.x + layout.left_pad)).max(0.0) / layout.char_width.max(1.0))
            .round() as usize;
        let mut offset = 0usize;
        for (line_idx, raw_line) in self.value.split('\n').enumerate() {
            let line_start = offset;
            let line_end = offset + raw_line.len();
            offset = line_end + 1;
            if line_idx == target_line {
                let line_clean = raw_line.strip_suffix('\r').unwrap_or(raw_line);
                return line_clean
                    .char_indices()
                    .nth(char_pos)
                    .map(|(i, _)| line_start + i)
                    .unwrap_or(line_start + line_clean.len());
            }
        }
        self.value.len()
    }

    /// Routes pointer click/drag/double-click for `action` using default layout metrics.
    pub fn handle_event_for_action(
        &mut self,
        action: ActionId,
        event: &AppEvent,
        modifiers: KeyModifiers,
    ) -> bool {
        self.handle_event_for_action_with_layout(action, event, modifiers, TextAreaLayout::default())
    }

    /// Routes pointer click/drag/double-click for `action` with custom layout metrics as well as keyboard/IME events.
    pub fn handle_event_for_action_with_layout(
        &mut self,
        action: ActionId,
        event: &AppEvent,
        modifiers: KeyModifiers,
        layout: TextAreaLayout,
    ) -> bool {
        self.visible_lines = layout.visible_lines.max(2);
        match event {
            AppEvent::PointerDown {
                action: a,
                x,
                y,
                rect,
            } if *a == action => {
                self.set_focused(true);
                if *y < rect.y + (rect.h - layout.footer_height).max(0.0) {
                    let idx = self.hit_byte_index(*x, *y, *rect, layout);
                    self.move_cursor(idx, modifiers.shift);
                    self.ensure_cursor_visible(self.effective_visible_lines());
                }
                false
            }
            AppEvent::PointerDrag {
                action: a,
                x,
                y,
                rect,
                ..
            } if *a == action => {
                if self.focused {
                    let idx = self.hit_byte_index(*x, *y, *rect, layout);
                    self.move_cursor(idx, true);
                    self.ensure_cursor_visible(self.effective_visible_lines());
                }
                false
            }
            AppEvent::DoubleClick {
                action: Some(a),
                ..
            } if *a == action => {
                if self.focused && !self.value.is_empty() {
                    let (s, e) = word_bounds_at(&self.value, self.cursor);
                    self.anchor = Some(s);
                    self.cursor = e;
                    self.ensure_cursor_visible(self.effective_visible_lines());
                }
                false
            }
            _ => self.handle_event(event, modifiers),
        }
    }

    #[inline]
    pub fn line_count(&self) -> usize {
        self.value.bytes().filter(|&b| b == b'\n').count() + 1
    }

    /// Returns 1-based `(line, col)` of the caret in Unicode scalar units.
    pub fn line_col(&self) -> (usize, usize) {
        let cur = self.clamp_boundary(self.cursor);
        let before = &self.value[..cur];
        let line = before.bytes().filter(|&b| b == b'\n').count() + 1;
        let line_start = before.rfind('\n').map(|i| i + 1).unwrap_or(0);
        let col = before[line_start..].chars().count() + 1;
        (line, col)
    }

    pub fn scroll_by(&mut self, delta_lines: isize, visible_lines: usize) {
        let max_scroll = self.line_count().saturating_sub(visible_lines.max(1));
        if delta_lines < 0 {
            self.scroll_line = self
                .scroll_line
                .saturating_add((-delta_lines) as usize)
                .min(max_scroll);
        } else {
            self.scroll_line = self.scroll_line.saturating_sub(delta_lines as usize);
        }
    }

    pub fn ensure_cursor_visible(&mut self, visible_lines: usize) {
        let vis = visible_lines.max(1);
        let (line_1, _) = self.line_col();
        let line = line_1.saturating_sub(1);
        if line < self.scroll_line {
            self.scroll_line = line;
        } else if line >= self.scroll_line + vis {
            self.scroll_line = line + 1 - vis;
        }
    }

    pub fn handle_event(&mut self, event: &AppEvent, modifiers: KeyModifiers) -> bool {
        if !self.focused {
            return false;
        }
        let mut changed = false;
        match event {
            AppEvent::KeyPress(code) => match code {
                KeyCode::Escape => self.set_focused(false),
                KeyCode::Enter => {
                    self.insert_str("\n");
                    changed = true;
                }
                KeyCode::ArrowLeft => {
                    let prev = if modifiers.ctrl {
                        prev_word_boundary(&self.value, self.cursor)
                    } else {
                        prev_char_boundary(&self.value, self.cursor)
                    };
                    self.move_cursor(prev, modifiers.shift);
                }
                KeyCode::ArrowRight => {
                    let next = if modifiers.ctrl {
                        next_word_boundary(&self.value, self.cursor)
                    } else {
                        next_char_boundary(&self.value, self.cursor)
                    };
                    self.move_cursor(next, modifiers.shift);
                }
                KeyCode::ArrowUp => {
                    let up = move_vertical(&self.value, self.cursor, -1);
                    self.move_cursor(up, modifiers.shift);
                }
                KeyCode::ArrowDown => {
                    let down = move_vertical(&self.value, self.cursor, 1);
                    self.move_cursor(down, modifiers.shift);
                }
                KeyCode::Home => {
                    let start = line_start_at(&self.value, self.cursor);
                    self.move_cursor(start, modifiers.shift);
                }
                KeyCode::End => {
                    let end = line_end_at(&self.value, self.cursor);
                    self.move_cursor(end, modifiers.shift);
                }
                KeyCode::Backspace => {
                    if self.selected_range().is_some() {
                        self.push_undo();
                        changed = self.delete_selection();
                    } else {
                        let cur = self.clamp_boundary(self.cursor);
                        if cur > 0 {
                            self.push_undo();
                            let prev = if modifiers.ctrl {
                                prev_word_boundary(&self.value, cur)
                            } else {
                                prev_char_boundary(&self.value, cur)
                            };
                            self.value.replace_range(prev..cur, "");
                            self.cursor = prev;
                            changed = true;
                        }
                    }
                    self.ensure_cursor_visible(self.effective_visible_lines());
                }
                KeyCode::Delete => {
                    if self.selected_range().is_some() {
                        self.push_undo();
                        changed = self.delete_selection();
                    } else {
                        let cur = self.clamp_boundary(self.cursor);
                        if cur < self.value.len() {
                            self.push_undo();
                            let next = if modifiers.ctrl {
                                next_word_boundary(&self.value, cur)
                            } else {
                                next_char_boundary(&self.value, cur)
                            };
                            self.value.replace_range(cur..next, "");
                            self.cursor = cur;
                            changed = true;
                        }
                    }
                    self.ensure_cursor_visible(self.effective_visible_lines());
                }
                KeyCode::KeyA if modifiers.ctrl => {
                    self.anchor = Some(0);
                    self.cursor = self.value.len();
                }
                KeyCode::KeyC if modifiers.ctrl => {
                    if let Some(sel) = self.selected_text() {
                        let _ = clipboard::set_text(sel);
                    }
                }
                KeyCode::KeyX if modifiers.ctrl => {
                    if let Some(sel) = self.selected_text().map(str::to_string) {
                        let _ = clipboard::set_text(&sel);
                        self.push_undo();
                        if self.delete_selection() {
                            changed = true;
                        }
                    }
                }
                KeyCode::KeyV if modifiers.ctrl => {
                    if let Some(clip) = clipboard::get_text() {
                        let normalized = clip.replace("\r\n", "\n").replace('\r', "\n");
                        if !normalized.is_empty() {
                            self.insert_str(&normalized);
                            changed = true;
                        }
                    }
                }
                KeyCode::KeyZ if modifiers.ctrl && modifiers.shift => {
                    changed = self.redo();
                }
                KeyCode::KeyZ if modifiers.ctrl => {
                    changed = self.undo();
                }
                KeyCode::KeyY if modifiers.ctrl => {
                    changed = self.redo();
                }
                _ => {}
            },
            AppEvent::TextInput(s) => {
                self.preedit.clear();
                self.insert_str(s);
                changed = true;
            }
            AppEvent::ImePreedit { text, .. } => {
                self.preedit = text.clone();
            }
            AppEvent::ImeCommit(text) => {
                self.preedit.clear();
                if !text.is_empty() {
                    self.insert_str(text);
                    changed = true;
                }
            }
            AppEvent::MouseWheel { delta_y, .. } => {
                let step = if *delta_y > 0.0 {
                    2
                } else if *delta_y < 0.0 {
                    -2
                } else {
                    0
                };
                if step != 0 {
                    self.scroll_by(step, self.effective_visible_lines());
                }
            }
            _ => {}
        }
        changed
    }

    fn move_cursor(&mut self, next_pos: usize, extend_selection: bool) {
        let cur = self.clamp_boundary(self.cursor);
        if extend_selection {
            if self.anchor.is_none() {
                self.anchor = Some(cur);
            }
        } else {
            self.anchor = None;
        }
        self.cursor = self.clamp_boundary(next_pos);
        self.ensure_cursor_visible(self.effective_visible_lines());
    }

    fn delete_selection(&mut self) -> bool {
        let Some((start, end)) = self.selected_range() else {
            return false;
        };
        self.value.replace_range(start..end, "");
        self.cursor = start;
        self.anchor = None;
        true
    }

    fn clamp_boundary(&self, idx: usize) -> usize {
        clamp_char_boundary(&self.value, idx)
    }
}

fn clamp_char_boundary(s: &str, idx: usize) -> usize {
    let mut p = idx.min(s.len());
    while p > 0 && !s.is_char_boundary(p) {
        p -= 1;
    }
    p
}

fn prev_char_boundary(s: &str, idx: usize) -> usize {
    let p = clamp_char_boundary(s, idx);
    s[..p].char_indices().next_back().map(|(i, _)| i).unwrap_or(0)
}

fn next_char_boundary(s: &str, idx: usize) -> usize {
    let p = clamp_char_boundary(s, idx);
    s[p..].chars().next().map(|c| p + c.len_utf8()).unwrap_or(p)
}

#[inline]
fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn prev_word_boundary(s: &str, idx: usize) -> usize {
    let p = clamp_char_boundary(s, idx);
    let mut iter = s[..p].char_indices().rev().peekable();
    while let Some(&(_, ch)) = iter.peek() {
        if ch.is_whitespace() {
            iter.next();
        } else {
            break;
        }
    }
    let Some(&(first_i, first_ch)) = iter.peek() else {
        return 0;
    };
    let target_word = is_word_char(first_ch);
    let mut out = first_i;
    for (i, ch) in iter {
        if is_word_char(ch) != target_word || ch.is_whitespace() {
            break;
        }
        out = i;
    }
    out
}

fn next_word_boundary(s: &str, idx: usize) -> usize {
    let p = clamp_char_boundary(s, idx);
    let mut iter = s[p..].char_indices().peekable();
    let Some(&(_, first_ch)) = iter.peek() else {
        return s.len();
    };
    if first_ch.is_whitespace() {
        while let Some(&(rel, ch)) = iter.peek() {
            if !ch.is_whitespace() {
                return p + rel;
            }
            iter.next();
        }
        return s.len();
    }
    let target_word = is_word_char(first_ch);
    while let Some(&(rel, ch)) = iter.peek() {
        if ch.is_whitespace() || is_word_char(ch) != target_word {
            while let Some(&(ws_rel, ws_ch)) = iter.peek() {
                if !ws_ch.is_whitespace() {
                    return p + ws_rel;
                }
                iter.next();
            }
            return p + rel;
        }
        iter.next();
    }
    s.len()
}

fn word_bounds_at(s: &str, idx: usize) -> (usize, usize) {
    let p = clamp_char_boundary(s, idx);
    let anchor_ch = s[p..]
        .chars()
        .next()
        .or_else(|| s[..p].chars().next_back());
    let Some(ch0) = anchor_ch else {
        return (p, p);
    };
    if ch0.is_whitespace() {
        let mut start = p;
        for (i, ch) in s[..p].char_indices().rev() {
            if !ch.is_whitespace() {
                start = i + ch.len_utf8();
                break;
            }
            start = 0;
        }
        let mut end = s.len();
        for (rel, ch) in s[p..].char_indices() {
            if !ch.is_whitespace() {
                end = p + rel;
                break;
            }
        }
        return (start, end);
    }
    let target_word = is_word_char(ch0);
    let mut start = 0usize;
    for (i, ch) in s[..p].char_indices().rev() {
        if ch.is_whitespace() || is_word_char(ch) != target_word {
            start = i + ch.len_utf8();
            break;
        }
    }
    let mut end = s.len();
    for (rel, ch) in s[p..].char_indices() {
        if ch.is_whitespace() || is_word_char(ch) != target_word {
            end = p + rel;
            break;
        }
    }
    (start, end)
}

fn line_start_at(s: &str, idx: usize) -> usize {
    let p = clamp_char_boundary(s, idx);
    s[..p].rfind('\n').map(|i| i + 1).unwrap_or(0)
}

fn line_end_at(s: &str, idx: usize) -> usize {
    let p = clamp_char_boundary(s, idx);
    s[p..].find('\n').map(|rel| p + rel).unwrap_or(s.len())
}

fn move_vertical(s: &str, idx: usize, delta: isize) -> usize {
    let p = clamp_char_boundary(s, idx);
    let cur_start = line_start_at(s, p);
    let col_chars = s[cur_start..p].chars().count();

    if delta < 0 {
        if cur_start == 0 {
            return 0;
        }
        let prev_end = cur_start - 1;
        let prev_start = line_start_at(s, prev_end);
        s[prev_start..prev_end]
            .char_indices()
            .nth(col_chars)
            .map(|(i, _)| prev_start + i)
            .unwrap_or(prev_end)
    } else {
        let cur_end = line_end_at(s, p);
        if cur_end >= s.len() {
            return s.len();
        }
        let next_start = cur_end + 1;
        let next_end = line_end_at(s, next_start);
        s[next_start..next_end]
            .char_indices()
            .nth(col_chars)
            .map(|(i, _)| next_start + i)
            .unwrap_or(next_end)
    }
}

/// Multi-line scrollable text editor widget with per-line caret, selection highlight, and line/col footer.
pub fn z_textarea(
    state: &TextAreaState,
    placeholder: &str,
    visible_lines: usize,
    action: ActionId,
    theme: &ZTheme,
) -> Element {
    let vis = visible_lines.max(2);
    let line_h = 18.0;
    let total_lines = state.line_count();
    let max_scroll = total_lines.saturating_sub(vis);
    let start_line = state.scroll_line.min(max_scroll);

    let border = if state.focused {
        theme.primary_accent
    } else {
        theme.border_default
    };

    let mut lines_col = col().flex_1().min_w(0.0).gap(1.0).clip();
    if state.value.is_empty() && state.preedit.is_empty() && !state.focused {
        lines_col = lines_col.child(text(placeholder).font_size(12.5).color(theme.text_muted));
    } else {
        let cur = state.clamp_boundary(state.cursor);
        let sel = state.selected_range();
        let mut offset = 0usize;
        for (line_idx, raw_line) in state.value.split('\n').enumerate() {
            let line_start = offset;
            let line_end = offset + raw_line.len();
            offset = line_end + 1;

            if line_idx < start_line || line_idx >= start_line + vis {
                continue;
            }

            let mut r = row().w_full().h(line_h).items_center().clip();
            if let Some((sel_s, sel_e)) = sel {
                let ov_s = sel_s.max(line_start).min(line_end);
                let ov_e = sel_e.max(line_start).min(line_end);
                if ov_e > ov_s {
                    if ov_s > line_start {
                        r = r.child(
                            text(&raw_line[..(ov_s - line_start)])
                                .font_size(12.5)
                                .color(theme.text_primary),
                        );
                    }
                    r = r.child(
                        box_el().rounded(2.0).bg(theme.selection_bg).child(
                            text(&raw_line[(ov_s - line_start)..(ov_e - line_start)])
                                .font_size(12.5)
                                .color(theme.text_primary),
                        ),
                    );
                    if ov_e < line_end {
                        r = r.child(
                            text(&raw_line[(ov_e - line_start)..])
                                .font_size(12.5)
                                .color(theme.text_primary),
                        );
                    }
                } else {
                    r = r.child(text(raw_line).font_size(12.5).color(theme.text_primary));
                }
            } else if state.focused && cur >= line_start && cur <= line_end {
                let rel_cur = cur - line_start;
                if rel_cur > 0 {
                    r = r.child(
                        text(&raw_line[..rel_cur])
                            .font_size(12.5)
                            .color(theme.text_primary),
                    );
                }
                if !state.preedit.is_empty() {
                    r = r.child(
                        box_el().rounded(2.0).bg(theme.selection_bg).child(
                            text(state.preedit.clone())
                                .font_size(12.5)
                                .color(theme.primary_accent),
                        ),
                    );
                }
                r = r.child(
                    box_el()
                        .w(1.5)
                        .h(14.0)
                        .no_shrink()
                        .bg(theme.primary_accent),
                );
                if rel_cur < raw_line.len() {
                    r = r.child(
                        text(&raw_line[rel_cur..])
                            .font_size(12.5)
                            .color(theme.text_primary),
                    );
                }
            } else {
                r = r.child(text(raw_line).font_size(12.5).color(theme.text_primary));
            }
            lines_col = lines_col.child(r);
        }
    }

    let body_h = vis as f32 * (line_h + 1.0) + 12.0;
    let mut body = row()
        .w_full()
        .h(body_h)
        .p(8.0)
        .gap(6.0)
        .clip()
        .child(lines_col);

    if total_lines > vis {
        let track_h = (body_h - 16.0).max(20.0);
        let thumb_h = (track_h * (vis as f32 / total_lines as f32)).clamp(14.0, track_h);
        let top_pad = if max_scroll > 0 {
            (track_h - thumb_h) * (start_line as f32 / max_scroll as f32)
        } else {
            0.0
        };
        let mut track = col().w(6.0).h(track_h).rounded(3.0).bg(theme.bg_card);
        if top_pad > 0.5 {
            track = track.child(box_el().w(6.0).h(top_pad));
        }
        track = track.child(
            box_el()
                .w(6.0)
                .h(thumb_h)
                .rounded(3.0)
                .bg(theme.border_default),
        );
        body = body.child(track);
    }

    let (cur_line, cur_col) = state.line_col();
    let footer = row()
        .w_full()
        .h(20.0)
        .px(8.0)
        .bg(theme.bg_card)
        .border_top(1.0, theme.border_subtle)
        .items_center()
        .justify_between()
        .child(
            text(format!("{total_lines} lines"))
                .font_size(10.5)
                .mono()
                .color(theme.text_muted),
        )
        .child(spacer())
        .child(
            text(format!("Ln {cur_line}, Col {cur_col}"))
                .font_size(10.5)
                .mono()
                .color(theme.text_muted),
        );

    col()
        .w_full()
        .rounded(6.0)
        .bg(theme.bg_input)
        .border(1.0, border)
        .cursor(CursorKind::Text)
        .a11y_role(A11yRole::TextInput)
        .a11y_label(placeholder)
        .a11y_value(state.value.clone())
        .a11y_focused(state.focused)
        .on_click(action)
        .on_drag(action)
        .clip()
        .child(body)
        .child(footer)
}
