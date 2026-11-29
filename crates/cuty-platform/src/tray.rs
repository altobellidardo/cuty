use std::sync::mpsc;

use crate::apps::launch_target;
use crate::storage::config_path;


/// Events emitted by the background Windows controller (global hotkey + system tray).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackgroundEvent {
    ToggleLauncher,
    ShowLauncher,
    ReloadApps,
    ClipboardChanged,
    Quit,
}

/// Parses a configured hotkey string (e.g. `"Alt+Space"`, `"Ctrl+Space"`, `"Ctrl+Alt+Space"`)
/// into Win32 `(modifiers, virtual_key)`. Falls back to `Alt+Space` on unrecognized input.
pub fn parse_hotkey(spec: &str) -> (u32, u32) {
    const MOD_ALT: u32 = 0x0001;
    const MOD_CONTROL: u32 = 0x0002;
    const MOD_SHIFT: u32 = 0x0004;
    const MOD_NOREPEAT: u32 = 0x4000;
    const VK_SPACE: u32 = 0x20;

    let mut mods = MOD_NOREPEAT;
    let mut vk: Option<u32> = None;

    for part in spec.split('+') {
        let token = part.trim().to_ascii_lowercase();
        match token.as_str() {
            "alt" => mods |= MOD_ALT,
            "ctrl" | "control" => mods |= MOD_CONTROL,
            "shift" => mods |= MOD_SHIFT,
            "space" => vk = Some(VK_SPACE),
            s if s.len() == 1 && s.as_bytes()[0].is_ascii_alphanumeric() => {
                vk = Some(s.as_bytes()[0].to_ascii_uppercase() as u32);
            }
            _ => {}
        }
    }

    if mods == MOD_NOREPEAT || vk.is_none() {
        return (MOD_ALT | MOD_NOREPEAT, VK_SPACE);
    }

    (mods, vk.unwrap_or(VK_SPACE))
}

#[cfg(target_os = "windows")]
#[repr(C)]
pub(crate) struct NotifyIconDataW {
    cb_size: u32,
    hwnd: isize,
    u_id: u32,
    u_flags: u32,
    u_callback_message: u32,
    h_icon: isize,
    sz_tip: [u16; 128],
    dw_state: u32,
    dw_state_mask: u32,
    sz_info: [u16; 256],
    u_timeout_or_version: u32,
    sz_info_title: [u16; 64],
    dw_info_flags: u32,
    guid_item: [u8; 16],
    h_balloon_icon: isize,
}

#[cfg(target_os = "windows")]
mod win_tray {
    use super::{BackgroundEvent, NotifyIconDataW, config_path, launch_target, parse_hotkey};
    use std::sync::atomic::{AtomicIsize, Ordering};
    use std::sync::{OnceLock, mpsc};

    const HOTKEY_ID: i32 = 1;
    const TRAY_ICON_ID: u32 = 1;
    const WM_APP: u32 = 0x8000;
    const WM_TRAYICON: u32 = WM_APP + 1;
    const WM_UPDATE_HOTKEY: u32 = WM_APP + 2;
    const WM_HOTKEY: u32 = 0x0312;
    const WM_CLIPBOARDUPDATE: u32 = 0x031D;
    const WM_COMMAND: u32 = 0x0111;
    const WM_DESTROY: u32 = 0x0002;
    const WM_LBUTTONUP: isize = 0x0202;
    const WM_RBUTTONUP: isize = 0x0205;

    const NIF_MESSAGE: u32 = 0x0000_0001;
    const NIF_ICON: u32 = 0x0000_0002;
    const NIF_TIP: u32 = 0x0000_0004;
    const NIM_ADD: u32 = 0x0000_0000;
    const NIM_MODIFY: u32 = 0x0000_0001;
    const NIM_DELETE: u32 = 0x0000_0002;

    const MF_STRING: u32 = 0x0000_0000;
    const MF_SEPARATOR: u32 = 0x0000_0800;
    const TPM_RIGHTBUTTON: u32 = 0x0002;
    const TPM_BOTTOMALIGN: u32 = 0x0020;

    const IDM_OPEN: usize = 1001;
    const IDM_RELOAD: usize = 1002;
    const IDM_CONFIG: usize = 1003;
    const IDM_QUIT: usize = 1004;

    static EVENT_TX: OnceLock<mpsc::Sender<BackgroundEvent>> = OnceLock::new();
    static TRAY_HWND: AtomicIsize = AtomicIsize::new(0);

    pub fn cleanup() {
        let hwnd = TRAY_HWND.swap(0, Ordering::AcqRel);
        if hwnd != 0 {
            // SAFETY: Removes our own tray icon cleanly on process exit.
            unsafe {
                remove_tray_icon(hwnd);
            }
        }
    }

