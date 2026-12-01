use crate::app::{AppEvent, KeyModifiers};
use crate::clipboard;
use winit::keyboard::KeyCode;
use zero_ui_core::{box_el, row, text, A11yRole, ActionId, CursorKind, Element, Rect, ZTheme};

const MAX_UNDO_STEPS: usize = 64;

/// Stateful UTF-8 single-line text input with caret navigation, word/Shift selection, Undo/Redo, Ctrl+A/C/X/V, and IME preedit.
#[derive(Debug, Clone, Default)]
pub struct TextInputState {
    pub value: String,
    pub cursor: usize,
    pub anchor: Option<usize>,
    pub focused: bool,
    pub preedit: String,
    pub password: bool,
    pub scroll_chars: usize,
    pub visible_chars: usize,
    undo_stack: Vec<(String, usize)>,
    redo_stack: Vec<(String, usize)>,
}

impl TextInputState {
    #[inline]
    fn effective_visible_chars(&self) -> usize {
        if self.visible_chars == 0 {
            28
        } else {
            self.visible_chars.max(4)
        }
    }

    pub fn ensure_cursor_visible(&mut self, max_visible: usize) {
        let cap = max_visible.max(4);
        let total_chars = self.value.chars().count();
        let cur = self.clamp_boundary(self.cursor);
        let cur_chars = self.value[..cur].chars().count();
        if cur_chars < self.scroll_chars {
            self.scroll_chars = cur_chars;
        } else if cur_chars >= self.scroll_chars + cap {
            self.scroll_chars = cur_chars.saturating_sub(cap - 1);
        }
        let max_scroll = total_chars.saturating_sub(cap.saturating_sub(1));
        if self.scroll_chars > max_scroll {
            self.scroll_chars = max_scroll;
        }
    }

