use std::ops::Range;
use std::time::Duration;

use cuty_core::clipboard::{ClipboardEntry, ClipboardFilter, ClipboardHistory};
use cuty_core::color::RgbColor;
use cuty_platform::{
    clipboard_image_path, copy_image_to_clipboard, copy_to_clipboard, delete_clipboard_images,
    save_clipboard_history,
};
use gpui::prelude::FluentBuilder;
use gpui::*;
use gpui_scroll::{ScrollableExt, ScrollbarLayout};

use crate::components::{
    back_chevron, caret, ease_out_cubic, keycap, subview_footer_bar, subview_header_bar,
    subview_shell,
};
use crate::icons::{IconName, render_vector_badge};
use crate::theme::*;
use crate::{CutyLauncher, ViewMode};

pub(crate) struct ClipboardViewState {
    pub history: ClipboardHistory,
    pub filter: ClipboardFilter,
    pub clear_confirm: bool,
    pub selection_revision: usize,
    pub wheel_accumulator: f32,
    pub detail_scroll: ScrollHandle,
}

impl ClipboardViewState {
    pub fn new(history: ClipboardHistory) -> Self {
        Self {
            history,
            filter: ClipboardFilter::All,
            clear_confirm: false,
            selection_revision: 0,
            wheel_accumulator: 0.0,
            detail_scroll: ScrollHandle::new(),
        }
    }

    pub fn mark_selection_changed(&mut self) {
        self.selection_revision = self.selection_revision.wrapping_add(1);
        self.wheel_accumulator = 0.0;
        self.clear_confirm = false;
        self.detail_scroll.scroll_to_item(0);
    }

    pub fn reset_transient(&mut self) {
        self.clear_confirm = false;
        self.wheel_accumulator = 0.0;
    }
}

impl CutyLauncher {
    fn clipboard_visible_rows(&self) -> usize {
        self.visible_rows().max(1)
    }

    fn mark_clipboard_selection_changed(&mut self) {
        self.clipboard_state.mark_selection_changed();
    }

    fn copy_clipboard_entry_at(&mut self, orig_idx: usize, cx: &mut Context<Self>) -> bool {
        let Some(entry) = self.clipboard_state.history.entries().get(orig_idx).cloned() else {
            return false;
        };
        let res = match &entry {
            ClipboardEntry::Text(text) => copy_to_clipboard(text),
            ClipboardEntry::Image { file_name, .. } => {
                if let Some(path) = clipboard_image_path(file_name) {
                    copy_image_to_clipboard(&path)
                } else {
                    Err("Missing cached image path".to_owned())
                }
            }
        };
        match res {
            Ok(()) => {
                self.hide(cx);
                true
            }
            Err(err) => {
                self.error_message = Some(err);
                false
            }
        }
    }

