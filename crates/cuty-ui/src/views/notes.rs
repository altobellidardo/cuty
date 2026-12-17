use std::time::Duration;

use cuty_core::{Note, SizePreset, TextArea, input::TextInput};
use cuty_platform::{
    copy_to_clipboard, delete_note_file, load_notes, new_note_id, now_epoch_secs,
    read_from_clipboard, save_note,
};
use gpui::prelude::FluentBuilder;
use gpui::*;

use crate::components::{
    back_chevron, caret, ease_out_cubic, keycap, render_windowed_text_input, subview_footer_bar,
    subview_header_bar, subview_shell,
};
use crate::theme::*;
use crate::views::quicklinks::apply_text_input_key;
use crate::{CutyLauncher, ViewMode};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum NotesFocus {
    #[default]
    List,
    Title,
    Body,
}

impl NotesFocus {
    fn next(self) -> Self {
        match self {
            Self::List => Self::Title,
            Self::Title => Self::Body,
            Self::Body => Self::List,
        }
    }

    fn prev(self) -> Self {
        match self {
            Self::List => Self::Body,
            Self::Title => Self::List,
            Self::Body => Self::Title,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub(crate) struct NotesState {
    pub notes: Vec<Note>,
    pub filter: TextInput,
    pub selected_id: Option<String>,
    pub list_scroll: usize,
    pub title_input: TextInput,
    pub body_input: TextArea,
    pub body_scroll_line: usize,
    pub cached_visual_lines: Vec<(usize, usize)>,
    pub cached_visual_cols: usize,
    pub focus: NotesFocus,
    pub confirm_delete_id: Option<String>,
    pub status_message: Option<String>,
    pub status_revision: usize,
}

impl NotesState {
    fn set_status(&mut self, msg: impl Into<String>) {
        self.status_revision = self.status_revision.wrapping_add(1);
        self.status_message = Some(msg.into());
    }

    fn sort_notes(&mut self) {
        self.notes.sort_unstable_by(|a, b| {
            b.pinned
                .cmp(&a.pinned)
                .then_with(|| b.updated_at.cmp(&a.updated_at))
                .then_with(|| b.id.cmp(&a.id))
        });
    }

    fn filtered_indices(&self) -> Vec<usize> {
        let query = self.filter.text().trim().to_ascii_lowercase();
        if query.is_empty() {
            return (0..self.notes.len()).collect();
        }
        self.notes
            .iter()
            .enumerate()
            .filter(|(_, n)| {
                n.title.to_ascii_lowercase().contains(&query)
                    || n.body.to_ascii_lowercase().contains(&query)
            })
            .map(|(idx, _)| idx)
            .collect()
    }

    fn load_selected_into_editors(&mut self) {
        self.cached_visual_lines.clear();
        self.cached_visual_cols = 0;
        if let Some(id) = self.selected_id.as_deref()
            && let Some(note) = self.notes.iter().find(|n| n.id == id)
        {
            self.title_input.set_text(note.title.clone());
            self.body_input.set_text(note.body.clone());
            self.body_scroll_line = 0;
            return;
        }
        self.title_input.clear();
        self.body_input.clear();
        self.body_scroll_line = 0;
    }

    fn ensure_selection(&mut self, visible_list_rows: usize) {
        let filtered = self.filtered_indices();
        if filtered.is_empty() {
            self.selected_id = None;
            self.list_scroll = 0;
            self.load_selected_into_editors();
            return;
        }

        let pos = self
            .selected_id
            .as_deref()
            .and_then(|id| filtered.iter().position(|&idx| self.notes[idx].id == id));

        let active_pos = match pos {
            Some(p) => p,
            None => {
                self.selected_id = Some(self.notes[filtered[0]].id.clone());
                self.load_selected_into_editors();
                0
            }
        };

        if active_pos < self.list_scroll {
            self.list_scroll = active_pos;
        } else if active_pos >= self.list_scroll + visible_list_rows {
            self.list_scroll = active_pos + 1 - visible_list_rows;
        }
    }

    fn refresh_visual_lines(&mut self, max_cols: usize) {
        self.cached_visual_lines = build_visual_lines(&self.body_input, max_cols);
        self.cached_visual_cols = max_cols;
    }

    fn sync_body_scroll(&mut self, max_visible_lines: usize, max_cols: usize) {
        if self.cached_visual_cols != max_cols || self.cached_visual_lines.is_empty() {
            self.refresh_visual_lines(max_cols);
        }
        let line = cursor_visual_line(&self.cached_visual_lines, self.body_input.cursor());
        let max_lines = max_visible_lines.max(1);
        if line < self.body_scroll_line {
            self.body_scroll_line = line;
        } else if line >= self.body_scroll_line + max_lines {
            self.body_scroll_line = line + 1 - max_lines;
        }
    }

    /// Removes any untouched empty draft notes from memory so users never accumulate blank files.
    fn prune_empty_drafts(&mut self, keep_id: Option<&str>) {
        self.notes.retain(|n| {
            let is_kept = keep_id.is_some_and(|k| k == n.id);
            is_kept || !n.title.trim().is_empty() || !n.body.trim().is_empty() || n.pinned
        });
    }
}

impl CutyLauncher {
    fn notes_visible_list_rows(&self) -> usize {
        match self.config.size {
            SizePreset::Compact => 5,
            SizePreset::Standard => 6,
            SizePreset::Large => 8,
        }
    }

    fn notes_visible_body_lines(&self) -> usize {
        match self.config.size {
            SizePreset::Compact => 9,
            SizePreset::Standard => 11,
            SizePreset::Large => 15,
        }
    }

    fn notes_body_max_cols(&self) -> usize {
        match self.config.size {
            SizePreset::Compact => 50,
            SizePreset::Standard => 56,
            SizePreset::Large => 66,
        }
    }

    pub(crate) fn open_notes_view(&mut self, cx: &mut Context<Self>) {
        self.notes_state = NotesState {
            notes: load_notes(),
            focus: NotesFocus::Body,
            ..Default::default()
        };
        let rows = self.notes_visible_list_rows();
        self.notes_state.ensure_selection(rows);
        if self.notes_state.selected_id.is_none() {
            let id = new_note_id();
            self.notes_state.notes.push(Note {
                id: id.clone(),
                title: String::new(),
                body: String::new(),
                pinned: false,
                updated_at: now_epoch_secs(),
            });
            self.notes_state.selected_id = Some(id);
            self.notes_state.load_selected_into_editors();
            self.notes_state.ensure_selection(rows);
        }
        let visible_lines = self.notes_visible_body_lines();
        let max_cols = self.notes_body_max_cols();
        self.notes_state.sync_body_scroll(visible_lines, max_cols);
        self.action_menu_open = false;
        self.action_menu_index = 0;
        self.action_menu_confirm_delete = false;
        self.pending_query_link = None;
        self.error_message = None;
        self.cursor_visible = true;
        self.start_blink_task(cx);
        self.transition_to_subview(ViewMode::Notes, cx);
    }

    pub(crate) fn create_quick_note_and_hide(&mut self, text: String, cx: &mut Context<Self>) {
        let note = Note {
            id: new_note_id(),
            title: String::new(),
            body: text,
            pinned: false,
            updated_at: now_epoch_secs(),
        };
        save_note(&note);
        self.hide(cx);
    }

    fn create_new_note_in_view(&mut self, cx: &mut Context<Self>) {
        // Reuse an existing empty draft instead of spawning duplicate blank notes.
        if let Some(existing_empty) = self
            .notes_state
            .notes
            .iter()
            .find(|n| n.title.trim().is_empty() && n.body.trim().is_empty() && !n.pinned)
            .map(|n| n.id.clone())
        {
            self.notes_state.filter.clear();
            self.select_note_by_id(existing_empty, NotesFocus::Body, cx);
            return;
        }

        let mut id = new_note_id();
        let mut suffix = 1usize;
        while self.notes_state.notes.iter().any(|n| n.id == id) {
            id = format!("{}-{suffix}", new_note_id());
            suffix += 1;
        }
        let note = Note {
            id: id.clone(),
            title: String::new(),
            body: String::new(),
            pinned: false,
            updated_at: now_epoch_secs(),
        };
        // Keep new empty draft in memory until the user types; avoids leaving 0-byte `.md` files.
        self.notes_state.notes.insert(0, note);
        self.notes_state.sort_notes();
        self.notes_state.filter.clear();
        self.notes_state.selected_id = Some(id);
        self.notes_state.confirm_delete_id = None;
        self.notes_state.load_selected_into_editors();
        self.notes_state.focus = NotesFocus::Body;
        self.notes_state.set_status("New draft");
        let rows = self.notes_visible_list_rows();
        self.notes_state.ensure_selection(rows);
        self.cursor_visible = true;
        cx.notify();
    }

    fn persist_active_note_edits(&mut self) {
        let Some(id) = self.notes_state.selected_id.clone() else {
            return;
        };
        let new_title = self.notes_state.title_input.text().to_owned();
        let new_body = self.notes_state.body_input.text().to_owned();
        let now = now_epoch_secs();

        if let Some(note) = self.notes_state.notes.iter_mut().find(|n| n.id == id) {
            note.title = new_title;
            note.body = new_body;
            note.updated_at = now;
            save_note(note);
        }
        self.notes_state.sort_notes();
        let rows = self.notes_visible_list_rows();
        self.notes_state.ensure_selection(rows);
        self.notes_state.set_status("Saved");
    }

    fn toggle_pin_selected_note(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.notes_state.selected_id.clone() else {
            return;
        };
        let mut pinned_now = false;
        if let Some(note) = self.notes_state.notes.iter_mut().find(|n| n.id == id) {
            note.pinned = !note.pinned;
            pinned_now = note.pinned;
            save_note(note);
        }
        self.notes_state.sort_notes();
        let rows = self.notes_visible_list_rows();
        self.notes_state.ensure_selection(rows);
        self.notes_state.set_status(if pinned_now {
            "Pinned note"
        } else {
            "Unpinned note"
        });
        cx.notify();
    }

    fn copy_selected_note(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.notes_state.selected_id.as_deref() else {
            return;
        };
        let Some(note) = self.notes_state.notes.iter().find(|n| n.id == id) else {
            return;
        };
        let text = note.clipboard_text();
        if text.is_empty() {
            self.notes_state.set_status("Note is empty");
        } else {
            match copy_to_clipboard(&text) {
                Ok(()) => self.notes_state.set_status("Copied note"),
                Err(err) => self.error_message = Some(err),
            }
        }
        cx.notify();
    }

    fn trigger_delete_selected_note(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.notes_state.selected_id.clone() else {
            return;
        };
        if self.notes_state.confirm_delete_id.as_deref() == Some(id.as_str()) {
            self.notes_state.confirm_delete_id = None;
            delete_note_file(&id);
            self.notes_state.notes.retain(|n| n.id != id);
            self.notes_state.selected_id = None;
            let rows = self.notes_visible_list_rows();
            self.notes_state.ensure_selection(rows);
            self.notes_state.set_status("Deleted note");
        } else {
            self.notes_state.confirm_delete_id = Some(id);
        }
        cx.notify();
    }

    fn select_note_by_id(&mut self, id: String, focus: NotesFocus, cx: &mut Context<Self>) {
        let changed = self.notes_state.selected_id.as_deref() != Some(id.as_str());
        if changed {
            self.notes_state.prune_empty_drafts(Some(&id));
        }
        self.notes_state.selected_id = Some(id);
        self.notes_state.confirm_delete_id = None;
        self.notes_state.focus = focus;
        if changed {
            self.notes_state.load_selected_into_editors();
        }
        let rows = self.notes_visible_list_rows();
        self.notes_state.ensure_selection(rows);
        self.cursor_visible = true;
        cx.notify();
    }

    pub(crate) fn handle_notes_key_down(
        &mut self,
        key: &str,
        mods: Modifiers,
        key_char: &Option<String>,
        cx: &mut Context<Self>,
    ) {
        self.notes_state.status_message = None;

        if mods.control && !mods.alt && !mods.platform {
            match key.to_ascii_lowercase().as_str() {
                "n" => {
                    self.create_new_note_in_view(cx);
                    return;
                }
                "p" => {
                    self.toggle_pin_selected_note(cx);
                    return;
                }
                "d" => {
                    self.trigger_delete_selected_note(cx);
                    return;
                }
                "c" if mods.shift => {
                    self.copy_selected_note(cx);
                    return;
                }
                _ => {}
            }
        }

        if key == "tab" && !mods.control && !mods.alt && !mods.platform {
            self.notes_state.confirm_delete_id = None;
            if self.notes_state.selected_id.is_some() {
                self.notes_state.focus = if mods.shift {
                    self.notes_state.focus.prev()
                } else {
                    self.notes_state.focus.next()
                };
            }
            cx.notify();
            return;
        }

        if key == "escape" {
            if self.notes_state.confirm_delete_id.is_some() {
                self.notes_state.confirm_delete_id = None;
                cx.notify();
                return;
            }
            if self.notes_state.focus != NotesFocus::List {
                self.notes_state.focus = NotesFocus::List;
                cx.notify();
                return;
            }
            if !self.notes_state.filter.is_empty() {
                self.notes_state.filter.clear();
                let rows = self.notes_visible_list_rows();
                self.notes_state.ensure_selection(rows);
                cx.notify();
                return;
            }
            self.view_mode = ViewMode::Launcher;
            self.input.clear();
            self.recompute_matches();
            self.start_blink_task(cx);
            cx.notify();
            return;
        }

        match self.notes_state.focus {
            NotesFocus::List => {
                let filtered = self.notes_state.filtered_indices();
                match key {
                    "up" => {
                        self.notes_state.confirm_delete_id = None;
                        if let Some(pos) = self.notes_state.selected_id.as_deref().and_then(|id| {
                            filtered
                                .iter()
                                .position(|&idx| self.notes_state.notes[idx].id == id)
                        }) && pos > 0
                        {
                            let new_id = self.notes_state.notes[filtered[pos - 1]].id.clone();
                            self.select_note_by_id(new_id, NotesFocus::List, cx);
                            return;
                        }
                    }
                    "down" => {
                        self.notes_state.confirm_delete_id = None;
                        if let Some(pos) = self.notes_state.selected_id.as_deref().and_then(|id| {
                            filtered
                                .iter()
                                .position(|&idx| self.notes_state.notes[idx].id == id)
                        }) && pos + 1 < filtered.len()
                        {
                            let new_id = self.notes_state.notes[filtered[pos + 1]].id.clone();
                            self.select_note_by_id(new_id, NotesFocus::List, cx);
                            return;
                        }
                    }
                    "enter" | "return" => {
                        if self.notes_state.confirm_delete_id.is_some() {
                            self.trigger_delete_selected_note(cx);
                            return;
                        }
                        if self.notes_state.selected_id.is_some() {
                            self.notes_state.focus = NotesFocus::Body;
                            cx.notify();
                        } else {
                            self.create_new_note_in_view(cx);
                        }
                        return;
                    }
                    "delete" if self.notes_state.filter.is_empty() => {
                        self.trigger_delete_selected_note(cx);
                        return;
                    }
                    "backspace"
                        if self.notes_state.filter.is_empty()
                            && !mods.control
                            && !mods.alt
                            && !mods.platform =>
                    {
                        self.notes_state.confirm_delete_id = None;
                        self.view_mode = ViewMode::Launcher;
                        self.input.clear();
                        self.recompute_matches();
                        self.start_blink_task(cx);
                        cx.notify();
                        return;
                    }
                    _ => {
                        if apply_text_input_key(&mut self.notes_state.filter, key, mods, key_char) {
                            self.notes_state.confirm_delete_id = None;
                            let rows = self.notes_visible_list_rows();
                            self.notes_state.ensure_selection(rows);
                        }
                    }
                }
            }
            NotesFocus::Title => {
                if self.notes_state.selected_id.is_none() {
                    self.create_new_note_in_view(cx);
                    return;
                }
                if matches!(key, "enter" | "return" | "down") {
                    self.notes_state.focus = NotesFocus::Body;
                    cx.notify();
                    return;
                }
                if apply_text_input_key(&mut self.notes_state.title_input, key, mods, key_char) {
                    self.persist_active_note_edits();
                }
            }
            NotesFocus::Body => {
                if self.notes_state.selected_id.is_none() {
                    self.create_new_note_in_view(cx);
                    return;
                }
                let edited = apply_text_area_key(
                    &mut self.notes_state.body_input,
                    key,
                    mods,
                    key_char,
                );
                let visible_lines = self.notes_visible_body_lines();
                let max_cols = self.notes_body_max_cols();
                if edited {
                    self.notes_state.refresh_visual_lines(max_cols);
                    self.persist_active_note_edits();
                }
                self.notes_state.sync_body_scroll(visible_lines, max_cols);
            }
        }

        cx.notify();
    }

    pub(crate) fn render_notes_view(&self, cx: &mut Context<Self>) -> Div {
        let p = self.palette();
        let body_h = list_height(self.config.size);
        let sidebar_w = match self.config.size {
            SizePreset::Compact => 194.0,
            SizePreset::Standard => 214.0,
            SizePreset::Large => 232.0,
        };
        let visible_list_rows = self.notes_visible_list_rows();
        let visible_body_lines = self.notes_visible_body_lines();
        let filtered = self.notes_state.filtered_indices();
        let selected_id = self.notes_state.selected_id.as_deref();
        let list_focused = self.notes_state.focus == NotesFocus::List;
        let title_focused = self.notes_state.focus == NotesFocus::Title;
        let body_focused = self.notes_state.focus == NotesFocus::Body;

        let filter_display = render_windowed_text_input(
            &self.notes_state.filter,
            "Filter notes...",
            list_focused,
            self.cursor_visible,
            26,
            true,
            p,
        );

        let list_rows_el: AnyElement = if filtered.is_empty() {
            div()
                .flex()
                .flex_1()
                .items_center()
                .justify_center()
                .px_2()
                .text_center()
                .text_xs()
                .text_color(rgb(0xa1a1aa))
                .child(if self.notes_state.notes.is_empty() {
                    "No notes yet\nCtrl+N to create"
                } else {
                    "No matching notes\nEsc to clear filter"
                })
                .into_any_element()
        } else {
            let max_scroll = filtered.len().saturating_sub(visible_list_rows);
            let scroll = self.notes_state.list_scroll.min(max_scroll);
            let rows: Vec<_> = filtered
                .iter()
                .skip(scroll)
                .take(visible_list_rows)
                .enumerate()
                .map(|(row_idx, &note_idx)| {
                    let note = &self.notes_state.notes[note_idx];
                    let is_selected = selected_id == Some(note.id.as_str());
                    let is_confirming =
                        self.notes_state.confirm_delete_id.as_deref() == Some(note.id.as_str());
                    let note_id = note.id.clone();
                    let title = note.display_title();
                    let preview = note.preview_line();

                    div()
                        .id(("note-list-row", row_idx))
                        .cursor_pointer()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.select_note_by_id(note_id.clone(), NotesFocus::Body, cx);
                        }))
                        .flex()
                        .flex_shrink_0()
                        .items_center()
                        .gap_2()
                        .h(px(44.0))
                        .px_2()
                        .rounded_lg()
                        .border_1()
                        .border_color(if is_confirming {
                            rgb(p.danger)
                        } else if is_selected {
                            rgb(p.active_row_border)
                        } else {
                            rgba(0x00000000)
                        })
                        .bg(if is_confirming {
                            rgba(0xdc262655)
                        } else if is_selected {
                            rgb(p.active_row_bg)
                        } else {
                            rgba(0x00000000)
                        })
                        .hover(move |s| {
                            if is_selected || is_confirming {
                                s
                            } else {
                                s.bg(rgba(p.hover_overlay))
                            }
                        })
                        .child(
                            div()
                                .flex_shrink_0()
                                .w(px(3.0))
                                .h(px(18.0))
                                .rounded_full()
                                .bg(if is_confirming {
                                    rgb(p.danger)
                                } else if is_selected {
                                    rgb(p.accent)
                                } else {
                                    rgba(0x00000000)
                                }),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .flex_1()
                                .min_w_0()
                                .overflow_hidden()
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_1()
                                        .min_w_0()
                                        .overflow_hidden()
                                        .children(note.pinned.then(|| {
                                            div()
                                                .flex_shrink_0()
                                                .text_xs()
                                                .text_color(rgb(p.accent))
                                                .child("★")
                                        }))
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w_0()
                                                .overflow_hidden()
                                                .text_xs()
                                                .font_weight(if is_selected {
                                                    FontWeight::SEMIBOLD
                                                } else {
                                                    FontWeight::MEDIUM
                                                })
                                                .text_color(if is_confirming {
                                                    rgb(0xffffff)
                                                } else {
                                                    rgb(p.text_primary)
                                                })
                                                .child(title),
                                        ),
                                )
                                .children((!preview.is_empty()).then(|| {
                                    div()
                                        .overflow_hidden()
                                        .text_xs()
                                        .text_color(if is_confirming {
                                            rgb(0xfecaca)
                                        } else {
                                            rgb(p.text_muted)
                                        })
                                        .child(preview)
                                })),
                        )
                })
                .collect();

            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .overflow_hidden()
                .gap_1()
                .children(rows)
                .into_any_element()
        };

        let left_panel = div()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .w(px(sidebar_w))
            .h_full()
            .pr_2()
            .border_r_1()
            .border_color(rgba(p.divider))
            .overflow_hidden()
            .child(list_rows_el);

        let active_note = selected_id
            .and_then(|id| self.notes_state.notes.iter().find(|n| n.id == id));

        let right_panel: AnyElement = if let Some(note) = active_note {
            let is_pinned = note.pinned;
            let is_confirming =
                self.notes_state.confirm_delete_id.as_deref() == Some(note.id.as_str());

            let title_field = div()
                .id("note-title-input")
                .cursor_text()
                .on_click(cx.listener(|this, _, _, cx| {
                    this.notes_state.focus = NotesFocus::Title;
                    this.cursor_visible = true;
                    cx.notify();
                }))
                .flex()
                .flex_1()
                .min_w_0()
                .h(px(30.0))
                .items_center()
                .px_2p5()
                .rounded_md()
                .bg(rgb(p.surface))
                .border_1()
                .border_color(if title_focused {
                    rgb(p.accent)
                } else {
                    rgb(p.subtle_border)
                })
                .overflow_hidden()
                .child(render_windowed_text_input(
                    &self.notes_state.title_input,
                    "Untitled note...",
                    title_focused,
                    self.cursor_visible,
                    36,
                    true,
                    p,
                ));

            let max_cols = self.notes_body_max_cols();
            let visual_override = (self.notes_state.cached_visual_cols == max_cols
                && !self.notes_state.cached_visual_lines.is_empty())
            .then_some(self.notes_state.cached_visual_lines.as_slice());
            let body_lines = render_textarea_lines(
                &self.notes_state.body_input,
                visual_override,
                TextAreaRenderOpts {
                    scroll_line: self.notes_state.body_scroll_line,
                    max_lines: visible_body_lines,
                    max_cols,
                    is_focused: body_focused,
                    cursor_visible: self.cursor_visible,
                    palette: p,
                },
            );

            let body_box = div()
                .id("note-body-input")
                .cursor_text()
                .on_click(cx.listener(|this, _, _, cx| {
                    this.notes_state.focus = NotesFocus::Body;
                    this.cursor_visible = true;
                    cx.notify();
                }))
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .w_full()
                .pt_1()
                .overflow_hidden()
                .child(body_lines);

            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .h_full()
                .gap_2()
                .p_3()
                .rounded_lg()
                .bg(rgb(p.elevated))
                .border_1()
                .border_color(if body_focused || title_focused {
                    rgb(p.accent)
                } else {
                    rgb(p.subtle_border)
                })
                .child(
                    div()
                        .flex()
                        .flex_shrink_0()
                        .items_center()
                        .gap_1p5()
                        .pb_2()
                        .border_b_1()
                        .border_color(rgba(p.divider))
                        .child(title_field)
                        .child(
                            div()
                                .id("note-pin-btn")
                                .cursor_pointer()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.toggle_pin_selected_note(cx);
                                }))
                                .flex_shrink_0()
                                .px_2()
                                .py_1()
                                .rounded_md()
                                .bg(if is_pinned {
                                    rgb(p.active_row_bg)
                                } else {
                                    rgb(p.surface)
                                })
                                .hover(move |s| s.bg(rgb(p.active_row_bg)))
                                .border_1()
                                .border_color(if is_pinned {
                                    rgb(p.accent)
                                } else {
                                    rgb(p.subtle_border)
                                })
                                .text_xs()
                                .text_color(if is_pinned {
                                    rgb(p.accent)
                                } else {
                                    rgb(p.keycap_text)
                                })
                                .child(if is_pinned { "★ Pinned" } else { "Pin" }),
                        )
                        .child(
                            div()
                                .id("note-copy-btn")
                                .cursor_pointer()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.copy_selected_note(cx);
                                }))
                                .flex_shrink_0()
                                .px_2()
                                .py_1()
                                .rounded_md()
                                .bg(rgb(p.surface))
                                .hover(move |s| s.bg(rgb(p.active_row_bg)))
                                .border_1()
                                .border_color(rgb(p.subtle_border))
                                .text_xs()
                                .text_color(rgb(p.keycap_text))
                                .child("Copy"),
                        )
                        .child(
                            div()
                                .id("note-del-btn")
                                .cursor_pointer()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.trigger_delete_selected_note(cx);
                                }))
                                .flex_shrink_0()
                                .px_2()
                                .py_1()
                                .rounded_md()
                                .bg(if is_confirming {
                                    rgb(0xdc2626)
                                } else {
                                    rgb(p.surface)
                                })
                                .hover(move |s| {
                                    if is_confirming {
                                        s.bg(rgb(0xef4444))
                                    } else {
                                        s.bg(rgba(0xef444428))
                                    }
                                })
                                .border_1()
                                .border_color(if is_confirming {
                                    rgb(p.danger)
                                } else {
                                    rgb(p.subtle_border)
                                })
                                .text_xs()
                                .font_weight(if is_confirming {
                                    FontWeight::SEMIBOLD
                                } else {
                                    FontWeight::NORMAL
                                })
                                .text_color(if is_confirming {
                                    rgb(0xffffff)
                                } else {
                                    rgb(p.danger_text)
                                })
                                .child(if is_confirming { "Confirm?" } else { "Del" }),
                        ),
                )
                .child(body_box)
                .with_animation(
                    (
                        "note-editor-enter",
                        note.id
                            .bytes()
                            .fold(0usize, |acc, b| acc.wrapping_mul(31).wrapping_add(b as usize)),
                    ),
                    Animation::new(Duration::from_millis(115)).with_easing(ease_out_cubic),
                    |el, delta| el.opacity(0.75 + delta * 0.25),
                )
                .into_any_element()
        } else {
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .h_full()
                .items_center()
                .justify_center()
                .gap_2p5()
                .rounded_lg()
                .bg(rgb(p.elevated))
                .border_1()
                .border_color(rgb(p.subtle_border))
                .child(
                    div()
                        .text_sm()
                        .text_color(rgb(p.text_secondary))
                        .child("Capture ideas, snippets, or quick checklists"),
                )
                .child(
                    div()
                        .id("notes-empty-create-btn")
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.create_new_note_in_view(cx);
                        }))
                        .px_3()
                        .py_1p5()
                        .rounded_lg()
                        .bg(rgb(p.accent))
                        .hover(|s| s.opacity(0.9))
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(p.accent_fg))
                        .child("+ Create Note (Ctrl+N)"),
                )
                .into_any_element()
        };

        let count = filtered.len();
        let count_label = if count == 1 {
            "1 note".to_owned()
        } else {
            format!("{count} notes")
        };
        let footer_status = if let Some(err) = &self.error_message {
            (err.clone(), p.danger)
        } else if let Some(status) = &self.notes_state.status_message {
            (status.clone(), p.success)
        } else if self.notes_state.focus == NotesFocus::Body && active_note.is_some() {
            let (ln, col) = self.notes_state.body_input.cursor_line_col();
            (
                format!("{count_label} · Ln {}, Col {}", ln + 1, col + 1),
                p.text_muted,
            )
        } else {
            (count_label, p.text_muted)
        };

        let footer_hints = if list_focused {
            div()
                .flex()
                .items_center()
                .gap_2()
                .text_color(rgb(p.text_muted))
                .child(keycap("Ctrl+N", p))
                .child("New")
                .child(keycap("↵", p))
                .child("Edit")
                .child(keycap("Ctrl+D", p))
                .child("Del")
                .child(keycap("Esc", p))
                .child("Back")
        } else {
            div()
                .flex()
                .items_center()
                .gap_2()
                .text_color(rgb(p.text_muted))
                .child(keycap("Tab", p))
                .child("Switch")
                .child(keycap("Ctrl+P", p))
                .child("Pin")
                .child(keycap("Ctrl+⇧C", p))
                .child("Copy")
                .child(keycap("Esc", p))
                .child("List")
        };

        subview_shell(self.config.capsule_alpha(), p)
            .child(
                subview_header_bar(p)
                    .gap_3()
                    .child(back_chevron("notes-back-btn", p).on_click(cx.listener(
                        |this, _, _, cx| {
                            this.view_mode = ViewMode::Launcher;
                            this.input.clear();
                            this.recompute_matches();
                            cx.notify();
                        },
                    )))
                    .child(filter_display)
                    .child(
                        div()
                            .id("notes-new-btn")
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.create_new_note_in_view(cx);
                            }))
                            .flex_shrink_0()
                            .px_2p5()
                            .py_1()
                            .rounded_md()
                            .bg(rgb(p.accent))
                            .hover(|s| s.opacity(0.9))
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(p.accent_fg))
                            .child("+ New"),
                    ),
            )
            .child(
                div()
                    .flex()
                    .h(px(body_h))
                    .flex_shrink_0()
                    .gap_2()
                    .overflow_hidden()
                    .child(left_panel)
                    .child(right_panel),
            )
            .child(
                subview_footer_bar(p)
                    .text_color(rgb(footer_status.1))
                    .child(
                        div()
                            .child(footer_status.0)
                            .map(|el| {
                                if self.notes_state.status_message.is_some() {
                                    el.with_animation(
                                        ("notes-status", self.notes_state.status_revision),
                                        Animation::new(Duration::from_millis(150))
                                            .with_easing(ease_out_cubic),
                                        |el, delta| el.opacity(delta),
                                    )
                                    .into_any_element()
                                } else {
                                    el.into_any_element()
                                }
                            }),
                    )
                    .child(footer_hints),
            )
    }
}

