#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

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
    BackgroundEvent, cleanup_tray, config_path, configure_launcher_window, copy_to_clipboard,
    discover_apps, hide_window, icons::load_or_extract_icons, launch_target,
    load_clipboard_history, load_or_create_config, load_usage_stats, pick_screen_color_blocking,
    qr::{DetectedQr, scan_screen_qr_codes},
    rates::{load_cached_rates, refresh_rates_if_stale},
    read_from_clipboard, resize_and_center_window, save_clipboard_history, save_config,
    save_usage_stats, show_window, start_background_controller, sync_launch_at_login,
    sysmon::{CpuSample, SystemSnapshot, kill_process, sample_system},
    toggle_bluetooth_async, toggle_mute, trim_process_memory, update_global_hotkey,
};
use gpui::prelude::FluentBuilder;
use gpui::*;

const CALC_CARD_HEIGHT: f32 = 96.0;
const CURRENCY_PANEL_HEIGHT: f32 = 132.0;
const OUTER_BORDER: f32 = 1.0;
const BEZEL_INSET: f32 = 4.0;
const INNER_BORDER: f32 = 1.0;
const OUTER_RADIUS: f32 = 18.0;
const INNER_RADIUS: f32 = OUTER_RADIUS - OUTER_BORDER - BEZEL_INSET;
const ROW_HEIGHT: f32 = 36.0;
const ROW_GAP: f32 = 4.0;
const HEADER_HEIGHT: f32 = 44.0;
const FOOTER_HEIGHT: f32 = 32.0;
const OUTER_PADDING: f32 = 12.0;
const SECTION_GAP: f32 = 8.0;

fn list_height(size: SizePreset) -> f32 {
    let rows = size.visible_rows() as f32;
    rows * ROW_HEIGHT + (rows - 1.0) * ROW_GAP
}

fn window_height(size: SizePreset) -> f32 {
    (OUTER_BORDER + BEZEL_INSET + INNER_BORDER + OUTER_PADDING) * 2.0
        + HEADER_HEIGHT
        + list_height(size)
        + FOOTER_HEIGHT
        + SECTION_GAP * 2.0
}

#[derive(Clone, Copy)]
struct ThemePalette {
    outer_bg: u32,
    outer_border: u32,
    surface: u32,
    inner_border: u32,
    elevated: u32,
    active_row_bg: u32,
    active_row_border: u32,
    hover: u32,
    subtle_border: u32,
    accent: u32,
    selection_bg: u32,
}

