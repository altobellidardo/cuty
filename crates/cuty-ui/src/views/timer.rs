use std::time::{Duration, Instant};

use cuty_core::timer::{format_countdown, format_stopwatch};
use cuty_platform::{play_timer_alert, show_window, stop_timer_alert, sync_backdrop};
use gpui::*;

use crate::components::{back_chevron, keycap};
use crate::theme::*;
use crate::{CutyLauncher, ViewMode};

const TIMER_PRESETS: &[(&str, u64)] = &[
    ("1m", 60),
    ("5m", 300),
    ("10m", 600),
    ("15m", 900),
    ("25m", 1500),
    ("45m", 2700),
];

/// Monospace face on Windows for zero-jitter tabular clock digits.
const TABULAR_FONT: &str = "Consolas";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ClockTab {
    Timer,
    Stopwatch,
}

pub(crate) struct ClockState {
    pub(crate) tab: ClockTab,
    pub(crate) timer_duration_ms: u64,
    pub(crate) timer_remaining_ms: u64,
    pub(crate) timer_deadline: Option<Instant>,
    pub(crate) timer_label: Option<String>,
    pub(crate) timer_finished: bool,
    pub(crate) sw_accumulated_ms: u64,
    pub(crate) sw_started_at: Option<Instant>,
    /// Recorded lap cumulative timestamps in milliseconds (oldest first).
    pub(crate) sw_laps: Vec<u64>,
}

impl Default for ClockState {
    fn default() -> Self {
        let default_ms = 5 * 60 * 1000;
        Self {
            tab: ClockTab::Timer,
            timer_duration_ms: default_ms,
            timer_remaining_ms: default_ms,
            timer_deadline: None,
            timer_label: None,
            timer_finished: false,
            sw_accumulated_ms: 0,
            sw_started_at: None,
            sw_laps: Vec::new(),
        }
    }
}

impl ClockState {
    pub(crate) fn current_timer_ms(&self) -> u64 {
        if let Some(deadline) = self.timer_deadline {
            let now = Instant::now();
            if now >= deadline {
                0
            } else {
                (deadline - now).as_millis() as u64
            }
        } else {
            self.timer_remaining_ms
        }
    }

    pub(crate) fn current_stopwatch_ms(&self) -> u64 {
        let running = self
            .sw_started_at
            .map_or(0, |start| start.elapsed().as_millis() as u64);
        self.sw_accumulated_ms.saturating_add(running)
    }

    pub(crate) fn is_timer_running(&self) -> bool {
        self.timer_deadline.is_some()
    }

    pub(crate) fn is_stopwatch_running(&self) -> bool {
        self.sw_started_at.is_some()
    }

    pub(crate) fn is_any_running(&self) -> bool {
        self.is_timer_running() || self.is_stopwatch_running()
    }

    /// Compact live badge text for the main launcher footer while a clock is active.
    pub(crate) fn active_badge_text(&self) -> Option<String> {
        if self.timer_finished {
            return Some("⏱ Done!".to_owned());
        }
        if self.is_timer_running() {
            return Some(format!("⏱ {}", format_countdown(self.current_timer_ms())));
        }
        if self.is_stopwatch_running() {
            return Some(format!("⏱ {}", format_stopwatch(self.current_stopwatch_ms())));
        }
        None
    }
}

/// Renders a tabular `MM:SS` or `H:MM:SS` string with subtly dimmed `:` separators
/// so the numerals lead visually without horizontal jitter.
fn render_tabular_time(formatted: &str, font_px: f32, digit_color: u32, colon_color: u32) -> Div {
    let mut row = div()
        .flex()
        .items_baseline()
        .font_family(TABULAR_FONT)
        .text_size(px(font_px))
        .line_height(px(font_px * 1.05))
        .font_weight(FontWeight::BOLD);

    for (idx, segment) in formatted.split(':').enumerate() {
        if idx > 0 {
            row = row.child(
                div()
                    .px(px(1.0))
                    .text_color(rgb(colon_color))
                    .child(":"),
            );
        }
        row = row.child(div().text_color(rgb(digit_color)).child(segment.to_owned()));
    }
    row
}

