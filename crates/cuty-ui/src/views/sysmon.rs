use cuty_platform::sysmon::{kill_process, sample_system};
use gpui::*;

use crate::components::keycap;
use crate::theme::*;
use crate::{CutyLauncher, ViewMode};

impl CutyLauncher {
    pub(crate) fn handle_sysmon_key_down(&mut self, key: &str, cx: &mut Context<Self>) {
        let max_visible_procs = 4usize;
        match key {
            "escape" | "backspace" => {
                self.view_mode = ViewMode::Launcher;
                self._sysmon_task = None;
                self.sysmon.top_processes = Vec::new();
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
                let count = self.sysmon.top_processes.len();
                if count > 0 && self.selected_index + 1 < count {
                    self.selected_index += 1;
                    if self.selected_index >= self.scroll_offset + max_visible_procs {
                        self.scroll_offset = self.selected_index + 1 - max_visible_procs;
                    }
                }
            }
            "delete" => {
                if let Some(proc_info) = self.sysmon.top_processes.get(self.selected_index) {
                    match kill_process(proc_info.pid) {
                        Ok(()) => {
                            let (snap, sample) = sample_system(self.prev_cpu);
                            self.sysmon = snap;
                            self.prev_cpu = Some(sample);
                            let new_len = self.sysmon.top_processes.len();
                            if new_len > 0 && self.selected_index >= new_len {
                                self.selected_index = new_len - 1;
                            }
                            if self.scroll_offset > self.selected_index {
                                self.scroll_offset = self.selected_index;
                            }
                        }
                        Err(err) => self.error_message = Some(err),
                    }
                }
            }
            _ => {}
        }
        cx.notify();
    }

    pub(crate) fn render_sysmon_view(&self, cx: &mut Context<Self>) -> Div {
        let p = self.palette();
        let body_h = list_height(self.config.size);
        let cpu_pct = self.sysmon.cpu_percent.clamp(0.0, 100.0);
        let ram_pct = self.sysmon.ram_percent.min(100) as f32;
        let selected_idx = self
            .selected_index
            .min(self.sysmon.top_processes.len().saturating_sub(1));

        let metric_card = |label: &'static str, value: String, detail: String, pct: f32, bar_color: u32| {
            let fill_w = (pct / 100.0 * 240.0).clamp(4.0, 240.0);
            div()
                .flex()
                .flex_col()
                .flex_1()
                .gap_2()
                .p_3()
                .rounded_lg()
                .bg(rgb(p.hover))
                .border_1()
                .border_color(rgb(p.subtle_border))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(0xa1a1aa))
                                .child(label),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(rgb(0x71717a))
                                .child(detail),
                        ),
                )
                .child(
                    div()
                        .text_xl()
                        .font_weight(FontWeight::BOLD)
                        .text_color(rgb(0xf4f4f5))
                        .child(value),
                )
                .child(
                    div()
                        .w_full()
                        .h(px(4.0))
                        .rounded_full()
                        .bg(rgb(p.elevated))
                        .child(div().w(px(fill_w)).h(px(4.0)).rounded_full().bg(rgb(bar_color))),
                )
        };

        let max_visible_procs = 4usize;
        let max_proc_offset = self
            .sysmon
            .top_processes
            .len()
            .saturating_sub(max_visible_procs);
        let proc_offset = self.scroll_offset.min(max_proc_offset);
        let proc_end = (proc_offset + max_visible_procs).min(self.sysmon.top_processes.len());

        let proc_rows: Vec<_> = self.sysmon.top_processes[proc_offset..proc_end]
            .iter()
            .enumerate()
            .map(|(offset, proc_info)| {
                let idx = proc_offset + offset;
                let is_selected = idx == selected_idx;
                let pid = proc_info.pid;
                div()
                    .id(("proc-row", idx))
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.selected_index = idx;
                        cx.notify();
                    }))
                    .flex()
                    .flex_shrink_0()
                    .h(px(32.0))
                    .items_center()
                    .justify_between()
                    .px_2p5()
                    .rounded_md()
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
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(rgb(0xf4f4f5))
                                    .child(proc_info.name.clone()),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(0x63636e))
                                    .child(format!("PID {pid}")),
                            ),
                    )
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(p.accent))
                            .child(format!("{} MB", proc_info.ram_mb)),
                    )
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
                                    .id("sysmon-back-btn")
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
                                    .child("System Resource Monitor"),
                            ),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(0x71717a))
                            .child("Live · 1s"),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .h(px(body_h))
                    .flex_shrink_0()
                    .overflow_hidden()
                    .gap_2()
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .child(metric_card(
                                "CPU USAGE",
                                format!("{cpu_pct:.1}%"),
                                "Windows".to_owned(),
                                cpu_pct,
                                p.accent,
                            ))
                            .child(metric_card(
                                "MEMORY",
                                format!("{}%", self.sysmon.ram_percent),
                                format!(
                                    "{:.1} / {:.1} GB",
                                    self.sysmon.ram_used_gb, self.sysmon.ram_total_gb
                                ),
                                ram_pct,
                                0x34d399,
                            )),
                    )
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(0x71717a))
                            .px_1()
                            .child("TOP PROCESSES BY RAM"),
                    )
                    .child(div().flex().flex_col().gap_1().children(proc_rows)),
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
                    .text_color(if self.error_message.is_some() {
                        rgb(0xf87171)
                    } else {
                        rgb(0x71717a)
                    })
                    .child(
                        self.error_message
                            .clone()
                            .unwrap_or_else(|| "Select a process and press Del to end".to_owned()),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(keycap("Del", p))
                            .child("Kill")
                            .child(keycap("Esc", p))
                            .child("Back"),
                    ),
            )
    }

}