impl ThemePalette {
    fn from_preset(preset: ThemePreset) -> Self {
        match preset {
            ThemePreset::Obsidian => Self {
                outer_bg: 0x101014,
                outer_border: 0x27272e,
                surface: 0x17171c,
                inner_border: 0x383842,
                elevated: 0x222229,
                active_row_bg: 0x182936,
                active_row_border: 0x28475c,
                hover: 0x1e1e25,
                subtle_border: 0x3b3b45,
                accent: 0x38bdf8,
                selection_bg: 0x0369a1cc,
            },
            ThemePreset::Midnight => Self {
                outer_bg: 0x0b0b14,
                outer_border: 0x23233a,
                surface: 0x12121f,
                inner_border: 0x333352,
                elevated: 0x1e1e33,
                active_row_bg: 0x221d3d,
                active_row_border: 0x3e336b,
                hover: 0x18182a,
                subtle_border: 0x363656,
                accent: 0xa78bfa,
                selection_bg: 0x6d28d9cc,
            },
            ThemePreset::Nord => Self {
                outer_bg: 0x1e222a,
                outer_border: 0x323946,
                surface: 0x252a34,
                inner_border: 0x434c5e,
                elevated: 0x313846,
                active_row_bg: 0x283c4a,
                active_row_border: 0x3f5f75,
                hover: 0x2b313e,
                subtle_border: 0x4c566a,
                accent: 0x88c0d0,
                selection_bg: 0x4c7c8fcc,
            },
            ThemePreset::Rose => Self {
                outer_bg: 0x130e12,
                outer_border: 0x30222b,
                surface: 0x1b1419,
                inner_border: 0x473340,
                elevated: 0x291e26,
                active_row_bg: 0x331a26,
                active_row_border: 0x5c2d42,
                hover: 0x22181f,
                subtle_border: 0x4d3745,
                accent: 0xfb7185,
                selection_bg: 0xbe123ccc,
            },
        }
    }
}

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
    fn new(config: Config, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus_handle = cx.focus_handle();
        window.focus(&focus_handle);
        let hwnd = configure_launcher_window();

        sync_launch_at_login(config.launch_at_login);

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
            is_visible: true,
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
        launcher.start_blink_task(cx);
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
                    if launcher.is_visible && launcher.view_mode != ViewMode::Settings {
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
                toggle_bluetooth_async();
                self.hide(cx);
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

    fn handle_clipboard_key_down(
        &mut self,
        key: &str,
        mods: Modifiers,
        key_char: &Option<String>,
        cx: &mut Context<Self>,
    ) {
        let visible_rows = self.visible_rows();
        let hits: Vec<(usize, String)> = self
            .clipboard
            .search(self.input.text())
            .into_iter()
            .map(|(i, s)| (i, s.to_owned()))
            .collect();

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
                if let Some((orig_idx, _)) = hits.get(self.selected_index)
                    && self.clipboard.remove(*orig_idx)
                {
                    save_clipboard_history(&self.clipboard);
                    let new_len = hits.len().saturating_sub(1);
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
                let total = hits.len();
                if total > 0 && self.selected_index + 1 < total {
                    self.selected_index += 1;
                    if self.selected_index >= self.scroll_offset + visible_rows {
                        self.scroll_offset = self.selected_index + 1 - visible_rows;
                    }
                }
            }
            "enter" | "return" => {
                if let Some((_, text)) = hits.get(self.selected_index) {
                    if copy_to_clipboard(text).is_ok() {
                        self.hide(cx);
                        return;
                    }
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

    fn render_qr_result_view(&self, cx: &mut Context<Self>) -> Div {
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

    fn render_color_result_view(&self, cx: &mut Context<Self>) -> Div {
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

    fn render_sysmon_view(&self, cx: &mut Context<Self>) -> Div {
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

    fn render_clipboard_view(&self, cx: &mut Context<Self>) -> Div {
        let p = self.palette();
        let visible_rows = self.visible_rows();
        let list_h = list_height(self.config.size);

        let hits: Vec<(usize, String)> = self
            .clipboard
            .search(self.input.text())
            .into_iter()
            .map(|(i, s)| (i, s.to_owned()))
            .collect();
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
                .map(|(offset, (_, text))| {
                    let idx = scroll_offset + offset;
                    let is_selected = idx == selected_index;
                    let preview = ClipboardHistory::preview(text);
                    let char_meta = format!("{} chars", text.chars().count());
                    let text_to_copy = text.clone();

                    div()
                        .id(("clip-row", idx))
                        .cursor_pointer()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if copy_to_clipboard(&text_to_copy).is_ok() {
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

    fn render_result_row(
        &self,
        idx: usize,
        entry: &ResolvedEntry,
        is_selected: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let p = self.palette();
        let item = &entry.item;
        let icon_el = render_row_icon(item, self.icons.get(&item.id), p);

        let right_meta = if is_selected {
            div()
                .flex()
                .flex_shrink_0()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .text_xs()
                        .text_color(rgb(0xa1a1aa))
                        .child(item.subtitle.clone()),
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
                )
        } else {
            div()
                .flex()
                .flex_shrink_0()
                .items_center()
                .text_xs()
                .text_color(rgb(0x63636e))
                .child(item.subtitle.clone())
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

    fn render_currency_panel(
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

    fn render_calculator_card(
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

    fn render_settings_view(&self, cx: &mut Context<Self>) -> Div {
        let p = self.palette();
        let body_h = list_height(self.config.size);

        let theme_cards = ThemePreset::ALL.into_iter().enumerate().map(|(idx, preset)| {
            let swatch = ThemePalette::from_preset(preset);
            let active = self.config.theme == preset;
            div()
                .id(("theme-btn", idx))
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, _, cx| this.set_theme(preset, cx)))
                .flex()
                .flex_col()
                .flex_1()
                .gap_1()
                .p_1p5()
                .rounded_lg()
                .bg(rgb(swatch.outer_bg))
                .border_1()
                .border_color(if active {
                    rgb(swatch.accent)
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
                        .text_color(rgb(0xf4f4f5))
                        .child(preset.label()),
                )
        });

        let size_buttons = SizePreset::ALL.into_iter().enumerate().map(|(idx, preset)| {
            let active = self.config.size == preset;
            div()
                .id(("size-btn", idx))
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.set_size(preset, window, cx)
                }))
                .flex()
                .flex_1()
                .items_center()
                .justify_between()
                .px_2p5()
                .py_1p5()
                .rounded_lg()
                .bg(if active {
                    rgb(p.active_row_bg)
                } else {
                    rgb(p.hover)
                })
                .border_1()
                .border_color(if active {
                    rgb(p.accent)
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
                        .text_color(rgb(0xf4f4f5))
                        .child(preset.label()),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(rgb(0x71717a))
                        .child(format!(
                            "{}px · {} rows",
                            preset.width() as i32,
                            preset.visible_rows()
                        )),
                )
        });

        let hotkey_options = ["Alt+Space", "Ctrl+Space", "Ctrl+Alt+Space"];
        let hotkey_buttons = hotkey_options.into_iter().enumerate().map(|(idx, combo)| {
            let active = self.config.hotkey.eq_ignore_ascii_case(combo);
            div()
                .id(("hotkey-btn", idx))
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.set_hotkey(combo, cx);
                }))
                .flex()
                .flex_1()
                .items_center()
                .justify_center()
                .px_2p5()
                .py_1()
                .rounded_lg()
                .bg(if active {
                    rgb(p.active_row_bg)
                } else {
                    rgb(p.hover)
                })
                .border_1()
                .border_color(if active {
                    rgb(p.accent)
                } else {
                    rgb(p.subtle_border)
                })
                .text_xs()
                .font_weight(if active {
                    FontWeight::SEMIBOLD
                } else {
                    FontWeight::NORMAL
                })
                .text_color(if active {
                    rgb(0xf4f4f5)
                } else {
                    rgb(0xa1a1aa)
                })
                .child(combo)
        });

        let startup_on = self.config.launch_at_login;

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
                                    .id("settings-back-btn")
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
                                    .child("Cuty Settings"),
                            ),
                    )
                    .child(
                        div()
                            .id("open-toml-btn")
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Some(path) = config_path() {
                                    let _ = launch_target(&path.to_string_lossy());
                                    this.hide(cx);
                                }
                            }))
                            .text_xs()
                            .text_color(rgb(0xa1a1aa))
                            .child("Edit config.toml ↗"),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .h(px(body_h))
                    .flex_shrink_0()
                    .overflow_hidden()
                    .gap_1p5()
                    .px_1()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(0xa1a1aa))
                                    .child("THEME"),
                            )
                            .child(div().flex().gap_2().children(theme_cards)),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(0xa1a1aa))
                                    .child("WINDOW SIZE"),
                            )
                            .child(div().flex().gap_2().children(size_buttons)),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(0xa1a1aa))
                                    .child("GLOBAL HOTKEY"),
                            )
                            .child(div().flex().gap_2().children(hotkey_buttons)),
                    )
                    .child(
                        div()
                            .id("startup-toggle")
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.toggle_launch_at_login(cx);
                            }))
                            .flex()
                            .items_center()
                            .justify_between()
                            .px_3()
                            .py_1()
                            .rounded_lg()
                            .bg(rgb(p.hover))
                            .border_1()
                            .border_color(rgb(p.subtle_border))
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(0xf4f4f5))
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
                                        rgb(0x09090b)
                                    } else {
                                        rgb(0xa1a1aa)
                                    })
                                    .child(if startup_on { "ON" } else { "OFF" }),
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
                            .unwrap_or_else(|| "Changes are saved automatically to config.toml".to_owned()),
                    )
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

