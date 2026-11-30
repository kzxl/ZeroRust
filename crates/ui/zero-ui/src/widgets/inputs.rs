use crate::app::{AppEvent, KeyModifiers};
use crate::clipboard;
use winit::keyboard::KeyCode;
use zero_ui_core::{box_el, col, row, spacer, text, A11yRole, ActionId, Color, Element, ZTheme};

/// Stateful UTF-8 single-line text input with caret navigation, Shift selection, Ctrl+A/C/X/V, and IME preedit.
#[derive(Debug, Clone, Default)]
pub struct TextInputState {
    pub value: String,
    pub cursor: usize,
    pub anchor: Option<usize>,
    pub focused: bool,
    pub preedit: String,
}

impl TextInputState {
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
        self.value.clear();
        self.cursor = 0;
        self.anchor = None;
        self.preedit.clear();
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
        self.delete_selection();
        let pos = self.clamp_boundary(self.cursor);
        self.value.insert_str(pos, s);
        self.cursor = pos + s.len();
        self.anchor = None;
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
                    let prev = prev_char_boundary(&self.value, self.cursor);
                    self.move_cursor(prev, modifiers.shift);
                }
                KeyCode::ArrowRight => {
                    let next = next_char_boundary(&self.value, self.cursor);
                    self.move_cursor(next, modifiers.shift);
                }
                KeyCode::Home => self.move_cursor(0, modifiers.shift),
                KeyCode::End => self.move_cursor(self.value.len(), modifiers.shift),
                KeyCode::Backspace => {
                    if self.delete_selection() {
                        changed = true;
                    } else if self.cursor > 0 {
                        let prev = prev_char_boundary(&self.value, self.cursor);
                        self.value.replace_range(prev..self.cursor, "");
                        self.cursor = prev;
                        changed = true;
                    }
                }
                KeyCode::Delete => {
                    if self.delete_selection() {
                        changed = true;
                    } else if self.cursor < self.value.len() {
                        let next = next_char_boundary(&self.value, self.cursor);
                        self.value.replace_range(self.cursor..next, "");
                        changed = true;
                    }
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
                    if let Some(sel) = self.selected_text() {
                        let _ = clipboard::set_text(sel);
                        if self.delete_selection() {
                            changed = true;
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

pub fn z_text_input_state(
    state: &TextInputState,
    placeholder: &str,
    action: ActionId,
    theme: &ZTheme,
) -> Element {
    let border = if state.focused {
        theme.primary_accent
    } else {
        theme.border_default
    };

    let (display, fg) = if state.value.is_empty() && state.preedit.is_empty() && !state.focused {
        (placeholder.to_string(), theme.text_muted)
    } else if state.focused {
        let cur = state.clamp_boundary(state.cursor);
        let (left, right) = state.value.split_at(cur);
        let rendered = if state.preedit.is_empty() {
            format!("{left}|{right}")
        } else {
            format!("{left}[{}]|{right}", state.preedit)
        };
        (rendered, theme.text_primary)
    } else {
        (state.value.clone(), theme.text_primary)
    };

    let mut box_node = row()
        .h(30.0)
        .px(10.0)
        .rounded(6.0)
        .bg(if state.selected_range().is_some() && state.focused {
            theme.selection_bg
        } else {
            theme.bg_input
        })
        .hover_bg(theme.bg_hover)
        .border(1.0, border)
        .items_center()
        .a11y_role(A11yRole::TextInput)
        .a11y_label(placeholder)
        .a11y_value(state.value.clone())
        .a11y_focused(state.focused)
        .on_click(action)
        .clip()
        .child(text(display).font_size(12.5).color(fg));

    if let Some((a, b)) = state.selected_range() {
        if state.focused && b > a {
            box_node = box_node.child(spacer()).child(
                text(format!("{}sel", state.value[a..b].chars().count()))
                    .font_size(10.5)
                    .mono()
                    .color(theme.primary_accent),
            );
        }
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
    let display = if value.is_empty() && !focused {
        placeholder.to_string()
    } else if focused {
        format!("{value}|")
    } else {
        value.to_string()
    };
    let fg = if value.is_empty() && !focused {
        theme.text_muted
    } else {
        theme.text_primary
    };

    row()
        .h(30.0)
        .px(10.0)
        .rounded(6.0)
        .bg(theme.bg_input)
        .hover_bg(theme.bg_hover)
        .border(1.0, border)
        .items_center()
        .a11y_role(A11yRole::TextInput)
        .a11y_label(placeholder)
        .a11y_value(value)
        .a11y_focused(focused)
        .on_click(action)
        .clip()
        .child(text(display).font_size(12.5).color(fg))
}

pub fn z_checkbox(label: &str, checked: bool, action: ActionId, theme: &ZTheme) -> Element {
    let (box_bg, box_border) = if checked {
        (theme.primary_accent, theme.primary_accent)
    } else {
        (theme.bg_input, theme.border_default)
    };
    let check_glyph = if checked { "v" } else { "" };

    row()
        .h(26.0)
        .gap(8.0)
        .px(4.0)
        .rounded(5.0)
        .hover_bg(theme.bg_hover)
        .items_center()
        .a11y_role(A11yRole::CheckBox)
        .a11y_label(label)
        .a11y_toggled(checked)
        .on_click(action)
        .child(
            box_el()
                .w(16.0)
                .h(16.0)
                .rounded(4.0)
                .bg(box_bg)
                .border(1.0, box_border)
                .items_center()
                .justify_center()
                .child(
                    text(check_glyph)
                        .font_size(11.0)
                        .bold()
                        .mono()
                        .color(Color::hex(0xFFFFFF)),
                ),
        )
        .child(text(label).font_size(12.5).color(theme.text_primary))
}

pub fn z_switch(label: &str, checked: bool, action: ActionId, theme: &ZTheme) -> Element {
    let track_bg = if checked {
        theme.primary_accent
    } else {
        theme.bg_active
    };
    let mut track = row()
        .w(34.0)
        .h(18.0)
        .px(2.0)
        .rounded(9.0)
        .bg(track_bg)
        .items_center();

    let knob = box_el().w(14.0).h(14.0).rounded(7.0).bg(Color::hex(0xFFFFFF));
    if checked {
        track = track.child(spacer()).child(knob);
    } else {
        track = track.child(knob).child(spacer());
    }

    row()
        .h(26.0)
        .gap(8.0)
        .px(4.0)
        .rounded(5.0)
        .hover_bg(theme.bg_hover)
        .items_center()
        .a11y_role(A11yRole::Switch)
        .a11y_label(label)
        .a11y_toggled(checked)
        .on_click(action)
        .child(track)
        .child(text(label).font_size(12.5).color(theme.text_primary))
}

pub fn z_radio_group(
    options: &[(&str, ActionId)],
    selected_index: usize,
    theme: &ZTheme,
) -> Element {
    let mut list = col().gap(4.0);
    for (idx, (label, action)) in options.iter().enumerate() {
        let selected = idx == selected_index;
        let outer_border = if selected {
            theme.primary_accent
        } else {
            theme.border_default
        };
        let mut ring = box_el()
            .w(16.0)
            .h(16.0)
            .rounded(8.0)
            .bg(theme.bg_input)
            .border(1.0, outer_border)
            .items_center()
            .justify_center();
        if selected {
            ring = ring.child(box_el().w(8.0).h(8.0).rounded(4.0).bg(theme.primary_accent));
        }

        list = list.child(
            row()
                .h(24.0)
                .gap(8.0)
                .px(4.0)
                .rounded(5.0)
                .hover_bg(theme.bg_hover)
                .items_center()
                .a11y_role(A11yRole::RadioButton)
                .a11y_label(*label)
                .a11y_selected(selected)
                .on_click(*action)
                .child(ring)
                .child(text(*label).font_size(12.5).color(theme.text_primary)),
        );
    }
    list
}

pub fn z_slider(
    label: &str,
    value: f32,
    min: f32,
    max: f32,
    dec_action: ActionId,
    inc_action: ActionId,
    theme: &ZTheme,
) -> Element {
    let span = (max - min).abs().max(0.0001);
    let ratio = ((value - min) / span).clamp(0.0, 1.0);
    let track_w = 140.0;
    let fill_w = (track_w * ratio).max(4.0);

    col()
        .gap(5.0)
        .a11y_role(A11yRole::Slider)
        .a11y_label(label)
        .a11y_numeric(value as f64)
        .child(
            row()
                .w_full()
                .justify_between()
                .items_center()
                .child(text(label).font_size(12.0).color(theme.text_secondary))
                .child(
                    text(format!("{value:.0}"))
                        .font_size(12.0)
                        .bold()
                        .mono()
                        .color(theme.text_primary),
                ),
        )
        .child(
            row()
                .gap(6.0)
                .items_center()
                .child(
                    box_el()
                        .w(24.0)
                        .h(24.0)
                        .rounded(5.0)
                        .bg(theme.bg_card)
                        .hover_bg(theme.bg_hover)
                        .border(1.0, theme.border_subtle)
                        .items_center()
                        .justify_center()
                        .on_click(dec_action)
                        .child(text("-").font_size(12.0).bold().mono().color(theme.text_primary)),
                )
                .child(
                    row()
                        .w(track_w)
                        .h(8.0)
                        .rounded(4.0)
                        .bg(theme.bg_input)
                        .border(1.0, theme.border_subtle)
                        .clip()
                        .items_center()
                        .child(box_el().w(fill_w).h(8.0).bg(theme.primary_accent)),
                )
                .child(
                    box_el()
                        .w(24.0)
                        .h(24.0)
                        .rounded(5.0)
                        .bg(theme.bg_card)
                        .hover_bg(theme.bg_hover)
                        .border(1.0, theme.border_subtle)
                        .items_center()
                        .justify_center()
                        .on_click(inc_action)
                        .child(text("+").font_size(12.0).bold().mono().color(theme.text_primary)),
                ),
        )
}

pub fn z_select(
    label: &str,
    current: &str,
    expanded: bool,
    toggle_action: ActionId,
    options: &[(&str, ActionId)],
    theme: &ZTheme,
) -> Element {
    let mut wrap = col().gap(4.0);
    if !label.is_empty() {
        wrap = wrap.child(text(label).font_size(11.5).color(theme.text_secondary));
    }

    wrap = wrap.child(
        row()
            .h(30.0)
            .px(10.0)
            .rounded(6.0)
            .bg(theme.bg_input)
            .hover_bg(theme.bg_hover)
            .border(
                1.0,
                if expanded {
                    theme.primary_accent
                } else {
                    theme.border_default
                },
            )
            .justify_between()
            .items_center()
            .a11y_role(A11yRole::ComboBox)
            .a11y_label(if label.is_empty() { current } else { label })
            .a11y_value(current)
            .on_click(toggle_action)
            .child(text(current).font_size(12.5).color(theme.text_primary))
            .child(
                text(if expanded { "^" } else { "v" })
                    .font_size(11.0)
                    .mono()
                    .color(theme.text_muted),
            ),
    );

    if expanded {
        let mut menu = col()
            .p(4.0)
            .gap(2.0)
            .rounded(6.0)
            .bg(theme.bg_card)
            .border(1.0, theme.border_default)
            .z_index(20);

        for (opt, action) in options {
            let selected = *opt == current;
            menu = menu.child(
                row()
                    .h(26.0)
                    .px(8.0)
                    .rounded(4.0)
                    .bg(if selected {
                        theme.selection_bg
                    } else {
                        Color::TRANSPARENT
                    })
                    .hover_bg(theme.bg_hover)
                    .items_center()
                    .a11y_role(A11yRole::ListItem)
                    .a11y_label(*opt)
                    .a11y_selected(selected)
                    .on_click(*action)
                    .child(
                        text(*opt)
                            .font_size(12.0)
                            .when(selected, |t| t.bold().color(theme.primary_accent))
                            .when(!selected, |t| t.color(theme.text_primary)),
                    ),
            );
        }
        wrap = wrap.child(menu);
    }

    wrap
}
