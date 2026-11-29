#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod components;
mod theme;
mod views;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use cuty_core::{
    Config, ItemAction, LauncherItem, ResolvedEntry, SizePreset, ThemePreset, UsageStats,
    clipboard::ClipboardHistory, color::RgbColor, currency::DollarRates, input::TextInput,
    resolve_query,
};
use cuty_platform::{
    BackgroundEvent, BluetoothState, capture_screen_to_clipboard, cleanup_tray, config_path,
    configure_launcher_window, copy_to_clipboard, discover_apps, get_bluetooth_state, hide_window,
    icons::load_or_extract_icons, launch_target, load_clipboard_history, load_or_create_config,
    load_usage_stats, pick_screen_color_blocking,
    qr::{DetectedQr, scan_screen_qr_codes},
    rates::{load_cached_rates, refresh_rates_if_stale},
    read_from_clipboard, resize_and_center_window, save_clipboard_history, save_config,
    save_usage_stats, set_bluetooth_state, show_window, start_background_controller,
    sync_launch_at_login,
    sysmon::{CpuSample, SystemSnapshot, kill_process, sample_system},
    toggle_mute, trim_process_memory, update_global_hotkey,
};
use gpui::*;
use crate::components::{caret, enter_action_label, keycap};
use crate::theme::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ViewMode {
    Launcher,
    Clipboard,
    SystemMonitor,
    ColorResult,
    QrResult,
    Settings,
}

struct CutyLauncher {
    hwnd: Option<isize>,
    window_handle: AnyWindowHandle,
    focus_handle: FocusHandle,
    _activation_sub: Subscription,
    is_visible: bool,
    view_mode: ViewMode,
    config: Config,
    input: TextInput,
    items: Vec<LauncherItem>,
    icons: HashMap<String, PathBuf>,
    rates: Option<DollarRates>,
    clipboard: ClipboardHistory,
    sysmon: SystemSnapshot,
    prev_cpu: Option<CpuSample>,
    picked_color: Option<RgbColor>,
    qr_results: Vec<DetectedQr>,
    bt_state: Option<BluetoothState>,
    bt_busy: bool,
    usage: UsageStats,
    /// Cached resolved results: recomputed only when `input`, `items`, or `rates` change.
    matches: Vec<ResolvedEntry>,
    selected_index: usize,
    scroll_offset: usize,
    cursor_visible: bool,
    error_message: Option<String>,
    _blink_task: Option<Task<()>>,
    _sysmon_task: Option<Task<()>>,
}