fn render_highlighted_title(title: &str, matched_indices: &[usize], accent: u32) -> Div {
    let mut container = div().flex().min_w_0().overflow_hidden().items_center().text_sm();

    if matched_indices.is_empty() {
        return container.text_color(rgb(0xf4f4f5)).child(title.to_owned());
    }

    let mut current_run = String::new();
    let mut current_is_match = false;
    let mut match_pos = 0;

    for (idx, ch) in title.chars().enumerate() {
        let is_match = matched_indices.get(match_pos).copied() == Some(idx);
        if is_match {
            match_pos += 1;
        }

        if idx > 0 && is_match != current_is_match {
            let segment = std::mem::take(&mut current_run);
            container = container.child(style_title_segment(segment, current_is_match, accent));
        }

        current_is_match = is_match;
        current_run.push(ch);
    }

    if !current_run.is_empty() {
        container = container.child(style_title_segment(current_run, current_is_match, accent));
    }

    container
}

fn style_title_segment(text: String, is_match: bool, accent: u32) -> Div {
    if is_match {
        div()
            .text_color(rgb(accent))
            .font_weight(FontWeight::SEMIBOLD)
            .child(text)
    } else {
        div().text_color(rgb(0xf4f4f5)).child(text)
    }
}

fn caret(visible: bool, accent: u32) -> Div {
    // Zero-width wrapper so moving the caret between letters never shifts surrounding text.
    div()
        .relative()
        .w(px(0.0))
        .h(px(18.0))
        .child(
            div()
                .absolute()
                .top_0()
                .left(px(-1.0))
                .w(px(2.0))
                .h(px(18.0))
                .rounded_sm()
                .bg(if visible {
                    rgb(accent)
                } else {
                    rgba(0x00000000)
                }),
        )
}

