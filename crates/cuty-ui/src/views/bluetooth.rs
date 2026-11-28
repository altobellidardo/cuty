use cuty_platform::{BluetoothState, get_bluetooth_state, set_bluetooth_state};
use gpui::*;

use crate::components::keycap;
use crate::theme::*;
use crate::{CutyLauncher, ViewMode};

impl CutyLauncher {
    pub(crate) fn open_bluetooth_view(&mut self, cx: &mut Context<Self>) {
        self.view_mode = ViewMode::Bluetooth;
        self.bt_state = None;
        self.bt_busy = true;
        self.error_message = None;
        self.refresh_bluetooth_state(cx);
        cx.notify();
    }

    pub(crate) fn refresh_bluetooth_state(&mut self, cx: &mut Context<Self>) {
        self.bt_busy = true;
        self.error_message = None;
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { get_bluetooth_state() })
                .await;
            let _ = this.update(cx, |launcher, cx| {
                launcher.bt_busy = false;
                match result {
                    Ok(state) => {
                        launcher.bt_state = Some(state);
                        launcher.error_message = None;
                    }
                    Err(err) => {
                        launcher.error_message = Some(err);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn toggle_bluetooth_state(&mut self, cx: &mut Context<Self>) {
        if self.bt_busy {
            return;
        }
        let Some(current) = self.bt_state else {
            self.refresh_bluetooth_state(cx);
            return;
        };
        if current == BluetoothState::Unavailable {
            return;
        }

        let target_on = current != BluetoothState::On;
        self.bt_busy = true;
        self.error_message = None;
        cx.notify();

        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { set_bluetooth_state(target_on) })
                .await;
            let _ = this.update(cx, |launcher, cx| {
                launcher.bt_busy = false;
                match result {
                    Ok(new_state) => {
                        launcher.bt_state = Some(new_state);
                        launcher.error_message = None;
                    }
                    Err(err) => {
                        launcher.error_message = Some(err);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn render_bluetooth_view(&self, cx: &mut Context<Self>) -> Div {
        let p = self.palette();
        let body_h = list_height(self.config.size);

        let is_on = self.bt_state == Some(BluetoothState::On);
        let is_unavailable = self.bt_state == Some(BluetoothState::Unavailable);

        let (status_badge, badge_bg, badge_fg) = if self.bt_busy && self.bt_state.is_none() {
            ("Checking...", p.elevated, 0xa1a1aa)
        } else if self.bt_busy {
            (
                if is_on { "Turning off..." } else { "Turning on..." },
                p.elevated,
                p.accent,
            )
        } else {
            match self.bt_state {
                Some(BluetoothState::On) => ("ON", p.accent, 0x09090b),
                Some(BluetoothState::Off) => ("OFF", p.elevated, 0xa1a1aa),
                Some(BluetoothState::Unavailable) => ("Unavailable", p.elevated, 0x71717a),
                None => ("Unknown", p.elevated, 0x71717a),
            }
        };

        let headline = if self.bt_busy && self.bt_state.is_none() {
            "Checking Bluetooth radio..."
        } else if self.bt_busy {
            if is_on {
                "Disabling Bluetooth..."
            } else {
                "Enabling Bluetooth..."
            }
        } else {
            match self.bt_state {
                Some(BluetoothState::On) => "Bluetooth is On",
                Some(BluetoothState::Off) => "Bluetooth is Off",
                Some(BluetoothState::Unavailable) => "No Bluetooth radio found",
                None => "Bluetooth status unavailable",
            }
        };

        let subtext = if self.bt_busy {
            "Communicating with Windows Radio API..."
        } else {
            match self.bt_state {
                Some(BluetoothState::On) => "Radio active · Press Enter or Space to turn off",
                Some(BluetoothState::Off) => "Radio disabled · Press Enter or Space to turn on",
                Some(BluetoothState::Unavailable) => {
                    "Make sure a Bluetooth adapter is enabled in Windows"
                }
                None => "Press R to retry reading the Bluetooth radio",
            }
        };

        let button_label = if self.bt_busy {
            "Working..."
        } else if is_on {
            "Turn Off"
        } else {
            "Turn On"
        };

        let can_toggle = !self.bt_busy && !is_unavailable && self.bt_state.is_some();

        div()
            .flex()
            .flex_col()
            .size_full()
            .bg(rgb(p.surface))
            .border_1()
            .border_color(rgb(p.inner_border))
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
                                    .id("bt-back-btn")
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.view_mode = ViewMode::Launcher;
                                        this.input.clear();
                                        this.recompute_matches();
                                        this.start_blink_task(cx);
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
                                    .child("Bluetooth"),
                            ),
                    )
                    .child(
                        div()
                            .px_2()
                            .py_0p5()
                            .rounded_md()
                            .bg(rgb(badge_bg))
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(badge_fg))
                            .child(status_badge),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .h(px(body_h))
                    .flex_shrink_0()
                    .items_center()
                    .justify_center()
                    .gap_4()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_center()
                            .size(px(56.0))
                            .rounded(px(16.0))
                            .bg(rgb(if is_on { p.active_row_bg } else { p.hover }))
                            .border_1()
                            .border_color(rgb(if is_on { p.accent } else { p.subtle_border }))
                            .text_2xl()
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(if is_on { p.accent } else { 0x71717a }))
                            .child("ᛒ"),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .items_center()
                            .gap_1()
                            .child(
                                div()
                                    .text_lg()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(0xf4f4f5))
                                    .child(headline),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(0x71717a))
                                    .child(subtext),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .id("bt-toggle-btn")
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.toggle_bluetooth_state(cx);
                                    }))
                                    .px_4()
                                    .py_2()
                                    .rounded_lg()
                                    .bg(rgb(if can_toggle && !is_on {
                                        p.accent
                                    } else if can_toggle {
                                        p.active_row_bg
                                    } else {
                                        p.elevated
                                    }))
                                    .border_1()
                                    .border_color(rgb(if can_toggle {
                                        p.accent
                                    } else {
                                        p.subtle_border
                                    }))
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(if can_toggle && !is_on {
                                        0x09090b
                                    } else if can_toggle {
                                        0xf4f4f5
                                    } else {
                                        0x71717a
                                    }))
                                    .child(button_label),
                            )
                            .child(
                                div()
                                    .id("bt-refresh-btn")
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        if !this.bt_busy {
                                            this.refresh_bluetooth_state(cx);
                                        }
                                    }))
                                    .px_3()
                                    .py_2()
                                    .rounded_lg()
                                    .bg(rgb(p.hover))
                                    .border_1()
                                    .border_color(rgb(p.subtle_border))
                                    .text_xs()
                                    .text_color(rgb(0xa1a1aa))
                                    .child("Refresh"),
                            ),
                    ),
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
                            .unwrap_or_else(|| "Windows Bluetooth Radio".to_owned()),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(keycap("↵", p))
                            .child("Toggle")
                            .child(keycap("R", p))
                            .child("Refresh")
                            .child(keycap("Esc", p))
                            .child("Back"),
                    ),
            )
    }
}