    pub fn update_hotkey(hotkey_spec: &str, prev_spec: &str) -> Result<(), String> {
        let hwnd = TRAY_HWND.load(Ordering::Acquire);
        if hwnd == 0 {
            return Err("Background hotkey listener is not active".to_owned());
        }
        let (mods, vk) = parse_hotkey(hotkey_spec);
        // SAFETY: Sends a private WM_APP message to our own hidden message window thread.
        unsafe {
            let ok = SendMessageW(hwnd, WM_UPDATE_HOTKEY, mods as usize, vk as isize) != 0;
            if ok {
                let mut nid = std::mem::zeroed::<NotifyIconDataW>();
                nid.cb_size = std::mem::size_of::<NotifyIconDataW>() as u32;
                nid.hwnd = hwnd;
                nid.u_id = TRAY_ICON_ID;
                nid.u_flags = NIF_TIP;
                let tip = format!("Cuty ({hotkey_spec})");
                for (dst, src) in nid.sz_tip.iter_mut().zip(tip.encode_utf16()) {
                    *dst = src;
                }
                let _ = Shell_NotifyIconW(NIM_MODIFY, &raw mut nid);
                Ok(())
            } else {
                // Restore previous hotkey so the user is never stranded.
                let (prev_mods, prev_vk) = parse_hotkey(prev_spec);
                let _ = SendMessageW(hwnd, WM_UPDATE_HOTKEY, prev_mods as usize, prev_vk as isize);
                Err(format!(
                    "{hotkey_spec} is already registered by another app"
                ))
            }
        }
    }

    #[repr(C)]
    struct Point {
        x: i32,
        y: i32,
    }

    #[repr(C)]
    struct Msg {
        hwnd: isize,
        message: u32,
        w_param: usize,
        l_param: isize,
        time: u32,
        pt: Point,
        l_private: u32,
    }

    #[repr(C)]
    struct WndClassW {
        style: u32,
        lpfn_wnd_proc: unsafe extern "system" fn(isize, u32, usize, isize) -> isize,
        cb_cls_extra: i32,
        cb_wnd_extra: i32,
        h_instance: isize,
        h_icon: isize,
        h_cursor: isize,
        hbr_background: isize,
        lpsz_menu_name: *const u16,
        lpsz_class_name: *const u16,
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetModuleHandleW(lp_module_name: *const u16) -> isize;
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn RegisterClassW(lp_wnd_class: *const WndClassW) -> u16;
        fn CreateWindowExW(
            dw_ex_style: u32,
            lp_class_name: *const u16,
            lp_window_name: *const u16,
            dw_style: u32,
            x: i32,
            y: i32,
            n_width: i32,
            n_height: i32,
            hwnd_parent: isize,
            h_menu: isize,
            h_instance: isize,
            lp_param: *const std::ffi::c_void,
        ) -> isize;
        fn DefWindowProcW(hwnd: isize, msg: u32, w_param: usize, l_param: isize) -> isize;
        fn RegisterHotKey(hwnd: isize, id: i32, fs_modifiers: u32, vk: u32) -> i32;
        fn UnregisterHotKey(hwnd: isize, id: i32) -> i32;
        fn GetMessageW(
            lp_msg: *mut Msg,
            hwnd: isize,
            w_msg_filter_min: u32,
            w_msg_filter_max: u32,
        ) -> i32;
        fn TranslateMessage(lp_msg: *const Msg) -> i32;
        fn DispatchMessageW(lp_msg: *const Msg) -> isize;
        fn PostQuitMessage(n_exit_code: i32);
        fn LoadIconW(h_instance: isize, lp_icon_name: *const u16) -> isize;
        fn CreatePopupMenu() -> isize;
        fn AppendMenuW(
            h_menu: isize,
            u_flags: u32,
            u_id_new_item: usize,
            lp_new_item: *const u16,
        ) -> i32;
        fn TrackPopupMenu(
            h_menu: isize,
            u_flags: u32,
            x: i32,
            y: i32,
            n_reserved: i32,
            hwnd: isize,
            prc_rect: *const std::ffi::c_void,
        ) -> i32;
        fn DestroyMenu(h_menu: isize) -> i32;
        fn GetCursorPos(lp_point: *mut Point) -> i32;
        fn SetForegroundWindow(hwnd: isize) -> i32;
        fn PostMessageW(hwnd: isize, msg: u32, w_param: usize, l_param: isize) -> i32;
        fn SendMessageW(hwnd: isize, msg: u32, w_param: usize, l_param: isize) -> isize;
        fn AddClipboardFormatListener(hwnd: isize) -> i32;
        fn RemoveClipboardFormatListener(hwnd: isize) -> i32;
    }