fn render_row_icon(
    item: &LauncherItem,
    icon_path: Option<&PathBuf>,
    p: ThemePalette,
) -> AnyElement {
    if let Some(path) = icon_path {
        return img(path.clone())
            .size(px(20.0))
            .rounded_sm()
            .flex_shrink_0()
            .into_any_element();
    }

    if let ItemAction::CopyToClipboard(glyph) = &item.action
        && item.id.starts_with("sym:")
    {
        return div()
            .flex()
            .flex_shrink_0()
            .size(px(22.0))
            .items_center()
            .justify_center()
            .rounded_md()
            .bg(rgb(p.elevated))
            .border_1()
            .border_color(rgb(p.subtle_border))
            .text_sm()
            .text_color(rgb(0xf4f4f5))
            .child(glyph.clone())
            .into_any_element();
    }

    let badge = match &item.action {
        ItemAction::CopyToClipboard(_) if item.id.starts_with("calc:") => "=".to_owned(),
        ItemAction::CopyToClipboard(_) if item.id.starts_with("fx:") => "$".to_owned(),
        ItemAction::CopyToClipboard(_) => "✦".to_owned(),
        ItemAction::ToggleBluetooth => "ᛒ".to_owned(),
        ItemAction::ToggleMute => "♪".to_owned(),
        ItemAction::OpenUrl(_) => "G".to_owned(),
        ItemAction::PickScreenColor => "◉".to_owned(),
        ItemAction::ScanScreenQr => "⊞".to_owned(),
        ItemAction::OpenSystemMonitor => "⚡".to_owned(),
        ItemAction::OpenClipboard => "⧉".to_owned(),
        ItemAction::OpenSettings => "⚙".to_owned(),
        ItemAction::OpenConfig | ItemAction::ReloadApps | ItemAction::Quit => "⌘".to_owned(),
        ItemAction::Launch(_) => item
            .title
            .chars()
            .next()
            .map(|c| c.to_uppercase().to_string())
            .unwrap_or_else(|| "·".to_owned()),
    };

    div()
        .flex()
        .flex_shrink_0()
        .size(px(20.0))
        .items_center()
        .justify_center()
        .rounded_sm()
        .bg(rgb(p.elevated))
        .text_xs()
        .text_color(rgb(p.accent))
        .child(badge)
        .into_any_element()
}

fn enter_action_label(entry: Option<&ResolvedEntry>) -> &'static str {
    let Some(entry) = entry else {
        return "Open";
    };
    match entry.item.action {
        ItemAction::Launch(_)
        | ItemAction::OpenSettings
        | ItemAction::OpenClipboard
        | ItemAction::OpenSystemMonitor => "Open",
        ItemAction::PickScreenColor => "Pick",
        ItemAction::ScanScreenQr => "Scan",
        ItemAction::CopyToClipboard(_) => "Copy",
        ItemAction::OpenUrl(_) => "Search",
        ItemAction::ToggleBluetooth | ItemAction::ToggleMute => "Toggle",
        ItemAction::OpenConfig | ItemAction::ReloadApps | ItemAction::Quit => "Run",
    }
}

fn keycap(label: &'static str, p: ThemePalette) -> Div {
    div()
        .px_1p5()
        .py_0p5()
        .rounded_sm()
        .bg(rgb(p.elevated))
        .border_1()
        .border_color(rgb(p.subtle_border))
        .text_xs()
        .text_color(rgb(0xd4d4d8))
        .child(label)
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
            focus: true,
            is_resizable: false,
            is_movable: true,
            window_background: WindowBackgroundAppearance::Transparent,
            ..Default::default()
        };

        let cfg = config.clone();
        cx.open_window(options, move |window, cx| {
            cx.new(|cx| CutyLauncher::new(cfg, window, cx))
        })
        .expect("failed to open Cuty window");
    });
}
