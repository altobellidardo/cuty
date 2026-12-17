use std::time::Duration;

use cuty_core::{BackdropMode, HomeMode, SizePreset, ThemePreset};
use gpui::prelude::FluentBuilder;
use gpui::*;
use gpui_scroll::{ScrollableExt, ScrollbarLayout};

use crate::components::{
    back_chevron, ease_out_cubic, footer_status_pill, keycap, subview_footer_bar,
    subview_header_bar, subview_shell,
};
use crate::theme::*;
use crate::{CutyLauncher, ViewMode};

const HOTKEY_OPTIONS: [&str; 3] = ["Alt+Space", "Ctrl+Space", "Ctrl+Alt+Space"];
const SETTINGS_SECTIONS: usize = 8;

impl CutyLauncher {
    pub(crate) fn handle_settings_key_down(
        &mut self,
        key: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let max_index = (SETTINGS_SECTIONS - 1) + self.config.hidden_apps.len().saturating_sub(1);
        match key {
            "escape" | "backspace" => {
                self.view_mode = ViewMode::Launcher;
                self.input.clear();
                self.recompute_matches();
                self.start_blink_task(cx);
                cx.notify();
            }
            "up" => {
                self.selected_index = self.selected_index.saturating_sub(1);
                let scroll_idx = if self.selected_index <= 6 || self.config.hidden_apps.is_empty() {
                    self.selected_index.min(SETTINGS_SECTIONS - 1)
                } else {
                    8 + (self.selected_index - 7)
                };
                self.settings_scroll.scroll_to_item(scroll_idx);
                cx.notify();
            }
            "down" => {
                if self.selected_index < max_index {
                    self.selected_index += 1;
                    let scroll_idx =
                        if self.selected_index <= 6 || self.config.hidden_apps.is_empty() {
                            self.selected_index.min(SETTINGS_SECTIONS - 1)
                        } else {
                            8 + (self.selected_index - 7)
                        };
                    self.settings_scroll.scroll_to_item(scroll_idx);
                    cx.notify();
                }
            }
            "left" | "right" | "enter" | "return" | "space" => {
                let step: isize = if key == "left" { -1 } else { 1 };
                match self.selected_index {
                    0 => {
                        let all = ThemePreset::ALL;
                        let cur = all.iter().position(|&t| t == self.config.theme).unwrap_or(0);
                        let next = (cur as isize + step).rem_euclid(all.len() as isize) as usize;
                        self.set_theme(all[next], cx);
                    }
                    1 => {
                        let all = SizePreset::ALL;
                        let cur = all.iter().position(|&s| s == self.config.size).unwrap_or(0);
                        let next = (cur as isize + step).rem_euclid(all.len() as isize) as usize;
                        self.set_size(all[next], window, cx);
                    }
                    2 => {
                        let cur = HOTKEY_OPTIONS
                            .iter()
                            .position(|&h| self.config.hotkey.eq_ignore_ascii_case(h))
                            .unwrap_or(0);
                        let next =
                            (cur as isize + step).rem_euclid(HOTKEY_OPTIONS.len() as isize) as usize;
                        self.set_hotkey(HOTKEY_OPTIONS[next], cx);
                    }
                    3 => {
                        let all = BackdropMode::ALL;
                        let cur = all
                            .iter()
                            .position(|&b| b == self.config.backdrop)
                            .unwrap_or(0);
                        let next = (cur as isize + step).rem_euclid(all.len() as isize) as usize;
                        self.set_backdrop(all[next], cx);
                    }
                    4 => {
                        let cur = self.config.opacity_percent as isize;
                        let next = (cur + step * 5).clamp(40, 100) as u8;
                        self.set_opacity_percent(next, cx);
                    }
                    _ => {
                        if self.selected_index == 5 {
                            self.toggle_launch_at_login(cx);
                        } else if self.selected_index == 6 {
                            let all = HomeMode::ALL;
                            let cur = all
                                .iter()
                                .position(|&m| m == self.config.home_mode)
                                .unwrap_or(0);
                            let next = (cur as isize + step).rem_euclid(all.len() as isize) as usize;
                            self.set_home_mode(all[next], cx);
                        } else if self.selected_index >= 7 && matches!(key, "enter" | "return" | "space") {
                            let hidden_idx = self.selected_index - 7;
                            if hidden_idx < self.config.hidden_apps.len() {
                                self.config.hidden_apps.remove(hidden_idx);
                                cuty_platform::save_config(&self.config);
                                self.recompute_matches();
                                self.settings_feedback_revision =
                                    self.settings_feedback_revision.wrapping_add(1);
                                let new_max = (SETTINGS_SECTIONS - 1)
                                    + self.config.hidden_apps.len().saturating_sub(1);
                                self.selected_index = self.selected_index.min(new_max);
                                cx.notify();
                            }
                        }
                    }
                }
            }
            _ => {}
        }
    }

