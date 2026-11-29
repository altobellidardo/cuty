use cuty_core::clipboard::ClipboardHistory;
use cuty_platform::{copy_to_clipboard, launch_target};
use gpui::prelude::FluentBuilder;
use gpui::*;

use crate::components::keycap;
use crate::theme::*;
use crate::{CutyLauncher, ViewMode};

impl CutyLauncher {
    pub(crate) fn handle_qr_key_down(&mut self, key: &str, cx: &mut Context<Self>) {
        let max_visible_qr = 5usize;
        match key {
            "escape" | "backspace" => {
                self.view_mode = ViewMode::Launcher;
                self.qr_results = Vec::new();
                self.input.clear();
                self.recompute_matches();
                self.start_blink_task(cx);
            }
            "up" => {
                self.selected_index = self.selected_index.saturating_sub(1);
                if self.selected_index < self.scroll_offset {
                    self.scroll_offset = self.selected_index;
                }
            }
            "down" => {
                let count = self.qr_results.len();
                if count > 0 && self.selected_index + 1 < count {
                    self.selected_index += 1;
                    if self.selected_index >= self.scroll_offset + max_visible_qr {
                        self.scroll_offset = self.selected_index + 1 - max_visible_qr;
                    }
                }
            }
            "enter" | "return" => {
                if let Some(qr) = self.qr_results.get(self.selected_index).cloned() {
                    if copy_to_clipboard(&qr.content).is_ok() {
                        self.hide(cx);
                        return;
                    }
                }
            }
            _ => {}
        }
        cx.notify();
    }

    pub(crate) fn render_qr_result_view(&self, cx: &mut Context<Self>) -> Div {
        let p = self.palette();
        let body_h = list_height(self.config.size);
        let selected_idx = self
            .selected_index
            .min(self.qr_results.len().saturating_sub(1));

        let max_visible_qr = 5usize;
        let max_qr_offset = self.qr_results.len().saturating_sub(max_visible_qr);
        let qr_offset = self.scroll_offset.min(max_qr_offset);
        let qr_end = (qr_offset + max_visible_qr).min(self.qr_results.len());

        let body = if self.qr_results.is_empty() {
            div()
                .flex()
                .flex_col()
                .h(px(body_h))
                .flex_shrink_0()
                .items_center()
                .justify_center()
                .gap_2()
                .child(
                    div()
                        .text_sm()
                        .text_color(rgb(0xa1a1aa))
                        .child("No QR codes detected on screen"),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(rgb(0x71717a))
                        .child("Make sure a QR code is clearly visible and click Scan again"),
                )
        } else {
            let rows: Vec<_> = self.qr_results[qr_offset..qr_end]
                .iter()
                .enumerate()
                .map(|(offset, qr)| {
                    let idx = qr_offset + offset;
                    let is_selected = idx == selected_idx;
                    let is_url =
                        qr.content.starts_with("https://") || qr.content.starts_with("http://");
                    let copy_val = qr.content.clone();
                    let open_val = qr.content.clone();

                    div()
                        .id(("qr-row", idx))
                        .cursor_pointer()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.selected_index = idx;
                            if copy_to_clipboard(&copy_val).is_ok() {
                                this.hide(cx);
                            }
                        }))
                        .flex()
                        .flex_shrink_0()
                        .h(px(44.0))
                        .items_center()
                        .justify_between()
                        .gap_3()
                        .px_3()
                        .rounded_lg()
                        .border_1()
                        .border_color(if is_selected {
                            rgb(p.active_row_border)
                        } else {
                            rgb(p.subtle_border)
                        })
                        .bg(if is_selected {
                            rgb(p.active_row_bg)
                        } else {
                            rgb(p.hover)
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
                                        .px_1p5()
                                        .py_0p5()
                                        .rounded_sm()
                                        .bg(rgb(p.elevated))
                                        .text_xs()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(rgb(p.accent))
                                        .child(format!("#{}", idx + 1)),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .min_w_0()
                                        .overflow_hidden()
                                        .child(
                                            div()
                                                .overflow_hidden()
                                                .text_sm()
                                                .text_color(rgb(0xf4f4f5))
                                                .child(ClipboardHistory::preview(&qr.content)),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(rgb(0x71717a))
                                                .child(qr.region_label.clone()),
                                        ),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_shrink_0()
                                .items_center()
                                .gap_2()
                                .when(is_url, |el| {
                                    el.child(
                                        div()
                                            .id(("qr-open", idx))
                                            .cursor_pointer()
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                cx.stop_propagation();
                                                if launch_target(&open_val).is_ok() {
                                                    this.hide(cx);
                                                }
                                            }))
                                            .px_2()
                                            .py_0p5()
                                            .rounded_md()
                                            .bg(rgb(p.elevated))
                                            .border_1()
                                            .border_color(rgb(p.subtle_border))
                                            .text_xs()
                                            .text_color(rgb(p.accent))
                                            .child("Open ↗"),
                                    )
                                })
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(rgb(p.accent))
                                        .child(if is_selected { "↵ Copy" } else { "Copy" }),
                                ),
                        )
                })
                .collect();

            div()
                .flex()
                .flex_col()
                .h(px(body_h))
                .flex_shrink_0()
                .overflow_hidden()
                .gap_2()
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
                    .justify_between()
                    .px_3()
                    .rounded(px(10.0))
                    .bg(rgb(p.elevated))
                    .border_1()
                    .border_color(rgb(p.subtle_border))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .id("qr-back-btn")
                                    .cursor_pointer()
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
                                    .child("← Back"),
                            )
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(0xf4f4f5))
                                    .child("Screen QR Code Reader"),
                            ),
                    )
                    .child(
                        div()
                            .id("qr-scan-again")
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.start_qr_scan(cx);
                            }))
                            .px_2()
                            .py_0p5()
                            .rounded_md()
                            .bg(rgb(p.active_row_bg))
                            .border_1()
                            .border_color(rgb(p.active_row_border))
                            .text_xs()
                            .text_color(rgb(p.accent))
                            .child("Scan again"),
                    ),
            )
            .child(body)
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
                    .child(format!("{} QR code(s) found", self.qr_results.len()))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(keycap("↵", p))
                            .child("Copy")
                            .child(keycap("Esc", p))
                            .child("Back"),
                    ),
            )
    }

}
