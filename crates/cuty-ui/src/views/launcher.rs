use cuty_core::{ItemAction, ResolvedEntry};
use cuty_platform::BluetoothState;
use gpui::*;

use crate::components::{render_highlighted_title, render_row_icon};
use crate::theme::*;
use crate::CutyLauncher;

impl CutyLauncher {
    pub(crate) fn render_result_row(
        &self,
        idx: usize,
        entry: &ResolvedEntry,
        is_selected: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let p = self.palette();
        let item = &entry.item;
        let icon_el = render_row_icon(item, self.icons.get(&item.id), p);

        let subtitle_el: AnyElement = if item.action == ItemAction::ToggleBluetooth {
            let (label, dot_color, bg_color, border_color, text_color) =
                if self.bt_busy && self.bt_state.is_none() {
                    ("Checking...", 0x71717a, p.elevated, p.subtle_border, 0xa1a1aa)
                } else if self.bt_busy {
                    (
                        if self.bt_state == Some(BluetoothState::On) {
                            "Turning off..."
                        } else {
                            "Turning on..."
                        },
                        p.accent,
                        p.elevated,
                        p.active_row_border,
                        p.accent,
                    )
                } else {
                    match self.bt_state {
                        Some(BluetoothState::On) => {
                            ("ON", 0x34d399, p.active_row_bg, p.active_row_border, 0x34d399)
                        }
                        Some(BluetoothState::Off) => {
                            ("OFF", 0x71717a, p.elevated, p.subtle_border, 0xa1a1aa)
                        }
                        Some(BluetoothState::Unavailable) => {
                            ("Unavailable", 0x52525b, p.elevated, p.subtle_border, 0x71717a)
                        }
                        None => ("System", 0x71717a, p.elevated, p.subtle_border, 0x71717a),
                    }
                };

            div()
                .flex()
                .items_center()
                .gap_1p5()
                .px_2()
                .py_0p5()
                .rounded_full()
                .bg(rgb(bg_color))
                .border_1()
                .border_color(rgb(border_color))
                .child(div().size(px(6.0)).rounded_full().bg(rgb(dot_color)))
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(text_color))
                        .child(label),
                )
                .into_any_element()
        } else {
            div()
                .text_xs()
                .text_color(if is_selected {
                    rgb(0xa1a1aa)
                } else {
                    rgb(0x63636e)
                })
                .child(item.subtitle.clone())
                .into_any_element()
        };

        let right_meta = if is_selected {
            div()
                .flex()
                .flex_shrink_0()
                .items_center()
                .gap_2()
                .child(subtitle_el)
                .child(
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
        } else {
            div()
                .flex()
                .flex_shrink_0()
                .items_center()
                .child(subtitle_el)
        };

        div()
            .id(("result-row", idx))
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, _, cx| {
                this.execute_index(idx, cx);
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
                    .child(icon_el)
                    .child(render_highlighted_title(
                        &item.title,
                        &entry.matched_indices,
                        p.accent,
                    )),
            )
            .child(right_meta)
    }

    pub(crate) fn render_currency_panel(
        &self,
        query: &str,
        cards: &[(String, String, String)],
        selected_index: usize,
        cx: &mut Context<Self>,
    ) -> Div {
        let p = self.palette();
        let header_label = query.trim().to_uppercase();
        let card_elements = cards
            .iter()
            .enumerate()
            .map(|(idx, (name, amount, rate_note))| {
                let is_selected = idx == selected_index;
                let accent = match idx {
                    0 => rgb(0x34d399), // Oficial
                    1 => rgb(0x38bdf8), // Blue
                    _ => rgb(0xc084fc), // Cripto
                };
                let short_name = name.strip_prefix("Dólar ").unwrap_or(name);

                div()
                    .id(("fx-card", idx))
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.execute_index(idx, cx);
                    }))
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .justify_between()
                    .p_3()
                    .rounded_lg()
                    .bg(if is_selected {
                        rgb(p.active_row_bg)
                    } else {
                        rgb(p.hover)
                    })
                    .hover(move |style| {
                        if is_selected {
                            style
                        } else {
                            style.bg(rgb(p.elevated))
                        }
                    })
                    .border_1()
                    .border_color(if is_selected {
                        accent
                    } else {
                        rgb(p.subtle_border)
                    })
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_1p5()
                                    .child(div().size(px(6.0)).rounded_full().bg(accent))
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(rgb(0xe4e4e7))
                                            .child(short_name.to_owned()),
                                    ),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(0x71717a))
                                    .child("VENTA"),
                            ),
                    )
                    .child(
                        div()
                            .overflow_hidden()
                            .text_xl()
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(0xf4f4f5))
                            .child(amount.clone()),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .pt_1()
                            .border_t_1()
                            .border_color(rgb(p.subtle_border))
                            .child(
                                div()
                                    .overflow_hidden()
                                    .text_xs()
                                    .text_color(rgb(0x71717a))
                                    .child(rate_note.clone()),
                            )
                            .child(div().text_xs().text_color(accent).child(if is_selected {
                                "↵"
                            } else {
                                ""
                            })),
                    )
            });

        div()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .h(px(CURRENCY_PANEL_HEIGHT))
            .w_full()
            .gap_2()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px_1()
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(0xa1a1aa))
                            .child(format!("ARGENTINA USD · {header_label}")),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(0x71717a))
                            .child("dolarapi.com · ↑↓ Select · ↵ Copy"),
                    ),
            )
            .child(div().flex().flex_1().gap_2().children(card_elements))
    }

    pub(crate) fn render_calculator_card(
        &self,
        expression: &str,
        result: &str,
        is_selected: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let p = self.palette();
        div()
            .id("calc-hero-card")
            .cursor_pointer()
            .on_click(cx.listener(|this, _, _, cx| {
                this.execute_index(0, cx);
            }))
            .flex()
            .flex_shrink_0()
            .h(px(CALC_CARD_HEIGHT))
            .w_full()
            .items_center()
            .px_5()
            .gap_4()
            .rounded_lg()
            .bg(if is_selected {
                rgb(p.active_row_bg)
            } else {
                rgb(p.hover)
            })
            .hover(move |style| {
                if is_selected {
                    style
                } else {
                    style.bg(rgb(p.elevated))
                }
            })
            .border_1()
            .border_color(if is_selected {
                rgb(p.accent)
            } else {
                rgb(p.subtle_border)
            })
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .gap_1()
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(0x71717a))
                            .child("EXPRESSION"),
                    )
                    .child(
                        div()
                            .text_xl()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(0xe4e4e7))
                            .child(expression.to_owned()),
                    ),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .w(px(1.0))
                    .h(px(48.0))
                    .bg(rgb(p.subtle_border)),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .items_end()
                    .gap_1()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(0x71717a))
                                    .child("RESULT"),
                            )
                            .child(
                                div()
                                    .px_1p5()
                                    .py_0p5()
                                    .rounded_sm()
                                    .bg(rgb(p.elevated))
                                    .text_xs()
                                    .text_color(rgb(p.accent))
                                    .child(if is_selected { "↵ Copy" } else { "Copy" }),
                            ),
                    )
                    .child(
                        div()
                            .text_2xl()
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(p.accent))
                            .child(result.to_owned()),
                    ),
            )
    }

}