    pub(crate) fn render_settings_view(&self, cx: &mut Context<Self>) -> Div {
        let p = self.palette();
        let body_h = list_height(self.config.size);
        let max_index = (SETTINGS_SECTIONS - 1) + self.config.hidden_apps.len().saturating_sub(1);
        let focused = self.selected_index.min(max_index);

        let theme_cards = ThemePreset::ALL.into_iter().enumerate().map(|(idx, preset)| {
            let swatch = ThemePalette::from_preset(preset);
            let active = self.config.theme == preset;
            let is_focused = active && focused == 0;
            div()
                .id(("theme-btn", idx))
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.selected_index = 0;
                    this.set_theme(preset, cx);
                }))
                .flex()
                .flex_col()
                .flex_1()
                .gap_1()
                .p_1p5()
                .rounded_lg()
                .bg(rgb(swatch.outer_bg))
                .border_2()
                .border_color(if is_focused {
                    rgb(swatch.accent)
                } else if active {
                    rgb(p.active_row_border)
                } else {
                    rgb(swatch.subtle_border)
                })
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .px_1p5()
                        .py_0p5()
                        .rounded_md()
                        .bg(rgb(swatch.surface))
                        .border_1()
                        .border_color(rgb(swatch.inner_border))
                        .child(div().w(px(16.0)).h(px(4.0)).rounded_full().bg(rgb(swatch.accent)))
                        .child(div().size(px(6.0)).rounded_full().bg(rgb(swatch.elevated))),
                )
                .child(
                    div()
                        .text_xs()
                        .font_weight(if active {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::NORMAL
                        })
                        .text_color(if is_focused {
                            rgb(swatch.text_primary)
                        } else if active {
                            rgb(swatch.text_secondary)
                        } else {
                            rgb(swatch.text_muted)
                        })
                        .child(preset.label()),
                )
        });

        let size_buttons = SizePreset::ALL.into_iter().enumerate().map(|(idx, preset)| {
            let active = self.config.size == preset;
            let is_focused = active && focused == 1;
            div()
                .id(("size-btn", idx))
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.selected_index = 1;
                    this.set_size(preset, window, cx)
                }))
                .flex()
                .flex_1()
                .items_center()
                .justify_between()
                .px_2p5()
                .py_1p5()
                .rounded_lg()
                .bg(if is_focused {
                    rgb(p.accent)
                } else if active {
                    rgb(p.active_row_bg)
                } else {
                    rgb(p.hover)
                })
                .border_1()
                .border_color(if is_focused {
                    rgb(p.accent)
                } else if active {
                    rgb(p.active_row_border)
                } else {
                    rgb(p.subtle_border)
                })
                .child(
                    div()
                        .text_xs()
                        .font_weight(if active {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::NORMAL
                        })
                        .text_color(if is_focused {
                            rgb(p.accent_fg)
                        } else if active {
                            rgb(p.text_primary)
                        } else {
                            rgb(p.text_secondary)
                        })
                        .child(preset.label()),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(if is_focused {
                            rgb(p.accent_fg)
                        } else {
                            rgb(p.text_muted)
                        })
                        .child(format!(
                            "{}px · {} rows",
                            preset.width() as i32,
                            preset.visible_rows()
                        )),
                )
        });

        let hotkey_buttons = HOTKEY_OPTIONS.into_iter().enumerate().map(|(idx, combo)| {
            let active = self.config.hotkey.eq_ignore_ascii_case(combo);
            let is_focused = active && focused == 2;
            div()
                .id(("hotkey-btn", idx))
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.selected_index = 2;
                    this.set_hotkey(combo, cx);
                }))
                .flex()
                .flex_1()
                .items_center()
                .justify_center()
                .px_2p5()
                .py_1()
                .rounded_lg()
                .bg(if is_focused {
                    rgb(p.accent)
                } else if active {
                    rgb(p.active_row_bg)
                } else {
                    rgb(p.hover)
                })
                .border_1()
                .border_color(if is_focused {
                    rgb(p.accent)
                } else if active {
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
                .text_color(if is_focused {
                    rgb(p.accent_fg)
                } else if active {
                    rgb(p.text_primary)
                } else {
                    rgb(p.text_secondary)
                })
                .child(combo)
        });

        let backdrop_buttons = BackdropMode::ALL.into_iter().enumerate().map(|(idx, mode)| {
            let active = self.config.backdrop == mode;
            let is_focused = active && focused == 3;
            div()
                .id(("backdrop-btn", idx))
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.selected_index = 3;
                    this.set_backdrop(mode, cx);
                }))
                .flex()
                .flex_1()
                .items_center()
                .justify_center()
                .px_2p5()
                .py_1()
                .rounded_lg()
                .bg(if is_focused {
                    rgb(p.accent)
                } else if active {
                    rgb(p.active_row_bg)
                } else {
                    rgb(p.hover)
                })
                .border_1()
                .border_color(if is_focused {
                    rgb(p.accent)
                } else if active {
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
                .text_color(if is_focused {
                    rgb(p.accent_fg)
                } else if active {
                    rgb(p.text_primary)
                } else {
                    rgb(p.text_secondary)
                })
                .child(mode.label())
        });

        let opacity_pct = self.config.opacity_percent.clamp(40, 100);
        let opacity_focused = focused == 4;
        let slider_steps: Vec<_> = (0..=12usize)
            .map(|idx| {
                let pct = (40 + idx * 5) as u8;
                let filled = pct <= opacity_pct;
                let is_thumb = (opacity_pct as i32 - pct as i32).abs() <= 2;
                div()
                    .id(("opacity-step", idx))
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.selected_index = 4;
                        this.set_opacity_percent(pct, cx);
                    }))
                    .flex()
                    .flex_1()
                    .h(px(22.0))
                    .items_center()
                    .child(
                        div()
                            .w_full()
                            .h(if is_thumb { px(12.0) } else { px(6.0) })
                            .rounded_sm()
                            .bg(if is_thumb && opacity_focused {
                                rgb(p.text_primary)
                            } else if filled {
                                rgb(p.accent)
                            } else {
                                rgb(p.elevated)
                            }),
                    )
            })
            .collect();

        let opacity_slider = div()
            .flex()
            .items_center()
            .gap_2()
            .px_2p5()
            .py_1()
            .rounded_lg()
            .bg(if opacity_focused {
                rgb(p.active_row_bg)
            } else {
                rgb(p.hover)
            })
            .border_2()
            .border_color(if opacity_focused {
                rgb(p.accent)
            } else {
                rgb(p.subtle_border)
            })
            .child(
                div()
                    .id("opacity-minus")
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.selected_index = 4;
                        let next = this.config.opacity_percent.saturating_sub(5).max(40);
                        this.set_opacity_percent(next, cx);
                    }))
                    .px_2()
                    .py_0p5()
                    .rounded_md()
                    .bg(rgb(p.elevated))
                    .text_xs()
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(p.keycap_text))
                    .child("−"),
            )
            .child(
                div()
                    .flex()
                    .flex_1()
                    .items_center()
                    .gap_0p5()
                    .children(slider_steps),
            )
            .child(
                div()
                    .id("opacity-plus")
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.selected_index = 4;
                        let next = this.config.opacity_percent.saturating_add(5).min(100);
                        this.set_opacity_percent(next, cx);
                    }))
                    .px_2()
                    .py_0p5()
                    .rounded_md()
                    .bg(rgb(p.elevated))
                    .text_xs()
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(p.keycap_text))
                    .child("+"),
            )
            .child(
                div()
                    .w(px(38.0))
                    .text_right()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(if opacity_focused {
                        rgb(p.accent)
                    } else {
                        rgb(p.text_primary)
                    })
                    .child(format!("{opacity_pct}%")),
            );

        let home_mode_buttons = HomeMode::ALL.into_iter().enumerate().map(|(idx, mode)| {
            let active = self.config.home_mode == mode;
            let is_focused = active && focused == 6;
            div()
                .id(("home-mode-btn", idx))
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.selected_index = 6;
                    this.set_home_mode(mode, cx);
                }))
                .flex()
                .flex_1()
                .items_center()
                .justify_center()
                .px_2p5()
                .py_1()
                .rounded_lg()
                .bg(if is_focused {
                    rgb(p.accent)
                } else if active {
                    rgb(p.active_row_bg)
                } else {
                    rgb(p.hover)
                })
                .border_1()
                .border_color(if is_focused {
                    rgb(p.accent)
                } else if active {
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
                .text_color(if is_focused {
                    rgb(p.accent_fg)
                } else if active {
                    rgb(p.text_primary)
                } else {
                    rgb(p.text_secondary)
                })
                .child(mode.label())
        });

        let startup_on = self.config.launch_at_login;
        let section_label = |text: &'static str| {
            div()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(0x71717a))
                .child(text)
        };

        subview_shell(self.config.capsule_alpha(), p)
            .child(
                subview_header_bar(p)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_3()
                            .child(back_chevron("settings-back-btn", p).on_click(cx.listener(
                                |this, _, _, cx| {
                                    this.view_mode = ViewMode::Launcher;
                                    this.input.clear();
                                    this.recompute_matches();
                                    cx.notify();
                                },
                            )))
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(p.text_primary))
                                    .child("Cuty Settings"),
                            ),
                    )
                    .child(
                        div()
                            .px_2()
                            .py_0p5()
                            .rounded_full()
                            .bg(rgb(p.hover))
                            .border_1()
                            .border_color(rgb(p.subtle_border))
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(0xa1a1aa))
                            .child(concat!("v", env!("CARGO_PKG_VERSION"))),
                    ),
            )
            .child(
                div()
                    .id("settings-scroll")
                    .track_scroll(&self.settings_scroll)
                    .flex()
                    .flex_col()
                    .h(px(body_h))
                    .flex_shrink_0()
                    .overflow_y_scroll()
                    .gap_2()
                    .px_1()
                    .pb_1()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(section_label("THEME"))
                            .child(div().flex().gap_2().children(theme_cards)),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(section_label("WINDOW SIZE"))
                            .child(div().flex().gap_2().children(size_buttons)),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(section_label("GLOBAL HOTKEY"))
                            .child(div().flex().gap_2().children(hotkey_buttons)),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(section_label("DIM BACKGROUND"))
                            .child(div().flex().gap_2().children(backdrop_buttons)),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(section_label("GLASS OPACITY"))
                            .child(opacity_slider),
                    )
                    .child(
                        div()
                            .id("startup-toggle")
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.selected_index = 5;
                                this.toggle_launch_at_login(cx);
                            }))
                            .flex()
                            .items_center()
                            .justify_between()
                            .px_3()
                            .py_1()
                            .rounded_lg()
                            .bg(if focused == 5 {
                                rgb(p.active_row_bg)
                            } else {
                                rgb(p.hover)
                            })
                            .border_2()
                            .border_color(if focused == 5 {
                                rgb(p.accent)
                            } else {
                                rgb(p.subtle_border)
                            })
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(p.text_primary))
                                    .child("Launch at Windows startup"),
                            )
                            .child(
                                div()
                                    .px_2p5()
                                    .py_0p5()
                                    .rounded_md()
                                    .bg(if startup_on {
                                        rgb(p.accent)
                                    } else {
                                        rgb(p.elevated)
                                    })
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(if startup_on {
                                        rgb(p.accent_fg)
                                    } else {
                                        rgb(p.text_secondary)
                                    })
                                    .child(if startup_on { "ON" } else { "OFF" })
                                    .map(|el| {
                                        if self.settings_feedback_revision > 0 {
                                            el.with_animation(
                                                ("startup-badge", self.settings_feedback_revision),
                                                Animation::new(Duration::from_millis(130))
                                                    .with_easing(ease_out_cubic),
                                                |el, delta| el.opacity(0.7 + delta * 0.3),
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
                            .flex_col()
                            .gap_1()
                            .child(section_label("HOME LAYOUT"))
                            .child(div().flex().gap_2().children(home_mode_buttons)),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(section_label("HIDDEN APPS"))
                            .when(self.config.hidden_apps.is_empty(), |el| {
                                el.child(
                                    div()
                                        .px_3()
                                        .py_2()
                                        .rounded_lg()
                                        .bg(rgb(p.hover))
                                        .border_2()
                                        .border_color(if focused == 7 {
                                            rgb(p.accent)
                                        } else {
                                            rgb(p.subtle_border)
                                        })
                                        .text_xs()
                                        .text_color(rgb(p.text_muted))
                                        .child("No hidden apps (press Tab on any app to hide it)"),
                                )
                            }),
                    )
                    .children(self.config.hidden_apps.iter().enumerate().map(|(idx, hidden_id)| {
                        let row_focused = focused == 7 + idx;
                        let title = self
                            .items
                            .iter()
                            .find(|item| &item.id == hidden_id)
                            .map(|item| item.title.clone())
                            .unwrap_or_else(|| hidden_id.clone());
                        let id_to_unhide = hidden_id.clone();
                        div()
                            .id(("unhide-app-row", idx))
                            .flex()
                            .items_center()
                            .justify_between()
                            .px_3()
                            .py_1p5()
                            .rounded_lg()
                            .bg(if row_focused {
                                rgb(p.active_row_bg)
                            } else {
                                rgb(p.hover)
                            })
                            .border_2()
                            .border_color(if row_focused {
                                rgb(p.accent)
                            } else {
                                rgb(p.subtle_border)
                            })
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(if row_focused {
                                        FontWeight::SEMIBOLD
                                    } else {
                                        FontWeight::NORMAL
                                    })
                                    .text_color(rgb(p.text_primary))
                                    .child(title),
                            )
                            .child(
                                div()
                                    .id(("unhide-app-btn", idx))
                                    .cursor_pointer()
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.config
                                            .hidden_apps
                                            .retain(|id| id != &id_to_unhide);
                                        cuty_platform::save_config(&this.config);
                                        this.recompute_matches();
                                        this.settings_feedback_revision =
                                            this.settings_feedback_revision.wrapping_add(1);
                                        cx.notify();
                                    }))
                                    .px_2()
                                    .py_0p5()
                                    .rounded_md()
                                    .bg(rgb(p.active_row_bg))
                                    .border_1()
                                    .border_color(rgb(p.active_row_border))
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(p.accent))
                                    .child("Unhide"),
                            )
                    }))
                    .with_scrollbar("settings-sb", &self.settings_scroll)
                    .h(px(body_h))
                    .flex_shrink_0()
                    .scrollbar_w(5.0, 8.0)
                    .scrollbar_rounded(999.0)
                    .scrollbar_auto_hide(true)
                    .scrollbar_layout(ScrollbarLayout::Reserved),
            )
            .child(
                subview_footer_bar(p)
                    .child(if let Some(err) = &self.error_message {
                        footer_status_pill(err.clone(), p.danger, p.danger).into_any_element()
                    } else if self.settings_feedback_revision > 0 {
                        footer_status_pill("Saved to config.toml", p.success, p.text_secondary)
                            .with_animation(
                                ("settings-saved-pill", self.settings_feedback_revision),
                                Animation::new(Duration::from_millis(140))
                                    .with_easing(ease_out_cubic),
                                |el, delta| el.opacity(0.45 + delta * 0.55),
                            )
                            .into_any_element()
                    } else {
                        footer_status_pill(
                            "Changes are saved automatically to config.toml",
                            p.accent,
                            p.text_muted,
                        )
                        .into_any_element()
                    })
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(keycap("Esc", p))
                            .child("Back"),
                    ),
            )
    }
}
