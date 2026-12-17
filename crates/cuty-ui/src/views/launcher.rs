use std::ops::Range;
use std::time::Duration;

use cuty_core::{
    ItemAction, ResolvedEntry, link_subtitle,
    translate::{detect_es_en_pair, parse_translate_query},
};
use cuty_platform::{BluetoothState, instant::FetchedInstantAnswer};
use gpui::prelude::FluentBuilder;
use gpui::*;
use gpui_scroll::{ScrollableExt, ScrollbarLayout};

use crate::components::{
    caret, ease_out_cubic, enter_action_label, keycap, render_highlighted_title, render_row_icon,
    status_pill,
};
use crate::icons::{IconName, render_inline_icon, render_vector_badge};
use crate::theme::*;
use crate::{ContextAction, CutyLauncher};

const BUBBLE_TRANSITION_MS: u64 = 280;

fn merge_join_progress(delta: f32, is_merging: bool) -> f32 {
    if is_merging {
        ease_out_cubic((delta / 0.55).clamp(0.0, 1.0))
    } else {
        1.0 - ease_out_cubic(((delta - 0.45) / 0.55).clamp(0.0, 1.0))
    }
}

fn merge_inflate_progress(delta: f32, is_merging: bool) -> f32 {
    if is_merging {
        ease_out_cubic(((delta - 0.45) / 0.55).clamp(0.0, 1.0))
    } else {
        1.0 - ease_out_cubic((delta / 0.55).clamp(0.0, 1.0))
    }
}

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
        let icon_el = if item.action == ItemAction::ToggleMute {
            let icon = match self.audio_state {
                Some(state) if !state.muted => IconName::VolumeOn,
                _ => IconName::VolumeOff,
            };
            render_vector_badge(icon, p)
        } else {
            render_row_icon(item, self.icons.get(&item.id), p)
        };

        let subtitle_el: AnyElement = if item.action == ItemAction::ToggleBluetooth {
            let (label, dot_color, bg_color, border_color, text_color) =
                if self.bt_busy && self.bt_state.is_none() {
                    ("Checking...", p.text_muted, p.elevated, p.subtle_border, p.text_secondary)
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
                            ("ON", p.success, p.active_row_bg, p.active_row_border, p.success)
                        }
                        Some(BluetoothState::Off) => {
                            ("OFF", p.text_muted, p.elevated, p.subtle_border, p.text_secondary)
                        }
                        Some(BluetoothState::Unavailable) => {
                            ("Unavailable", 0x52525b, p.elevated, p.subtle_border, p.text_muted)
                        }
                        None => ("System", p.text_muted, p.elevated, p.subtle_border, p.text_muted),
                    }
                };

            status_pill(label, dot_color, bg_color, border_color, text_color).into_any_element()
        } else if item.action == ItemAction::ToggleMute {
            let (label, dot_color, bg_color, border_color, text_color): (
                String,
                u32,
                u32,
                u32,
                u32,
            ) = if self.audio_busy && self.audio_state.is_none() {
                (
                    "Checking...".to_owned(),
                    p.text_muted,
                    p.elevated,
                    p.subtle_border,
                    p.text_secondary,
                )
            } else if let Some(state) = self.audio_state {
                if state.muted {
                    (
                        "MUTED".to_owned(),
                        p.danger,
                        p.elevated,
                        p.danger_border,
                        p.danger_text,
                    )
                } else {
                    (
                        format!("{}%", state.volume_percent),
                        p.success,
                        p.active_row_bg,
                        p.active_row_border,
                        p.success,
                    )
                }
            } else {
                (
                    "Audio".to_owned(),
                    p.text_muted,
                    p.elevated,
                    p.subtle_border,
                    p.text_secondary,
                )
            };

            status_pill(label, dot_color, bg_color, border_color, text_color).into_any_element()
        } else {
            div()
                .text_xs()
                .text_color(if is_selected {
                    rgb(p.text_secondary)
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
                rgba(p.selected_border)
            } else {
                rgba(0x00000000)
            })
            .bg(if is_selected {
                glass(p.active_row_bg, 0xB8)
            } else {
                rgba(0x00000000)
            })
            .when(!self.suppress_row_hover && !is_selected, |el| {
                el.hover(move |style| style.bg(rgba(p.hover_overlay)))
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
                            })
                            .map(|el| {
                                if is_selected && self.is_visible {
                                    el.with_animation(
                                        ("launcher-accent", self.launcher_selection_revision),
                                        Animation::new(Duration::from_millis(95))
                                            .with_easing(ease_out_cubic),
                                        |el, delta| el.h(px(6.0 + delta * 10.0)),
                                    )
                                    .into_any_element()
                                } else {
                                    el.into_any_element()
                                }
                            }),
                    )
                    .child(icon_el)
                    .child(render_highlighted_title(
                        &item.title,
                        &entry.matched_indices,
                        p,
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
                                            .text_color(rgb(p.text_primary))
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
                            .text_color(rgb(p.text_primary))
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
                            .text_color(rgb(p.text_primary))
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


    pub(crate) fn render_launcher_view(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let p = self.palette();
            self.maybe_refresh_bluetooth(cx);
            self.maybe_refresh_audio(cx);
            let visible_rows = self.visible_rows();
            let list_h = list_height(self.config.size);
            let total_matches = self.matches.len();

            let selected_index = if total_matches == 0 {
                0
            } else {
                self.selected_index.min(total_matches - 1)
            };

            let placeholder_text = match &self.pending_query_link {
                Some(ql) => format!("Search {}... (Enter empty to open home)", ql.name),
                None => "Search apps, commands, or math...".to_owned(),
            };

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
                            .text_color(rgb(0x8e8e99))
                            .child(placeholder_text),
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
                    .child(div().text_color(rgb(p.text_primary)).child(full_visual))
                    .child(overlay)
            };

            let calc_hero = self.matches.first().and_then(|entry| {
                if entry.item.id.starts_with("calc:")
                    && let ItemAction::CopyToClipboard(val) = &entry.item.action
                {
                    return Some((self.input.text().trim().to_owned(), val.clone()));
                }
                None
            });

            let translate_hero = parse_translate_query(self.input.text()).map(|src| {
                let (from_lang, to_lang) = detect_es_en_pair(src);
                let cached = self.translate_cache.get(src).cloned();
                (src.to_owned(), from_lang, to_lang, cached)
            });

            let instant_hero: Option<FetchedInstantAnswer> = if self
                .matches
                .last()
                .is_some_and(|e| e.item.id.starts_with("instant:"))
            {
                let key = self.input.text().trim().to_ascii_lowercase();
                self.instant_cache.get(&key).and_then(|opt| opt.clone())
            } else {
                None
            };

            let currency_cards: Option<Vec<(String, String, String)>> = if self.matches.len() >= 3
                && self.matches[0].item.id.starts_with("fx:")
                && self.matches[1].item.id.starts_with("fx:")
                && self.matches[2].item.id.starts_with("fx:")
            {
                Some(
                    self.matches[..3]
                        .iter()
                        .map(|entry| {
                            let name = entry
                                .item
                                .id
                                .strip_prefix("fx:")
                                .unwrap_or(&entry.item.title)
                                .to_owned();
                            let amount = entry
                                .item
                                .title
                                .strip_prefix(&name)
                                .map(str::trim)
                                .unwrap_or(&entry.item.title)
                                .to_owned();
                            let rate_note = entry
                                .item
                                .subtitle
                                .split('·')
                                .next()
                                .unwrap_or(&entry.item.subtitle)
                                .trim()
                                .to_owned();
                            (name, amount, rate_note)
                        })
                        .collect(),
                )
            } else {
                None
            };

            let results_list = if let Some(ql) = &self.pending_query_link {
                let trimmed = self.input.text().trim();
                let host = link_subtitle(&ql.template);
                let preview_title = if trimmed.is_empty() {
                    format!("Open {}", ql.name)
                } else {
                    format!("Search {} for \"{trimmed}\"", ql.name)
                };
                let preview_subtitle = if trimmed.is_empty() {
                    format!("{host} · Home")
                } else {
                    host
                };
                let preview_icon: AnyElement = if let Some(path) = self.icons.get(&ql.id) {
                    img(path.clone())
                        .size(px(20.0))
                        .rounded_sm()
                        .flex_shrink_0()
                        .into_any_element()
                } else {
                    render_vector_badge(IconName::Link, p)
                };

                div()
                    .flex()
                    .flex_col()
                    .h(px(list_h))
                    .flex_shrink_0()
                    .overflow_hidden()
                    .gap(px(ROW_GAP))
                    .child(
                        div()
                            .id("pending-query-preview")
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.execute_pending_query_link(cx);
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
                            .border_color(rgba(p.selected_border))
                            .bg(glass(p.active_row_bg, 0xB8))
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
                                            .bg(rgb(p.accent)),
                                    )
                                    .child(preview_icon)
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(rgb(p.text_primary))
                                            .child(preview_title),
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
                                            .text_color(rgb(0xa1a1aa))
                                            .child(preview_subtitle),
                                    )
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
                                    ),
                            ),
                    )
                    .into_any_element()
            } else if total_matches == 0 {
                div()
                    .flex()
                    .flex_col()
                    .h(px(list_h))
                    .flex_shrink_0()
                    .items_center()
                    .justify_center()
                    .gap_1()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(p.text_secondary))
                            .child("No matching results"),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(p.text_muted))
                            .child("Try an app name, math expression, or command"),
                    )
                    .into_any_element()
            } else if let Some(cards) = currency_cards {
                let extra_count = visible_rows.saturating_sub(4).max(2);
                let extra_rows: Vec<_> = self
                    .matches
                    .iter()
                    .enumerate()
                    .skip(3)
                    .take(extra_count)
                    .map(|(idx, entry)| self.render_result_row(idx, entry, idx == selected_index, cx))
                    .collect();

                div()
                    .flex()
                    .flex_col()
                    .h(px(list_h))
                    .flex_shrink_0()
                    .overflow_hidden()
                    .gap(px(8.0))
                    .child(self.render_currency_panel(
                        self.input.text(),
                        &cards,
                        selected_index,
                        cx,
                    ))
                    .child(div().flex().flex_col().gap(px(ROW_GAP)).children(extra_rows))
                    .into_any_element()
            } else if let Some((src, from_lang, to_lang, cached)) = translate_hero {
                let extra_count = visible_rows.saturating_sub(3).max(2);
                let extra_rows: Vec<_> = self
                    .matches
                    .iter()
                    .enumerate()
                    .skip(1)
                    .take(extra_count)
                    .map(|(idx, entry)| self.render_result_row(idx, entry, idx == selected_index, cx))
                    .collect();

                div()
                    .flex()
                    .flex_col()
                    .h(px(list_h))
                    .flex_shrink_0()
                    .overflow_hidden()
                    .gap(px(8.0))
                    .child(self.render_translator_card(
                        &src,
                        from_lang,
                        to_lang,
                        cached.as_ref(),
                        selected_index == 0,
                        cx,
                    ))
                    .child(div().flex().flex_col().gap(px(ROW_GAP)).children(extra_rows))
                    .into_any_element()
            } else if let Some(fetched) = instant_hero {
                let instant_idx = self.matches.len().saturating_sub(1);
                let top_count = visible_rows.saturating_sub(4).max(1);
                let top_rows: Vec<_> = self.matches[..instant_idx]
                    .iter()
                    .enumerate()
                    .take(top_count)
                    .map(|(idx, entry)| self.render_result_row(idx, entry, idx == selected_index, cx))
                    .collect();

                div()
                    .flex()
                    .flex_col()
                    .h(px(list_h))
                    .flex_shrink_0()
                    .overflow_hidden()
                    .justify_between()
                    .gap(px(8.0))
                    .when(!top_rows.is_empty(), |el| {
                        el.child(div().flex().flex_col().gap(px(ROW_GAP)).children(top_rows))
                    })
                    .child(self.render_instant_answer_card(
                        &fetched,
                        instant_idx,
                        selected_index == instant_idx,
                        cx,
                    ))
                    .into_any_element()
            } else if let Some((expr, result)) = calc_hero {
                let extra_count = visible_rows.saturating_sub(3).max(3);
                let extra_rows: Vec<_> = self
                    .matches
                    .iter()
                    .enumerate()
                    .skip(1)
                    .take(extra_count)
                    .map(|(idx, entry)| self.render_result_row(idx, entry, idx == selected_index, cx))
                    .collect();

                div()
                    .flex()
                    .flex_col()
                    .h(px(list_h))
                    .flex_shrink_0()
                    .overflow_hidden()
                    .gap(px(8.0))
                    .child(self.render_calculator_card(&expr, &result, selected_index == 0, cx))
                    .child(div().flex().flex_col().gap(px(ROW_GAP)).children(extra_rows))
                    .into_any_element()
            } else if !self.input.text().trim().is_empty()
                && total_matches == 1
                && self
                    .matches
                    .first()
                    .is_some_and(|entry| entry.item.id.starts_with("web:"))
            {
                let only_row = self.render_result_row(0, &self.matches[0], selected_index == 0, cx);
                div()
                    .id("launcher-results-empty-wrap")
                    .flex()
                    .flex_col()
                    .h(px(list_h))
                    .flex_shrink_0()
                    .overflow_hidden()
                    .child(only_row)
                    .child(
                        div()
                            .flex()
                            .flex_1()
                            .flex_col()
                            .items_center()
                            .justify_center()
                            .gap_2()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .size(px(36.0))
                                    .rounded_xl()
                                    .bg(rgb(p.elevated))
                                    .border_1()
                                    .border_color(rgb(p.subtle_border))
                                    .child(render_inline_icon(
                                        IconName::Sparkles,
                                        18.0,
                                        p.text_muted,
                                    )),
                            )
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(rgb(p.text_secondary))
                                    .child("No local matches"),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(p.text_muted))
                                    .child("Press Enter to search Google"),
                            ),
                    )
                    .into_any_element()
            } else {
                let list = uniform_list(
                    "launcher-results",
                    total_matches,
                    cx.processor(move |this, range: Range<usize>, _window, cx| {
                        range
                            .filter_map(|idx| {
                                this.matches.get(idx).map(|entry| {
                                    div()
                                        .w_full()
                                        .pb(px(ROW_GAP))
                                        .child(this.render_result_row(
                                            idx,
                                            entry,
                                            idx == selected_index,
                                            cx,
                                        ))
                                        .into_any_element()
                                })
                            })
                            .collect()
                    }),
                )
                .size_full()
                .track_scroll(self.launcher_list_scroll.clone())
                .vertical_scrollbar("launcher-results-sb", &self.launcher_list_scroll)
                .scrollbar_w(5.0, 8.0)
                .scrollbar_rounded(999.0)
                .scrollbar_auto_hide(true)
                .scrollbar_layout(ScrollbarLayout::Reserved);

                div()
                    .id("launcher-results-wrap")
                    .flex()
                    .flex_col()
                    .h(px(list_h))
                    .flex_shrink_0()
                    .overflow_hidden()
                    .on_mouse_move(cx.listener(|this, _, _, cx| {
                        if this.suppress_row_hover {
                            this.suppress_row_hover = false;
                            cx.notify();
                        }
                    }))
                    .child(list)
                    .into_any_element()
            };

            let status_label = if let Some(ql) = &self.pending_query_link {
                ql.name.clone()
            } else if self.instant_pending.is_some() && total_matches > 0 {
                format!("{}/{} · Looking up...", selected_index + 1, total_matches)
            } else if total_matches == 0 {
                "0".to_owned()
            } else {
                format!("{}/{}", selected_index + 1, total_matches)
            };
            let enter_label = if self.pending_query_link.is_some() {
                if self.input.text().trim().is_empty() {
                    "Open Home"
                } else {
                    "Search"
                }
            } else {
                enter_action_label(self.matches.get(selected_index))
            };
            let context_actions = if self.pending_query_link.is_some() {
                Vec::new()
            } else {
                self.selected_context_actions()
            };
            let has_context_actions = !context_actions.is_empty();
            let show_action_menu = self.action_menu_open && has_context_actions;

            let footer_hints = if self.pending_query_link.is_some() {
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(keycap("↵", p))
                    .child(enter_label)
                    .child(keycap("Esc", p))
                    .child("Back")
            } else if show_action_menu {
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(keycap("↑↓", p))
                    .child("Select")
                    .child(keycap("↵", p))
                    .child("Run")
                    .child(keycap("Esc", p))
                    .child("Back")
            } else if has_context_actions {
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(keycap("Tab", p))
                    .child("Actions")
                    .child(keycap("↵", p))
                    .child(enter_label)
                    .child(keycap("Esc", p))
                    .child("Hide")
            } else {
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(keycap("Alt+Space", p))
                    .child("Toggle")
                    .child(keycap("↵", p))
                    .child(enter_label)
                    .child(keycap("Esc", p))
                    .child("Hide")
            };

            let clock_badge = self.clock.active_badge_text().map(|badge_text| {
                let target_tab = if self.clock.is_timer_running() || self.clock.timer_finished {
                    crate::views::timer::ClockTab::Timer
                } else {
                    crate::views::timer::ClockTab::Stopwatch
                };
                let finished = self.clock.timer_finished;
                div()
                    .id("launcher-clock-badge")
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.open_clock_view(target_tab, cx);
                    }))
                    .px_2()
                    .py_0p5()
                    .rounded_full()
                    .bg(rgb(p.active_row_bg))
                    .border_1()
                    .border_color(if finished {
                        rgb(p.danger)
                    } else {
                        rgb(p.active_row_border)
                    })
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(if finished {
                        rgb(p.danger)
                    } else {
                        rgb(p.accent)
                    })
                    .child(badge_text)
            });

            let footer = match &self.error_message {
                Some(err) => div()
                    .flex()
                    .items_center()
                    .text_xs()
                    .text_color(rgb(p.danger))
                    .child(err.clone()),
                None => div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .text_xs()
                    .text_color(rgb(p.text_muted))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(div().size(px(6.0)).rounded_full().bg(rgb(p.accent)))
                            .child(
                                div()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(p.text_secondary))
                                    .child("cuty"),
                            )
                            .child(div().text_color(rgb(p.text_muted)).child("·"))
                            .child(status_label)
                            .children(clock_badge),
                    )
                    .child(footer_hints),
            };

            let action_menu_overlay = if show_action_menu {
                let selected_title = self
                    .matches
                    .get(selected_index)
                    .map(|e| e.item.title.clone())
                    .unwrap_or_default();
                let active_idx = self.action_menu_index.min(context_actions.len() - 1);
                let action_rows: Vec<_> = context_actions
                    .iter()
                    .enumerate()
                    .map(|(idx, &action)| {
                        self.render_context_action_row(idx, action, idx == active_idx, cx)
                    })
                    .collect();

                Some(
                    div()
                        .id("context-menu-backdrop")
                        .absolute()
                        .inset_0()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                this.action_menu_open = false;
                                this.action_menu_index = 0;
                                this.action_menu_confirm_delete = false;
                                cx.stop_propagation();
                                cx.notify();
                            }),
                        )
                        .child(
                            div()
                                .absolute()
                                .right(px(12.0))
                                .bottom(px(FOOTER_HEIGHT + 16.0))
                                .w(px(252.0))
                                .flex()
                                .flex_col()
                                .gap_1()
                                .p_1p5()
                                .rounded_lg()
                                .bg(glass(p.surface, 0xF4))
                                .border_1()
                                .border_color(rgba(p.selected_border))
                                .shadow(floating_shadows())
                                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .gap_2()
                                        .px_2()
                                        .py_1()
                                        .border_b_1()
                                        .border_color(rgba(p.divider))
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w_0()
                                                .overflow_hidden()
                                                .text_xs()
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(rgb(p.text_primary))
                                                .child(selected_title),
                                        )
                                        .child(
                                            div()
                                                .flex_shrink_0()
                                                .text_xs()
                                                .text_color(rgb(p.text_muted))
                                                .child("Actions"),
                                        ),
                                )
                                .children(action_rows)
                                .with_animation(
                                    ("context-menu-enter", self.action_menu_revision),
                                    Animation::new(Duration::from_millis(140))
                                        .with_easing(ease_out_cubic),
                                    |el, delta| {
                                        el.opacity(delta).bottom(px(
                                            FOOTER_HEIGHT + 16.0 - (1.0 - delta) * 4.0,
                                        ))
                                    },
                                ),
                        ),
                )
            } else {
                None
            };

            let query_pill = self.pending_query_link.as_ref().map(|ql| {
                div()
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .gap_1p5()
                    .px_2()
                    .py_0p5()
                    .rounded_md()
                    .bg(rgb(p.active_row_bg))
                    .border_1()
                    .border_color(rgb(p.accent))
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(p.accent))
                    .child(ql.name.clone())
            });

            let is_merging = self.pending_subview.is_some();
            let is_splitting = !is_merging && self.returned_from_subview;
            let anim_id = if is_merging {
                ("launcher-merge", self.merge_transition_revision)
            } else {
                ("launcher-split", self.view_transition_revision)
            };

            let top_capsule = div()
                .flex()
                .flex_shrink_0()
                .h(px(HEADER_HEIGHT))
                .items_center()
                .gap_3()
                .px_4()
                .rounded_tl(px(24.0))
                .rounded_tr(px(24.0))
                .rounded_bl(px(24.0))
                .rounded_br(px(24.0))
                .bg(glass(p.surface, self.config.capsule_alpha()))
                .border_1()
                .border_color(rgba(p.selected_border))
                .shadow(floating_shadows())
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
                .child(
                    div()
                        .flex()
                        .flex_1()
                        .min_w_0()
                        .items_center()
                        .gap_3()
                        .text_lg()
                        .children(query_pill)
                        .child(
                            div()
                                .flex_shrink_0()
                                .font_weight(FontWeight::BOLD)
                                .text_color(rgb(p.accent))
                                .child("›"),
                        )
                        .child(query_display)
                        .map(|el| {
                            if is_merging || is_splitting {
                                el.with_animation(
                                    ("capsule-inner", anim_id.1 * 2 + usize::from(is_merging)),
                                    Animation::new(Duration::from_millis(BUBBLE_TRANSITION_MS)),
                                    move |el, delta| {
                                        let alpha = if is_merging {
                                            (1.0 - delta * 2.5).max(0.0)
                                        } else {
                                            ((delta - 0.55) / 0.45).clamp(0.0, 1.0)
                                        };
                                        el.opacity(alpha)
                                    },
                                )
                                .into_any_element()
                            } else {
                                el.into_any_element()
                            }
                        }),
                )
                .map(|el| {
                    if is_merging || is_splitting {
                        el.with_animation(
                            ("capsule-edge", anim_id.1 * 2 + usize::from(is_merging)),
                            Animation::new(Duration::from_millis(BUBBLE_TRANSITION_MS)),
                            move |el, delta| {
                                let j = merge_join_progress(delta, is_merging);
                                let m = merge_inflate_progress(delta, is_merging);
                                let r = px((1.0 - m) * 24.0);
                                let top_r = px(24.0 - m * (24.0 - INNER_RADIUS));
                                el.h(px(HEADER_HEIGHT + j * DETACHED_GAP))
                                    .rounded_tl(top_r)
                                    .rounded_tr(top_r)
                                    .rounded_bl(r)
                                    .rounded_br(r)
                                    .border_b(px(1.0 - m))
                            },
                        )
                        .into_any_element()
                    } else {
                        el.into_any_element()
                    }
                });

            let bottom_sheet = div()
                .relative()
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .bg(glass(p.surface, self.config.sheet_alpha()))
                .border_1()
                .border_color(rgba(p.selected_border))
                .rounded_tl(px(INNER_RADIUS))
                .rounded_tr(px(INNER_RADIUS))
                .rounded_bl(px(INNER_RADIUS))
                .rounded_br(px(INNER_RADIUS))
                .shadow(floating_shadows())
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
                .p(px(OUTER_PADDING))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_h_0()
                        .gap(px(SECTION_GAP))
                        .child(results_list)
                        .child(
                            div()
                                .flex()
                                .flex_shrink_0()
                                .h(px(FOOTER_HEIGHT))
                                .items_center()
                                .pt_2()
                                .border_t_1()
                                .border_color(rgba(p.divider))
                                .child(div().w_full().child(footer)),
                        )
                        .map(|el| {
                            if is_merging || is_splitting {
                                el.with_animation(
                                    ("sheet-inner", anim_id.1 * 2 + usize::from(is_merging)),
                                    Animation::new(Duration::from_millis(BUBBLE_TRANSITION_MS)),
                                    move |el, delta| {
                                        let alpha = if is_merging {
                                            (1.0 - delta * 2.5).max(0.0)
                                        } else {
                                            ((delta - 0.55) / 0.45).clamp(0.0, 1.0)
                                        };
                                        el.opacity(alpha)
                                    },
                                )
                                .into_any_element()
                            } else {
                                el.into_any_element()
                            }
                        }),
                )
                .children(action_menu_overlay)
                .map(|el| {
                    if is_merging || is_splitting {
                        el.with_animation(
                            ("sheet-edge", anim_id.1 * 2 + usize::from(is_merging)),
                            Animation::new(Duration::from_millis(BUBBLE_TRANSITION_MS)),
                            move |el, delta| {
                                let m = merge_inflate_progress(delta, is_merging);
                                let r = px((1.0 - m) * INNER_RADIUS);
                                el.rounded_tl(r)
                                    .rounded_tr(r)
                                    .border_t(px(1.0 - m))
                            },
                        )
                        .into_any_element()
                    } else {
                        el.into_any_element()
                    }
                });

            if self.is_zen_collapsed() {
                const ZEN_CHIPS: [(&str, IconName); 6] = [
                    ("Notes", IconName::Notes),
                    ("Clipboard", IconName::Clipboard),
                    ("Timer", IconName::Timer),
                    ("Shot", IconName::Screenshot),
                    ("Color", IconName::Pipette),
                    ("Settings", IconName::Settings),
                ];

                let tiles = ZEN_CHIPS.into_iter().enumerate().map(|(idx, (label, icon))| {
                    let is_active = idx == self.zen_chip_index;
                    div()
                        .id(("zen-chip", idx))
                        .cursor_pointer()
                        .flex()
                        .flex_1()
                        .flex_col()
                        .items_center()
                        .justify_center()
                        .gap_2()
                        .h(px(90.0))
                        .rounded(px(14.0))
                        .bg(if is_active {
                            rgb(p.active_row_bg)
                        } else {
                            rgba(0x00000000)
                        })
                        .border_1()
                        .border_color(if is_active {
                            rgb(p.active_row_border)
                        } else {
                            rgb(p.subtle_border)
                        })
                        .hover(move |s| {
                            if is_active {
                                s
                            } else {
                                s.bg(rgba(p.hover_overlay))
                            }
                        })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.execute_zen_chip(idx, cx);
                        }))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_center()
                                .size(px(38.0))
                                .rounded_xl()
                                .bg(if is_active {
                                    rgba((p.accent << 8) | 0x26)
                                } else {
                                    rgb(p.elevated)
                                })
                                .border_1()
                                .border_color(if is_active {
                                    rgb(p.active_row_border)
                                } else {
                                    rgb(p.subtle_border)
                                })
                                .child(render_inline_icon(
                                    icon,
                                    20.0,
                                    if is_active {
                                        p.accent
                                    } else {
                                        p.text_primary
                                    },
                                )),
                        )
                        .child(
                            div()
                                .text_xs()
                                .font_weight(if is_active {
                                    FontWeight::SEMIBOLD
                                } else {
                                    FontWeight::MEDIUM
                                })
                                .text_color(if is_active {
                                    rgb(p.accent)
                                } else {
                                    rgb(p.text_secondary)
                                })
                                .child(label),
                        )
                });

                const ZEN_BLOCK_HEIGHT: f32 = 112.0;
                let full_sheet_height = (INNER_BORDER + OUTER_PADDING) * 2.0
                    + list_height(self.config.size)
                    + SECTION_GAP
                    + FOOTER_HEIGHT;

                let zen_inner = div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .children(tiles)
                    .map(|el| {
                        if is_merging || is_splitting {
                            el.with_animation(
                                ("zen-inner", anim_id.1 * 2 + usize::from(is_merging)),
                                Animation::new(Duration::from_millis(BUBBLE_TRANSITION_MS)),
                                move |el, delta| {
                                    let alpha = if is_merging {
                                        (1.0 - delta * 2.5).max(0.0)
                                    } else {
                                        ((delta - 0.55) / 0.45).clamp(0.0, 1.0)
                                    };
                                    el.opacity(alpha)
                                },
                            )
                            .into_any_element()
                        } else {
                            el.into_any_element()
                        }
                    });

                let zen_grid = div()
                    .flex()
                    .flex_col()
                    .flex_shrink_0()
                    .h(px(ZEN_BLOCK_HEIGHT))
                    .p_2p5()
                    .rounded_tl(px(OUTER_RADIUS))
                    .rounded_tr(px(OUTER_RADIUS))
                    .rounded_bl(px(OUTER_RADIUS))
                    .rounded_br(px(OUTER_RADIUS))
                    .bg(glass(p.surface, self.config.capsule_alpha()))
                    .border_1()
                    .border_color(rgba(p.selected_border))
                    .shadow(floating_shadows())
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
                    .child(zen_inner)
                    .map(|el| {
                        if is_merging || is_splitting {
                            el.with_animation(
                                ("zen-edge", anim_id.1 * 2 + usize::from(is_merging)),
                                Animation::new(Duration::from_millis(BUBBLE_TRANSITION_MS)),
                                move |el, delta| {
                                    let m = merge_inflate_progress(delta, is_merging);
                                    let r = px((1.0 - m) * OUTER_RADIUS);
                                    let h = ZEN_BLOCK_HEIGHT
                                        + m * (full_sheet_height - ZEN_BLOCK_HEIGHT);
                                    el.h(px(h))
                                        .rounded_tl(r)
                                        .rounded_tr(r)
                                        .border_t(px(1.0 - m))
                                },
                            )
                            .into_any_element()
                        } else {
                            el.with_animation(
                                ("zen-bar-in", self.view_transition_revision),
                                Animation::new(Duration::from_millis(120))
                                    .with_easing(ease_out_cubic),
                                |el, delta| el.opacity(0.6 + delta * 0.4),
                            )
                            .into_any_element()
                        }
                    });

                return div()
                    .flex()
                    .flex_col()
                    .size_full()
                    .gap(px(DETACHED_GAP))
                    .child(top_capsule)
                    .child(zen_grid)
                    .map(|el| {
                        if is_merging || is_splitting {
                            el.with_animation(
                                anim_id,
                                Animation::new(Duration::from_millis(BUBBLE_TRANSITION_MS)),
                                move |el, delta| {
                                    let j = merge_join_progress(delta, is_merging);
                                    el.gap(px((1.0 - j) * DETACHED_GAP))
                                },
                            )
                            .into_any_element()
                        } else {
                            el.into_any_element()
                        }
                    })
                    .into_any_element();
            }

            div()
                .flex()
                .flex_col()
                .size_full()
                .gap(px(DETACHED_GAP))
                .child(top_capsule)
                .child(bottom_sheet)
                .map(|el| {
                    if is_merging || is_splitting {
                        el.with_animation(
                            anim_id,
                            Animation::new(Duration::from_millis(BUBBLE_TRANSITION_MS)),
                            move |el, delta| {
                                let j = merge_join_progress(delta, is_merging);
                                el.gap(px((1.0 - j) * DETACHED_GAP))
                            },
                        )
                        .into_any_element()
                    } else {
                        el.into_any_element()
                    }
                })
    }

    fn render_context_action_row(
        &self,
        idx: usize,
        action: ContextAction,
        is_selected: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let p = self.palette();
        let is_confirm_delete =
            action == ContextAction::DeleteQuicklink && self.action_menu_confirm_delete;
        let is_danger = action == ContextAction::DeleteQuicklink;
        let badge_text = if is_confirm_delete {
            "YES"
        } else {
            action.badge()
        };
        let label_text = if is_confirm_delete {
            "Confirm Delete?"
        } else {
            action.label()
        };

        div()
            .id(("context-action-row", idx))
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, _, cx| {
                this.action_menu_index = idx;
                this.execute_context_action(action, cx);
            }))
            .flex()
            .items_center()
            .justify_between()
            .gap_2()
            .px_2()
            .py_1p5()
            .rounded_md()
            .border_1()
            .border_color(if is_confirm_delete {
                rgb(0xf87171)
            } else if is_selected {
                rgb(p.active_row_border)
            } else {
                rgba(0x00000000)
            })
            .bg(if is_confirm_delete {
                rgba(0xdc262655)
            } else if is_selected {
                rgb(p.active_row_bg)
            } else {
                rgba(0x00000000)
            })
            .hover(move |style| {
                if is_selected || is_confirm_delete {
                    style
                } else {
                    style.bg(rgba(0xffffff12))
                }
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .px_1p5()
                            .py_0p5()
                            .rounded_sm()
                            .bg(if is_confirm_delete {
                                rgb(0xef4444)
                            } else {
                                rgb(p.elevated)
                            })
                            .border_1()
                            .border_color(if is_confirm_delete {
                                rgb(0xf87171)
                            } else if is_selected {
                                rgb(p.active_row_border)
                            } else {
                                rgb(p.subtle_border)
                            })
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(if is_confirm_delete {
                                rgb(0xffffff)
                            } else if is_danger {
                                rgb(0xf87171)
                            } else if is_selected {
                                rgb(p.accent)
                            } else {
                                rgb(0xa1a1aa)
                            })
                            .child(badge_text),
                    )
                    .child(
                        div()
                            .text_xs()
                            .font_weight(if is_selected || is_confirm_delete {
                                FontWeight::SEMIBOLD
                            } else {
                                FontWeight::MEDIUM
                            })
                            .text_color(if is_confirm_delete {
                                rgb(0xffffff)
                            } else if is_danger && is_selected {
                                rgb(p.danger_text)
                            } else if is_selected {
                                rgb(p.text_primary)
                            } else {
                                rgb(p.keycap_text)
                            })
                            .child(label_text),
                    ),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(if is_confirm_delete {
                        rgb(0xffffff)
                    } else {
                        rgb(p.accent)
                    })
                    .child(if is_selected { "↵" } else { "" }),
            )
    }

    pub(crate) fn render_translator_card(
        &self,
        source: &str,
        from_lang: &str,
        to_lang: &str,
        cached: Option<&cuty_core::translate::TranslationResult>,
        is_selected: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = self.palette();
        let dir_label = format!("{} -> {}", from_lang.to_uppercase(), to_lang.to_uppercase());
        let (main_text, main_color, is_ready) = if let Some(tr) = cached {
            (tr.translated.clone(), p.text_primary, true)
        } else if let Some(err) = &self.translate_error {
            (format!("Translation unavailable ({err})"), p.danger, false)
        } else {
            ("Translating...".to_owned(), p.text_muted, false)
        };

        div()
            .id("translator-card")
            .cursor_pointer()
            .on_click(cx.listener(|this, _, _, cx| {
                this.execute_index(0, cx);
            }))
            .flex()
            .flex_col()
            .flex_shrink_0()
            .h(px(CALC_CARD_HEIGHT))
            .justify_between()
            .px_4()
            .py_3()
            .rounded_xl()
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
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .px_1p5()
                                    .py_0p5()
                                    .rounded_sm()
                                    .bg(rgb(p.elevated))
                                    .border_1()
                                    .border_color(rgb(p.active_row_border))
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(p.accent))
                                    .child(dir_label),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(p.text_muted))
                                    .child(source.to_owned()),
                            ),
                    )
                    .when(is_ready && is_selected, |el| {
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
                                .child("↵ Copy"),
                        )
                    }),
            )
            .child(
                div()
                    .text_lg()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(main_color))
                    .overflow_hidden()
                    .child(main_text),
            )
            .with_animation(
                ("translator-card-in", usize::from(is_ready)),
                Animation::new(Duration::from_millis(130)).with_easing(ease_out_cubic),
                |el, delta| el.opacity(0.6 + delta * 0.4),
            )
            .into_any_element()
    }

    pub(crate) fn render_instant_answer_card(
        &self,
        fetched: &FetchedInstantAnswer,
        card_idx: usize,
        is_selected: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = self.palette();
        let ans = &fetched.answer;
        div()
            .id("instant-answer-card")
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, _, cx| {
                this.execute_index(card_idx, cx);
            }))
            .flex()
            .flex_shrink_0()
            .h(px(INSTANT_CARD_HEIGHT))
            .items_center()
            .justify_between()
            .gap_4()
            .px_4()
            .py_3()
            .rounded_xl()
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
                    .h_full()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .min_w_0()
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(rgb(p.text_primary))
                                            .child(ans.title.clone()),
                                    )
                                    .child(
                                        div()
                                            .px_1p5()
                                            .py_0p5()
                                            .rounded_sm()
                                            .bg(rgb(p.elevated))
                                            .border_1()
                                            .border_color(rgb(p.subtle_border))
                                            .text_xs()
                                            .text_color(rgb(p.accent))
                                            .child(ans.source),
                                    ),
                            )
                            .when(is_selected, |el| {
                                el.child(
                                    div()
                                        .flex_shrink_0()
                                        .px_1p5()
                                        .py_0p5()
                                        .rounded_sm()
                                        .bg(rgb(p.elevated))
                                        .border_1()
                                        .border_color(rgb(p.active_row_border))
                                        .text_xs()
                                        .text_color(rgb(p.accent))
                                        .child("↵ Open"),
                                )
                            }),
                    )
                    .child(
                        div()
                            .text_sm()
                            .text_color(rgb(p.text_secondary))
                            .overflow_hidden()
                            .line_height(px(19.0))
                            .child(ans.summary.clone()),
                    ),
            )
            .children(fetched.image_path.as_ref().map(|path| {
                img(path.clone())
                    .size(px(96.0))
                    .rounded_lg()
                    .object_fit(ObjectFit::Cover)
                    .flex_shrink_0()
            }))
            .with_animation(
                ("instant-card-in", ans.title.len() ^ ans.summary.len()),
                Animation::new(Duration::from_millis(160)).with_easing(ease_out_cubic),
                |el, delta| {
                    el.opacity(0.5 + delta * 0.5)
                        .mt(px((1.0 - delta) * 6.0))
                },
            )
            .into_any_element()
    }
}