impl CutyLauncher {
    pub(crate) fn open_clock_view(&mut self, tab: ClockTab, cx: &mut Context<Self>) {
        self.clock.tab = tab;
        self.error_message = None;
        self.ensure_clock_tick_task(cx);
        self.transition_to_subview(ViewMode::Timer, cx);
    }

    pub(crate) fn start_countdown_timer(
        &mut self,
        seconds: u64,
        label: Option<String>,
        cx: &mut Context<Self>,
    ) {
        stop_timer_alert();
        let duration_ms = seconds.saturating_mul(1000);
        self.clock.tab = ClockTab::Timer;
        self.clock.timer_duration_ms = duration_ms;
        self.clock.timer_remaining_ms = duration_ms;
        self.clock.timer_deadline = Some(Instant::now() + Duration::from_millis(duration_ms));
        self.clock.timer_label = label;
        self.clock.timer_finished = false;
        self.error_message = None;
        self.schedule_timer_alarm(Duration::from_millis(duration_ms), cx);
        self.ensure_clock_tick_task(cx);
        self.transition_to_subview(ViewMode::Timer, cx);
    }

    pub(crate) fn add_timer_minute(&mut self, cx: &mut Context<Self>) {
        stop_timer_alert();
        let add_ms: u64 = 60_000;
        let max_ms: u64 = 24 * 60 * 60 * 1000;
        if let Some(deadline) = self.clock.timer_deadline {
            let now = Instant::now();
            let remaining = if now >= deadline {
                0
            } else {
                (deadline - now).as_millis() as u64
            };
            let next_remaining = remaining.saturating_add(add_ms).min(max_ms);
            self.clock.timer_duration_ms = self.clock.timer_duration_ms.max(next_remaining);
            self.clock.timer_remaining_ms = next_remaining;
            self.clock.timer_deadline = Some(now + Duration::from_millis(next_remaining));
            self.schedule_timer_alarm(Duration::from_millis(next_remaining), cx);
        } else {
            let base = if self.clock.timer_finished {
                0
            } else {
                self.clock.timer_remaining_ms
            };
            let next_remaining = base.saturating_add(add_ms).min(max_ms);
            self.clock.timer_finished = false;
            self.clock.timer_remaining_ms = next_remaining;
            self.clock.timer_duration_ms = self.clock.timer_duration_ms.max(next_remaining);
        }
        cx.notify();
    }

    pub(crate) fn toggle_timer_running(&mut self, cx: &mut Context<Self>) {
        stop_timer_alert();
        if self.clock.timer_finished {
            // First press silences the ringing alarm and resets it ready to start again.
            self.clock.timer_finished = false;
            self.clock.timer_remaining_ms = self.clock.timer_duration_ms;
            cx.notify();
            return;
        }
        if let Some(deadline) = self.clock.timer_deadline.take() {
            // Pause
            let now = Instant::now();
            self.clock.timer_remaining_ms = if now >= deadline {
                0
            } else {
                (deadline - now).as_millis() as u64
            };
            self._timer_alarm_task = None;
        } else {
            // Start
            if self.clock.timer_remaining_ms == 0 {
                self.clock.timer_remaining_ms = self.clock.timer_duration_ms;
            }
            let remaining = self.clock.timer_remaining_ms;
            if remaining == 0 {
                return;
            }
            self.clock.timer_finished = false;
            self.clock.timer_deadline = Some(Instant::now() + Duration::from_millis(remaining));
            self.schedule_timer_alarm(Duration::from_millis(remaining), cx);
            self.ensure_clock_tick_task(cx);
        }
        cx.notify();
    }

    pub(crate) fn reset_timer(&mut self, cx: &mut Context<Self>) {
        stop_timer_alert();
        self.clock.timer_deadline = None;
        self.clock.timer_remaining_ms = self.clock.timer_duration_ms;
        self.clock.timer_finished = false;
        self._timer_alarm_task = None;
        cx.notify();
    }

    pub(crate) fn select_timer_preset(&mut self, seconds: u64, cx: &mut Context<Self>) {
        stop_timer_alert();
        self.start_countdown_timer(seconds, None, cx);
    }

    pub(crate) fn toggle_stopwatch_running(&mut self, cx: &mut Context<Self>) {
        if let Some(started) = self.clock.sw_started_at.take() {
            self.clock.sw_accumulated_ms = self
                .clock
                .sw_accumulated_ms
                .saturating_add(started.elapsed().as_millis() as u64);
        } else {
            self.clock.sw_started_at = Some(Instant::now());
            self.ensure_clock_tick_task(cx);
        }
        cx.notify();
    }