    pub(crate) fn handle_clipboard_key_down(
        &mut self,
        key: &str,
        mods: Modifiers,
        key_char: &Option<String>,
        cx: &mut Context<Self>,
    ) {
        let visible_rows = self.clipboard_visible_rows();

        if mods.control && !mods.alt && !mods.platform {
            match key.to_ascii_lowercase().as_str() {
                "a" => {
                    self.input.select_all();
                    cx.notify();
                    return;
                }
                "backspace" => {
                    if self.input.backspace_word() {
                        self.selected_index = 0;
                        self.scroll_offset = 0;
                        self.mark_clipboard_selection_changed();
                        cx.notify();
                    }
                    return;
                }
                _ => {}
            }
        }

        match key {
            "tab" if !mods.control && !mods.alt && !mods.platform => {
                self.clipboard_state.filter = self.clipboard_state.filter.next();
                self.selected_index = 0;
                self.scroll_offset = 0;
                self.mark_clipboard_selection_changed();
            }
            "escape" => {
                if self.clipboard_state.clear_confirm {
                    self.clipboard_state.clear_confirm = false;
                } else {
                    self.view_mode = ViewMode::Launcher;
                    self.input.clear();
                    self.recompute_matches();
                }
            }
            "backspace" => {
                if self.input.is_empty() {
                    self.view_mode = ViewMode::Launcher;
                    self.clipboard_state.clear_confirm = false;
                    self.recompute_matches();
                } else if self.input.backspace() {
                    self.selected_index = 0;
                    self.scroll_offset = 0;
                    self.mark_clipboard_selection_changed();
                }
            }
            "delete" => {
                let target = {
                    let hits = self
                        .clipboard_state
                        .history
                        .search_filtered(self.input.text(), self.clipboard_state.filter);
                    hits.get(self.selected_index)
                        .map(|(orig_idx, _)| (*orig_idx, hits.len()))
                };
                if let Some((orig_idx, old_len)) = target {
                    let (removed, removed_file) = self.clipboard_state.history.remove(orig_idx);
                    if removed {
                        save_clipboard_history(&self.clipboard_state.history);
                        if let Some(file) = removed_file {
                            delete_clipboard_images(&[file]);
                        }
                        let new_len = old_len.saturating_sub(1);
                        if new_len > 0 && self.selected_index >= new_len {
                            self.selected_index = new_len - 1;
                        }
                        self.scroll_offset = self
                            .scroll_offset
                            .min(new_len.saturating_sub(visible_rows));
                        self.mark_clipboard_selection_changed();
                    }
                }
            }
            "up" => {
                if self.selected_index > 0 {
                    self.selected_index -= 1;
                    if self.selected_index < self.scroll_offset {
                        self.scroll_offset = self.selected_index;
                    }
                    self.mark_clipboard_selection_changed();
                }
            }
            "down" => {
                let total = self
                    .clipboard_state
                    .history
                    .search_filtered(self.input.text(), self.clipboard_state.filter)
                    .len();
                if total > 0 && self.selected_index + 1 < total {
                    self.selected_index += 1;
                    if self.selected_index >= self.scroll_offset + visible_rows {
                        self.scroll_offset = self.selected_index + 1 - visible_rows;
                    }
                    self.mark_clipboard_selection_changed();
                }
            }
            "enter" | "return" => {
                let orig_idx = self
                    .clipboard_state
                    .history
                    .search_filtered(self.input.text(), self.clipboard_state.filter)
                    .get(self.selected_index)
                    .map(|(idx, _)| *idx);
                if let Some(idx) = orig_idx
                    && self.copy_clipboard_entry_at(idx, cx)
                {
                    return;
                }
            }
            _ => {
                if !mods.control
                    && !mods.alt
                    && !mods.platform
                    && let Some(ch) = key_char
                    && !ch.chars().any(char::is_control)
                    && self.input.insert_str(ch)
                {
                    self.selected_index = 0;
                    self.scroll_offset = 0;
                    self.mark_clipboard_selection_changed();
                }
            }
        }

        cx.notify();
    }

    fn handle_clipboard_scroll_wheel(&mut self, event: &ScrollWheelEvent, cx: &mut Context<Self>) {
        let delta_y = f32::from(event.delta.pixel_delta(px(ROW_HEIGHT)).y) / ROW_HEIGHT;
        self.clipboard_state.wheel_accumulator =
            (self.clipboard_state.wheel_accumulator + delta_y).clamp(-5.0, 5.0);
        let steps = self.clipboard_state.wheel_accumulator.trunc() as isize;
        if steps == 0 {
            return;
        }

        self.clipboard_state.wheel_accumulator -= steps as f32;
        let total = self
            .clipboard_state
            .history
            .search_filtered(self.input.text(), self.clipboard_state.filter)
            .len();
        if total == 0 {
            self.selected_index = 0;
            self.scroll_offset = 0;
            return;
        }

        let previous_selection = self.selected_index;
        self.selected_index = self
            .selected_index
            .saturating_add_signed(steps)
            .min(total - 1);
        if self.selected_index != previous_selection {
            let visible_rows = self.clipboard_visible_rows();
            if self.selected_index < self.scroll_offset {
                self.scroll_offset = self.selected_index;
            } else if self.selected_index >= self.scroll_offset + visible_rows {
                self.scroll_offset = self.selected_index + 1 - visible_rows;
            }
            self.mark_clipboard_selection_changed();
            cx.notify();
        }
    }

