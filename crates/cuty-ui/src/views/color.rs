use cuty_core::color::RgbColor;
use cuty_platform::copy_to_clipboard;
use gpui::*;

use crate::components::keycap;
use crate::theme::*;
use crate::{CutyLauncher, ViewMode};

impl CutyLauncher {
    pub(crate) fn handle_color_key_down(&mut self, key: &str, cx: &mut Context<Self>) {
        match key {
            "escape" | "backspace" => {
                self.view_mode = ViewMode::Launcher;
                self.input.clear();
                self.recompute_matches();
                self.start_blink_task(cx);
            }
            "up" => self.selected_index = self.selected_index.saturating_sub(1),
            "down" => {
                if self.selected_index < 2 {
                    self.selected_index += 1;
                }
            }
            "enter" | "return" => {
                if let Some(color) = self.picked_color {
                    let val = match self.selected_index {
                        0 => color.to_hex(),
                        1 => color.to_rgb_string(),
                        _ => color.to_hsl_string(),
                    };
                    if copy_to_clipboard(&val).is_ok() {
                        self.hide(cx);
                        return;
                    }
                }
            }
            _ => {}
        }
        cx.notify();
    }

    pub(crate) fn render_color_result_view(&self, cx: &mut Context<Self>) -> Div {
        let p = self.palette();
        let body_h = list_height(self.config.size);
        let color = self.picked_color.unwrap_or(RgbColor {
            r: 56,
            g: 189,
            b: 248,
        });
        let formats = [
            ("HEX", color.to_hex()),
            ("RGB", color.to_rgb_string()),
            ("HSL", color.to_hsl_string()),
        ];
        let selected_idx = self.selected_index.min(2);

        let format_rows: Vec<_> = formats
            .into_iter()
            .enumerate()
            .map(|(idx, (label, val))| {
                let is_selected = idx == selected_idx;
                let copy_val = val.clone();
                div()
                    .id(("color-fmt", idx))
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if copy_to_clipboard(&copy_val).is_ok() {
                            this.hide(cx);
                        }
                    }))
                    .flex()
                    .flex_shrink_0()
                    .h(px(40.0))
                    .items_center()
                    .justify_between()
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
                            .items_center()
                            .gap_3()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(0x71717a))
                                    .child(label),
                            )
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(0xf4f4f5))
                                    .child(val),
                            ),
                    )
                    .child(div().text_xs().text_color(rgb(p.accent)).child(if is_selected {
                        "↵ Copy"
                    } else {
                        "Copy"
                    }))
            })
            .collect();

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
                                    .id("color-back-btn")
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
                                    .child("Color Picker"),
                            ),
                    )
                    .child(
                        div()
                            .id("color-pick-again")
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.start_color_pick(cx);
                            }))
                            .px_2()
                            .py_0p5()
                            .rounded_md()
                            .bg(rgb(p.active_row_bg))
                            .border_1()
                            .border_color(rgb(p.active_row_border))
                            .text_xs()
                            .text_color(rgb(p.accent))
                            .child("Pick another"),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .h(px(body_h))
                    .flex_shrink_0()
                    .overflow_hidden()
                    .gap_3()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_4()
                            .p_3()
                            .rounded_lg()
                            .bg(rgb(p.hover))
                            .border_1()
                            .border_color(rgb(p.subtle_border))
                            .child(
                                div()
                                    .size(px(48.0))
                                    .rounded_lg()
                                    .bg(rgb(color.as_u32()))
                                    .border_1()
                                    .border_color(rgb(p.inner_border)),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap_0p5()
                                    .child(
                                        div()
                                            .text_xl()
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(rgb(0xf4f4f5))
                                            .child(color.to_hex()),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(rgb(0x71717a))
                                            .child("Click any format or press Enter to copy"),
                                    ),
                            ),
                    )
                    .child(div().flex().flex_col().gap_1p5().children(format_rows)),
            )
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
                    .child("Picked from screen pixel")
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