    #[link(name = "shell32")]
    unsafe extern "system" {
        fn Shell_NotifyIconW(dw_message: u32, lp_data: *mut NotifyIconDataW) -> i32;
    }

    fn utf16_nul(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    unsafe fn show_tray_menu(hwnd: isize) {
        unsafe {
            let menu = CreatePopupMenu();
            if menu == 0 {
                return;
            }
            let open_lbl = utf16_nul("Open Cuty");
            let reload_lbl = utf16_nul("Reload Apps");
            let config_lbl = utf16_nul("Open Config");
            let quit_lbl = utf16_nul("Quit");

            let _ = AppendMenuW(menu, MF_STRING, IDM_OPEN, open_lbl.as_ptr());
            let _ = AppendMenuW(menu, MF_STRING, IDM_RELOAD, reload_lbl.as_ptr());
            let _ = AppendMenuW(menu, MF_STRING, IDM_CONFIG, config_lbl.as_ptr());
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
            let _ = AppendMenuW(menu, MF_STRING, IDM_QUIT, quit_lbl.as_ptr());

            let mut pt = Point { x: 0, y: 0 };
            let _ = GetCursorPos(&raw mut pt);
            let _ = SetForegroundWindow(hwnd);
            let _ = TrackPopupMenu(
                menu,
                TPM_RIGHTBUTTON | TPM_BOTTOMALIGN,
                pt.x,
                pt.y,
                0,
                hwnd,
                std::ptr::null(),
            );
            let _ = PostMessageW(hwnd, 0, 0, 0);
            let _ = DestroyMenu(menu);
        }
    }

    unsafe fn remove_tray_icon(hwnd: isize) {
        unsafe {
            let mut nid = std::mem::zeroed::<NotifyIconDataW>();
            nid.cb_size = std::mem::size_of::<NotifyIconDataW>() as u32;
            nid.hwnd = hwnd;
            nid.u_id = TRAY_ICON_ID;
            let _ = Shell_NotifyIconW(NIM_DELETE, &raw mut nid);
        }
    }

    unsafe extern "system" fn wnd_proc(
        hwnd: isize,
        msg: u32,
        w_param: usize,
        l_param: isize,
    ) -> isize {
        unsafe {
            match msg {
                WM_HOTKEY if w_param == HOTKEY_ID as usize => {
                    if let Some(tx) = EVENT_TX.get() {
                        let _ = tx.send(BackgroundEvent::ToggleLauncher);
                    }
                    0
                }
                WM_UPDATE_HOTKEY => {
                    let _ = UnregisterHotKey(hwnd, HOTKEY_ID);
                    if RegisterHotKey(hwnd, HOTKEY_ID, w_param as u32, l_param as u32) != 0 {
                        1
                    } else {
                        0
                    }
                }
                WM_CLIPBOARDUPDATE => {
                    if let Some(tx) = EVENT_TX.get() {
                        let _ = tx.send(BackgroundEvent::ClipboardChanged);
                    }
                    0
                }
                WM_TRAYICON => {
                    match l_param {
                        WM_LBUTTONUP => {
                            if let Some(tx) = EVENT_TX.get() {
                                let _ = tx.send(BackgroundEvent::ToggleLauncher);
                            }
                        }
                        WM_RBUTTONUP => {
                            show_tray_menu(hwnd);
                        }
                        _ => {}
                    }
                    0
                }
                WM_COMMAND => {
                    let cmd_id = w_param & 0xFFFF;
                    match cmd_id {
                        IDM_OPEN => {
                            if let Some(tx) = EVENT_TX.get() {
                                let _ = tx.send(BackgroundEvent::ShowLauncher);
                            }
                        }
                        IDM_RELOAD => {
                            if let Some(tx) = EVENT_TX.get() {
                                let _ = tx.send(BackgroundEvent::ReloadApps);
                            }
                        }
                        IDM_CONFIG => {
                            if let Some(path) = config_path() {
                                let _ = launch_target(&path.to_string_lossy());
                            }
                        }
                        IDM_QUIT => {
                            remove_tray_icon(hwnd);
                            if let Some(tx) = EVENT_TX.get() {
                                let _ = tx.send(BackgroundEvent::Quit);
                            }
                            PostQuitMessage(0);
                        }
                        _ => {}
                    }
                    0
                }
                WM_DESTROY => {
                    remove_tray_icon(hwnd);
                    PostQuitMessage(0);
                    0
                }
                _ => DefWindowProcW(hwnd, msg, w_param, l_param),
            }
        }
    }

    pub fn start(hotkey_spec: String) -> Result<mpsc::Receiver<BackgroundEvent>, String> {
        let (ready_tx, ready_rx) = mpsc::channel::<Result<(), String>>();
        let (event_tx, event_rx) = mpsc::channel::<BackgroundEvent>();
        let _ = EVENT_TX.set(event_tx);

        let (mods, vk) = parse_hotkey(&hotkey_spec);

        std::thread::spawn(move || unsafe {
            let h_instance = GetModuleHandleW(std::ptr::null());
            let class_name = utf16_nul("CutyBackgroundTrayClass");

            let wc = WndClassW {
                style: 0,
                lpfn_wnd_proc: wnd_proc,
                cb_cls_extra: 0,
                cb_wnd_extra: 0,
                h_instance,
                h_icon: 0,
                h_cursor: 0,
                hbr_background: 0,
                lpsz_menu_name: std::ptr::null(),
                lpsz_class_name: class_name.as_ptr(),
            };
            let _ = RegisterClassW(&raw const wc);

            let hwnd = CreateWindowExW(
                0,
                class_name.as_ptr(),
                class_name.as_ptr(),
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                h_instance,
                std::ptr::null(),
            );
            if hwnd == 0 {
                let _ = ready_tx.send(Err("Failed to create background tray window".to_owned()));
                return;
            }
            TRAY_HWND.store(hwnd, Ordering::Release);
            let _ = AddClipboardFormatListener(hwnd);

            // Load embedded icon resource #1 from cuty.rc (falls back to default app icon).
            let mut h_icon = LoadIconW(h_instance, 1usize as *const u16);
            if h_icon == 0 {
                const IDI_APPLICATION: usize = 32512;
                h_icon = LoadIconW(0, IDI_APPLICATION as *const u16);
            }

            let mut nid = std::mem::zeroed::<NotifyIconDataW>();
            nid.cb_size = std::mem::size_of::<NotifyIconDataW>() as u32;
            nid.hwnd = hwnd;
            nid.u_id = TRAY_ICON_ID;
            nid.u_flags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
            nid.u_callback_message = WM_TRAYICON;
            nid.h_icon = h_icon;
            let tip = format!("Cuty ({hotkey_spec})");
            for (dst, src) in nid.sz_tip.iter_mut().zip(tip.encode_utf16()) {
                *dst = src;
            }
            let _ = Shell_NotifyIconW(NIM_ADD, &raw mut nid);

            let hotkey_result = if RegisterHotKey(hwnd, HOTKEY_ID, mods, vk) == 0 {
                Err(format!(
                    "{hotkey_spec} is already registered by another app"
                ))
            } else {
                Ok(())
            };
            let _ = ready_tx.send(hotkey_result);

            let mut msg = std::mem::zeroed::<Msg>();
            while GetMessageW(&raw mut msg, 0, 0, 0) > 0 {
                let _ = TranslateMessage(&raw const msg);
                let _ = DispatchMessageW(&raw const msg);
            }

            let _ = RemoveClipboardFormatListener(hwnd);
            let _ = UnregisterHotKey(hwnd, HOTKEY_ID);
            remove_tray_icon(hwnd);
        });

        // Wait for startup status; even if hotkey conflicted, tray icon still stays active.
        let status = ready_rx
            .recv()
            .map_err(|_| "Background thread stopped unexpectedly".to_owned())?;
        if let Err(err) = status {
            return Err(err);
        }
        Ok(event_rx)
    }
}

/// Starts the dedicated Windows background thread owning both the System Tray icon
/// and the configured global hotkey (0% CPU while idle).
pub fn start_background_controller(
    hotkey_spec: &str,
) -> Result<mpsc::Receiver<BackgroundEvent>, String> {
    #[cfg(target_os = "windows")]
    {
        win_tray::start(hotkey_spec.to_owned())
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = hotkey_spec;
        Err("Background tray & hotkey are only supported on Windows".to_owned())
    }
}

/// Re-registers the global Windows hotkey live without restarting Cuty.
pub fn update_global_hotkey(hotkey_spec: &str, prev_spec: &str) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        win_tray::update_hotkey(hotkey_spec, prev_spec)
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = (hotkey_spec, prev_spec);
        Ok(())
    }
}


/// Removes the System Tray icon cleanly before process exit (e.g. `Ctrl+Q` or `/quit`).
pub fn cleanup_tray() {
    #[cfg(target_os = "windows")]
    {
        win_tray::cleanup();
    }
}