fn apply_text_area_key(
    area: &mut TextArea,
    key: &str,
    mods: Modifiers,
    key_char: &Option<String>,
) -> bool {
    if mods.control && !mods.alt && !mods.platform {
        match key.to_ascii_lowercase().as_str() {
            "a" => {
                area.select_all();
                return false;
            }
            "c" => {
                if let Some(selected) = area.selected_text() {
                    let _ = copy_to_clipboard(selected);
                }
                return false;
            }
            "x" => {
                if let Some(selected) = area.selected_text().map(str::to_owned) {
                    let _ = copy_to_clipboard(&selected);
                    return area.backspace();
                }
                return false;
            }
            "v" => {
                if let Some(pasted) = read_from_clipboard() {
                    let clean: String = pasted
                        .chars()
                        .filter(|c| *c == '\n' || *c == '\r' || *c == '\t' || !c.is_control())
                        .collect();
                    return area.insert_str(&clean);
                }
                return false;
            }
            "backspace" => return area.backspace_word(),
            _ => return false,
        }
    }

    match key {
        "enter" | "return" => area.insert_newline(),
        "backspace" => area.backspace(),
        "delete" => area.delete(),
        "left" => {
            area.move_left(mods.shift);
            false
        }
        "right" => {
            area.move_right(mods.shift);
            false
        }
        "up" => {
            area.move_up(mods.shift);
            false
        }
        "down" => {
            area.move_down(mods.shift);
            false
        }
        "home" => {
            area.move_line_start(mods.shift);
            false
        }
        "end" => {
            area.move_line_end(mods.shift);
            false
        }
        "space" if !mods.control && !mods.alt && !mods.platform => area.insert_str(" "),
        _ => {
            if !mods.control
                && !mods.alt
                && !mods.platform
                && let Some(ch) = key_char
                && !ch.chars().any(char::is_control)
            {
                area.insert_str(ch)
            } else {
                false
            }
        }
    }
}

