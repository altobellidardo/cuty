use cuty_core::clipboard::ClipboardHistory;
use cuty_platform::{copy_to_clipboard, save_clipboard_history};
use gpui::prelude::FluentBuilder;
use gpui::*;

use crate::components::{caret, keycap};
use crate::theme::*;
use crate::{CutyLauncher, ViewMode};

impl CutyLauncher {
    pub(crate) fn handle_clipboard_key_down(
        &mut self,
        key: &str,
        mods: Modifiers,
        key_char: &Option<String>,
        cx: &mut Context<Self>,
    ) {
        let visible_rows = self.visible_rows();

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
                        cx.notify();
                    }
                    return;
                }
                _ => {}
            }
        }

        match key {
            "escape" => {
                self.view_mode = ViewMode::Launcher;
                self.input.clear();
                self.recompute_matches();
            }
            "backspace" => {
                if self.input.is_empty() {
                    self.view_mode = ViewMode::Launcher;
                    self.recompute_matches();
                } else if self.input.backspace() {
                    self.selected_index = 0;
                    self.scroll_offset = 0;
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
                }
            }
            "up" => {
                self.selected_index = self.selected_index.saturating_sub(1);
                if self.selected_index < self.scroll_offset {
                    self.scroll_offset = self.selected_index;
                }
            }
            "down" => {
                let total = self.clipboard.search(self.input.text()).len();
                if total > 0 && self.selected_index + 1 < total {
                    self.selected_index += 1;
                    if self.selected_index >= self.scroll_offset + visible_rows {
                        self.scroll_offset = self.selected_index + 1 - visible_rows;
                    }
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
                    }
                }
            }
        }

        cx.notify();
    }


    pub(crate) fn render_clipboard_view(&self, cx: &mut Context<Self>) -> Div {
        let p = self.palette();
        let visible_rows = self.visible_rows();
        let list_h = list_height(self.config.size);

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
                .child("Clipboard history is empty")
        } else {
            let rows: Vec<_> = hits[scroll_offset..visible_end]
                .iter()
                .enumerate()
                .map(|(offset, &(orig_idx, text))| {
                    let idx = scroll_offset + offset;
                    let is_selected = idx == selected_index;
                    let preview = ClipboardHistory::preview(text);
                    let char_meta = format!("{} chars", text.chars().count());

                    div()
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
                                        .text_sm()
                                        .text_color(rgb(0xf4f4f5))
                                        .child(preview),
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
                        )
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

        div()
            .flex()
            .flex_col()
            .size_full()
            .bg(glass(p.surface, self.config.opacity.capsule_alpha()))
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
                    .gap_2()
                    .px_3()
                    .rounded(px(10.0))
                    .bg(rgb(p.elevated))
                    .border_1()
                    .border_color(rgb(p.subtle_border))
                    .text_lg()
                    .child(
                        div()
                            .id("clip-back-btn")
                            .cursor_pointer()
                            .flex_shrink_0()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.view_mode = ViewMode::Launcher;
                                this.input.clear();
                                this.recompute_matches();
                                cx.notify();
                            }))
                            .px_2()
                            .py_0p5()
                            .rounded_md()
                            .bg(rgb(p.hover))
                            .text_xs()
                            .text_color(rgb(p.accent))
                            .child("←"),
                    )
                    .child(query_display)
                    .child(
                        div()
                            .id("clip-clear-btn")
                            .cursor_pointer()
                            .flex_shrink_0()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.clipboard.clear();
                                save_clipboard_history(&this.clipboard);
                                this.selected_index = 0;
                                this.scroll_offset = 0;
                                cx.notify();
                            }))
                            .text_xs()
                            .text_color(rgb(0x71717a))
                            .child("Clear all"),
                    ),
            )
            .child(list_el)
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
                            .child("Back"),
                    ),
            )
    }

}
