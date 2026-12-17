#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod components;
mod icons;
mod theme;
mod views;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use cuty_core::{
    BackdropMode, Config, HomeMode, ItemAction, LauncherItem, Quicklink, QuicklinkKind,
    ResolvedEntry, SizePreset, ThemePreset, UsageStats, color::RgbColor, currency::DollarRates,
    expand_quicklink_url, input::TextInput, instant::should_query_instant_answer, resolve_query,
    translate::{TranslationResult, detect_es_en_pair, parse_translate_query},
};
use cuty_platform::{
    AudioMuteState, BackgroundEvent, BluetoothState, ClipboardCapture, capture_screen_to_clipboard,
    cleanup_backdrop, cleanup_tray, config_path, configure_launcher_window, copy_to_clipboard,
    delete_clipboard_images, discover_apps, get_audio_mute_state, get_bluetooth_state, hide_window,
    icons::load_or_extract_icons,
    instant::{FetchedInstantAnswer, fetch_instant_answer},
    launch_target, launch_target_as_admin, load_clipboard_history, load_or_create_config,
    load_or_fetch_favicons, load_usage_stats, open_file_location, open_in_terminal,
    pick_screen_color_blocking,
    qr::{DetectedQr, scan_screen_qr_codes},
    rates::{load_cached_rates, refresh_rates_if_stale},
    read_clipboard_content, read_from_clipboard, resize_and_center_window, resolve_target_path,
    save_clipboard_history, save_clipboard_image, save_config, save_usage_stats, set_audio_mute,
    set_bluetooth_state, set_window_cloaked, show_window, start_background_controller,
    stop_timer_alert, sync_backdrop, sync_launch_at_login,
    sysmon::{CpuSample, SystemSnapshot, sample_system},
    translate::translate_es_en,
    trim_process_memory, update_global_hotkey,
};
use gpui::*;
use crate::theme::*;
use crate::views::clipboard::ClipboardViewState;
use crate::views::notes::NotesState;
use crate::views::quicklinks::{FormReturnTarget, QuicklinkFormState, QuicklinkManagerState};
use crate::views::timer::{ClockState, ClockTab};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ViewMode {
    Launcher,
    Clipboard,
    Notes,
    SystemMonitor,
    ColorResult,
    QrResult,
    Timer,
    QuicklinkForm,
    QuicklinkManager,
    Settings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ContextAction {
    Open,
    OpenInTerminal,
    EditQuicklink,
    DeleteQuicklink,
    RunAsAdmin,
    OpenLocation,
    CopyPath,
    CopyUrl,
    HideApp,
}

impl ContextAction {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Open => "Open",
            Self::OpenInTerminal => "Open in Terminal",
            Self::EditQuicklink => "Edit Quicklink",
            Self::DeleteQuicklink => "Delete Quicklink",
            Self::RunAsAdmin => "Run as Administrator",
            Self::OpenLocation => "Open File Location",
            Self::CopyPath => "Copy Path",
            Self::CopyUrl => "Copy URL",
            Self::HideApp => "Hide from Launcher",
        }
    }

    pub(crate) fn badge(self) -> &'static str {
        match self {
            Self::Open => "OPN",
            Self::OpenInTerminal => "TRM",
            Self::EditQuicklink => "EDT",
            Self::DeleteQuicklink => "DEL",
            Self::RunAsAdmin => "UAC",
            Self::OpenLocation => "DIR",
            Self::CopyPath | Self::CopyUrl => "CPY",
            Self::HideApp => "HID",
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct PendingQueryLink {
    pub id: String,
    pub name: String,
    pub template: String,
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
    clipboard_state: ClipboardViewState,
    search_history: SearchHistory,
    sysmon: SystemSnapshot,
    prev_cpu: Option<CpuSample>,
    picked_color: Option<RgbColor>,
    qr_results: Vec<DetectedQr>,
    bt_state: Option<BluetoothState>,
    bt_busy: bool,
    audio_state: Option<AudioMuteState>,
    audio_busy: bool,
    usage: UsageStats,
    /// Cached resolved results: recomputed only when `input`, `items`, or `rates` change.
    matches: Vec<ResolvedEntry>,
    selected_index: usize,
    scroll_offset: usize,
    action_menu_open: bool,
    action_menu_index: usize,
    action_menu_confirm_delete: bool,
    action_menu_revision: usize,
    settings_feedback_revision: usize,
    suppress_row_hover: bool,
    launcher_list_scroll: UniformListScrollHandle,
    launcher_selection_revision: usize,
    last_view_mode: ViewMode,
    view_transition_revision: usize,
    returned_from_subview: bool,
    pending_subview: Option<ViewMode>,
    merge_transition_revision: usize,
    cursor_visible: bool,
    settings_scroll: ScrollHandle,
    error_message: Option<String>,
    clock: ClockState,
    notes_state: NotesState,
    pending_query_link: Option<PendingQueryLink>,
    quicklink_form: QuicklinkFormState,
    quicklink_manager: QuicklinkManagerState,
    pub(crate) translate_cache: HashMap<String, TranslationResult>,
    pub(crate) translate_pending: Option<String>,
    pub(crate) translate_error: Option<String>,
    _translate_task: Option<Task<()>>,
    pub(crate) instant_cache: HashMap<String, Option<FetchedInstantAnswer>>,
    pub(crate) instant_pending: Option<String>,
    _instant_task: Option<Task<()>>,
    pub(crate) zen_expanded: bool,
    pub(crate) zen_chip_index: usize,
    _blink_task: Option<Task<()>>,
    _sysmon_task: Option<Task<()>>,
    _clock_tick_task: Option<Task<()>>,
    _timer_alarm_task: Option<Task<()>>,
    _view_transition_task: Option<Task<()>>,
    show_revision: u64,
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

        // Populate quicklinks immediately so the launcher opens at 0ms; discover Start Menu apps
        // and extract icons/favicons asynchronously on a background thread.
        let mut items = Vec::with_capacity(config.quicklinks.len());
        merge_quicklinks(&mut items, &config.quicklinks);
        let usage = load_usage_stats();
        let rates = load_cached_rates();
        let mut clipboard = load_clipboard_history();
        capture_clipboard_into(&mut clipboard);

        // Refresh Argentina USD rates in the background if missing or older than 15 minutes.
        cx.spawn(async move |this, cx| {
            let fresh = cx
                .background_executor()
                .spawn(async move { refresh_rates_if_stale() })
                .await;
            if let Some(fresh_rates) = fresh {
                let _ = this.update(cx, |launcher, cx| {
                    launcher.rates = Some(fresh_rates);
                    if launcher.is_visible {
                        launcher.recompute_matches();
                        cx.notify();
                    } else {
                        trim_process_memory();
                    }
                });
            }
        })
        .detach();

        let startup_quicklinks = config.quicklinks.clone();
        // Discover Start Menu apps + extract/load 32x32 PNG icons and cached favicons off the UI thread.
        cx.spawn(async move |this, cx| {
            let (discovered, loaded_icons) = cx
                .background_executor()
                .spawn(async move {
                    let mut all_items = discover_apps();
                    merge_quicklinks(&mut all_items, &startup_quicklinks);
                    let icon_targets: Vec<(String, String)> = all_items
                        .iter()
                        .filter_map(|item| match &item.action {
                            ItemAction::Launch(target) => Some((item.id.clone(), target.clone())),
                            _ => None,
                        })
                        .collect();
                    let favicon_targets: Vec<(String, String)> = startup_quicklinks
                        .iter()
                        .filter(|q| q.kind == QuicklinkKind::Link)
                        .map(|q| (q.id.clone(), q.target.clone()))
                        .collect();
                    let mut icons = load_or_extract_icons(&icon_targets);
                    icons.extend(load_or_fetch_favicons(&favicon_targets));
                    (all_items, icons)
                })
                .await;
            let _ = this.update(cx, |launcher, cx| {
                launcher.items = discovered;
                // Re-sync quicklinks in case user edited them before startup scan completed.
                launcher.items.retain(|item| !item.id.starts_with("ql:"));
                merge_quicklinks(&mut launcher.items, &launcher.config.quicklinks);
                launcher.icons = loaded_icons;
                if launcher.is_visible {
                    launcher.recompute_matches();
                    cx.notify();
                } else {
                    trim_process_memory();
                }
            });
        })
        .detach();

        let activation_sub = cx.observe_window_activation(window, |this, window, cx| {
            if !window.is_window_active() && this.is_visible && !this.quicklink_form.picking_folder
            {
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
                                    if capture_clipboard_into(&mut launcher.clipboard_state.history) {
                                        launcher.clipboard_state.clear_confirm = false;
                                        if launcher.view_mode == ViewMode::Clipboard {
                                            launcher.selected_index = 0;
                                            launcher.scroll_offset = 0;
                                            launcher.clipboard_state.mark_selection_changed();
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
            clipboard_state: ClipboardViewState::new(clipboard),
            search_history: SearchHistory::default(),
            sysmon: SystemSnapshot::default(),
            prev_cpu: None,
            picked_color: None,
            qr_results: Vec::new(),
            bt_state: None,
            bt_busy: false,
            audio_state: None,
            audio_busy: false,
            usage,
            matches: Vec::new(),
            selected_index: 0,
            scroll_offset: 0,
            action_menu_open: false,
            action_menu_index: 0,
            action_menu_confirm_delete: false,
            action_menu_revision: 0,
            settings_feedback_revision: 0,
            suppress_row_hover: false,
            launcher_list_scroll: UniformListScrollHandle::new(),
            launcher_selection_revision: 0,
            last_view_mode: ViewMode::Launcher,
            view_transition_revision: 0,
            returned_from_subview: false,
            pending_subview: None,
            merge_transition_revision: 0,
            cursor_visible: true,
            settings_scroll: ScrollHandle::new(),
            error_message,
            clock: ClockState::default(),
            notes_state: NotesState::default(),
            pending_query_link: None,
            quicklink_form: QuicklinkFormState::default(),
            quicklink_manager: QuicklinkManagerState::default(),
            translate_cache: HashMap::new(),
            translate_pending: None,
            translate_error: None,
            _translate_task: None,
            instant_cache: HashMap::new(),
            instant_pending: None,
            _instant_task: None,
            zen_expanded: false,
            zen_chip_index: 0,
            _blink_task: None,
            _sysmon_task: None,
            _clock_tick_task: None,
            _timer_alarm_task: None,
            _view_transition_task: None,
            show_revision: 0,
        };
        if start_hidden {
            if let Some(hwnd) = launcher.hwnd {
                sync_backdrop(hwnd, 0);
                hide_window(hwnd);
            }
            trim_process_memory();
        } else {
            launcher.recompute_matches();
            if let Some(hwnd) = launcher.hwnd {
                sync_backdrop(hwnd, launcher.config.backdrop.alpha());
            }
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
                        && matches!(
                            launcher.view_mode,
                            ViewMode::Launcher
                                | ViewMode::Clipboard
                                | ViewMode::Notes
                                | ViewMode::QuicklinkForm
                                | ViewMode::QuicklinkManager
                        )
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
        let w = window_width(size_preset);
        let h = window_height(size_preset);
        window.resize(size(px(w), px(h)));
        if let Some(hwnd) = self.hwnd {
            resize_and_center_window(hwnd, w, h);
        }
        window.refresh();
        cx.notify();
    }

    fn set_backdrop(&mut self, mode: BackdropMode, cx: &mut Context<Self>) {
        self.config.backdrop = mode;
        save_config(&self.config);
        if self.is_visible
            && let Some(hwnd) = self.hwnd
        {
            sync_backdrop(hwnd, mode.alpha());
        }
        cx.notify();
    }

    fn set_opacity_percent(&mut self, percent: u8, cx: &mut Context<Self>) {
        self.config.opacity_percent = percent.clamp(40, 100);
        save_config(&self.config);
        cx.notify();
    }

    fn set_home_mode(&mut self, mode: HomeMode, cx: &mut Context<Self>) {
        if self.config.home_mode == mode {
            return;
        }
        self.config.home_mode = mode;
        self.zen_expanded = false;
        self.zen_chip_index = 0;
        self.settings_feedback_revision = self.settings_feedback_revision.wrapping_add(1);
        save_config(&self.config);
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
        self.settings_feedback_revision = self.settings_feedback_revision.wrapping_add(1);
        sync_launch_at_login(self.config.launch_at_login);
        save_config(&self.config);
        cx.notify();
    }

    pub(crate) fn transition_to_subview(&mut self, target: ViewMode, cx: &mut Context<Self>) {
        if self.view_mode == ViewMode::Launcher && self.is_visible {
            self.pending_subview = Some(target);
            self.merge_transition_revision = self.merge_transition_revision.wrapping_add(1);
            self._view_transition_task = Some(cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(280))
                    .await;
                let _ = this.update(cx, |launcher, cx| {
                    if launcher.pending_subview == Some(target) {
                        launcher.pending_subview = None;
                        launcher.view_mode = target;
                        cx.notify();
                    }
                });
            }));
            cx.notify();
        } else {
            self.pending_subview = None;
            self._view_transition_task = None;
            self.view_mode = target;
            cx.notify();
        }
    }

    fn hide(&mut self, cx: &mut Context<Self>) {
        self.is_visible = false;
        self.show_revision = self.show_revision.wrapping_add(1);
        self.search_history.reset_cursor();
        self.last_view_mode = self.view_mode;
        self.returned_from_subview = false;
        self.pending_subview = None;
        self._view_transition_task = None;
        self.suppress_row_hover = false;
        self.action_menu_open = false;
        self.action_menu_index = 0;
        self.action_menu_confirm_delete = false;
        self._blink_task = None;
        self._sysmon_task = None;
        self._clock_tick_task = None;
        self._translate_task = None;
        self._instant_task = None;
        self.translate_pending = None;
        self.instant_pending = None;
        stop_timer_alert();
        if self.view_mode == ViewMode::Launcher {
            self.zen_expanded = false;
            self.zen_chip_index = 0;
            self.launcher_list_scroll.scroll_to_item(0, ScrollStrategy::Top);
            self.clipboard_state.reset_transient();
            self.pending_query_link = None;
            self.input.clear();
            self.matches = Vec::new();
            self.qr_results = Vec::new();
            self.sysmon.top_processes = Vec::new();
            self.notes_state = NotesState::default();
            self.bt_state = None;
            self.bt_busy = false;
            self.audio_state = None;
            self.audio_busy = false;
        }
        if let Some(hwnd) = self.hwnd {
            sync_backdrop(hwnd, 0);
            hide_window(hwnd);
            set_window_cloaked(hwnd, false);
        }
        trim_process_memory();
        cx.notify();
    }

    fn show(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.is_visible = true;
        self.show_revision = self.show_revision.wrapping_add(1);
        let show_rev = self.show_revision;
        self.action_menu_open = false;
        self.action_menu_index = 0;
        self.action_menu_confirm_delete = false;
        self.error_message = None;
        self.cursor_visible = true;
        if self.view_mode == ViewMode::Launcher {
            self.zen_expanded = false;
            self.zen_chip_index = 0;
            self.pending_query_link = None;
            self.input.clear();
            self.recompute_matches();
        } else if self.view_mode == ViewMode::SystemMonitor {
            self.start_sysmon_task(cx);
        }
        self.start_blink_task(cx);
        self.ensure_clock_tick_task(cx);
        if let Some(hwnd) = self.hwnd {
            // Cloak before SW_SHOW so DWM hides the stale swapchain frame until GPUI presents the clean one.
            set_window_cloaked(hwnd, true);
            show_window(hwnd);
        }
        window.activate_window();
        window.focus(&self.focus_handle);
        cx.notify();

        if let Some(hwnd) = self.hwnd {
            let entity = cx.entity().downgrade();
            window.on_next_frame(move |window, _cx| {
                window.on_next_frame(move |_window, cx| {
                    let _ = entity.update(cx, |launcher, _cx| {
                        if launcher.is_visible && launcher.show_revision == show_rev {
                            set_window_cloaked(hwnd, false);
                            sync_backdrop(hwnd, launcher.config.backdrop.alpha());
                        }
                    });
                });
            });
        }
    }

    fn toggle_visibility(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_visible {
            self.hide(cx);
        } else {
            self.show(window, cx);
        }
    }

    fn reload_apps(&mut self, cx: &mut Context<Self>) {
        self.config = load_or_create_config();
        let mut items = discover_apps();
        merge_quicklinks(&mut items, &self.config.quicklinks);
        self.items = items;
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
        let favicon_targets: Vec<(String, String)> = self
            .config
            .quicklinks
            .iter()
            .filter(|q| q.kind == QuicklinkKind::Link)
            .map(|q| (q.id.clone(), q.target.clone()))
            .collect();

        cx.spawn(async move |this, cx| {
            let loaded = cx
                .background_executor()
                .spawn(async move {
                    let mut icons = load_or_extract_icons(&icon_targets);
                    icons.extend(load_or_fetch_favicons(&favicon_targets));
                    icons
                })
                .await;
            let _ = this.update(cx, |launcher, cx| {
                launcher.icons = loaded;
                cx.notify();
            });
        })
        .detach();

        cx.notify();
    }

    pub(crate) fn sync_quicklinks_into_items(&mut self, cx: &mut Context<Self>) {
        self.items.retain(|item| !item.id.starts_with("ql:"));
        merge_quicklinks(&mut self.items, &self.config.quicklinks);

        // Clear cached quicklink icons so edited targets/domains refresh cleanly.
        self.icons.retain(|id, _| !id.starts_with("ql:"));

        let folder_icon_targets: Vec<(String, String)> = self
            .config
            .quicklinks
            .iter()
            .filter(|q| q.kind == QuicklinkKind::Folder)
            .map(|q| (q.id.clone(), q.target.clone()))
            .collect();
        let favicon_targets: Vec<(String, String)> = self
            .config
            .quicklinks
            .iter()
            .filter(|q| q.kind == QuicklinkKind::Link)
            .map(|q| (q.id.clone(), q.target.clone()))
            .collect();

        if !folder_icon_targets.is_empty() || !favicon_targets.is_empty() {
            cx.spawn(async move |this, cx| {
                let loaded = cx
                    .background_executor()
                    .spawn(async move {
                        let mut icons = load_or_extract_icons(&folder_icon_targets);
                        icons.extend(load_or_fetch_favicons(&favicon_targets));
                        icons
                    })
                    .await;
                let _ = this.update(cx, |launcher, cx| {
                    launcher.icons.extend(loaded);
                    cx.notify();
                });
            })
            .detach();
        }
    }

    fn recompute_matches(&mut self) {
        self.matches = resolve_query(
            &self.items,
            self.input.text(),
            &self.usage,
            self.rates.as_ref(),
        );
        if !self.config.hidden_apps.is_empty() {
            self.matches
                .retain(|entry| !self.config.hidden_apps.iter().any(|id| id == &entry.item.id));
        }

        let trimmed = self.input.text().trim();
        if let Some(source_text) = parse_translate_query(trimmed) {
            let (from_lang, to_lang) = detect_es_en_pair(source_text);
            let cached = self.translate_cache.get(source_text);
            let title = cached
                .map(|r| r.translated.clone())
                .unwrap_or_else(|| source_text.to_owned());
            let action_text = title.clone();
            self.matches.insert(
                0,
                ResolvedEntry {
                    item: LauncherItem {
                        id: "tr:result".to_owned(),
                        title,
                        subtitle: format!("{} -> {}", from_lang.to_uppercase(), to_lang.to_uppercase()),
                        aliases: Vec::new(),
                        action: ItemAction::CopyToClipboard(action_text),
                    },
                    matched_indices: Vec::new(),
                },
            );
        } else if should_query_instant_answer(trimmed)
            && let Some(Some(fetched)) = self.instant_cache.get(&trimmed.to_ascii_lowercase())
        {
            self.matches.push(ResolvedEntry {
                item: LauncherItem {
                    id: format!("instant:{}", fetched.answer.title),
                    title: fetched.answer.title.clone(),
                    subtitle: fetched.answer.source.to_owned(),
                    aliases: Vec::new(),
                    action: ItemAction::OpenUrl(fetched.answer.url.clone()),
                },
                matched_indices: Vec::new(),
            });
        }

        self.selected_index = 0;
        self.scroll_offset = 0;
        self.launcher_list_scroll.scroll_to_item(0, ScrollStrategy::Top);
        self.launcher_selection_revision = self.launcher_selection_revision.wrapping_add(1);
        self.action_menu_open = false;
        self.action_menu_index = 0;
        self.action_menu_confirm_delete = false;
    }

    fn on_launcher_query_changed(&mut self, cx: &mut Context<Self>) {
        if self.input.is_empty() {
            self.zen_expanded = false;
        }
        self.recompute_matches();
        self.schedule_remote_lookups(cx);
    }

    pub(crate) fn is_zen_collapsed(&self) -> bool {
        self.config.home_mode == HomeMode::Zen
            && self.input.is_empty()
            && self.pending_query_link.is_none()
            && !self.zen_expanded
    }

    pub(crate) fn execute_zen_chip(&mut self, idx: usize, cx: &mut Context<Self>) {
        match idx {
            0 => self.open_notes_view(cx),
            1 => {
                self.input.clear();
                self.selected_index = 0;
                self.scroll_offset = 0;
                self.clipboard_state.mark_selection_changed();
                self.error_message = None;
                self.transition_to_subview(ViewMode::Clipboard, cx);
            }
            2 => self.open_clock_view(ClockTab::Timer, cx),
            3 => {
                if let Some(hwnd) = self.hwnd {
                    sync_backdrop(hwnd, 0);
                    hide_window(hwnd);
                }
                std::thread::sleep(Duration::from_millis(60));
                match capture_screen_to_clipboard() {
                    Ok(_) => self.hide(cx),
                    Err(err) => {
                        if let Some(hwnd) = self.hwnd {
                            show_window(hwnd);
                            sync_backdrop(hwnd, self.config.backdrop.alpha());
                        }
                        self.error_message = Some(err);
                        cx.notify();
                    }
                }
            }
            4 => self.start_color_pick(cx),
            _ => {
                self.selected_index = 0;
                self.scroll_offset = 0;
                self.settings_scroll.scroll_to_item(0);
                self.error_message = None;
                self.transition_to_subview(ViewMode::Settings, cx);
            }
        }
    }

    fn schedule_remote_lookups(&mut self, cx: &mut Context<Self>) {
        let trimmed = self.input.text().trim().to_owned();
        if let Some(source_text) = parse_translate_query(&trimmed) {
            let key = source_text.to_owned();
            self._instant_task = None;
            self.instant_pending = None;

            if self.translate_cache.contains_key(&key) {
                self._translate_task = None;
                self.translate_pending = None;
                self.translate_error = None;
                return;
            }

            self.translate_pending = Some(key.clone());
            self.translate_error = None;
            self._translate_task = Some(cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(350))
                    .await;
                let query = key.clone();
                let res = cx
                    .background_executor()
                    .spawn(async move { translate_es_en(&query) })
                    .await;
                let _ = this.update(cx, |launcher, cx| {
                    if launcher.translate_pending.as_deref() == Some(key.as_str()) {
                        launcher.translate_pending = None;
                        match res {
                            Ok(tr) => {
                                if launcher.translate_cache.len() >= 64 {
                                    launcher.translate_cache.clear();
                                }
                                launcher.translate_cache.insert(key, tr);
                                launcher.translate_error = None;
                            }
                            Err(err) => {
                                launcher.translate_error = Some(err);
                            }
                        }
                        launcher.recompute_matches();
                        cx.notify();
                    }
                });
            }));
            return;
        }

        self._translate_task = None;
        self.translate_pending = None;
        self.translate_error = None;

        if should_query_instant_answer(&trimmed) {
            let key = trimmed.to_ascii_lowercase();
            if self.instant_cache.contains_key(&key) {
                self._instant_task = None;
                self.instant_pending = None;
                return;
            }

            self.instant_pending = Some(key.clone());
            let query_owned = trimmed;
            self._instant_task = Some(cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(450))
                    .await;
                let res = cx
                    .background_executor()
                    .spawn(async move { fetch_instant_answer(&query_owned) })
                    .await;
                let _ = this.update(cx, |launcher, cx| {
                    if launcher.instant_pending.as_deref() == Some(key.as_str()) {
                        launcher.instant_pending = None;
                        if launcher.instant_cache.len() >= 64 {
                            launcher.instant_cache.clear();
                        }
                        launcher.instant_cache.insert(key, res);
                        let prev_selected = launcher.selected_index;
                        launcher.recompute_matches();
                        if !launcher.matches.is_empty() {
                            launcher.selected_index = prev_selected.min(launcher.matches.len() - 1);
                        }
                        cx.notify();
                    }
                });
            }));
        } else {
            self._instant_task = None;
            self.instant_pending = None;
        }
    }

    pub(crate) fn selected_context_actions(&self) -> Vec<ContextAction> {
        let Some(entry) = self.matches.get(self.selected_index) else {
            return Vec::new();
        };

        if let Some(ql) = self
            .config
            .quicklinks
            .iter()
            .find(|q| q.id == entry.item.id)
        {
            return match ql.kind {
                QuicklinkKind::Folder => vec![
                    ContextAction::Open,
                    ContextAction::OpenInTerminal,
                    ContextAction::EditQuicklink,
                    ContextAction::CopyPath,
                    ContextAction::DeleteQuicklink,
                ],
                QuicklinkKind::Link => vec![
                    ContextAction::Open,
                    ContextAction::EditQuicklink,
                    ContextAction::CopyUrl,
                    ContextAction::DeleteQuicklink,
                ],
            };
        }

        let ItemAction::Launch(target) = &entry.item.action else {
            return Vec::new();
        };

        let mut actions = Vec::with_capacity(3);
        let is_uri = target.contains("://") || target.ends_with(':');
        let is_dir = std::path::Path::new(target).is_dir();
        if !is_uri && !is_dir {
            actions.push(ContextAction::RunAsAdmin);
        }
        if resolve_target_path(target).is_some() {
            actions.push(ContextAction::OpenLocation);
        }
        actions.push(ContextAction::CopyPath);
        actions.push(ContextAction::HideApp);
        actions
    }

    pub(crate) fn execute_context_action(&mut self, action: ContextAction, cx: &mut Context<Self>) {
        let Some(entry) = self.matches.get(self.selected_index).cloned() else {
            self.action_menu_open = false;
            self.action_menu_index = 0;
            self.action_menu_confirm_delete = false;
            cx.notify();
            return;
        };

        if action == ContextAction::DeleteQuicklink {
            if !self.action_menu_confirm_delete {
                self.action_menu_confirm_delete = true;
                cx.notify();
                return;
            }
            self.action_menu_open = false;
            self.action_menu_index = 0;
            self.action_menu_confirm_delete = false;
            self.delete_quicklink_by_id(&entry.item.id, cx);
            cx.notify();
            return;
        }

        self.action_menu_open = false;
        self.action_menu_index = 0;
        self.action_menu_confirm_delete = false;

        if action == ContextAction::EditQuicklink {
            self.open_edit_quicklink(&entry.item.id, FormReturnTarget::Launcher, cx);
            return;
        }

        if action == ContextAction::Open {
            self.execute_index(self.selected_index, cx);
            return;
        }

        if action == ContextAction::HideApp {
            if !self.config.hidden_apps.iter().any(|id| id == &entry.item.id) {
                self.config.hidden_apps.push(entry.item.id.clone());
                save_config(&self.config);
            }
            self.recompute_matches();
            cx.notify();
            return;
        }

        let target = match &entry.item.action {
            ItemAction::Launch(t)
            | ItemAction::OpenUrl(t)
            | ItemAction::PromptQuicklinkQuery { template: t, .. } => t.clone(),
            _ => {
                cx.notify();
                return;
            }
        };

        let result = match action {
            ContextAction::OpenInTerminal => open_in_terminal(&target),
            ContextAction::RunAsAdmin => {
                let res = launch_target_as_admin(&target);
                if res.is_ok() {
                    self.usage.record_launch(&entry.item.id);
                    save_usage_stats(&self.usage);
                }
                res
            }
            ContextAction::OpenLocation => open_file_location(&target),
            ContextAction::CopyPath => {
                let path_text = resolve_target_path(&target)
                    .map(|p| p.to_string_lossy().into_owned())
                    .unwrap_or(target);
                copy_to_clipboard(&path_text)
            }
            ContextAction::CopyUrl => copy_to_clipboard(&target),
            ContextAction::Open
            | ContextAction::EditQuicklink
            | ContextAction::DeleteQuicklink
            | ContextAction::HideApp => {
                unreachable!()
            }
        };

        match result {
            Ok(()) => self.hide(cx),
            Err(err) => {
                self.error_message = Some(err);
                cx.notify();
            }
        }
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
                        sync_backdrop(hwnd, launcher.config.backdrop.alpha());
                    }
                    window.activate_window();
                    window.focus(&launcher.focus_handle);
                    cx.notify();
                });
            });
        })
        .detach();
    }

    fn maybe_refresh_audio(&mut self, cx: &mut Context<Self>) {
        if self.audio_state.is_some()
            || self.audio_busy
            || !self
                .matches
                .iter()
                .any(|e| e.item.action == ItemAction::ToggleMute)
        {
            return;
        }
        self.audio_busy = true;
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { get_audio_mute_state() })
                .await;
            let _ = this.update(cx, |launcher, cx| {
                launcher.audio_busy = false;
                if let Some(state) = result {
                    launcher.audio_state = Some(state);
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn toggle_mute_inline(&mut self, cx: &mut Context<Self>) {
        if self.audio_busy {
            return;
        }
        self.audio_busy = true;
        self.error_message = None;
        let known = self.audio_state;
        cx.notify();

        cx.spawn(async move |this, cx| {
            let updated = cx
                .background_executor()
                .spawn(async move {
                    let currently_muted = match known {
                        Some(state) => state.muted,
                        None => get_audio_mute_state().is_some_and(|s| s.muted),
                    };
                    set_audio_mute(!currently_muted)
                })
                .await;
            let _ = this.update(cx, |launcher, cx| {
                launcher.audio_busy = false;
                if let Some(new_state) = updated {
                    launcher.audio_state = Some(new_state);
                }
                cx.notify();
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
        self.search_history.record(self.input.text());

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
                let lower = url.to_ascii_lowercase();
                if !lower.starts_with("https://") && !lower.starts_with("http://") {
                    self.error_message = Some("Blocked unsupported URL scheme".to_owned());
                    cx.notify();
                    return;
                }
                match launch_target(&url) {
                    Ok(()) => {
                        if entry.item.id.starts_with("ql:") {
                            self.usage.record_launch(&entry.item.id);
                            save_usage_stats(&self.usage);
                        }
                        self.hide(cx);
                    }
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
                self.toggle_mute_inline(cx);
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
                self.selected_index = 0;
                self.scroll_offset = 0;
                self.error_message = None;
                let (snap, sample) = sample_system(self.prev_cpu);
                self.sysmon = snap;
                self.prev_cpu = Some(sample);
                self.start_sysmon_task(cx);
                self.transition_to_subview(ViewMode::SystemMonitor, cx);
            }
            ItemAction::OpenClipboard => {
                self.input.clear();
                self.selected_index = 0;
                self.scroll_offset = 0;
                self.clipboard_state.mark_selection_changed();
                self.error_message = None;
                self.transition_to_subview(ViewMode::Clipboard, cx);
            }
            ItemAction::OpenNotes => {
                self.open_notes_view(cx);
            }
            ItemAction::CreateQuickNote(text) => {
                self.create_quick_note_and_hide(text, cx);
            }
            ItemAction::OpenTimer => {
                self.open_clock_view(ClockTab::Timer, cx);
            }
            ItemAction::StartTimer { seconds, label } => {
                self.start_countdown_timer(seconds, label, cx);
            }
            ItemAction::OpenStopwatch => {
                self.open_clock_view(ClockTab::Stopwatch, cx);
            }
            ItemAction::CreateQuicklink => {
                self.open_create_quicklink(FormReturnTarget::Launcher, cx);
            }
            ItemAction::ManageQuicklinks => {
                self.open_quicklink_manager(cx);
            }
            ItemAction::PromptQuicklinkQuery { id, name, template } => {
                self.pending_query_link = Some(PendingQueryLink { id, name, template });
                self.input.clear();
                self.action_menu_open = false;
                self.action_menu_index = 0;
                self.action_menu_confirm_delete = false;
                self.error_message = None;
                self.cursor_visible = true;
                cx.notify();
            }
            ItemAction::OpenSettings => {
                self.selected_index = 0;
                self.settings_scroll.scroll_to_item(0);
                self.error_message = None;
                self.transition_to_subview(ViewMode::Settings, cx);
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
        }
    }

    pub(crate) fn execute_pending_query_link(&mut self, cx: &mut Context<Self>) {
        let Some(ql) = self.pending_query_link.clone() else {
            return;
        };
        let url = expand_quicklink_url(&ql.template, self.input.text());
        let lower = url.to_ascii_lowercase();
        if !lower.starts_with("https://") && !lower.starts_with("http://") {
            self.error_message = Some("Blocked unsupported URL scheme".to_owned());
            cx.notify();
            return;
        }
        match launch_target(&url) {
            Ok(()) => {
                self.usage.record_launch(&ql.id);
                save_usage_stats(&self.usage);
                self.pending_query_link = None;
                self.hide(cx);
            }
            Err(err) => {
                self.error_message = Some(err);
                cx.notify();
            }
        }
    }

    fn handle_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = event.keystroke.key.as_str();
        let mods = event.keystroke.modifiers;
        self.error_message = None;
        self.cursor_visible = true;

        if mods.control && !mods.alt && !mods.platform && key.eq_ignore_ascii_case("q") {
            cleanup_backdrop();
            cleanup_tray();
            cx.quit();
            return;
        }

        match self.view_mode {
            ViewMode::Settings => {
                self.handle_settings_key_down(key, window, cx);
                return;
            }
            ViewMode::QrResult => {
                self.handle_qr_key_down(key, cx);
                return;
            }
            ViewMode::ColorResult => {
                self.handle_color_key_down(key, cx);
                return;
            }
            ViewMode::SystemMonitor => {
                self.handle_sysmon_key_down(key, cx);
                return;
            }
            ViewMode::Clipboard => {
                self.handle_clipboard_key_down(key, mods, &event.keystroke.key_char, cx);
                return;
            }
            ViewMode::Notes => {
                self.handle_notes_key_down(key, mods, &event.keystroke.key_char, cx);
                return;
            }
            ViewMode::Timer => {
                self.handle_timer_key_down(key, cx);
                return;
            }
            ViewMode::QuicklinkForm => {
                self.handle_quicklink_form_key_down(key, mods, &event.keystroke.key_char, cx);
                return;
            }
            ViewMode::QuicklinkManager => {
                self.handle_quicklink_manager_key_down(key, mods, &event.keystroke.key_char, cx);
                return;
            }
            ViewMode::Launcher => {}
        }

        if self.pending_query_link.is_some() {
            match key {
                "escape" => {
                    self.pending_query_link = None;
                    self.input.clear();
                    self.recompute_matches();
                    cx.notify();
                    return;
                }
                "backspace" if self.input.is_empty() && !mods.control && !mods.alt && !mods.platform => {
                    self.pending_query_link = None;
                    self.recompute_matches();
                    cx.notify();
                    return;
                }
                "enter" | "return" => {
                    self.execute_pending_query_link(cx);
                    return;
                }
                _ => {
                    crate::views::quicklinks::apply_text_input_key(
                        &mut self.input,
                        key,
                        mods,
                        &event.keystroke.key_char,
                    );
                    cx.notify();
                    return;
                }
            }
        }

        if self.action_menu_open {
            let actions = self.selected_context_actions();
            if actions.is_empty() {
                self.action_menu_open = false;
                self.action_menu_index = 0;
                self.action_menu_confirm_delete = false;
                cx.notify();
                return;
            }
            match key {
                "escape" | "tab" => {
                    self.action_menu_open = false;
                    self.action_menu_index = 0;
                    self.action_menu_confirm_delete = false;
                }
                "up" => {
                    self.action_menu_confirm_delete = false;
                    self.action_menu_index = if self.action_menu_index == 0 {
                        actions.len() - 1
                    } else {
                        self.action_menu_index - 1
                    };
                }
                "down" => {
                    self.action_menu_confirm_delete = false;
                    self.action_menu_index = (self.action_menu_index + 1) % actions.len();
                }
                "enter" | "return" => {
                    let action = actions[self.action_menu_index.min(actions.len() - 1)];
                    self.execute_context_action(action, cx);
                    return;
                }
                _ => {}
            }
            cx.notify();
            return;
        }

        if mods.control && !mods.alt && !mods.platform {
            match key.to_ascii_lowercase().as_str() {
                "enter" | "return" => {
                    if !self.selected_context_actions().is_empty() {
                        self.action_menu_open = true;
                        self.action_menu_index = 0;
                        self.action_menu_revision = self.action_menu_revision.wrapping_add(1);
                        cx.notify();
                    }
                    return;
                }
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
                            self.search_history.reset_cursor();
                            self.on_launcher_query_changed(cx);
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
                            self.search_history.reset_cursor();
                            self.on_launcher_query_changed(cx);
                            cx.notify();
                        }
                    }
                    return;
                }
                "backspace" => {
                    if self.input.backspace_word() {
                        self.search_history.reset_cursor();
                        self.on_launcher_query_changed(cx);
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
            "tab" if !mods.control && !mods.alt && !mods.platform => {
                if !self.selected_context_actions().is_empty() {
                    self.action_menu_open = true;
                    self.action_menu_index = 0;
                    self.action_menu_revision = self.action_menu_revision.wrapping_add(1);
                }
            }
            "backspace" => {
                if self.input.backspace() {
                    self.search_history.reset_cursor();
                    self.on_launcher_query_changed(cx);
                }
            }
            "delete" => {
                if self.input.delete() {
                    self.search_history.reset_cursor();
                    self.on_launcher_query_changed(cx);
                }
            }
            "left" => {
                if self.is_zen_collapsed() {
                    self.zen_chip_index = (self.zen_chip_index + 5) % 6;
                } else {
                    self.input.move_left(mods.shift);
                }
            }
            "right" => {
                if self.is_zen_collapsed() {
                    self.zen_chip_index = (self.zen_chip_index + 1) % 6;
                } else {
                    self.input.move_right(mods.shift);
                }
            }
            "home" => self.input.move_home(mods.shift),
            "end" => self.input.move_end(mods.shift),
            "space" if !mods.control && !mods.alt && !mods.platform => {
                if self.input.insert_str(" ") {
                    self.search_history.reset_cursor();
                    self.on_launcher_query_changed(cx);
                }
            }
            "up" => {
                if self.search_history.cursor.is_some()
                    || (self.input.is_empty() && self.selected_index == 0)
                {
                    if let Some(recalled) = self.search_history.step_up().map(str::to_owned) {
                        self.input.set_text(recalled);
                        self.on_launcher_query_changed(cx);
                    }
                } else {
                    self.suppress_row_hover = true;
                    let prev = self.selected_index;
                    self.selected_index = self.selected_index.saturating_sub(1);
                    if self.selected_index < self.scroll_offset {
                        self.scroll_offset = self.selected_index;
                        self.launcher_list_scroll
                            .scroll_to_item(self.selected_index, ScrollStrategy::Top);
                    }
                    if self.selected_index != prev {
                        self.launcher_selection_revision =
                            self.launcher_selection_revision.wrapping_add(1);
                    }
                }
            }
            "down" => {
                if self.is_zen_collapsed() {
                    self.zen_expanded = true;
                    self.selected_index = 0;
                    self.scroll_offset = 0;
                } else if self.search_history.cursor.is_some() {
                    match self
                        .search_history
                        .step_down()
                        .map(|opt| opt.map(str::to_owned))
                    {
                        Some(Some(recalled)) => {
                            self.input.set_text(recalled);
                            self.on_launcher_query_changed(cx);
                        }
                        Some(None) => {
                            self.input.clear();
                            self.on_launcher_query_changed(cx);
                        }
                        None => {}
                    }
                } else {
                    self.suppress_row_hover = true;
                    let total = self.matches.len();
                    if total > 0 && self.selected_index + 1 < total {
                        self.selected_index += 1;
                        if self.selected_index >= self.scroll_offset + visible_rows {
                            self.scroll_offset = self.selected_index + 1 - visible_rows;
                            self.launcher_list_scroll
                                .scroll_to_item(self.selected_index, ScrollStrategy::Bottom);
                        }
                        self.launcher_selection_revision =
                            self.launcher_selection_revision.wrapping_add(1);
                    }
                }
            }
            "enter" | "return" => {
                if self.is_zen_collapsed() {
                    self.execute_zen_chip(self.zen_chip_index, cx);
                    return;
                }
                self.execute_index(self.selected_index, cx);
                return;
            }
            _ => {
                if !mods.control
                    && !mods.alt
                    && !mods.platform
                    && let Some(ch) = &event.keystroke.key_char
                    && !ch.chars().any(char::is_control)
                    && self.input.insert_str(ch)
                {
                    self.search_history.reset_cursor();
                    self.on_launcher_query_changed(cx);
                }
            }
        }

        cx.notify();
    }

}

impl Render for CutyLauncher {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.view_mode != self.last_view_mode {
            self.returned_from_subview =
                self.view_mode == ViewMode::Launcher && self.last_view_mode != ViewMode::Launcher;
            self.last_view_mode = self.view_mode;
            self.view_transition_revision = self.view_transition_revision.wrapping_add(1);
        }
        let content = match self.view_mode {
            ViewMode::Launcher => self.render_launcher_view(cx),
            _ => {
                let subview = match self.view_mode {
                    ViewMode::Settings => self.render_settings_view(cx),
                    ViewMode::Clipboard => self.render_clipboard_view(cx),
                    ViewMode::Notes => self.render_notes_view(cx),
                    ViewMode::SystemMonitor => self.render_sysmon_view(cx),
                    ViewMode::ColorResult => self.render_color_result_view(cx),
                    ViewMode::QrResult => self.render_qr_result_view(cx),
                    ViewMode::Timer => self.render_timer_view(cx),
                    ViewMode::QuicklinkForm => self.render_quicklink_form_view(cx),
                    ViewMode::QuicklinkManager => self.render_quicklink_manager_view(cx),
                    ViewMode::Launcher => unreachable!(),
                };
                div()
                    .size_full()
                    .rounded(px(OUTER_RADIUS))
                    .shadow(floating_shadows())
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
                    .child(subview)
                    .into_any_element()
            }
        };

        div()
            .id("cuty-shadow-backdrop")
            .size_full()
            .p(px(SHADOW_MARGIN))
            .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| {
                this.hide(cx);
            }))
            .on_mouse_down(MouseButton::Right, cx.listener(|this, _, _, cx| {
                this.hide(cx);
            }))
            .child(
                div()
                    .id("cuty-root")
                    .track_focus(&self.focus_handle)
                    .on_key_down(cx.listener(Self::handle_key_down))
                    .size_full()
                    .child(content),
            )
            .with_animation(
                ("launcher-open", self.show_revision),
                Animation::new(Duration::from_millis(110))
                    .with_easing(crate::components::ease_out_cubic),
                |el, delta| el.opacity(0.85 + delta * 0.15),
            )
    }
}

fn capture_clipboard_into(history: &mut cuty_core::clipboard::ClipboardHistory) -> bool {
    let Some(captured) = read_clipboard_content() else {
        return false;
    };
    let (changed, evicted) = match captured {
        ClipboardCapture::Text(text) => history.push_text(text),
        ClipboardCapture::Image {
            width,
            height,
            rgba,
            hash,
        } => {
            let Some((file_name, byte_len)) = save_clipboard_image(hash, width, height, &rgba)
            else {
                return false;
            };
            history.push_image(file_name, width, height, byte_len)
        }
    };
    if changed {
        save_clipboard_history(history);
        delete_clipboard_images(&evicted);
    }
    changed
}

fn merge_quicklinks(items: &mut Vec<LauncherItem>, quicklinks: &[Quicklink]) {
    for ql in quicklinks {
        items.push(ql.to_launcher_item());
    }
}

#[derive(Debug, Default)]
struct SearchHistory {
    entries: Vec<String>,
    cursor: Option<usize>,
}

impl SearchHistory {
    const MAX_ENTRIES: usize = 25;

    fn record(&mut self, query: &str) {
        let trimmed = query.trim();
        if trimmed.is_empty() {
            return;
        }
        self.entries.retain(|existing| existing != trimmed);
        self.entries.insert(0, trimmed.to_owned());
        self.entries.truncate(Self::MAX_ENTRIES);
        self.cursor = None;
    }

    fn reset_cursor(&mut self) {
        self.cursor = None;
    }

    fn step_up(&mut self) -> Option<&str> {
        if self.entries.is_empty() {
            return None;
        }
        let next = match self.cursor {
            None => 0,
            Some(idx) if idx + 1 < self.entries.len() => idx + 1,
            Some(idx) => idx,
        };
        self.cursor = Some(next);
        self.entries.get(next).map(String::as_str)
    }

    fn step_down(&mut self) -> Option<Option<&str>> {
        let idx = self.cursor?;
        if idx == 0 {
            self.cursor = None;
            Some(None)
        } else {
            let next = idx - 1;
            self.cursor = Some(next);
            Some(self.entries.get(next).map(String::as_str))
        }
    }
}

fn main() {
    let start_hidden = std::env::args().any(|arg| arg == "--background");
    let config = load_or_create_config();
    let initial_size = config.size;

    Application::new()
        .with_assets(icons::CutyAssets)
        .run(move |cx: &mut App| {
        let bounds = Bounds::centered(
            None,
            size(px(window_width(initial_size)), px(window_height(initial_size))),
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

#[cfg(test)]
mod tests {
    use super::SearchHistory;

    #[test]
    fn search_history_deduplicates_and_recalls_most_recent_first() {
        let mut history = SearchHistory::default();
        history.record("  ");
        history.record("calc 2+2");
        history.record("terminal");
        history.record("calc 2+2");

        assert_eq!(history.step_up(), Some("calc 2+2"));
        assert_eq!(history.step_up(), Some("terminal"));
        assert_eq!(history.step_up(), Some("terminal"));
        assert_eq!(history.step_down(), Some(Some("calc 2+2")));
        assert_eq!(history.step_down(), Some(None));
        assert_eq!(history.step_down(), None);
    }

    #[test]
    fn search_history_caps_entries_and_resets_cursor() {
        let mut history = SearchHistory::default();
        for i in 0..30 {
            history.record(&format!("query-{i}"));
        }
        assert_eq!(history.entries.len(), SearchHistory::MAX_ENTRIES);
        assert_eq!(history.step_up(), Some("query-29"));
        history.reset_cursor();
        assert_eq!(history.cursor, None);
    }

    #[test]
    fn theme_palettes_provide_distinct_accents_and_semantic_colors() {
        use crate::theme::ThemePalette;
        use cuty_core::ThemePreset;

        let accents: std::collections::HashSet<u32> = ThemePreset::ALL
            .iter()
            .map(|&preset| {
                let p = ThemePalette::from_preset(preset);
                assert_ne!(p.text_primary, p.surface);
                assert_ne!(p.success, p.danger);
                p.accent
            })
            .collect();
        assert_eq!(accents.len(), ThemePreset::ALL.len());
    }

    #[test]
    fn clipboard_view_state_resets_transient_flags() {
        use crate::views::clipboard::ClipboardViewState;
        use cuty_core::clipboard::ClipboardHistory;

        let mut state = ClipboardViewState::new(ClipboardHistory::default());
        state.clear_confirm = true;
        state.wheel_accumulator = 2.5;
        state.mark_selection_changed();
        assert!(!state.clear_confirm);
        assert_eq!(state.wheel_accumulator, 0.0);
        assert_eq!(state.selection_revision, 1);

        state.clear_confirm = true;
        state.wheel_accumulator = -1.25;
        state.reset_transient();
        assert!(!state.clear_confirm);
        assert_eq!(state.wheel_accumulator, 0.0);
    }
}