/// Splits logical lines of `area` into soft-wrapped visual `(start_char, end_char)` segments
/// capped at `max_cols` characters (preferring word boundaries) so long paragraphs never clip.
fn build_visual_lines(area: &TextArea, max_cols: usize) -> Vec<(usize, usize)> {
    let chars: Vec<char> = area.text().chars().collect();
    let cap = max_cols.max(16);
    let mut visual = Vec::new();

    for (line_start, line_end) in area.line_ranges() {
        if line_start == line_end {
            visual.push((line_start, line_end));
            continue;
        }
        let mut pos = line_start;
        while pos < line_end {
            if line_end - pos <= cap {
                visual.push((pos, line_end));
                break;
            }
            let hard_end = pos + cap;
            let mut break_at = hard_end;
            for idx in (pos + 1..hard_end).rev() {
                if chars[idx].is_whitespace() {
                    break_at = idx + 1;
                    break;
                }
            }
            visual.push((pos, break_at));
            pos = break_at;
        }
    }

    if visual.is_empty() {
        visual.push((0, 0));
    }
    visual
}

fn cursor_visual_line(visual: &[(usize, usize)], cursor: usize) -> usize {
    for (idx, &(start, end)) in visual.iter().enumerate() {
        let next_starts_here = visual.get(idx + 1).is_some_and(|&(ns, _)| ns == cursor);
        if cursor >= start && cursor <= end && !next_starts_here {
            return idx;
        }
    }
    visual.len().saturating_sub(1)
}