impl CutyLauncher {
    fn new(
        config: Config,
        start_hidden: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus_handle = cx.focus_handle();
        window.focus(&focus_handle);
        let hwnd = configure_launcher_window();

        // Never let a debug `cargo run` overwrite the user's production Windows startup entry.
        if !cfg!(debug_assertions) {
            sync_launch_at_login(config.launch_at_login);
        }

        let items = discover_apps();
        let usage = load_usage_stats();
        let rates = load_cached_rates();
        let mut clipboard = load_clipboard_history();
        if let Some(current) = read_from_clipboard()
            && clipboard.push(current)
        {
            save_clipboard_history(&clipboard);
        }

        // Refresh Argentina USD rates in the background if missing or older than 15 minutes.
        cx.spawn(async move |this, cx| {
            let fresh = cx
                .background_executor()
                .spawn(async move { refresh_rates_if_stale() })
                .await;
            if let Some(fresh_rates) = fresh {
                let _ = this.update(cx, |launcher, cx| {
                    launcher.rates = Some(fresh_rates);
                    launcher.recompute_matches();
                    cx.notify();
                });
            }
        })
        .detach();

        let icon_targets: Vec<(String, String)> = items
            .iter()
            .filter_map(|item| match &item.action {
                ItemAction::Launch(target) => Some((item.id.clone(), target.clone())),
                _ => None,
            })
            .collect();

        // Extract/load 32x32 PNG icons asynchronously on a background thread (0ms startup delay).
        cx.spawn(async move |this, cx| {
            let loaded = cx
                .background_executor()
                .spawn(async move { load_or_extract_icons(&icon_targets) })
                .await;
            let _ = this.update(cx, |launcher, cx| {
                launcher.icons = loaded;
                cx.notify();
            });
        })
        .detach();

        let activation_sub = cx.observe_window_activation(window, |this, window, cx| {
            if !window.is_window_active() && this.is_visible {
                this.hide(cx);
            }
        });

        let mut error_message = None;
        match start_background_controller(&config.hotkey) {
            Ok(event_rx) => {
                let rx = Arc::new(std::sync::Mutex::new(event_rx));
                let window_handle = window.window_handle();
                cx.spawn(async move |this, cx| {
                    loop {
                        let rx_clone = Arc::clone(&rx);
                        let event = cx
                            .background_executor()
                            .spawn(async move {
                                rx_clone.lock().ok().and_then(|guard| guard.recv().ok())
                            })
                            .await;

                        let Some(event) = event else {
                            break;
                        };

                        let updated = window_handle.update(cx, |_, window, cx| {
                            let _ = this.update(cx, |launcher, cx| match event {
                                BackgroundEvent::ToggleLauncher => {
                                    launcher.toggle_visibility(window, cx);
                                }
                                BackgroundEvent::ShowLauncher => {
                                    launcher.show(window, cx);
                                }
                                BackgroundEvent::ReloadApps => {
                                    launcher.reload_apps(cx);
                                }
                                BackgroundEvent::ClipboardChanged => {
                                    if let Some(text) = read_from_clipboard()
                                        && launcher.clipboard.push(text)
                                    {
                                        save_clipboard_history(&launcher.clipboard);
                                        if launcher.view_mode == ViewMode::Clipboard {
                                            cx.notify();
                                        }
                                    }
                                }
                                BackgroundEvent::Quit => {
                                    cleanup_tray();
                                    cx.quit();
                                }
                            });
                        });
                        if updated.is_err() {
                            break;
                        }
                    }
                })
                .detach();
            }
            Err(err) => {
                error_message = Some(err);
            }
        }

        let mut launcher = Self {
            hwnd,
            window_handle: window.window_handle(),
            focus_handle,
            _activation_sub: activation_sub,
            is_visible: !start_hidden,
            view_mode: ViewMode::Launcher,
            config,
            input: TextInput::default(),
            items,
            icons: HashMap::new(),
            rates,
            clipboard,
            sysmon: SystemSnapshot::default(),
            prev_cpu: None,
            picked_color: None,
            qr_results: Vec::new(),
            bt_state: None,
            bt_busy: false,
            usage,
            matches: Vec::new(),
            selected_index: 0,
            scroll_offset: 0,
            cursor_visible: true,
            error_message,
            _blink_task: None,
            _sysmon_task: None,
        };
        launcher.recompute_matches();
        if start_hidden {
            if let Some(hwnd) = launcher.hwnd {
                hide_window(hwnd);
            }
            trim_process_memory();
        } else {
            launcher.start_blink_task(cx);
        }
        launcher
    }