    pub(crate) fn record_stopwatch_lap(&mut self, cx: &mut Context<Self>) {
        let elapsed = self.clock.current_stopwatch_ms();
        if elapsed > 0 {
            self.clock.sw_laps.push(elapsed);
            cx.notify();
        }
    }

    pub(crate) fn reset_stopwatch(&mut self, cx: &mut Context<Self>) {
        self.clock.sw_started_at = None;
        self.clock.sw_accumulated_ms = 0;
        self.clock.sw_laps.clear();
        cx.notify();
    }

    /// Schedules a single zero-CPU background sleep until the exact timer deadline.
    /// Fires even while Cuty is hidden, playing the Windows alarm loop and bringing Cuty forward.
    fn schedule_timer_alarm(&mut self, duration: Duration, cx: &mut Context<Self>) {
        let window_handle = self.window_handle;
        self._timer_alarm_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(duration).await;
            play_timer_alert();
            let _ = window_handle.update(cx, |_, window, cx| {
                let _ = this.update(cx, |launcher, cx| {
                    if launcher.clock.timer_deadline.is_none() {
                        return;
                    }
                    launcher.clock.timer_deadline = None;
                    launcher.clock.timer_remaining_ms = 0;
                    launcher.clock.timer_finished = true;
                    launcher.clock.tab = ClockTab::Timer;
                    launcher.view_mode = ViewMode::Timer;
                    launcher.is_visible = true;
                    if let Some(hwnd) = launcher.hwnd {
                        show_window(hwnd);
                        sync_backdrop(hwnd, launcher.config.backdrop.alpha());
                    }
                    window.activate_window();
                    window.focus(&launcher.focus_handle);
                    cx.notify();
                });
            });
        }));
    }

    /// Runs a lightweight 100ms redraw loop ONLY while Cuty is visible and a clock is running.
    pub(crate) fn ensure_clock_tick_task(&mut self, cx: &mut Context<Self>) {
        if self._clock_tick_task.is_some() || !self.is_visible || !self.clock.is_any_running() {
            return;
        }
        self._clock_tick_task = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(100))
                    .await;
                let keep_going = this
                    .update(cx, |launcher, cx| {
                        if launcher.is_visible && launcher.clock.is_any_running() {
                            cx.notify();
                            true
                        } else {
                            launcher._clock_tick_task = None;
                            false
                        }
                    })
                    .unwrap_or(false);
                if !keep_going {
                    break;
                }
            }
        }));
    }

    pub(crate) fn handle_timer_key_down(&mut self, key: &str, cx: &mut Context<Self>) {
        match key {
            "escape" | "backspace" => {
                stop_timer_alert();
                self.view_mode = ViewMode::Launcher;
                self.error_message = None;
                cx.notify();
            }
            "tab" | "left" | "right" => {
                self.clock.tab = match self.clock.tab {
                    ClockTab::Timer => ClockTab::Stopwatch,
                    ClockTab::Stopwatch => ClockTab::Timer,
                };
                cx.notify();
            }
            "space" | "enter" | "return" => match self.clock.tab {
                ClockTab::Timer => self.toggle_timer_running(cx),
                ClockTab::Stopwatch => self.toggle_stopwatch_running(cx),
            },
            "r" | "R" => match self.clock.tab {
                ClockTab::Timer => self.reset_timer(cx),
                ClockTab::Stopwatch => self.reset_stopwatch(cx),
            },
            "+" | "=" if self.clock.tab == ClockTab::Timer => {
                self.add_timer_minute(cx);
            }
            "l" | "L" if self.clock.tab == ClockTab::Stopwatch => {
                self.record_stopwatch_lap(cx);
            }
            "1" | "2" | "3" | "4" | "5" | "6" if self.clock.tab == ClockTab::Timer => {
                let idx = (key.as_bytes()[0] - b'1') as usize;
                if let Some(&(_, secs)) = TIMER_PRESETS.get(idx) {
                    self.select_timer_preset(secs, cx);
                }
            }
            _ => {}
        }
    }

    pub(crate) fn render_timer_view(&mut self, cx: &mut Context<Self>) -> Div {
        let p = self.palette();
        let tab = self.clock.tab;

        let tab_pill = |label: &'static str, target: ClockTab, live_dot: bool, id: &'static str| {
            let active = tab == target;
            div()
                .id(id)
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.clock.tab = target;
                    cx.notify();
                }))
                .flex()
                .items_center()
                .gap_1p5()
                .px_3()
                .py_1()
                .rounded_md()
                .bg(if active {
                    rgb(p.active_row_bg)
                } else {
                    rgba(0x00000000)
                })
                .border_1()
                .border_color(if active {
                    rgb(p.active_row_border)
                } else {
                    rgba(0x00000000)
                })
                .hover(move |s| if active { s } else { s.bg(rgba(0xffffff0e)) })
                .active(|s| s.opacity(0.8))
                .text_xs()
                .font_weight(if active {
                    FontWeight::SEMIBOLD
                } else {
                    FontWeight::MEDIUM
                })
                .text_color(if active {
                    rgb(0xf4f4f5)
                } else {
                    rgb(0xa1a1aa)
                })
                .children(live_dot.then(|| {
                    div()
                        .size(px(6.0))
                        .rounded_full()
                        .bg(rgb(if target == ClockTab::Timer && self.clock.timer_finished {
                            0xf87171
                        } else {
                            0x34d399
                        }))
                }))
                .child(label)
        };

        let header = div()
            .flex()
            .flex_shrink_0()
            .h(px(HEADER_HEIGHT))
            .items_center()
            .justify_between()
            .px_4()
            .border_b_1()
            .border_color(rgba(0xffffff14))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(back_chevron("timer-back-btn", p).on_click(cx.listener(
                        |this, _, _, cx| {
                            stop_timer_alert();
                            this.view_mode = ViewMode::Launcher;
                            this.error_message = None;
                            cx.notify();
                        },
                    )))
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(0xf4f4f5))
                            .child(if tab == ClockTab::Timer {
                                "Timer"
                            } else {
                                "Stopwatch"
                            }),
                    )
                    .children(
                        (tab == ClockTab::Timer)
                            .then(|| self.clock.timer_label.clone())
                            .flatten()
                            .map(|lbl| {
                                div()
                                    .px_2()
                                    .py_0p5()
                                    .rounded_full()
                                    .bg(rgb(p.elevated))
                                    .border_1()
                                    .border_color(rgb(p.subtle_border))
                                    .text_xs()
                                    .text_color(rgb(0xd4d4d8))
                                    .child(lbl)
                            }),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .p_0p5()
                    .rounded_lg()
                    .bg(rgba(0x00000038))
                    .border_1()
                    .border_color(rgba(0xffffff16))
                    .child(tab_pill(
                        "Timer",
                        ClockTab::Timer,
                        self.clock.is_timer_running() || self.clock.timer_finished,
                        "clock-tab-timer",
                    ))
                    .child(tab_pill(
                        "Stopwatch",
                        ClockTab::Stopwatch,
                        self.clock.is_stopwatch_running(),
                        "clock-tab-stopwatch",
                    )),
            );

        let body = match tab {
            ClockTab::Timer => self.render_timer_tab(p, cx),
            ClockTab::Stopwatch => self.render_stopwatch_tab(p, cx),
        };

        let mut footer_hints = div()
            .flex()
            .items_center()
            .gap_2()
            .child(keycap("Tab", p))
            .child("Switch")
            .child(keycap("Space", p))
            .child(if tab == ClockTab::Timer && self.clock.timer_finished {
                "Stop"
            } else {
                "Start/Pause"
            });
        if tab == ClockTab::Stopwatch {
            footer_hints = footer_hints.child(keycap("L", p)).child("Lap");
        }
        footer_hints = footer_hints
            .child(keycap("R", p))
            .child("Reset")
            .child(keycap("Esc", p))
            .child("Back");

        let footer = div()
            .flex()
            .flex_shrink_0()
            .h(px(FOOTER_HEIGHT))
            .items_center()
            .justify_between()
            .pt_2()
            .border_t_1()
            .border_color(rgba(0xffffff14))
            .text_xs()
            .text_color(rgb(0x71717a))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(div().size(px(6.0)).rounded_full().bg(rgb(p.accent)))
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(0xa1a1aa))
                            .child(if tab == ClockTab::Timer {
                                "1-6 presets · +1m"
                            } else {
                                "Runs in background"
                            }),
                    ),
            )
            .child(footer_hints);

        div()
            .flex()
            .flex_col()
            .size_full()
            .bg(glass(p.surface, self.config.capsule_alpha()))
            .border_1()
            .border_color(rgba(0xffffff30))
            .rounded(px(OUTER_RADIUS))
            .p(px(OUTER_PADDING))
            .gap(px(SECTION_GAP))
            .child(header)
            .child(body)
            .child(footer)
    }

    fn render_timer_tab(&self, p: ThemePalette, cx: &mut Context<Self>) -> Div {
        let remaining_ms = self.clock.current_timer_ms();
        let running = self.clock.is_timer_running();
        let finished = self.clock.timer_finished;
        let at_initial =
            !running && !finished && self.clock.timer_remaining_ms == self.clock.timer_duration_ms;

        let ratio = if self.clock.timer_duration_ms == 0 {
            0.0
        } else {
            (remaining_ms as f32 / self.clock.timer_duration_ms as f32).clamp(0.0, 1.0)
        };

        let formatted = format_countdown(remaining_ms);
        let (digit_color, colon_color) = if finished {
            (0xf87171, 0x991b1b)
        } else if running {
            (0xfafafa, 0x71717a)
        } else {
            (0xd4d4d8, 0x52525b)
        };

        let (primary_label, primary_bg, primary_fg, primary_border) = if finished {
            ("Stop Alarm", 0xef4444, 0xffffff, 0xf87171)
        } else if running {
            ("Pause", p.active_row_bg, p.accent, p.active_row_border)
        } else {
            ("Start", p.accent, 0x09090b, p.accent)
        };

        let total_formatted = format_countdown(self.clock.timer_duration_ms);
        let subtitle = if finished {
            "Time's up — press Space or Esc to dismiss".to_owned()
        } else if running {
            format!("Counting down from {total_formatted}")
        } else if at_initial {
            format!("Ready · {total_formatted}")
        } else {
            format!("Paused · {total_formatted} total")
        };

        let preset_pills = TIMER_PRESETS.iter().enumerate().map(|(idx, &(label, secs))| {
            let is_active =
                self.clock.timer_duration_ms == secs * 1000 && self.clock.timer_label.is_none();
            div()
                .id(("timer-preset", idx))
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.select_timer_preset(secs, cx);
                }))
                .px_3()
                .py_1()
                .rounded_full()
                .border_1()
                .border_color(if is_active {
                    rgb(p.active_row_border)
                } else {
                    rgba(0xffffff16)
                })
                .bg(if is_active {
                    rgb(p.active_row_bg)
                } else {
                    rgba(0xffffff0a)
                })
                .hover(move |s| s.bg(rgb(p.active_row_bg)))
                .active(|s| s.opacity(0.75))
                .text_xs()
                .font_weight(if is_active {
                    FontWeight::SEMIBOLD
                } else {
                    FontWeight::MEDIUM
                })
                .text_color(if is_active {
                    rgb(p.accent)
                } else {
                    rgb(0xd4d4d8)
                })
                .child(label)
        });

        let reset_btn = if at_initial {
            div()
                .id("timer-reset-btn")
                .px_4()
                .py_1p5()
                .rounded_full()
                .bg(rgba(0xffffff06))
                .border_1()
                .border_color(rgba(0xffffff0e))
                .text_sm()
                .text_color(rgb(0x52525b))
                .child("Reset")
        } else {
            div()
                .id("timer-reset-btn")
                .cursor_pointer()
                .on_click(cx.listener(|this, _, _, cx| {
                    this.reset_timer(cx);
                }))
                .px_4()
                .py_1p5()
                .rounded_full()
                .bg(rgba(0xffffff0e))
                .border_1()
                .border_color(rgba(0xffffff20))
                .hover(|s| s.bg(rgba(0xffffff1a)))
                .active(|s| s.opacity(0.75))
                .text_sm()
                .font_weight(FontWeight::MEDIUM)
                .text_color(rgb(0xe4e4e7))
                .child("Reset")
        };

        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .justify_between()
            .child(
                // Clean open stage — no nested card chrome
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .items_center()
                    .justify_center()
                    .gap_4()
                    .child(render_tabular_time(&formatted, 66.0, digit_color, colon_color))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .w(px(280.0))
                                    .h(px(3.0))
                                    .rounded_full()
                                    .bg(rgba(0xffffff14))
                                    .overflow_hidden()
                                    .child(
                                        div()
                                            .h_full()
                                            .w(px(280.0 * ratio))
                                            .rounded_full()
                                            .bg(rgb(if finished { 0xf87171 } else { p.accent })),
                                    ),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(if finished {
                                        rgb(0xfca5a5)
                                    } else {
                                        rgb(0x8e8e98)
                                    })
                                    .child(subtitle),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2p5()
                            .pt_1()
                            .child(
                                div()
                                    .id("timer-toggle-btn")
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.toggle_timer_running(cx);
                                    }))
                                    .px_5()
                                    .py_1p5()
                                    .rounded_full()
                                    .bg(rgb(primary_bg))
                                    .border_1()
                                    .border_color(rgb(primary_border))
                                    .hover(|s| s.opacity(0.92))
                                    .active(|s| s.opacity(0.78))
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(primary_fg))
                                    .child(primary_label),
                            )
                            .child(
                                div()
                                    .id("timer-plus-btn")
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.add_timer_minute(cx);
                                    }))
                                    .px_3()
                                    .py_1p5()
                                    .rounded_full()
                                    .bg(rgba(0xffffff0e))
                                    .border_1()
                                    .border_color(rgba(0xffffff20))
                                    .hover(|s| s.bg(rgba(0xffffff1a)))
                                    .active(|s| s.opacity(0.75))
                                    .text_sm()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(rgb(0xe4e4e7))
                                    .child("+1m"),
                            )
                            .child(reset_btn),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .justify_center()
                    .gap_2()
                    .pb_1()
                    .children(preset_pills),
            )
    }

    fn render_stopwatch_tab(&self, p: ThemePalette, cx: &mut Context<Self>) -> Div {
        let elapsed_ms = self.clock.current_stopwatch_ms();
        let running = self.clock.is_stopwatch_running();
        let at_zero = elapsed_ms == 0 && !running;

        let formatted = format_stopwatch(elapsed_ms);
        let (main_part, tenths_part) = formatted
            .split_once('.')
            .unwrap_or((formatted.as_str(), "0"));

        let (primary_label, primary_bg, primary_fg, primary_border) = if running {
            ("Pause", p.active_row_bg, p.accent, p.active_row_border)
        } else {
            ("Start", p.accent, 0x09090b, p.accent)
        };

        let lap_btn = if elapsed_ms == 0 {
            div()
                .id("sw-lap-btn")
                .px_4()
                .py_1p5()
                .rounded_full()
                .bg(rgba(0xffffff06))
                .border_1()
                .border_color(rgba(0xffffff0e))
                .text_sm()
                .text_color(rgb(0x52525b))
                .child("Lap")
        } else {
            div()
                .id("sw-lap-btn")
                .cursor_pointer()
                .on_click(cx.listener(|this, _, _, cx| {
                    this.record_stopwatch_lap(cx);
                }))
                .px_4()
                .py_1p5()
                .rounded_full()
                .bg(rgba(0xffffff0e))
                .border_1()
                .border_color(rgba(0xffffff20))
                .hover(|s| s.bg(rgba(0xffffff1a)))
                .active(|s| s.opacity(0.75))
                .text_sm()
                .font_weight(FontWeight::MEDIUM)
                .text_color(rgb(0xe4e4e7))
                .child("Lap")
        };

        let reset_btn = if at_zero {
            div()
                .id("sw-reset-btn")
                .px_4()
                .py_1p5()
                .rounded_full()
                .bg(rgba(0xffffff06))
                .border_1()
                .border_color(rgba(0xffffff0e))
                .text_sm()
                .text_color(rgb(0x52525b))
                .child("Reset")
        } else {
            div()
                .id("sw-reset-btn")
                .cursor_pointer()
                .on_click(cx.listener(|this, _, _, cx| {
                    this.reset_stopwatch(cx);
                }))
                .px_4()
                .py_1p5()
                .rounded_full()
                .bg(rgba(0xffffff0e))
                .border_1()
                .border_color(rgba(0xffffff20))
                .hover(|s| s.bg(rgba(0xffffff1a)))
                .active(|s| s.opacity(0.75))
                .text_sm()
                .font_weight(FontWeight::MEDIUM)
                .text_color(rgb(0xe4e4e7))
                .child("Reset")
        };

        // Compute fastest / slowest lap splits when 2+ laps exist (Apple Clock convention).
        let splits: Vec<u64> = self
            .clock
            .sw_laps
            .iter()
            .enumerate()
            .map(|(i, &cum)| {
                if i == 0 {
                    cum
                } else {
                    cum.saturating_sub(self.clock.sw_laps[i - 1])
                }
            })
            .collect();
        let (fastest_idx, slowest_idx) = if splits.len() >= 2 {
            let min_i = splits
                .iter()
                .enumerate()
                .min_by_key(|&(_, &v)| v)
                .map(|(i, _)| i);
            let max_i = splits
                .iter()
                .enumerate()
                .max_by_key(|&(_, &v)| v)
                .map(|(i, _)| i);
            (min_i, max_i)
        } else {
            (None, None)
        };

        let laps_area: AnyElement = if self.clock.sw_laps.is_empty() {
            div()
                .flex()
                .flex_1()
                .items_center()
                .justify_center()
                .border_t_1()
                .border_color(rgba(0xffffff10))
                .text_xs()
                .text_color(rgb(0x71717a))
                .child("Press L while running to record split times")
                .into_any_element()
        } else {
            let total_laps = self.clock.sw_laps.len();
            let lap_rows: Vec<_> = self
                .clock
                .sw_laps
                .iter()
                .enumerate()
                .rev()
                .take(5)
                .map(|(idx, &cum_ms)| {
                    let split_ms = splits[idx];
                    let (label_color, split_color) = if fastest_idx == Some(idx) {
                        (0x34d399, 0x34d399)
                    } else if slowest_idx == Some(idx) {
                        (0xf87171, 0xf87171)
                    } else {
                        (0xa1a1aa, 0xd4d4d8)
                    };
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .px_2()
                        .py_1()
                        .border_b_1()
                        .border_color(rgba(0xffffff0c))
                        .text_xs()
                        .child(
                            div()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(rgb(label_color))
                                .child(format!("Lap {:02}", idx + 1)),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_6()
                                .font_family(TABULAR_FONT)
                                .child(
                                    div()
                                        .text_color(rgb(split_color))
                                        .child(format!("+{}", format_stopwatch(split_ms))),
                                )
                                .child(
                                    div()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(rgb(0xf4f4f5))
                                        .child(format_stopwatch(cum_ms)),
                                ),
                        )
                })
                .collect();

            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .overflow_hidden()
                .pt_2()
                .border_t_1()
                .border_color(rgba(0xffffff12))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .px_2()
                        .pb_1()
                        .text_xs()
                        .text_color(rgb(0x71717a))
                        .child(format!("Laps ({total_laps})"))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_8()
                                .child("Split")
                                .child("Total"),
                        ),
                )
                .children(lap_rows)
                .into_any_element()
        };

        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .gap_3()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_shrink_0()
                    .items_center()
                    .justify_center()
                    .py_3()
                    .gap_3()
                    .child(
                        div()
                            .flex()
                            .items_baseline()
                            .child(render_tabular_time(
                                main_part,
                                56.0,
                                if running { 0xfafafa } else { 0xd4d4d8 },
                                0x52525b,
                            ))
                            .child(
                                div()
                                    .font_family(TABULAR_FONT)
                                    .text_size(px(32.0))
                                    .line_height(px(34.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(if running { p.accent } else { 0x71717a }))
                                    .child(format!(".{tenths_part}")),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2p5()
                            .child(
                                div()
                                    .id("sw-toggle-btn")
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.toggle_stopwatch_running(cx);
                                    }))
                                    .px_5()
                                    .py_1p5()
                                    .rounded_full()
                                    .bg(rgb(primary_bg))
                                    .border_1()
                                    .border_color(rgb(primary_border))
                                    .hover(|s| s.opacity(0.92))
                                    .active(|s| s.opacity(0.78))
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(primary_fg))
                                    .child(primary_label),
                            )
                            .child(lap_btn)
                            .child(reset_btn),
                    ),
            )
            .child(laps_area)
    }
}