struct TextAreaRenderOpts {
    scroll_line: usize,
    max_lines: usize,
    max_cols: usize,
    is_focused: bool,
    cursor_visible: bool,
    palette: ThemePalette,
}

fn render_textarea_lines(
    area: &TextArea,
    cached_visual: Option<&[(usize, usize)]>,
    opts: TextAreaRenderOpts,
) -> Div {
    let TextAreaRenderOpts {
        scroll_line,
        max_lines,
        max_cols,
        is_focused,
        cursor_visible,
        palette: p,
    } = opts;
    let mut col = div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .w_full()
        .overflow_hidden()
        .gap_0p5();

    if area.is_empty() {
        let mut line = div()
            .flex()
            .items_center()
            .h(px(18.0))
            .text_xs()
            .text_color(rgb(0x8e8e99));
        if is_focused {
            line = line.child(caret(cursor_visible, p.accent));
        }
        return col.child(line.child("Write your note... (auto-saved as Markdown)"));
    }

    let chars: Vec<char> = area.text().chars().collect();
    let owned_visual;
    let visual: &[(usize, usize)] = match cached_visual {
        Some(v) => v,
        None => {
            owned_visual = build_visual_lines(area, max_cols);
            &owned_visual
        }
    };
    let selection = area.selection_range();
    let cursor = area.cursor();
    let active_v_line = cursor_visual_line(visual, cursor);

    let start_line = scroll_line.min(visual.len().saturating_sub(1));
    let end_line = (start_line + max_lines).min(visual.len());

    let slice_str = |from: usize, to: usize| -> String {
        if from >= to {
            String::new()
        } else {
            chars[from..to].iter().collect()
        }
    };

    for (v_idx, &(line_start, line_end)) in visual[start_line..end_line].iter().enumerate() {
        let global_v_idx = start_line + v_idx;
        let mut row = div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .h(px(18.0))
            .w_full()
            .overflow_hidden()
            .text_xs()
            .text_color(rgb(p.text_primary));

        if let Some((sel_s, sel_e)) = selection {
            let s = sel_s.clamp(line_start, line_end);
            let e = sel_e.clamp(line_start, line_end);
            let before = slice_str(line_start, s);
            let selected = slice_str(s, e);
            let after = slice_str(e, line_end);
            if !before.is_empty() {
                row = row.child(before);
            }
            if !selected.is_empty() {
                row = row.child(
                    div()
                        .rounded_sm()
                        .bg(rgb(p.accent))
                        .text_color(rgb(0x09090b))
                        .child(selected),
                );
            }
            if !after.is_empty() {
                row = row.child(after);
            }
        } else if is_focused && global_v_idx == active_v_line {
            let c = cursor.clamp(line_start, line_end);
            let before = slice_str(line_start, c);
            let after = slice_str(c, line_end);
            if !before.is_empty() {
                row = row.child(before);
            }
            row = row.child(caret(cursor_visible, p.accent));
            if !after.is_empty() {
                row = row.child(after);
            }
        } else {
            let text = slice_str(line_start, line_end);
            if !text.is_empty() {
                row = row.child(text);
            }
        }

        col = col.child(row);
    }

    col
}