    pub(crate) fn render_clipboard_view(&self, cx: &mut Context<Self>) -> Div {
        let p = self.palette();
        let visible_rows = self.clipboard_visible_rows();
        let body_h = list_height(self.config.size);
        let active_filter = self.clipboard_state.filter;

        let hits = self
            .clipboard_state
            .history
            .search_filtered(self.input.text(), active_filter);
        let total = hits.len();

        let selected_index = if total == 0 {
            0
        } else {
            self.selected_index.min(total - 1)
        };
        let scroll_offset = if total <= visible_rows {
            0
        } else {
            self.scroll_offset.min(total - visible_rows)
        };
        let visible_end = (scroll_offset + visible_rows).min(total);

        let query_display = if self.input.is_empty() {
            div()
                .flex()
                .flex_1()
                .min_w_0()
                .items_center()
                .text_sm()
                .child(caret(self.cursor_visible, p.accent))
                .child(
                    div()
                        .text_color(rgb(p.text_muted))
                        .child("Filter clipboard history..."),
                )
        } else {
            let nbsp = |s: &str| s.replace(' ', "\u{00A0}");
            let full_visual = nbsp(self.input.text());
            let (before, selected, _after) = self.input.render_parts();

            let mut overlay = div().absolute().inset_0().flex().items_center();
            if !before.is_empty() {
                overlay = overlay.child(div().text_color(rgba(0x00000000)).child(nbsp(before)));
            }
            if let Some(sel) = selected {
                overlay = overlay.child(
                    div()
                        .bg(rgba(p.selection_bg))
                        .text_color(rgb(p.text_primary))
                        .rounded_sm()
                        .child(nbsp(sel)),
                );
            } else {
                overlay = overlay.child(caret(self.cursor_visible, p.accent));
            }

            div()
                .relative()
                .flex()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .items_center()
                .text_sm()
                .child(div().text_color(rgb(p.text_primary)).child(full_visual))
                .child(overlay)
        };

        let filter_chips = ClipboardFilter::ALL.into_iter().enumerate().map(|(idx, f)| {
            let active = active_filter == f;
            div()
                .id(("clip-filter", idx))
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.clipboard_state.filter = f;
                    this.selected_index = 0;
                    this.scroll_offset = 0;
                    this.mark_clipboard_selection_changed();
                    cx.notify();
                }))
                .px_2()
                .py_0p5()
                .rounded_md()
                .bg(if active {
                    rgb(p.active_row_bg)
                } else {
                    rgb(p.hover)
                })
                .border_1()
                .border_color(if active {
                    rgb(p.active_row_border)
                } else {
                    rgb(p.subtle_border)
                })
                .text_xs()
                .font_weight(if active {
                    FontWeight::SEMIBOLD
                } else {
                    FontWeight::NORMAL
                })
                .text_color(if active {
                    rgb(p.accent)
                } else {
                    rgb(p.text_secondary)
                })
                .child(f.label())
        });

        let left_list = if total == 0 {
            let empty_icon = if active_filter == ClipboardFilter::Images {
                IconName::Screenshot
            } else {
                IconName::Clipboard
            };
            let (title, hint) = if active_filter == ClipboardFilter::Images {
                ("No images yet", "Use shot or Win+Shift+S")
            } else if self.clipboard_state.history.entries().is_empty() {
                ("History is empty", "Copy text or images anywhere")
            } else {
                ("No matching items", "Try a different keyword")
            };
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .items_center()
                .justify_center()
                .gap_1p5()
                .px_3()
                .child(render_vector_badge(empty_icon, p))
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(p.text_secondary))
                        .child(title),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(rgb(p.text_muted))
                        .child(hint),
                )
        } else {
            let rows: Vec<_> = hits[scroll_offset..visible_end]
                .iter()
                .enumerate()
                .map(|(offset, &(orig_idx, entry))| {
                    let idx = scroll_offset + offset;
                    let is_selected = idx == selected_index;

                    let (row_icon, title_el, meta_label): (AnyElement, AnyElement, String) =
                        match entry {
                            ClipboardEntry::Text(text) => {
                                let preview = ClipboardHistory::preview(text);
                                let meta = text_kind_badge(text);
                                (
                                    render_vector_badge(IconName::Clipboard, p),
                                    render_clipboard_highlighted_title(
                                        &preview,
                                        self.input.text(),
                                        p,
                                    )
                                    .into_any_element(),
                                    meta,
                                )
                            }
                            ClipboardEntry::Image {
                                file_name,
                                width,
                                height,
                                ..
                            } => {
                                let thumb: AnyElement =
                                    if let Some(path) = clipboard_image_path(file_name) {
                                        img(path)
                                            .size(px(22.0))
                                            .rounded_sm()
                                            .object_fit(ObjectFit::Cover)
                                            .flex_shrink_0()
                                            .into_any_element()
                                    } else {
                                        render_vector_badge(IconName::Screenshot, p)
                                    };
                                (
                                    thumb,
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .overflow_hidden()
                                        .text_xs()
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(rgb(p.text_primary))
                                        .child(format!("Image · {width}×{height}"))
                                        .into_any_element(),
                                    "IMG".to_owned(),
                                )
                            }
                        };

                    let row = div()
                        .id(("clip-row", idx))
                        .cursor_pointer()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.copy_clipboard_entry_at(orig_idx, cx);
                        }))
                        .flex()
                        .flex_shrink_0()
                        .h(px(ROW_HEIGHT))
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .px_2()
                        .rounded_lg()
                        .border_1()
                        .border_color(if is_selected {
                            rgb(p.active_row_border)
                        } else {
                            rgba(0x00000000)
                        })
                        .bg(if is_selected {
                            rgb(p.active_row_bg)
                        } else {
                            rgba(0x00000000)
                        })
                        .when(!is_selected, |el| {
                            el.hover(move |style| style.bg(rgb(p.hover)))
                        })
                        .child(
                            div()
                                .flex()
                                .flex_1()
                                .min_w_0()
                                .overflow_hidden()
                                .items_center()
                                .gap_2()
                                .child(
                                    div()
                                        .flex_shrink_0()
                                        .w(px(3.0))
                                        .h(px(16.0))
                                        .rounded_full()
                                        .bg(if is_selected {
                                            rgb(p.accent)
                                        } else {
                                            rgba(0x00000000)
                                        }),
                                )
                                .child(row_icon)
                                .child(title_el),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .text_xs()
                                .text_color(if is_selected {
                                    rgb(p.accent)
                                } else {
                                    rgb(p.text_muted)
                                })
                                .child(meta_label),
                        );

                    if is_selected && self.is_visible {
                        row.with_animation(
                            ("clipboard-selection", self.clipboard_state.selection_revision),
                            Animation::new(Duration::from_millis(110))
                                .with_easing(ease_out_cubic),
                            |element, progress| element.opacity(0.94 + progress * 0.06),
                        )
                        .into_any_element()
                    } else {
                        row.into_any_element()
                    }
                })
                .collect();

            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .overflow_hidden()
                .gap(px(ROW_GAP))
                .children(rows)
        };

        let left_pane = div()
            .id("clip-left-pane")
            .on_scroll_wheel(cx.listener(|this, event, _, cx| {
                this.handle_clipboard_scroll_wheel(event, cx);
            }))
            .flex()
            .flex_col()
            .w(px(252.0))
            .flex_shrink_0()
            .h(px(body_h))
            .pr_2()
            .border_r_1()
            .border_color(rgba(p.divider))
            .child(left_list);

        let selected_entry = hits.get(selected_index).map(|(_, entry)| *entry);
        let empty_detail_message = if self.clipboard_state.history.entries().is_empty() {
            "Copy text or images anywhere to see them here"
        } else {
            "No matching item to preview"
        };
        let right_pane = render_clipboard_detail_pane(
            selected_entry,
            empty_detail_message,
            &self.clipboard_state.detail_scroll,
            body_h,
            p,
        )
        .with_animation(
            ("clipboard-detail-enter", self.clipboard_state.selection_revision),
            Animation::new(Duration::from_millis(120)).with_easing(ease_out_cubic),
            |el, delta| {
                el.opacity(0.68 + delta * 0.32)
                    .pt(px(12.0 + (1.0 - delta) * 4.0))
            },
        );

        subview_shell(self.config.capsule_alpha(), p)
            .child(
                subview_header_bar(p)
                    .gap_2p5()
                    .child(back_chevron("clip-back-btn", p).on_click(cx.listener(
                        |this, _, _, cx| {
                            this.view_mode = ViewMode::Launcher;
                            this.input.clear();
                            this.clipboard_state.reset_transient();
                            this.recompute_matches();
                            cx.notify();
                        },
                    )))
                    .child(query_display)
                    .child(
                        div()
                            .flex()
                            .flex_shrink_0()
                            .items_center()
                            .gap_1()
                            .children(filter_chips),
                    )
                    .child(
                        div()
                            .id("clip-clear-btn")
                            .cursor_pointer()
                            .flex_shrink_0()
                            .on_click(cx.listener(|this, _, _, cx| {
                                if this.clipboard_state.clear_confirm {
                                    let files = this.clipboard_state.history.clear();
                                    save_clipboard_history(&this.clipboard_state.history);
                                    delete_clipboard_images(&files);
                                    this.selected_index = 0;
                                    this.scroll_offset = 0;
                                    this.clipboard_state.clear_confirm = false;
                                    this.mark_clipboard_selection_changed();
                                } else {
                                    this.clipboard_state.clear_confirm = true;
                                    this.clipboard_state.selection_revision =
                                        this.clipboard_state.selection_revision.wrapping_add(1);
                                }
                                cx.notify();
                            }))
                            .px_2()
                            .py_1()
                            .rounded_md()
                            .bg(if self.clipboard_state.clear_confirm {
                                rgb(p.active_row_bg)
                            } else {
                                rgb(p.hover)
                            })
                            .text_xs()
                            .text_color(if self.clipboard_state.clear_confirm {
                                rgb(p.accent)
                            } else {
                                rgb(p.text_muted)
                            })
                            .child(if self.clipboard_state.clear_confirm {
                                "Confirm clear?"
                            } else {
                                "Clear all"
                            })
                            .map(|el| {
                                if self.clipboard_state.clear_confirm {
                                    el.with_animation(
                                        (
                                            "clipboard-clear-confirm",
                                            self.clipboard_state.selection_revision,
                                        ),
                                        Animation::new(Duration::from_millis(120))
                                            .with_easing(ease_out_cubic),
                                        |el, delta| el.opacity(0.75 + delta * 0.25),
                                    )
                                    .into_any_element()
                                } else {
                                    el.into_any_element()
                                }
                            }),
                    ),
            )
            .child(
                div()
                    .flex()
                    .h(px(body_h))
                    .flex_shrink_0()
                    .gap_2()
                    .overflow_hidden()
                    .child(left_pane)
                    .child(right_pane),
            )
            .child(
                subview_footer_bar(p)
                    .text_color(rgb(p.text_muted))
                    .child(format!("{total} items"))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(keycap("Tab", p))
                            .child("Filter")
                            .child(keycap("↵", p))
                            .child("Copy")
                            .child(keycap("Del", p))
                            .child("Remove")
                            .child(keycap("Esc", p))
                            .child(if self.clipboard_state.clear_confirm {
                                "Cancel"
                            } else {
                                "Back"
                            }),
                    ),
            )
    }
}