    pub fn set_focused(&mut self, focused: bool) {
        self.focused = focused;
        if !focused {
            self.preedit.clear();
            self.anchor = None;
        } else {
            self.cursor = self.clamp_boundary(self.cursor);
            self.ensure_cursor_visible(self.effective_visible_chars());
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
        self.scroll_chars = 0;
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
        self.ensure_cursor_visible(self.effective_visible_chars());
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
        self.ensure_cursor_visible(self.effective_visible_chars());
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
        self.ensure_cursor_visible(self.effective_visible_chars());
    }

    /// Maps a logical pointer X coordinate inside `rect` to the nearest UTF-8 byte boundary.
    pub fn hit_char_index(&self, x: f32, rect: Rect) -> usize {
        let rel_x = (x - (rect.x + 10.0)).max(0.0);
        let char_pos = self.scroll_chars + (rel_x / 7.0).round() as usize;
        self.value
            .char_indices()
            .nth(char_pos)
            .map(|(i, _)| i)
            .unwrap_or(self.value.len())
    }

    /// Routes pointer click/drag/double-click for `action` as well as keyboard/IME events.
    pub fn handle_event_for_action(
        &mut self,
        action: ActionId,
        event: &AppEvent,
        modifiers: KeyModifiers,
    ) -> bool {
        match event {
            AppEvent::PointerDown {
                action: a,
                x,
                rect,
                ..
            } if *a == action => {
                if rect.w > 24.0 {
                    self.visible_chars = ((rect.w - 20.0) / 7.0).floor().max(4.0) as usize;
                }
                self.set_focused(true);
                let idx = self.hit_char_index(*x, *rect);
                self.move_cursor(idx, modifiers.shift);
                false
            }
            AppEvent::PointerDrag {
                action: a,
                x,
                rect,
                ..
            } if *a == action => {
                if self.focused {
                    if rect.w > 24.0 {
                        self.visible_chars = ((rect.w - 20.0) / 7.0).floor().max(4.0) as usize;
                    }
                    let idx = self.hit_char_index(*x, *rect);
                    self.move_cursor(idx, true);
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
                    self.ensure_cursor_visible(self.effective_visible_chars());
                }
                false
            }
            _ => self.handle_event(event, modifiers),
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
                KeyCode::Home => self.move_cursor(0, modifiers.shift),
                KeyCode::End => self.move_cursor(self.value.len(), modifiers.shift),
                KeyCode::Backspace => {
                    if self.selected_range().is_some() {
                        self.push_undo();
                        changed = self.delete_selection();
                    } else if self.cursor > 0 {
                        self.push_undo();
                        let prev = if modifiers.ctrl {
                            prev_word_boundary(&self.value, self.cursor)
                        } else {
                            prev_char_boundary(&self.value, self.cursor)
                        };
                        self.value.replace_range(prev..self.cursor, "");
                        self.cursor = prev;
                        changed = true;
                    }
                    self.ensure_cursor_visible(self.effective_visible_chars());
                }
                KeyCode::Delete => {
                    if self.selected_range().is_some() {
                        self.push_undo();
                        changed = self.delete_selection();
                    } else if self.cursor < self.value.len() {
                        self.push_undo();
                        let next = if modifiers.ctrl {
                            next_word_boundary(&self.value, self.cursor)
                        } else {
                            next_char_boundary(&self.value, self.cursor)
                        };
                        self.value.replace_range(self.cursor..next, "");
                        changed = true;
                    }
                    self.ensure_cursor_visible(self.effective_visible_chars());
                }
                KeyCode::KeyA if modifiers.ctrl => {
                    self.anchor = Some(0);
                    self.cursor = self.value.len();
                    self.ensure_cursor_visible(self.effective_visible_chars());
                }
                KeyCode::KeyC if modifiers.ctrl => {
                    if !self.password {
                        if let Some(sel) = self.selected_text() {
                            let _ = clipboard::set_text(sel);
                        }
                    }
                }
                KeyCode::KeyX if modifiers.ctrl => {
                    if !self.password {
                        if let Some(sel) = self.selected_text().map(str::to_string) {
                            let _ = clipboard::set_text(&sel);
                            self.push_undo();
                            if self.delete_selection() {
                                changed = true;
                            }
                            self.ensure_cursor_visible(self.effective_visible_chars());
                        }
                    }
                }
                KeyCode::KeyV if modifiers.ctrl => {
                    if let Some(clip) = clipboard::get_text() {
                        let sanitized: String =
                            clip.chars().filter(|c| *c != '\r' && *c != '\n').collect();
                        if !sanitized.is_empty() {
                            self.insert_str(&sanitized);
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
        self.ensure_cursor_visible(self.effective_visible_chars());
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
        let mut p = idx.min(self.value.len());
        while p > 0 && !self.value.is_char_boundary(p) {
            p -= 1;
        }
        p
    }
}

fn prev_char_boundary(s: &str, idx: usize) -> usize {
    let mut p = idx.min(s.len());
    while p > 0 && !s.is_char_boundary(p) {
        p -= 1;
    }
    s[..p].char_indices().next_back().map(|(i, _)| i).unwrap_or(0)
}

fn next_char_boundary(s: &str, idx: usize) -> usize {
    let mut p = idx.min(s.len());
    while p < s.len() && !s.is_char_boundary(p) {
        p += 1;
    }
    s[p..].chars().next().map(|c| p + c.len_utf8()).unwrap_or(p)
}

fn prev_word_boundary(s: &str, idx: usize) -> usize {
    let mut p = idx.min(s.len());
    while p > 0 && !s.is_char_boundary(p) {
        p -= 1;
    }
    let mut iter = s[..p].char_indices().rev().peekable();
    while let Some(&(_, ch)) = iter.peek() {
        if ch.is_whitespace() {
            iter.next();
        } else {
            break;
        }
    }
    let mut out = 0usize;
    for (i, ch) in iter {
        if ch.is_whitespace() {
            break;
        }
        out = i;
    }
    out
}

fn next_word_boundary(s: &str, idx: usize) -> usize {
    let mut p = idx.min(s.len());
    while p < s.len() && !s.is_char_boundary(p) {
        p += 1;
    }
    let mut seen_non_ws = false;
    for (rel, ch) in s[p..].char_indices() {
        if ch.is_whitespace() {
            if seen_non_ws {
                return p + rel;
            }
        } else {
            seen_non_ws = true;
        }
    }
    s.len()
}

fn word_bounds_at(s: &str, idx: usize) -> (usize, usize) {
    let mut p = idx.min(s.len());
    while p > 0 && !s.is_char_boundary(p) {
        p -= 1;
    }
    let is_word = |c: char| !c.is_whitespace();
    let mut start = 0usize;
    for (i, ch) in s[..p].char_indices().rev() {
        if !is_word(ch) {
            start = i + ch.len_utf8();
            break;
        }
    }
    let mut end = s.len();
    for (rel, ch) in s[p..].char_indices() {
        if !is_word(ch) {
            end = p + rel;
            break;
        }
    }
    (start, end)
}

#[inline]
fn slice_display(value: &str, password: bool, start_b: usize, end_b: usize) -> String {
    if !password {
        value[start_b..end_b].to_string()
    } else {
        "•".repeat(value[start_b..end_b].chars().count())
    }
}

/// Deep visual style tokens for `z_text_input_styled`.
#[derive(Debug, Clone, Copy)]
pub struct InputStyle {
    pub height: f32,
    pub px: f32,
    pub gap: f32,
    pub corner_radius: f32,
    pub font_size: f32,
    pub bg: zero_ui_core::Color,
    pub hover_bg: Option<zero_ui_core::Color>,
    pub border_width: f32,
    pub border_color: zero_ui_core::Color,
    pub hover_border_color: Option<zero_ui_core::Color>,
    pub focus_border_color: zero_ui_core::Color,
    pub focus_ring_color: Option<zero_ui_core::Color>,
    pub text_color: zero_ui_core::Color,
    pub placeholder_color: zero_ui_core::Color,
    pub selection_bg: zero_ui_core::Color,
    pub caret_color: zero_ui_core::Color,
}

impl InputStyle {
    pub const fn standard(theme: &ZTheme) -> Self {
        Self {
            height: theme.control_height + 2.0,
            px: 10.0,
            gap: 6.0,
            corner_radius: theme.radius_md,
            font_size: theme.font_size_md,
            bg: theme.bg_input,
            hover_bg: Some(theme.bg_hover),
            border_width: 1.0,
            border_color: theme.border_default,
            hover_border_color: Some(theme.primary_accent),
            focus_border_color: theme.primary_accent,
            focus_ring_color: Some(theme.focus_ring),
            text_color: theme.text_primary,
            placeholder_color: theme.text_muted,
            selection_bg: theme.selection_bg,
            caret_color: theme.primary_accent,
        }
    }
}

pub fn z_text_input_state(
    state: &TextInputState,
    placeholder: &str,
    action: ActionId,
    theme: &ZTheme,
) -> Element {
    let style = InputStyle::standard(theme);
    z_text_input_styled(state, placeholder, action, None, None, &style, theme)
}

/// Fully customizable single-line `TextInput` with `leading`/`trailing` widget slots and custom `InputStyle`.
pub fn z_text_input_styled(
    state: &TextInputState,
    placeholder: &str,
    action: ActionId,
    leading: Option<Element>,
    trailing: Option<Element>,
    style: &InputStyle,
    _theme: &ZTheme,
) -> Element {
    let border = if state.focused {
        style.focus_border_color
    } else {
        style.border_color
    };

    let mut box_node = row()
        .h(style.height)
        .px(style.px)
        .gap(style.gap)
        .rounded(style.corner_radius)
        .bg(style.bg)
        .border(style.border_width, border)
        .items_center()
        .cursor(CursorKind::Text)
        .a11y_role(A11yRole::TextInput)
        .a11y_label(placeholder)
        .a11y_value(if state.password {
            "•".repeat(state.value.chars().count())
        } else {
            state.value.clone()
        })
        .a11y_focused(state.focused)
        .on_click(action)
        .on_drag(action)
        .clip();

    if let Some(hb) = style.hover_bg {
        box_node = box_node.hover_bg(hb);
    }
    if let Some(hbc) = style.hover_border_color {
        box_node = box_node.hover_border(hbc);
    }
    if let Some(frc) = style.focus_ring_color {
        box_node = box_node.focus_ring(frc);
    }

    if let Some(lead) = leading {
        box_node = box_node.child(lead);
    }

    let mut inner = row().flex_1().min_w(0.0).h_full().items_center().clip();
    let caret_h = (style.font_size + 2.5).clamp(12.0, style.height - 4.0);

    if state.value.is_empty() && state.preedit.is_empty() && !state.focused {
        inner = inner.child(
            text(placeholder)
                .font_size(style.font_size)
                .color(style.placeholder_color),
        );
    } else if !state.focused {
        let scroll_b = state
            .value
            .char_indices()
            .nth(state.scroll_chars)
            .map(|(i, _)| i)
            .unwrap_or(state.value.len());
        let disp = slice_display(&state.value, state.password, scroll_b, state.value.len());
        inner = inner.child(
            text(disp)
                .font_size(style.font_size)
                .color(style.text_color),
        );
    } else {
        let scroll_b = state
            .value
            .char_indices()
            .nth(state.scroll_chars)
            .map(|(i, _)| i)
            .unwrap_or(state.value.len());
        let cur = state.clamp_boundary(state.cursor);
        if let Some((sel_s, sel_e)) = state.selected_range() {
            let vis_sel_s = sel_s.max(scroll_b);
            let vis_sel_e = sel_e.max(scroll_b);
            if vis_sel_s > scroll_b {
                let pre = slice_display(&state.value, state.password, scroll_b, vis_sel_s);
                inner = inner.child(
                    text(pre)
                        .font_size(style.font_size)
                        .color(style.text_color),
                );
            }
            if cur >= scroll_b && cur == sel_s {
                inner = inner.child(
                    box_el()
                        .w(1.5)
                        .h(caret_h)
                        .no_shrink()
                        .bg(style.caret_color),
                );
            }
            if vis_sel_e > vis_sel_s {
                let sel_txt = slice_display(&state.value, state.password, vis_sel_s, vis_sel_e);
                inner = inner.child(
                    box_el()
                        .rounded(2.0)
                        .bg(style.selection_bg)
                        .child(
                            text(sel_txt)
                                .font_size(style.font_size)
                                .color(style.text_color),
                        ),
                );
            }
            if cur >= scroll_b && cur == sel_e {
                inner = inner.child(
                    box_el()
                        .w(1.5)
                        .h(caret_h)
                        .no_shrink()
                        .bg(style.caret_color),
                );
            }
            if vis_sel_e < state.value.len() {
                let post = slice_display(&state.value, state.password, vis_sel_e, state.value.len());
                inner = inner.child(
                    text(post)
                        .font_size(style.font_size)
                        .color(style.text_color),
                );
            }
        } else {
            if cur > scroll_b {
                let left = slice_display(&state.value, state.password, scroll_b, cur);
                inner = inner.child(
                    text(left)
                        .font_size(style.font_size)
                        .color(style.text_color),
                );
            }
            if !state.preedit.is_empty() {
                inner = inner.child(
                    box_el()
                        .rounded(2.0)
                        .bg(style.selection_bg)
                        .child(
                            text(state.preedit.clone())
                                .font_size(style.font_size)
                                .color(style.caret_color),
                        ),
                );
            }
            inner = inner.child(
                box_el()
                    .w(1.5)
                    .h(caret_h)
                    .no_shrink()
                    .bg(style.caret_color),
            );
            let right_start = cur.max(scroll_b);
            if right_start < state.value.len() {
                let right =
                    slice_display(&state.value, state.password, right_start, state.value.len());
                inner = inner.child(
                    text(right)
                        .font_size(style.font_size)
                        .color(style.text_color),
                );
            }
        }
    }

    box_node = box_node.child(inner);
    if let Some(trail) = trailing {
        box_node = box_node.child(trail);
    }
    box_node
}

pub fn z_text_input(
    value: &str,
    placeholder: &str,
    focused: bool,
    action: ActionId,
    theme: &ZTheme,
) -> Element {
    let border = if focused {
        theme.primary_accent
    } else {
        theme.border_default
    };
    let mut node = row()
        .h(30.0)
        .px(10.0)
        .rounded(6.0)
        .bg(theme.bg_input)
        .hover_bg(theme.bg_hover)
        .border(1.0, border)
        .items_center()
        .cursor(CursorKind::Text)
        .a11y_role(A11yRole::TextInput)
        .a11y_label(placeholder)
        .a11y_value(value)
        .a11y_focused(focused)
        .on_click(action)
        .on_drag(action)
        .clip();

    if value.is_empty() && !focused {
        node = node.child(text(placeholder).font_size(12.5).color(theme.text_muted));
    } else {
        if !value.is_empty() {
            node = node.child(text(value).font_size(12.5).color(theme.text_primary));
        }
        if focused {
            node = node.child(
                box_el()
                    .w(1.5)
                    .h(15.0)
                    .no_shrink()
                    .bg(theme.primary_accent),
            );
        }
    }
    node
}
