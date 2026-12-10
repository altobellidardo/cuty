use std::ops::Range;
use std::time::Duration;

use cuty_core::clipboard::ClipboardHistory;
use cuty_platform::{copy_to_clipboard, save_clipboard_history};
use gpui::prelude::FluentBuilder;
use gpui::*;
use gpui_scroll::{ScrollableExt, ScrollbarLayout};

use crate::components::{back_chevron, caret, ease_out_cubic, keycap};
use crate::theme::*;
use crate::{CutyLauncher, ViewMode};

impl CutyLauncher {
    fn clipboard_visible_rows(&self) -> usize {
        self.visible_rows().saturating_sub(2).max(1)
    }

    fn mark_clipboard_selection_changed(&mut self) {
        self.clipboard_selection_revision = self.clipboard_selection_revision.wrapping_add(1);
        self.clipboard_wheel_accumulator = 0.0;
        self.clipboard_clear_confirm = false;
        self.clipboard_detail_scroll.scroll_to_item(0);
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
            "escape" => {
                if self.clipboard_clear_confirm {
                    self.clipboard_clear_confirm = false;
                } else {
                    self.view_mode = ViewMode::Launcher;
                    self.input.clear();
                    self.recompute_matches();
                }
            }
            "backspace" => {
                if self.input.is_empty() {
                    self.view_mode = ViewMode::Launcher;
                    self.clipboard_clear_confirm = false;
                    self.recompute_matches();
                } else if self.input.backspace() {
                    self.selected_index = 0;
                    self.scroll_offset = 0;
                    self.mark_clipboard_selection_changed();
                }
            }
            "delete" => {
                let target = {
                    let hits = self.clipboard.search(self.input.text());
                    hits.get(self.selected_index)
                        .map(|(orig_idx, _)| (*orig_idx, hits.len()))
                };
                if let Some((orig_idx, old_len)) = target
                    && self.clipboard.remove(orig_idx)
                {
                    save_clipboard_history(&self.clipboard);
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
            "left" => self.input.move_left(mods.shift),
            "right" => self.input.move_right(mods.shift),
            "home" => self.input.move_home(mods.shift),
            "end" => self.input.move_end(mods.shift),
            "space" if !mods.control && !mods.alt && !mods.platform => {
                if self.input.insert_str(" ") {
                    self.selected_index = 0;
                    self.scroll_offset = 0;
                    self.mark_clipboard_selection_changed();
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
                let total = self.clipboard.search(self.input.text()).len();
                if total > 0 && self.selected_index + 1 < total {
                    self.selected_index += 1;
                    if self.selected_index >= self.scroll_offset + visible_rows {
                        self.scroll_offset = self.selected_index + 1 - visible_rows;
                    }
                    self.mark_clipboard_selection_changed();
                }
            }
            "enter" | "return" => {
                let copied = self
                    .clipboard
                    .search(self.input.text())
                    .get(self.selected_index)
                    .is_some_and(|(_, text)| copy_to_clipboard(text).is_ok());
                if copied {
                    self.hide(cx);
                    return;
                }
            }
            _ => {
                if !mods.control
                    && !mods.alt
                    && !mods.platform
                    && let Some(ch) = key_char
                    && !ch.chars().any(char::is_control)
                {
                    if self.input.insert_str(ch) {
                        self.selected_index = 0;
                        self.scroll_offset = 0;
                        self.mark_clipboard_selection_changed();
                    }
                }
            }
        }

        cx.notify();
    }

    fn handle_clipboard_scroll_wheel(&mut self, event: &ScrollWheelEvent, cx: &mut Context<Self>) {
        let delta_y = f32::from(event.delta.pixel_delta(px(ROW_HEIGHT)).y) / ROW_HEIGHT;
        self.clipboard_wheel_accumulator =
            (self.clipboard_wheel_accumulator + delta_y).clamp(-5.0, 5.0);
        let steps = self.clipboard_wheel_accumulator.trunc() as isize;
        if steps == 0 {
            return;
        }

        self.clipboard_wheel_accumulator -= steps as f32;
        let total = self.clipboard.search(self.input.text()).len();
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
        let list_h = list_height(self.config.size) - CLIPBOARD_DETAIL_HEIGHT - SECTION_GAP;

        let hits = self.clipboard.search(self.input.text());
        let total = hits.len();

        let selected_index = if total == 0 {
            0
        } else {
            self.selected_index.min(total - 1)
        };
        let max_offset = total.saturating_sub(visible_rows);
        let scroll_offset = self.scroll_offset.min(max_offset);
        let visible_end = (scroll_offset + visible_rows).min(total);

        let query_display = if self.input.is_empty() {
            div()
                .flex()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .items_center()
                .child(caret(self.cursor_visible, p.accent))
                .child(
                    div()
                        .pl_0p5()
                        .text_color(rgb(0x71717a))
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
                        .text_color(rgb(0xffffff))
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
                .child(div().text_color(rgb(0xf4f4f5)).child(full_visual))
                .child(overlay)
        };

        let list_el = if total == 0 {
            div()
                .flex()
                .h(px(list_h))
                .flex_shrink_0()
                .items_center()
                .justify_center()
                .text_sm()
                .text_color(rgb(0x71717a))
                .child(if self.clipboard.entries().is_empty() {
                    "Clipboard history is empty"
                } else {
                    "No items match this filter"
                })
        } else {
            let rows: Vec<_> = hits[scroll_offset..visible_end]
                .iter()
                .enumerate()
                .map(|(offset, &(orig_idx, text))| {
                    let idx = scroll_offset + offset;
                    let is_selected = idx == selected_index;
                    let preview = ClipboardHistory::preview(text);
                    let char_meta = format!("{} chars", text.chars().count());

                    let row = div()
                        .id(("clip-row", idx))
                        .cursor_pointer()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(entry) = this.clipboard.entries().get(orig_idx)
                                && copy_to_clipboard(entry).is_ok()
                            {
                                this.hide(cx);
                            }
                        }))
                        .flex()
                        .flex_shrink_0()
                        .h(px(ROW_HEIGHT))
                        .items_center()
                        .justify_between()
                        .gap_3()
                        .px_2p5()
                        .rounded_lg()
                        .border_1()
                        .border_color(if is_selected {
                            rgb(p.active_row_border)
                        } else {
                            rgb(p.surface)
                        })
                        .bg(if is_selected {
                            rgb(p.active_row_bg)
                        } else {
                            rgb(p.surface)
                        })
                        .hover(move |style| {
                            if is_selected {
                                style
                            } else {
                                style.bg(rgb(p.hover))
                            }
                        })
                        .child(
                            div()
                                .flex()
                                .flex_1()
                                .min_w_0()
                                .overflow_hidden()
                                .items_center()
                                .gap_2p5()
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
                                .child(
                                    div()
                                        .min_w_0()
                                        .overflow_hidden()
                                        .child(render_clipboard_preview(
                                            &preview,
                                            self.input.text(),
                                            p,
                                        )),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_shrink_0()
                                .items_center()
                                .gap_2()
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(rgb(0x63636e))
                                        .child(char_meta),
                                )
                                .when(is_selected, |el| {
                                    el.child(
                                        div()
                                            .px_1p5()
                                            .py_0p5()
                                            .rounded_sm()
                                            .bg(rgb(p.elevated))
                                            .border_1()
                                            .border_color(rgb(p.active_row_border))
                                            .text_xs()
                                            .text_color(rgb(p.accent))
                                            .child("↵"),
                                    )
                                }),
                        );

                    if is_selected && self.is_visible {
                        row.with_animation(
                            ("clipboard-selection", self.clipboard_selection_revision),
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
                .h(px(list_h))
                .flex_shrink_0()
                .overflow_hidden()
                .gap(px(ROW_GAP))
                .children(rows)
        };
        let list_el = list_el.on_scroll_wheel(cx.listener(|this, event, _, cx| {
            this.handle_clipboard_scroll_wheel(event, cx);
        }));

        let selected_text = hits.get(selected_index).map(|(_, text)| *text);
        let empty_detail_message = if self.clipboard.entries().is_empty() {
            "Clipboard history is empty"
        } else {
            "No matching item to preview"
        };
        let detail = render_clipboard_detail(
            selected_text,
            empty_detail_message,
            &self.clipboard_detail_scroll,
            p,
        );

        div()
            .flex()
            .flex_col()
            .size_full()
            .bg(glass(p.surface, self.config.capsule_alpha()))
            .border_1()
            .border_color(rgba(0xffffff30))
            .rounded(px(INNER_RADIUS))
            .p(px(OUTER_PADDING))
            .gap(px(SECTION_GAP))
            .child(
                div()
                    .flex()
                    .flex_shrink_0()
                    .h(px(HEADER_HEIGHT))
                    .items_center()
                    .gap_3()
                    .px_4()
                    .border_b_1()
                    .border_color(rgba(0xffffff14))
                    .text_lg()
                    .child(back_chevron("clip-back-btn", p).on_click(cx.listener(
                        |this, _, _, cx| {
                            this.view_mode = ViewMode::Launcher;
                            this.input.clear();
                            this.clipboard_clear_confirm = false;
                            this.clipboard_wheel_accumulator = 0.0;
                            this.recompute_matches();
                            cx.notify();
                        },
                    )))
                    .child(query_display)
                    .child(
                        div()
                            .id("clip-clear-btn")
                            .cursor_pointer()
                            .flex_shrink_0()
                            .on_click(cx.listener(|this, _, _, cx| {
                                if this.clipboard_clear_confirm {
                                    this.clipboard.clear();
                                    save_clipboard_history(&this.clipboard);
                                    this.selected_index = 0;
                                    this.scroll_offset = 0;
                                    this.clipboard_clear_confirm = false;
                                    this.mark_clipboard_selection_changed();
                                } else {
                                    this.clipboard_clear_confirm = true;
                                    this.clipboard_selection_revision =
                                        this.clipboard_selection_revision.wrapping_add(1);
                                }
                                cx.notify();
                            }))
                            .px_2()
                            .py_1()
                            .rounded_md()
                            .bg(if self.clipboard_clear_confirm {
                                rgb(p.active_row_bg)
                            } else {
                                rgb(p.hover)
                            })
                            .text_xs()
                            .text_color(if self.clipboard_clear_confirm {
                                rgb(p.accent)
                            } else {
                                rgb(0x71717a)
                            })
                            .child(if self.clipboard_clear_confirm {
                                "Confirm clear?"
                            } else {
                                "Clear all"
                            })
                            .map(|el| {
                                if self.clipboard_clear_confirm {
                                    el.with_animation(
                                        (
                                            "clipboard-clear-confirm",
                                            self.clipboard_selection_revision,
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
            .child(list_el)
            .child(detail)
            .child(
                div()
                    .flex()
                    .flex_shrink_0()
                    .h(px(FOOTER_HEIGHT))
                    .items_center()
                    .justify_between()
                    .pt_2()
                    .border_t_1()
                    .border_color(rgb(p.elevated))
                    .text_xs()
                    .text_color(rgb(0x71717a))
                    .child(format!("{total} items"))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(keycap("↵", p))
                            .child("Copy")
                            .child(keycap("Del", p))
                            .child("Remove")
                            .child(keycap("Esc", p))
                            .child(if self.clipboard_clear_confirm {
                                "Cancel"
                            } else {
                                "Back"
                            }),
                    ),
            )
    }

}

fn render_clipboard_preview(text: &str, query: &str, p: ThemePalette) -> Div {
    let container = div()
        .flex()
        .min_w_0()
        .overflow_hidden()
        .items_center()
        .text_sm();
    let Some(range) = case_insensitive_match_range(text, query) else {
        return container.text_color(rgb(0xf4f4f5)).child(text.to_owned());
    };

    let mut highlighted = container;
    if range.start > 0 {
        highlighted = highlighted.child(
            div()
                .text_color(rgb(0xf4f4f5))
                .child(text[..range.start].to_owned()),
        );
    }
    highlighted = highlighted.child(
        div()
            .rounded_sm()
            .bg(rgba(p.selection_bg))
            .text_color(rgb(0xffffff))
            .font_weight(FontWeight::SEMIBOLD)
            .child(text[range.clone()].to_owned()),
    );
    if range.end < text.len() {
        highlighted = highlighted.child(
            div()
                .text_color(rgb(0xf4f4f5))
                .child(text[range.end..].to_owned()),
        );
    }
    highlighted
}

fn case_insensitive_match_range(text: &str, query: &str) -> Option<Range<usize>> {
    let folded_query: Vec<char> = query.trim().to_lowercase().chars().collect();
    if folded_query.is_empty() {
        return None;
    }

    let folded_text: Vec<(char, usize, usize)> = text
        .char_indices()
        .flat_map(|(start, ch)| {
            let end = start + ch.len_utf8();
            ch.to_lowercase()
                .map(move |folded| (folded, start, end))
        })
        .collect();
    if folded_query.len() > folded_text.len() {
        return None;
    }

    folded_text
        .windows(folded_query.len())
        .position(|window| {
            window
                .iter()
                .map(|(ch, _, _)| *ch)
                .eq(folded_query.iter().copied())
        })
        .map(|start| {
            let end = start + folded_query.len() - 1;
            folded_text[start].1..folded_text[end].2
        })
}

fn render_clipboard_detail(
    text: Option<&str>,
    empty_message: &'static str,
    detail_scroll: &ScrollHandle,
    p: ThemePalette,
) -> Div {
    let Some(text) = text else {
        return div()
            .flex()
            .flex_col()
            .h(px(CLIPBOARD_DETAIL_HEIGHT))
            .flex_shrink_0()
            .justify_center()
            .px_3()
            .rounded_lg()
            .bg(rgb(p.elevated))
            .border_1()
            .border_color(rgb(p.subtle_border))
            .text_xs()
            .text_color(rgb(0x71717a))
            .child(empty_message);
    };

    let line_count = text.lines().count().max(1);
    div()
        .flex()
        .flex_col()
        .h(px(CLIPBOARD_DETAIL_HEIGHT))
        .flex_shrink_0()
        .gap_1()
        .px_3()
        .py_1p5()
        .rounded_lg()
        .bg(rgb(p.elevated))
        .border_1()
        .border_color(rgb(p.subtle_border))
        .child(
            div()
                .flex_shrink_0()
                .text_xs()
                .text_color(rgb(0x8b8b96))
                .child(format!(
                    "Selected · {} chars · {line_count} lines",
                    text.chars().count()
                )),
        )
        .child(
            div()
                .id("clipboard-detail-scroll")
                .track_scroll(detail_scroll)
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .text_sm()
                .text_color(rgb(0xf4f4f5))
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