fn text_kind_badge(text: &str) -> String {
    let trimmed = text.trim();
    if trimmed.starts_with("https://") || trimmed.starts_with("http://") {
        "URL".to_owned()
    } else if RgbColor::parse(trimmed).is_some() {
        "Color".to_owned()
    } else if trimmed.contains('\n') {
        format!("{}L", trimmed.lines().count())
    } else {
        format!("{}c", text.chars().count())
    }
}

fn render_clipboard_highlighted_title(text: &str, query: &str, p: ThemePalette) -> Div {
    let container = div()
        .flex()
        .min_w_0()
        .overflow_hidden()
        .items_center()
        .text_xs();
    let Some(range) = case_insensitive_match_range(text, query) else {
        return container.text_color(rgb(p.text_primary)).child(text.to_owned());
    };

    let mut highlighted = container;
    if range.start > 0 {
        highlighted = highlighted.child(
            div()
                .text_color(rgb(p.text_primary))
                .child(text[..range.start].to_owned()),
        );
    }
    highlighted = highlighted.child(
        div()
            .rounded_sm()
            .bg(rgba(p.selection_bg))
            .text_color(rgb(p.text_primary))
            .font_weight(FontWeight::SEMIBOLD)
            .child(text[range.clone()].to_owned()),
    );
    if range.end < text.len() {
        highlighted = highlighted.child(
            div()
                .text_color(rgb(p.text_primary))
                .child(text[range.end..].to_owned()),
        );
    }
    highlighted
}