    fn start_blink_task(&mut self, cx: &mut Context<Self>) {
        if self._blink_task.is_some() {
            return;
        }
        self._blink_task = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(530))
                    .await;
                let Ok(()) = this.update(cx, |launcher, cx| {
                    if launcher.is_visible
                        && matches!(launcher.view_mode, ViewMode::Launcher | ViewMode::Clipboard)
                    {
                        launcher.cursor_visible = !launcher.cursor_visible;
                        cx.notify();
                    }
                }) else {
                    break;
                };
            }
        }));
    }

    fn start_sysmon_task(&mut self, cx: &mut Context<Self>) {
        if self._sysmon_task.is_some() {
            return;
        }
        self._sysmon_task = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(1000))
                    .await;
                let should_poll = this
                    .update(cx, |launcher, _| {
                        if launcher.is_visible && launcher.view_mode == ViewMode::SystemMonitor {
                            Some(launcher.prev_cpu)
                        } else {
                            None
                        }
                    })
                    .ok()
                    .flatten();

                if let Some(prev) = should_poll {
                    let (snap, sample) = cx
                        .background_executor()
                        .spawn(async move { sample_system(prev) })
                        .await;
                    let _ = this.update(cx, |launcher, cx| {
                        launcher.sysmon = snap;
                        launcher.prev_cpu = Some(sample);
                        cx.notify();
                    });
                } else {
                    break;
                }
            }
        }));
    }

    fn palette(&self) -> ThemePalette {
        ThemePalette::from_preset(self.config.theme)
    }

    fn visible_rows(&self) -> usize {
        self.config.size.visible_rows()
    }

    fn set_theme(&mut self, theme: ThemePreset, cx: &mut Context<Self>) {
        self.config.theme = theme;
        save_config(&self.config);
        cx.notify();
    }

    fn set_size(&mut self, size_preset: SizePreset, window: &mut Window, cx: &mut Context<Self>) {
        self.config.size = size_preset;
        save_config(&self.config);
        let w = size_preset.width();
        let h = window_height(size_preset);
        window.resize(size(px(w), px(h)));
        if let Some(hwnd) = self.hwnd {
            resize_and_center_window(hwnd, w, h);
        }
        window.refresh();
        cx.notify();
    }

    fn set_hotkey(&mut self, hotkey: &str, cx: &mut Context<Self>) {
        if self.config.hotkey.eq_ignore_ascii_case(hotkey) {
            return;
        }
        match update_global_hotkey(hotkey, &self.config.hotkey) {
            Ok(()) => {
                self.config.hotkey = hotkey.to_owned();
                save_config(&self.config);
                self.error_message = None;
            }
            Err(err) => {
                self.error_message = Some(err);
            }
        }
        cx.notify();
    }

    fn toggle_launch_at_login(&mut self, cx: &mut Context<Self>) {
        self.config.launch_at_login = !self.config.launch_at_login;
        sync_launch_at_login(self.config.launch_at_login);
        save_config(&self.config);
        cx.notify();
    }

    fn hide(&mut self, cx: &mut Context<Self>) {
        self.is_visible = false;
        self.view_mode = ViewMode::Launcher;
        self._blink_task = None;
        self._sysmon_task = None;
        self.qr_results = Vec::new();
        self.sysmon.top_processes = Vec::new();
        self.bt_state = None;
        self.bt_busy = false;
        if let Some(hwnd) = self.hwnd {
            hide_window(hwnd);
        }
        trim_process_memory();
        cx.notify();
    }

    fn show(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.is_visible = true;
        self.view_mode = ViewMode::Launcher;
        self.input.clear();
        self.error_message = None;
        self.cursor_visible = true;
        self.recompute_matches();
        self.start_blink_task(cx);
        if let Some(hwnd) = self.hwnd {
            show_window(hwnd);
        }
        window.activate_window();
        window.focus(&self.focus_handle);
        cx.notify();
    }

    fn toggle_visibility(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_visible {
            self.hide(cx);
        } else {
            self.show(window, cx);
        }
    }

    fn reload_apps(&mut self, cx: &mut Context<Self>) {
        self.items = discover_apps();
        self.input.clear();
        self.recompute_matches();

        let icon_targets: Vec<(String, String)> = self
            .items
            .iter()
            .filter_map(|item| match &item.action {
                ItemAction::Launch(target) => Some((item.id.clone(), target.clone())),
                _ => None,
            })
            .collect();

        cx.spawn(async move |this, cx| {
            let loaded = cx
                .background_executor()
                .spawn(async move { load_or_extract_icons(&icon_targets) })
                .await;
            let _ = this.update(cx, |launcher, cx| {
                launcher.icons = loaded;
                cx.notify();
            });
        })
        .detach();

        cx.notify();
    }

    fn recompute_matches(&mut self) {
        self.matches = resolve_query(
            &self.items,
            self.input.text(),
            &self.usage,
            self.rates.as_ref(),
        );
        self.selected_index = 0;
        self.scroll_offset = 0;
    }

    fn start_color_pick(&mut self, cx: &mut Context<Self>) {
        self.hide(cx);
        let window_handle = self.window_handle;
        cx.spawn(async move |this, cx| {
            let picked = cx
                .background_executor()
                .spawn(async move { pick_screen_color_blocking() })
                .await;

            if let Some((r, g, b)) = picked {
                let _ = window_handle.update(cx, |_, window, cx| {
                    let _ = this.update(cx, |launcher, cx| {
                        launcher.picked_color = Some(RgbColor { r, g, b });
                        launcher.is_visible = true;
                        launcher.view_mode = ViewMode::ColorResult;
                        launcher.selected_index = 0;
                        launcher.error_message = None;
                        if let Some(hwnd) = launcher.hwnd {
                            show_window(hwnd);
                        }
                        window.activate_window();
                        window.focus(&launcher.focus_handle);
                        cx.notify();
                    });
                });
            }
        })
        .detach();
    }

    fn start_qr_scan(&mut self, cx: &mut Context<Self>) {
        self.hide(cx);
        let window_handle = self.window_handle;
        cx.spawn(async move |this, cx| {
            // Brief delay so the hidden Cuty window is fully off-screen before BitBlt.
            cx.background_executor()
                .timer(Duration::from_millis(120))
                .await;
            let scanned = cx
                .background_executor()
                .spawn(async move { scan_screen_qr_codes() })
                .await;

            let _ = window_handle.update(cx, |_, window, cx| {
                let _ = this.update(cx, |launcher, cx| {
                    match scanned {
                        Ok(codes) => {
                            launcher.qr_results = codes;
                            launcher.error_message = None;
                        }
                        Err(err) => {
                            launcher.qr_results.clear();
                            launcher.error_message = Some(err);
                        }
                    }
                    launcher.is_visible = true;
                    launcher.view_mode = ViewMode::QrResult;
                    launcher.selected_index = 0;
                    launcher.scroll_offset = 0;
                    if let Some(hwnd) = launcher.hwnd {
                        show_window(hwnd);
                    }
                    window.activate_window();
                    window.focus(&launcher.focus_handle);
                    cx.notify();
                });
            });
        })
        .detach();
    }

    fn maybe_refresh_bluetooth(&mut self, cx: &mut Context<Self>) {
        if self.bt_state.is_some()
            || self.bt_busy
            || !self
                .matches
                .iter()
                .any(|e| e.item.action == ItemAction::ToggleBluetooth)
        {
            return;
        }
        self.bt_busy = true;
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { get_bluetooth_state() })
                .await;
            let _ = this.update(cx, |launcher, cx| {
                launcher.bt_busy = false;
                if let Ok(state) = result {
                    launcher.bt_state = Some(state);
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn toggle_bluetooth_inline(&mut self, cx: &mut Context<Self>) {
        if self.bt_busy {
            return;
        }
        self.bt_busy = true;
        self.error_message = None;
        let known = self.bt_state;
        cx.notify();

        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    let current = match known {
                        Some(state) => state,
                        None => get_bluetooth_state()?,
                    };
                    if current == BluetoothState::Unavailable {
                        return Ok(BluetoothState::Unavailable);
                    }
                    set_bluetooth_state(current != BluetoothState::On)
                })
                .await;
            let _ = this.update(cx, |launcher, cx| {
                launcher.bt_busy = false;
                match result {
                    Ok(new_state) => launcher.bt_state = Some(new_state),
                    Err(err) => launcher.error_message = Some(err),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn execute_index(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(entry) = self.matches.get(index).cloned() else {
            return;
        };

        match entry.item.action {
            ItemAction::Launch(target_id) => match launch_target(&target_id) {
                Ok(()) => {
                    self.usage.record_launch(&entry.item.id);
                    save_usage_stats(&self.usage);
                    self.hide(cx);
                }
                Err(err) => {
                    self.error_message = Some(err);
                    cx.notify();
                }
            },
            ItemAction::OpenUrl(url) => {
                if !url.starts_with("https://") {
                    self.error_message = Some("Blocked non-HTTPS URL".to_owned());
                    cx.notify();
                    return;
                }
                match launch_target(&url) {
                    Ok(()) => self.hide(cx),
                    Err(err) => {
                        self.error_message = Some(err);
                        cx.notify();
                    }
                }
            }
            ItemAction::CopyToClipboard(text) => match copy_to_clipboard(&text) {
                Ok(()) => self.hide(cx),
                Err(err) => {
                    self.error_message = Some(err);
                    cx.notify();
                }
            },
            ItemAction::ToggleBluetooth => {
                self.toggle_bluetooth_inline(cx);
            }
            ItemAction::ToggleMute => {
                toggle_mute();
                self.hide(cx);
            }
            ItemAction::PickScreenColor => {
                self.start_color_pick(cx);
            }
            ItemAction::ScanScreenQr => {
                self.start_qr_scan(cx);
            }
            ItemAction::CaptureScreenshot => {
                self.hide(cx);
                cx.spawn(async move |_, cx| {
                    cx.background_executor()
                        .timer(Duration::from_millis(160))
                        .await;
                    let _ = cx
                        .background_executor()
                        .spawn(async move { capture_screen_to_clipboard() })
                        .await;
                })
                .detach();
            }
            ItemAction::OpenSystemMonitor => {
                self.view_mode = ViewMode::SystemMonitor;
                self.selected_index = 0;
                self.scroll_offset = 0;
                self.error_message = None;
                let (snap, sample) = sample_system(self.prev_cpu);
                self.sysmon = snap;
                self.prev_cpu = Some(sample);
                self.start_sysmon_task(cx);
                cx.notify();
            }
            ItemAction::OpenClipboard => {
                self.view_mode = ViewMode::Clipboard;
                self.input.clear();
                self.selected_index = 0;
                self.scroll_offset = 0;
                self.error_message = None;
                cx.notify();
            }
            ItemAction::OpenSettings => {
                self.view_mode = ViewMode::Settings;
                self.error_message = None;
                cx.notify();
            }
            ItemAction::OpenConfig => {
                if let Some(path) = config_path() {
                    match launch_target(&path.to_string_lossy()) {
                        Ok(()) => self.hide(cx),
                        Err(err) => {
                            self.error_message = Some(err);
                            cx.notify();
                        }
                    }
                }
            }
            ItemAction::ReloadApps => {
                self.reload_apps(cx);
            }
            ItemAction::Quit => {
                cleanup_tray();
                cx.quit();
            }
        }
    }

    fn handle_key_down(
        &mut self,
        event: &KeyDownEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = event.keystroke.key.as_str();
        let mods = event.keystroke.modifiers;
        self.error_message = None;
        self.cursor_visible = true;

        if mods.control && !mods.alt && !mods.platform && key.eq_ignore_ascii_case("q") {
            cleanup_tray();
            cx.quit();
            return;
        }

        if self.view_mode == ViewMode::Settings {
            if matches!(key, "escape" | "backspace") {
                self.view_mode = ViewMode::Launcher;
                self.input.clear();
                self.recompute_matches();
                cx.notify();
            }
            return;
        }

        if self.view_mode == ViewMode::QrResult {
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
            return;
        }

        if self.view_mode == ViewMode::ColorResult {
            match key {
                "escape" | "backspace" => {
                    self.view_mode = ViewMode::Launcher;
                    self.qr_results = Vec::new();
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
            return;
        }

        if self.view_mode == ViewMode::SystemMonitor {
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
            return;
        }

        if self.view_mode == ViewMode::Clipboard {
            self.handle_clipboard_key_down(key, mods, &event.keystroke.key_char, cx);
            return;
        }

        if mods.control && !mods.alt && !mods.platform {
            match key.to_ascii_lowercase().as_str() {
                "a" => {
                    self.input.select_all();
                    cx.notify();
                    return;
                }
                "c" => {
                    if let Some(selected) = self.input.selected_text() {
                        let _ = copy_to_clipboard(selected);
                    }
                    return;
                }
                "x" => {
                    if let Some(selected) = self.input.selected_text().map(str::to_owned) {
                        let _ = copy_to_clipboard(&selected);
                        if self.input.backspace() {
                            self.recompute_matches();
                        }
                        cx.notify();
                    }
                    return;
                }
                "v" => {
                    if let Some(pasted) = read_from_clipboard() {
                        let clean: String = pasted
                            .chars()
                            .map(|c| if c == '\r' || c == '\n' { ' ' } else { c })
                            .filter(|c| !c.is_control())
                            .collect();
                        if self.input.insert_str(&clean) {
                            self.recompute_matches();
                            cx.notify();
                        }
                    }
                    return;
                }
                "backspace" => {
                    if self.input.backspace_word() {
                        self.recompute_matches();
                        cx.notify();
                    }
                    return;
                }
                _ => {}
            }
        }

        let visible_rows = self.visible_rows();
        match key {
            "escape" => {
                self.hide(cx);
                return;
            }
            "backspace" => {
                if self.input.backspace() {
                    self.recompute_matches();
                }
            }
            "delete" => {
                if self.input.delete() {
                    self.recompute_matches();
                }
            }
            "left" => self.input.move_left(mods.shift),
            "right" => self.input.move_right(mods.shift),
            "home" => self.input.move_home(mods.shift),
            "end" => self.input.move_end(mods.shift),
            "space" if !mods.control && !mods.alt && !mods.platform => {
                if self.input.insert_str(" ") {
                    self.recompute_matches();
                }
            }
            "up" => {
                self.selected_index = self.selected_index.saturating_sub(1);
                if self.selected_index < self.scroll_offset {
                    self.scroll_offset = self.selected_index;
                }
            }
            "down" => {
                let total = self.matches.len();
                if total > 0 && self.selected_index + 1 < total {
                    self.selected_index += 1;
                    if self.selected_index >= self.scroll_offset + visible_rows {
                        self.scroll_offset = self.selected_index + 1 - visible_rows;
                    }
                }
            }
            "enter" | "return" => {
                self.execute_index(self.selected_index, cx);
                return;
            }
            _ => {
                if !mods.control
                    && !mods.alt
                    && !mods.platform
                    && let Some(ch) = &event.keystroke.key_char
                    && !ch.chars().any(char::is_control)
                {
                    if self.input.insert_str(ch) {
                        self.recompute_matches();
                    }
                }
            }
        }

        cx.notify();
    }

}

impl Render for CutyLauncher {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette();

        let inner_content = if self.view_mode == ViewMode::Settings {
            self.render_settings_view(cx)
        } else if self.view_mode == ViewMode::Clipboard {
            self.render_clipboard_view(cx)
        } else if self.view_mode == ViewMode::SystemMonitor {
            self.render_sysmon_view(cx)
        } else if self.view_mode == ViewMode::ColorResult {
            self.render_color_result_view(cx)
        } else if self.view_mode == ViewMode::QrResult {
            self.render_qr_result_view(cx)
        } else {
            self.maybe_refresh_bluetooth(cx);
            let visible_rows = self.visible_rows();
            let list_h = list_height(self.config.size);
            let total_matches = self.matches.len();

            let selected_index = if total_matches == 0 {
                0
            } else {
                self.selected_index.min(total_matches - 1)
            };

            let max_offset = total_matches.saturating_sub(visible_rows);
            let scroll_offset = self.scroll_offset.min(max_offset);
            let visible_end = (scroll_offset + visible_rows).min(total_matches);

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
                            .child("Search apps, commands, or math..."),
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

            let calc_hero = self.matches.first().and_then(|entry| {
                if entry.item.id.starts_with("calc:") {
                    if let ItemAction::CopyToClipboard(val) = &entry.item.action {
                        return Some((self.input.text().trim().to_owned(), val.clone()));
                    }
                }
                None
            });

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

            let results_list = if total_matches == 0 {
                div()
                    .flex()
                    .h(px(list_h))
                    .flex_shrink_0()
                    .items_center()
                    .justify_center()
                    .text_sm()
                    .text_color(rgb(0x71717a))
                    .child("No matching results")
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
            } else {
                let rows: Vec<_> = self.matches[scroll_offset..visible_end]
                    .iter()
                    .enumerate()
                    .map(|(offset, entry)| {
                        let idx = scroll_offset + offset;
                        self.render_result_row(idx, entry, idx == selected_index, cx)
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

            let status_label = if total_matches == 0 {
                "0".to_owned()
            } else {
                format!("{}/{}", selected_index + 1, total_matches)
            };
            let enter_label = enter_action_label(self.matches.get(selected_index));

            let footer = match &self.error_message {
                Some(err) => div()
                    .flex()
                    .items_center()
                    .text_xs()
                    .text_color(rgb(0xf87171))
                    .child(err.clone()),
                None => div()
                    .flex()
                    .items_center()
                    .justify_between()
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
                                    .child("cuty"),
                            )
                            .child(div().text_color(rgb(0x52525b)).child("·"))
                            .child(status_label),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(keycap("Alt+Space", p))
                            .child("Toggle")
                            .child(keycap("↵", p))
                            .child(enter_label)
                            .child(keycap("Esc", p))
                            .child("Hide"),
                    ),
            };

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
                        .gap_2p5()
                        .px_3()
                        .rounded(px(10.0))
                        .bg(rgb(p.elevated))
                        .border_1()
                        .border_color(rgb(p.subtle_border))
                        .text_lg()
                        .child(
                            div()
                                .flex_shrink_0()
                                .font_weight(FontWeight::BOLD)
                                .text_color(rgb(p.accent))
                                .child("›"),
                        )
                        .child(query_display),
                )
                .child(results_list)
                .child(
                    div()
                        .flex()
                        .flex_shrink_0()
                        .h(px(FOOTER_HEIGHT))
                        .items_center()
                        .pt_2()
                        .border_t_1()
                        .border_color(rgb(p.elevated))
                        .child(div().w_full().child(footer)),
                )
        };

        div()
            .id("cuty-root")
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::handle_key_down))
            .size_full()
            .bg(rgb(p.outer_bg))
            .border_1()
            .border_color(rgb(p.outer_border))
            .rounded(px(OUTER_RADIUS))
            .p(px(BEZEL_INSET))
            .child(inner_content)
    }
}

fn main() {
    let start_hidden = std::env::args().any(|arg| arg == "--background");
    let config = load_or_create_config();
    let initial_size = config.size;

    Application::new().run(move |cx: &mut App| {
        let bounds = Bounds::centered(
            None,
            size(px(initial_size.width()), px(window_height(initial_size))),
            cx,
        );
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: None,
            kind: WindowKind::PopUp,
            focus: !start_hidden,
            is_resizable: false,
            is_movable: true,
            window_background: WindowBackgroundAppearance::Transparent,
            ..Default::default()
        };

        let cfg = config.clone();
        cx.open_window(options, move |window, cx| {
            cx.new(|cx| CutyLauncher::new(cfg, start_hidden, window, cx))
        })
        .expect("failed to open Cuty window");
    });
}