fn case_insensitive_match_range(text: &str, query: &str) -> Option<Range<usize>> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return None;
    }

    let needle = trimmed.to_lowercase();
    let mut lowered = String::with_capacity(text.len());
    let mut byte_map = Vec::with_capacity(text.len() + 1);

    for (src_idx, ch) in text.char_indices() {
        for lower_ch in ch.to_lowercase() {
            let start = lowered.len();
            lowered.push(lower_ch);
            while byte_map.len() < lowered.len() {
                byte_map.push(src_idx);
            }
            debug_assert!(start < lowered.len());
        }
    }
    byte_map.push(text.len());

    let start = lowered.find(&needle)?;
    let end = start + needle.len();
    let src_start = *byte_map.get(start)?;
    let src_end = *byte_map.get(end)?;
    Some(src_start..src_end)
}

fn render_clipboard_detail_pane(
    entry: Option<&ClipboardEntry>,
    empty_message: &'static str,
    detail_scroll: &ScrollHandle,
    body_h: f32,
    p: ThemePalette,
) -> Div {
    let Some(entry) = entry else {
        return div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .h(px(body_h))
            .items_center()
            .justify_center()
            .p_4()
            .gap_2()
            .rounded_lg()
            .bg(rgb(p.elevated))
            .border_1()
            .border_color(rgb(p.subtle_border))
            .child(render_vector_badge(IconName::Clipboard, p))
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(p.text_muted))
                    .child(empty_message),
            );
    };

    match entry {
        ClipboardEntry::Image {
            file_name,
            width,
            height,
            byte_len,
        } => {
            let size_label = ClipboardHistory::format_bytes(*byte_len);
            let image_el: AnyElement = if let Some(path) = clipboard_image_path(file_name) {
                img(path)
                    .size_full()
                    .object_fit(ObjectFit::Contain)
                    .rounded_md()
                    .into_any_element()
            } else {
                div()
                    .text_xs()
                    .text_color(rgb(p.text_muted))
                    .child("Cached image unavailable")
                    .into_any_element()
            };

            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .h(px(body_h))
                .gap_2()
                .p_3()
                .rounded_lg()
                .bg(rgb(p.elevated))
                .border_1()
                .border_color(rgb(p.subtle_border))
                .child(
                    div()
                        .flex()
                        .flex_shrink_0()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(p.accent))
                                .child("IMAGE · PNG"),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(rgb(p.text_muted))
                                .child(format!("{width}×{height} px · {size_label}")),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_1()
                        .min_h_0()
                        .w_full()
                        .items_center()
                        .justify_center()
                        .p_2()
                        .rounded_md()
                        .bg(rgb(p.surface))
                        .border_1()
                        .border_color(rgb(p.subtle_border))
                        .overflow_hidden()
                        .child(image_el),
                )
        }
        ClipboardEntry::Text(text) => {
            let line_count = text.lines().count().max(1);
            let parsed_color = RgbColor::parse(text.trim());
            let kind_label = text_kind_badge(text);

            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .h(px(body_h))
                .gap_2()
                .p_3()
                .rounded_lg()
                .bg(rgb(p.elevated))
                .border_1()
                .border_color(rgb(p.subtle_border))
                .child(
                    div()
                        .flex()
                        .flex_shrink_0()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(p.accent))
                                .child(kind_label),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(rgb(p.text_muted))
                                .child(format!("{} chars · {line_count} lines", text.chars().count())),
                        ),
                )
                .children(parsed_color.map(|c| {
                    div()
                        .flex()
                        .flex_shrink_0()
                        .items_center()
                        .gap_2()
                        .p_2()
                        .rounded_md()
                        .bg(rgb(p.surface))
                        .border_1()
                        .border_color(rgb(p.subtle_border))
                        .child(
                            div()
                                .size(px(22.0))
                                .rounded_sm()
                                .bg(rgb(c.as_u32()))
                                .border_1()
                                .border_color(rgb(p.inner_border)),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(rgb(p.text_secondary))
                                .child(format!("{} · {}", c.to_hex(), c.to_rgb_string())),
                        )
                }))
                .child(
                    div()
                        .id("clipboard-detail-scroll")
                        .track_scroll(detail_scroll)
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scroll()
                        .text_sm()
                        .text_color(rgb(p.text_primary))
                        .line_height(px(19.0))
                        .child(text.to_owned())
                        .with_scrollbar("clipboard-detail-sb", detail_scroll)
                        .flex_1()
                        .min_h_0()
                        .scrollbar_w(4.0, 7.0)
                        .scrollbar_rounded(999.0)
                        .scrollbar_auto_hide(true)
                        .scrollbar_layout(ScrollbarLayout::Reserved),
                )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::case_insensitive_match_range;

    #[test]
    fn clipboard_highlighting_uses_utf8_byte_boundaries() {
        assert_eq!(
            case_insensitive_match_range("Café au lait", "AFÉ"),
            Some(1..5)
        );
    }

    #[test]
    fn clipboard_highlighting_maps_lowercase_expansions_to_source_characters() {
        assert_eq!(
            case_insensitive_match_range("İstanbul", "i\u{307}s"),
            Some(0..3)
        );
    }

    #[test]
    fn clipboard_highlighting_returns_none_for_missing_or_empty_queries() {
        assert_eq!(case_insensitive_match_range("snippet", ""), None);
        assert_eq!(case_insensitive_match_range("snippet", "other"), None);
    }
}
