pub mod icons;
pub mod qr;
pub mod rates;
pub mod sysmon;

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc;

use cuty_core::{Config, ItemAction, LauncherItem, UsageStats, clipboard::ClipboardHistory};

const MAX_SCAN_DEPTH: usize = 4;

/// Events emitted by the background Windows controller (global hotkey + system tray).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackgroundEvent {
    ToggleLauncher,
    ShowLauncher,
    ReloadApps,
    ClipboardChanged,
    Quit,
}

/// Discovers user-facing Windows applications from Start Menu `.lnk` shortcuts
/// plus built-in Windows 11 system apps, filtering out internal noise.
pub fn discover_apps() -> Vec<LauncherItem> {
    let mut roots = Vec::new();

    if let Ok(program_data) = std::env::var("ProgramData") {
        roots.push(
            PathBuf::from(program_data)
                .join("Microsoft")
                .join("Windows")
                .join("Start Menu")
                .join("Programs"),
        );
    }

    if let Ok(app_data) = std::env::var("APPDATA") {
        roots.push(
            PathBuf::from(app_data)
                .join("Microsoft")
                .join("Windows")
                .join("Start Menu")
                .join("Programs"),
        );
    }

    let mut seen = HashSet::new();
    let mut items = Vec::new();

    for root in roots {
        collect_shortcuts(&root, 0, &mut seen, &mut items);
    }

    // Windows 11 built-in/MSIX apps (Settings, Terminal, Notepad, etc.) do not live as `.lnk`
    // files in Start Menu\Programs, so we register them directly via their shell targets/URIs.
    add_builtin_windows_apps(&mut seen, &mut items);

    items.sort_unstable_by(|a, b| a.title.to_lowercase().cmp(&b.title.to_lowercase()));
    items
}

fn add_builtin_windows_apps(seen: &mut HashSet<String>, out: &mut Vec<LauncherItem>) {
    const BUILTINS: &[(&str, &str)] = &[
        ("Windows Settings", "ms-settings:"),
        ("Windows Terminal", "wt"),
        ("Notepad", "notepad"),
        ("PowerShell", "powershell"),
        ("Command Prompt", "cmd"),
        ("File Explorer", "explorer"),
        ("Task Manager", "taskmgr"),
        ("Calculator", "calc"),
    ];

    for &(title, target) in BUILTINS {
        if seen.insert(title.to_lowercase()) {
            out.push(LauncherItem {
                id: target.to_owned(),
                title: title.to_owned(),
                subtitle: "System".to_owned(),
                action: ItemAction::Launch(target.to_owned()),
            });
        }
    }
}

/// Launches a Windows application, `.lnk` shortcut, or shell URI directly via `ShellExecuteExW`
/// on a dedicated STA COM thread with `SEE_MASK_NOASYNC` (so exiting/hiding immediately after
/// launch never cancels the handoff) and without `cmd.exe`.
pub fn launch_target(target: &str) -> Result<(), String> {
    let trimmed = target.trim();
    if trimmed.is_empty() {
        return Err("Target path is empty".to_owned());
    }
    if trimmed.contains('\0') {
        return Err("Target path contains an invalid NUL byte".to_owned());
    }

    #[cfg(target_os = "windows")]
    {
        const ASFW_ANY: u32 = u32::MAX;

        #[link(name = "user32")]
        unsafe extern "system" {
            fn AllowSetForegroundWindow(dw_process_id: u32) -> i32;
        }

        // SAFETY: Grants foreground focus transfer from our currently focused launcher window
        // to the application being launched, matching Windows Start Menu behavior.
        unsafe {
            let _ = AllowSetForegroundWindow(ASFW_ANY);
        }

        let owned_target = trimmed.to_owned();
        std::thread::spawn(move || shell_execute_sta(&owned_target))
            .join()
            .map_err(|_| "Launcher thread panicked".to_owned())?
    }

    #[cfg(not(target_os = "windows"))]
    {
        Err("launch_target is only supported on Windows".to_owned())
    }
}

#[cfg(target_os = "windows")]
#[repr(C)]
struct ShellExecuteInfoW {
    cb_size: u32,
    f_mask: u32,
    hwnd: isize,
    lp_verb: *const u16,
    lp_file: *const u16,
    lp_parameters: *const u16,
    lp_directory: *const u16,
    n_show: i32,
    h_inst_app: isize,
    lp_id_list: *mut std::ffi::c_void,
    lp_class: *const u16,
    hkey_class: isize,
    dw_hot_key: u32,
    h_icon_or_monitor: isize,
    h_process: isize,
}

#[cfg(target_os = "windows")]
fn shell_execute_sta(target: &str) -> Result<(), String> {
    use std::ffi::c_void;

    const COINIT_APARTMENTTHREADED: u32 = 0x2;
    const COINIT_DISABLE_OLE1DDE: u32 = 0x4;
    const SEE_MASK_NOASYNC: u32 = 0x0000_0100;
    const SW_SHOWNORMAL: i32 = 1;

    #[link(name = "ole32")]
    unsafe extern "system" {
        fn CoInitializeEx(pv_reserved: *mut c_void, dw_co_init: u32) -> i32;
        fn CoUninitialize();
    }

    #[link(name = "shell32")]
    unsafe extern "system" {
        fn ShellExecuteExW(p_exec_info: *mut ShellExecuteInfoW) -> i32;
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetLastError() -> u32;
    }

    let file: Vec<u16> = target.encode_utf16().chain(std::iter::once(0)).collect();

    let mut info = ShellExecuteInfoW {
        cb_size: std::mem::size_of::<ShellExecuteInfoW>() as u32,
        f_mask: SEE_MASK_NOASYNC,
        hwnd: 0,
        lp_verb: std::ptr::null(),
        lp_file: file.as_ptr(),
        lp_parameters: std::ptr::null(),
        lp_directory: std::ptr::null(),
        n_show: SW_SHOWNORMAL,
        h_inst_app: 0,
        lp_id_list: std::ptr::null_mut(),
        lp_class: std::ptr::null(),
        hkey_class: 0,
        dw_hot_key: 0,
        h_icon_or_monitor: 0,
        h_process: 0,
    };

    // SAFETY: Fresh thread owns its STA COM apartment; `file` is NUL-terminated UTF-16 for the call.
    let (ok, err_code) = unsafe {
        let hr = CoInitializeEx(
            std::ptr::null_mut(),
            COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE,
        );
        let ok = ShellExecuteExW(&raw mut info) != 0;
        let err_code = if ok { 0 } else { GetLastError() };
        if hr >= 0 {
            CoUninitialize();
        }
        (ok, err_code)
    };

    if ok {
        Ok(())
    } else {
        Err(format!(
            "Failed to launch '{target}' (Win32 error {err_code})"
        ))
    }
}

/// Configures the calling thread's active window as a frameless launcher:
/// removes Windows 11 DWM border/rounding/shadow and hides it from Taskbar and `Alt+Tab`.
/// Returns the native `HWND` (or `None` if unavailable).
pub fn configure_launcher_window() -> Option<isize> {
    #[cfg(target_os = "windows")]
    {
        use std::ffi::c_void;

        const DWMWA_NCRENDERING_POLICY: u32 = 2;
        const DWMNCRP_DISABLED: u32 = 1;
        const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
        const DWMWCP_DONOTROUND: u32 = 1;
        const DWMWA_BORDER_COLOR: u32 = 34;
        const DWMWA_COLOR_NONE: u32 = 0xFFFF_FFFE;

        const GWL_EXSTYLE: i32 = -20;
        const WS_EX_TOOLWINDOW: isize = 0x0000_0080;
        const WS_EX_APPWINDOW: isize = 0x0004_0000;
        const SWP_NOSIZE: u32 = 0x0001;
        const SWP_NOMOVE: u32 = 0x0002;
        const SWP_NOZORDER: u32 = 0x0004;
        const SWP_NOACTIVATE: u32 = 0x0010;
        const SWP_FRAMECHANGED: u32 = 0x0020;

        #[link(name = "user32")]
        unsafe extern "system" {
            fn GetActiveWindow() -> isize;
            fn GetWindowLongPtrW(hwnd: isize, n_index: i32) -> isize;
            fn SetWindowLongPtrW(hwnd: isize, n_index: i32, dw_new_long: isize) -> isize;
            fn SetWindowPos(
                hwnd: isize,
                hwnd_insert_after: isize,
                x: i32,
                y: i32,
                cx: i32,
                cy: i32,
                u_flags: u32,
            ) -> i32;
        }

        #[link(name = "dwmapi")]
        unsafe extern "system" {
            fn DwmSetWindowAttribute(
                hwnd: isize,
                dw_attribute: u32,
                pv_attribute: *const c_void,
                cb_attribute: u32,
            ) -> i32;
        }

        // SAFETY: Only operates on the calling thread's own active HWND via `GetActiveWindow`.
        unsafe {
            let hwnd = GetActiveWindow();
            if hwnd == 0 {
                return None;
            }

            let nc_policy = DWMNCRP_DISABLED;
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_NCRENDERING_POLICY,
                (&raw const nc_policy).cast::<c_void>(),
                std::mem::size_of::<u32>() as u32,
            );

            let corner_pref = DWMWCP_DONOTROUND;
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                (&raw const corner_pref).cast::<c_void>(),
                std::mem::size_of::<u32>() as u32,
            );

            let border_color = DWMWA_COLOR_NONE;
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_BORDER_COLOR,
                (&raw const border_color).cast::<c_void>(),
                std::mem::size_of::<u32>() as u32,
            );

            // Hide from Taskbar and Alt+Tab.
            let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            let new_ex_style = (ex_style | WS_EX_TOOLWINDOW) & !WS_EX_APPWINDOW;
            let _ = SetWindowLongPtrW(hwnd, GWL_EXSTYLE, new_ex_style);
            let _ = SetWindowPos(
                hwnd,
                0,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            );

            Some(hwnd)
        }
    }

    #[cfg(not(target_os = "windows"))]
    {
        None
    }
}

/// Compacts the process heap and hints Windows to trim unused pages from the working set.
/// Ideal when the launcher hides to the background so idle RAM drops to a few megabytes.
pub fn trim_process_memory() {
    #[cfg(target_os = "windows")]
    {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetCurrentProcess() -> isize;
            fn GetProcessHeap() -> isize;
            fn HeapCompact(h_heap: isize, dw_flags: u32) -> usize;
            fn SetProcessWorkingSetSizeEx(
                h_process: isize,
                dw_minimum_working_set_size: usize,
                dw_maximum_working_set_size: usize,
                flags: u32,
            ) -> i32;
        }

        // SAFETY: Standard Win32 hints on the current process and default process heap.
        unsafe {
            let heap = GetProcessHeap();
            if heap != 0 {
                let _ = HeapCompact(heap, 0);
            }
            let _ = SetProcessWorkingSetSizeEx(GetCurrentProcess(), usize::MAX, usize::MAX, 0);
        }
    }
}

/// Hides the launcher window without terminating the background process.
pub fn hide_window(hwnd: isize) {
    #[cfg(target_os = "windows")]
    {
        if hwnd == 0 {
            return;
        }
        const SW_HIDE: i32 = 0;

        #[link(name = "user32")]
        unsafe extern "system" {
            fn ShowWindow(hwnd: isize, n_cmd_show: i32) -> i32;
        }

        // SAFETY: `hwnd` is our own launcher window handle.
        unsafe {
            let _ = ShowWindow(hwnd, SW_HIDE);
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = hwnd;
    }
}

/// Shows the launcher window and brings it to the foreground with keyboard focus.
pub fn show_window(hwnd: isize) {
    #[cfg(target_os = "windows")]
    {
        if hwnd == 0 {
            return;
        }
        const SW_SHOW: i32 = 5;

        #[link(name = "user32")]
        unsafe extern "system" {
            fn ShowWindow(hwnd: isize, n_cmd_show: i32) -> i32;
            fn SetForegroundWindow(hwnd: isize) -> i32;
        }

        // SAFETY: `hwnd` is our own launcher window handle.
        unsafe {
            let _ = ShowWindow(hwnd, SW_SHOW);
            let _ = SetForegroundWindow(hwnd);
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = hwnd;
    }
}

/// Saves user configuration to `%APPDATA%\cuty\config.toml`.
pub fn save_config(config: &Config) {
    let Some(path) = config_path() else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let _ = fs::write(path, config.to_toml());
}

/// Resizes and re-centers the launcher window in logical pixels (accounting for Windows DPI).
pub fn resize_and_center_window(hwnd: isize, logical_w: f32, logical_h: f32) {
    #[cfg(target_os = "windows")]
    {
        if hwnd == 0 {
            return;
        }
        const SM_CXSCREEN: i32 = 0;
        const SM_CYSCREEN: i32 = 1;
        const SWP_NOZORDER: u32 = 0x0004;
        const SWP_NOACTIVATE: u32 = 0x0010;
        const SWP_FRAMECHANGED: u32 = 0x0020;

        #[link(name = "user32")]
        unsafe extern "system" {
            fn GetDpiForWindow(hwnd: isize) -> u32;
            fn GetSystemMetrics(n_index: i32) -> i32;
            fn SetWindowPos(
                hwnd: isize,
                hwnd_insert_after: isize,
                x: i32,
                y: i32,
                cx: i32,
                cy: i32,
                u_flags: u32,
            ) -> i32;
        }

        // SAFETY: Resizes our own launcher HWND using its current DPI scale.
        unsafe {
            let dpi = GetDpiForWindow(hwnd);
            let scale = if dpi > 0 { dpi as f32 / 96.0 } else { 1.0 };
            let phys_w = (logical_w * scale).round() as i32;
            let phys_h = (logical_h * scale).round() as i32;
            let screen_w = GetSystemMetrics(SM_CXSCREEN);
            let screen_h = GetSystemMetrics(SM_CYSCREEN);
            let x = (screen_w - phys_w) / 2;
            let y = (screen_h - phys_h) / 2;
            let _ = SetWindowPos(
                hwnd,
                0,
                x,
                y,
                phys_w,
                phys_h,
                SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            );
        }
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = (hwnd, logical_w, logical_h);
    }
}

/// Loads `%APPDATA%\cuty\config.toml`, creating it with defaults if missing.
pub fn load_or_create_config() -> Config {
    let Some(path) = config_path() else {
        return Config::default();
    };

    if let Ok(content) = fs::read_to_string(&path) {
        return Config::from_toml(&content);
    }

    let default = Config::default();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let _ = fs::write(path, default.to_toml());
    default
}

/// Returns `%APPDATA%\cuty\config.toml`.
pub fn config_path() -> Option<PathBuf> {
    std::env::var("APPDATA")
        .ok()
        .map(|dir| PathBuf::from(dir).join("cuty").join("config.toml"))
}

/// Synchronizes the Windows per-user startup entry (`HKCU\...\Run\Cuty`) with `launch_at_login`.
pub fn sync_launch_at_login(enabled: bool) {
    #[cfg(target_os = "windows")]
    {
        const HKEY_CURRENT_USER: isize = -2147483647; // 0x80000001
        const KEY_SET_VALUE: u32 = 0x0002;
        const REG_SZ: u32 = 1;

        #[link(name = "advapi32")]
        unsafe extern "system" {
            fn RegOpenKeyExW(
                h_key: isize,
                lp_sub_key: *const u16,
                ul_options: u32,
                sam_desired: u32,
                phk_result: *mut isize,
            ) -> i32;
            fn RegSetValueExW(
                h_key: isize,
                lp_value_name: *const u16,
                reserved: u32,
                dw_type: u32,
                lp_data: *const u8,
                cb_data: u32,
            ) -> i32;
            fn RegDeleteValueW(h_key: isize, lp_value_name: *const u16) -> i32;
            fn RegCloseKey(h_key: isize) -> i32;
        }

        let sub_key: Vec<u16> = "Software\\Microsoft\\Windows\\CurrentVersion\\Run"
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let value_name: Vec<u16> = "Cuty".encode_utf16().chain(std::iter::once(0)).collect();

        // SAFETY: Standard HKCU Run registry key update with NUL-terminated UTF-16 strings.
        unsafe {
            let mut hkey: isize = 0;
            if RegOpenKeyExW(
                HKEY_CURRENT_USER,
                sub_key.as_ptr(),
                0,
                KEY_SET_VALUE,
                &raw mut hkey,
            ) != 0
            {
                return;
            }

            if enabled {
                if let Ok(exe_path) = std::env::current_exe() {
                    let quoted = format!("\"{}\" --background", exe_path.to_string_lossy());
                    let data: Vec<u16> = quoted.encode_utf16().chain(std::iter::once(0)).collect();
                    let byte_len = (data.len() * std::mem::size_of::<u16>()) as u32;
                    let _ = RegSetValueExW(
                        hkey,
                        value_name.as_ptr(),
                        0,
                        REG_SZ,
                        data.as_ptr().cast::<u8>(),
                        byte_len,
                    );
                }
            } else {
                let _ = RegDeleteValueW(hkey, value_name.as_ptr());
            }

            let _ = RegCloseKey(hkey);
        }
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = enabled;
    }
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
struct NotifyIconDataW {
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

/// Shows a floating live color preview pill (swatch + `#HEX`) following the cursor until
/// the user left-clicks to pick that pixel or presses `Esc` to cancel.
pub fn pick_screen_color_blocking() -> Option<(u8, u8, u8)> {
    #[cfg(target_os = "windows")]
    {
        use std::ffi::c_void;
        use std::time::Duration;

        const VK_LBUTTON: i32 = 0x01;
        const VK_ESCAPE: i32 = 0x1B;
        const WS_POPUP: u32 = 0x8000_0000;
        const WS_EX_TOPMOST: u32 = 0x0000_0008;
        const WS_EX_TOOLWINDOW: u32 = 0x0000_0080;
        const WS_EX_TRANSPARENT: u32 = 0x0000_0020;
        const WS_EX_NOACTIVATE: u32 = 0x0800_0000;
        const SW_SHOWNOACTIVATE: i32 = 4;
        const SWP_NOSIZE: u32 = 0x0001;
        const SWP_NOZORDER: u32 = 0x0004;
        const SWP_NOACTIVATE: u32 = 0x0010;
        const TRANSPARENT_BK: i32 = 1;
        const PILL_W: i32 = 116;
        const PILL_H: i32 = 34;

        #[repr(C)]
        struct Point {
            x: i32,
            y: i32,
        }

        #[repr(C)]
        struct Rect {
            left: i32,
            top: i32,
            right: i32,
            bottom: i32,
        }

        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetModuleHandleW(lp_module_name: *const u16) -> isize;
        }

        #[link(name = "user32")]
        unsafe extern "system" {
            fn GetAsyncKeyState(v_key: i32) -> i16;
            fn GetCursorPos(lp_point: *mut Point) -> i32;
            fn GetDC(hwnd: isize) -> isize;
            fn ReleaseDC(hwnd: isize, hdc: isize) -> i32;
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
                lp_param: *const c_void,
            ) -> isize;
            fn DestroyWindow(hwnd: isize) -> i32;
            fn ShowWindow(hwnd: isize, n_cmd_show: i32) -> i32;
            fn SetWindowPos(
                hwnd: isize,
                hwnd_insert_after: isize,
                x: i32,
                y: i32,
                cx: i32,
                cy: i32,
                u_flags: u32,
            ) -> i32;
            fn FillRect(hdc: isize, lprc: *const Rect, hbr: isize) -> i32;
            fn FrameRect(hdc: isize, lprc: *const Rect, hbr: isize) -> i32;
        }

        #[link(name = "gdi32")]
        unsafe extern "system" {
            fn GetPixel(hdc: isize, x: i32, y: i32) -> u32;
            fn CreateSolidBrush(color: u32) -> isize;
            fn DeleteObject(ho: isize) -> i32;
            fn SetBkMode(hdc: isize, mode: i32) -> i32;
            fn SetTextColor(hdc: isize, color: u32) -> u32;
            fn TextOutW(hdc: isize, x: i32, y: i32, lp_string: *const u16, c: i32) -> i32;
        }

        std::thread::sleep(Duration::from_millis(180));

        // SAFETY: Self-contained Win32 top-most preview pill with strict GDI/HWND cleanup.
        unsafe {
            while (GetAsyncKeyState(VK_LBUTTON) as u16 & 0x8000) != 0 {
                std::thread::sleep(Duration::from_millis(16));
            }

            let class_name: Vec<u16> = "STATIC".encode_utf16().chain(std::iter::once(0)).collect();
            let h_instance = GetModuleHandleW(std::ptr::null());
            let preview_hwnd = CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE,
                class_name.as_ptr(),
                std::ptr::null(),
                WS_POPUP,
                0,
                0,
                PILL_W,
                PILL_H,
                0,
                0,
                h_instance,
                std::ptr::null(),
            );
            if preview_hwnd != 0 {
                let _ = ShowWindow(preview_hwnd, SW_SHOWNOACTIVATE);
            }

            let bg_brush = CreateSolidBrush(0x001c_1717); // BGR for #17171c
            let border_brush = CreateSolidBrush(0x00f8_bd38); // BGR for #38bdf8
            let mut picked: Option<(u8, u8, u8)> = None;

            loop {
                if (GetAsyncKeyState(VK_ESCAPE) as u16 & 0x8000) != 0 {
                    break;
                }

                let mut pt = Point { x: 0, y: 0 };
                let mut current_rgb = (24u8, 24u8, 27u8);
                if GetCursorPos(&raw mut pt) != 0 {
                    let screen_dc = GetDC(0);
                    if screen_dc != 0 {
                        let colorref = GetPixel(screen_dc, pt.x, pt.y);
                        let _ = ReleaseDC(0, screen_dc);
                        if colorref != 0xFFFF_FFFF {
                            current_rgb = (
                                (colorref & 0xFF) as u8,
                                ((colorref >> 8) & 0xFF) as u8,
                                ((colorref >> 16) & 0xFF) as u8,
                            );
                        }
                    }

                    if preview_hwnd != 0 {
                        let _ = SetWindowPos(
                            preview_hwnd,
                            0,
                            pt.x + 18,
                            pt.y + 18,
                            0,
                            0,
                            SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                        );
                        let hdc = GetDC(preview_hwnd);
                        if hdc != 0 {
                            let full = Rect {
                                left: 0,
                                top: 0,
                                right: PILL_W,
                                bottom: PILL_H,
                            };
                            let _ = FillRect(hdc, &raw const full, bg_brush);
                            let _ = FrameRect(hdc, &raw const full, border_brush);

                            let swatch_color = (u32::from(current_rgb.2) << 16)
                                | (u32::from(current_rgb.1) << 8)
                                | u32::from(current_rgb.0);
                            let swatch_brush = CreateSolidBrush(swatch_color);
                            let swatch_rect = Rect {
                                left: 7,
                                top: 7,
                                right: 27,
                                bottom: 27,
                            };
                            let _ = FillRect(hdc, &raw const swatch_rect, swatch_brush);
                            let _ = DeleteObject(swatch_brush);

                            let hex = format!(
                                "#{:02X}{:02X}{:02X}",
                                current_rgb.0, current_rgb.1, current_rgb.2
                            );
                            let hex_w: Vec<u16> = hex.encode_utf16().collect();
                            let _ = SetBkMode(hdc, TRANSPARENT_BK);
                            let _ = SetTextColor(hdc, 0x00f5_f4f4);
                            let _ = TextOutW(hdc, 35, 9, hex_w.as_ptr(), hex_w.len() as i32);
                            let _ = ReleaseDC(preview_hwnd, hdc);
                        }
                    }
                }

                if (GetAsyncKeyState(VK_LBUTTON) as u16 & 0x8000) != 0 {
                    picked = Some(current_rgb);
                    break;
                }

                std::thread::sleep(Duration::from_millis(16));
            }

            let _ = DeleteObject(bg_brush);
            let _ = DeleteObject(border_brush);
            if preview_hwnd != 0 {
                let _ = DestroyWindow(preview_hwnd);
            }
            picked
        }
    }

    #[cfg(not(target_os = "windows"))]
    {
        None
    }
}

/// Toggles system master audio mute/unmute via native Win32 `VK_VOLUME_MUTE`.
pub fn toggle_mute() {
    #[cfg(target_os = "windows")]
    {
        const VK_VOLUME_MUTE: u8 = 0xAD;
        const KEYEVENTF_KEYUP: u32 = 0x0002;

        #[link(name = "user32")]
        unsafe extern "system" {
            fn keybd_event(b_vk: u8, b_scan: u8, dw_flags: u32, dw_extra_info: usize);
        }

        // SAFETY: Standard Win32 media-key synthesis for system mute toggle.
        unsafe {
            keybd_event(VK_VOLUME_MUTE, 0, 0, 0);
            keybd_event(VK_VOLUME_MUTE, 0, KEYEVENTF_KEYUP, 0);
        }
    }
}

/// Current state of the Windows Bluetooth radio.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BluetoothState {
    On,
    Off,
    Unavailable,
}

#[cfg(target_os = "windows")]
fn run_bluetooth_radio_script(target_state: Option<bool>) -> Result<BluetoothState, String> {
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let action_block = match target_state {
        None => r#"Write-Output $bt.State"#,
        Some(true) => {
            r#"
    $res = Await ($bt.SetStateAsync([Windows.Devices.Radios.RadioState]::On)) ([Windows.Devices.Radios.RadioAccessStatus])
    if ($res -ne 'Allowed') { Write-Output "DENIED"; exit 0 }
    Write-Output "On"
"#
        }
        Some(false) => {
            r#"
    $res = Await ($bt.SetStateAsync([Windows.Devices.Radios.RadioState]::Off)) ([Windows.Devices.Radios.RadioAccessStatus])
    if ($res -ne 'Allowed') { Write-Output "DENIED"; exit 0 }
    Write-Output "Off"
"#
        }
    };

    let script = format!(
        r#"
Add-Type -AssemblyName System.Runtime.WindowsRuntime
$asTask = ([System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object {{ $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1' }})[0]
function Await($WinRtTask, $ResultType) {{
    $netTask = $asTask.MakeGenericMethod($ResultType).Invoke($null, @($WinRtTask))
    $netTask.Wait(-1) | Out-Null
    $netTask.Result
}}
[Windows.Devices.Radios.Radio,Windows.System.Devices,ContentType=WindowsRuntime] | Out-Null
[Windows.Devices.Radios.RadioAccessStatus,Windows.System.Devices,ContentType=WindowsRuntime] | Out-Null
[Windows.Devices.Radios.RadioState,Windows.System.Devices,ContentType=WindowsRuntime] | Out-Null
Await ([Windows.Devices.Radios.Radio]::RequestAccessAsync()) ([Windows.Devices.Radios.RadioAccessStatus]) | Out-Null
$radios = Await ([Windows.Devices.Radios.Radio]::GetRadiosAsync()) ([System.Collections.Generic.IReadOnlyList[Windows.Devices.Radios.Radio]])
$bt = $radios | Where-Object {{ $_.Kind -eq 'Bluetooth' }} | Select-Object -First 1
if (-not $bt) {{
    Write-Output "Unavailable"
}} else {{
    {action_block}
}}
"#
    );

    let output = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("Failed to query Bluetooth radio: {e}"))?;

    let stdout = String::from_utf8_lossy(&output.stdout);
    let token = stdout
        .lines()
        .rev()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("");

    match token {
        "On" => Ok(BluetoothState::On),
        "Off" => Ok(BluetoothState::Off),
        "Unavailable" => Ok(BluetoothState::Unavailable),
        "DENIED" => Err("Windows denied access to change Bluetooth state".to_owned()),
        other => Err(if other.is_empty() {
            "Could not read Bluetooth radio state".to_owned()
        } else {
            format!("Unexpected Bluetooth radio state: {other}")
        }),
    }
}

/// Queries the current Windows Bluetooth radio state (`On`, `Off`, or `Unavailable`).
pub fn get_bluetooth_state() -> Result<BluetoothState, String> {
    #[cfg(target_os = "windows")]
    {
        run_bluetooth_radio_script(None)
    }

    #[cfg(not(target_os = "windows"))]
    {
        Ok(BluetoothState::Unavailable)
    }
}

/// Sets the Windows Bluetooth radio explicitly on or off and returns the confirmed state.
pub fn set_bluetooth_state(turn_on: bool) -> Result<BluetoothState, String> {
    #[cfg(target_os = "windows")]
    {
        run_bluetooth_radio_script(Some(turn_on))
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = turn_on;
        Ok(BluetoothState::Unavailable)
    }
}

/// Removes the System Tray icon cleanly before process exit (e.g. `Ctrl+Q` or `/quit`).
pub fn cleanup_tray() {
    #[cfg(target_os = "windows")]
    {
        win_tray::cleanup();
    }
}

/// Captures the full Windows virtual screen via `BitBlt` and places it on the clipboard as `CF_BITMAP`.
pub fn capture_screen_to_clipboard() -> Result<(i32, i32), String> {
    #[cfg(target_os = "windows")]
    {
        use std::ffi::c_void;

        const SM_XVIRTUALSCREEN: i32 = 76;
        const SM_YVIRTUALSCREEN: i32 = 77;
        const SM_CXVIRTUALSCREEN: i32 = 78;
        const SM_CYVIRTUALSCREEN: i32 = 79;
        const SRCCOPY: u32 = 0x00CC_0020;
        const CF_BITMAP: u32 = 2;

        #[link(name = "user32")]
        unsafe extern "system" {
            fn GetSystemMetrics(n_index: i32) -> i32;
            fn GetDC(hwnd: isize) -> isize;
            fn ReleaseDC(hwnd: isize, hdc: isize) -> i32;
            fn OpenClipboard(hwnd_new_owner: isize) -> i32;
            fn EmptyClipboard() -> i32;
            fn SetClipboardData(u_format: u32, h_mem: *mut c_void) -> *mut c_void;
            fn CloseClipboard() -> i32;
        }

        #[link(name = "gdi32")]
        unsafe extern "system" {
            fn CreateCompatibleDC(hdc: isize) -> isize;
            fn DeleteDC(hdc: isize) -> i32;
            fn CreateCompatibleBitmap(hdc: isize, cx: i32, cy: i32) -> isize;
            fn SelectObject(hdc: isize, h: isize) -> isize;
            fn DeleteObject(ho: isize) -> i32;
            fn BitBlt(
                hdc: isize,
                x: i32,
                y: i32,
                cx: i32,
                cy: i32,
                hdc_src: isize,
                x1: i32,
                y1: i32,
                rop: u32,
            ) -> i32;
        }

        // SAFETY: Standard Win32 screen BitBlt into a compatible bitmap transferred to clipboard.
        // Once `SetClipboardData` succeeds, Windows owns `hbmp` and we must NOT delete it.
        unsafe {
            let vx = GetSystemMetrics(SM_XVIRTUALSCREEN);
            let vy = GetSystemMetrics(SM_YVIRTUALSCREEN);
            let vw = GetSystemMetrics(SM_CXVIRTUALSCREEN);
            let vh = GetSystemMetrics(SM_CYVIRTUALSCREEN);
            if vw <= 0 || vh <= 0 {
                return Err("Invalid virtual screen dimensions".to_owned());
            }

            let screen_dc = GetDC(0);
            if screen_dc == 0 {
                return Err("GetDC(0) failed".to_owned());
            }

            let mem_dc = CreateCompatibleDC(screen_dc);
            if mem_dc == 0 {
                let _ = ReleaseDC(0, screen_dc);
                return Err("CreateCompatibleDC failed".to_owned());
            }

            let hbmp = CreateCompatibleBitmap(screen_dc, vw, vh);
            if hbmp == 0 {
                let _ = DeleteDC(mem_dc);
                let _ = ReleaseDC(0, screen_dc);
                return Err("CreateCompatibleBitmap failed".to_owned());
            }

            let old_obj = SelectObject(mem_dc, hbmp);
            let blt_ok = BitBlt(mem_dc, 0, 0, vw, vh, screen_dc, vx, vy, SRCCOPY) != 0;
            let _ = SelectObject(mem_dc, old_obj);
            let _ = DeleteDC(mem_dc);
            let _ = ReleaseDC(0, screen_dc);

            if !blt_ok {
                let _ = DeleteObject(hbmp);
                return Err("BitBlt screen capture failed".to_owned());
            }

            if OpenClipboard(0) == 0 {
                let _ = DeleteObject(hbmp);
                return Err("Failed to open Windows clipboard".to_owned());
            }

            let _ = EmptyClipboard();
            let transferred = !SetClipboardData(CF_BITMAP, hbmp as *mut c_void).is_null();
            let _ = CloseClipboard();

            if transferred {
                Ok((vw, vh))
            } else {
                let _ = DeleteObject(hbmp);
                Err("SetClipboardData(CF_BITMAP) failed".to_owned())
            }
        }
    }

    #[cfg(not(target_os = "windows"))]
    {
        Err("Screen capture is only supported on Windows".to_owned())
    }
}

/// Copies UTF-8 text to the Windows clipboard via `CF_UNICODETEXT` (zero extra crates).
pub fn copy_to_clipboard(text: &str) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        use std::ffi::c_void;

        const CF_UNICODETEXT: u32 = 13;
        const GMEM_MOVEABLE: u32 = 0x0002;

        #[link(name = "user32")]
        unsafe extern "system" {
            fn OpenClipboard(hwnd_new_owner: isize) -> i32;
            fn EmptyClipboard() -> i32;
            fn SetClipboardData(u_format: u32, h_mem: *mut c_void) -> *mut c_void;
            fn CloseClipboard() -> i32;
        }

        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GlobalAlloc(u_flags: u32, dw_bytes: usize) -> *mut c_void;
            fn GlobalLock(h_mem: *mut c_void) -> *mut c_void;
            fn GlobalUnlock(h_mem: *mut c_void) -> i32;
            fn GlobalFree(h_mem: *mut c_void) -> *mut c_void;
        }

        let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
        let byte_len = wide.len() * std::mem::size_of::<u16>();

        // SAFETY: Standard Win32 clipboard protocol with GMEM_MOVEABLE UTF-16 buffer.
        unsafe {
            if OpenClipboard(0) == 0 {
                return Err("Could not open Windows clipboard".to_owned());
            }
            let _ = EmptyClipboard();

            let hmem = GlobalAlloc(GMEM_MOVEABLE, byte_len);
            if hmem.is_null() {
                let _ = CloseClipboard();
                return Err("GlobalAlloc failed for clipboard".to_owned());
            }

            let ptr = GlobalLock(hmem).cast::<u16>();
            if ptr.is_null() {
                let _ = GlobalFree(hmem);
                let _ = CloseClipboard();
                return Err("GlobalLock failed for clipboard".to_owned());
            }

            std::ptr::copy_nonoverlapping(wide.as_ptr(), ptr, wide.len());
            let _ = GlobalUnlock(hmem);

            if SetClipboardData(CF_UNICODETEXT, hmem).is_null() {
                let _ = GlobalFree(hmem);
                let _ = CloseClipboard();
                return Err("SetClipboardData failed".to_owned());
            }

            let _ = CloseClipboard();
            Ok(())
        }
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = text;
        Err("Clipboard copy is only supported on Windows".to_owned())
    }
}

/// Reads UTF-8 text from the Windows clipboard via `CF_UNICODETEXT` (zero extra crates).
pub fn read_from_clipboard() -> Option<String> {
    #[cfg(target_os = "windows")]
    {
        use std::ffi::c_void;

        const CF_UNICODETEXT: u32 = 13;

        #[link(name = "user32")]
        unsafe extern "system" {
            fn OpenClipboard(hwnd_new_owner: isize) -> i32;
            fn GetClipboardData(u_format: u32) -> *mut c_void;
            fn CloseClipboard() -> i32;
        }

        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GlobalLock(h_mem: *mut c_void) -> *mut c_void;
            fn GlobalUnlock(h_mem: *mut c_void) -> i32;
        }

        // SAFETY: Standard Win32 clipboard read; locks global memory handle until UTF-16 is copied.
        unsafe {
            if OpenClipboard(0) == 0 {
                return None;
            }
            let hmem = GetClipboardData(CF_UNICODETEXT);
            let result = if !hmem.is_null() {
                let ptr = GlobalLock(hmem).cast::<u16>();
                if !ptr.is_null() {
                    let mut len = 0usize;
                    while *ptr.add(len) != 0 && len < 4096 {
                        len += 1;
                    }
                    let slice = std::slice::from_raw_parts(ptr, len);
                    let text = String::from_utf16_lossy(slice);
                    let _ = GlobalUnlock(hmem);
                    Some(text)
                } else {
                    None
                }
            } else {
                None
            };
            let _ = CloseClipboard();
            result
        }
    }

    #[cfg(not(target_os = "windows"))]
    {
        None
    }
}

/// Loads persisted clipboard history from `%APPDATA%\cuty\clipboard.txt`.
pub fn load_clipboard_history() -> ClipboardHistory {
    let Some(path) = clipboard_history_path() else {
        return ClipboardHistory::default();
    };
    fs::read_to_string(path)
        .map(|content| ClipboardHistory::from_storage(&content))
        .unwrap_or_default()
}

/// Saves clipboard history to `%APPDATA%\cuty\clipboard.txt`.
pub fn save_clipboard_history(history: &ClipboardHistory) {
    let Some(path) = clipboard_history_path() else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let _ = fs::write(path, history.to_storage());
}

fn clipboard_history_path() -> Option<PathBuf> {
    std::env::var("APPDATA")
        .ok()
        .map(|dir| PathBuf::from(dir).join("cuty").join("clipboard.txt"))
}

/// Loads persisted usage stats from `%APPDATA%\cuty\usage.tsv`.
pub fn load_usage_stats() -> UsageStats {
    let Some(path) = usage_stats_path() else {
        return UsageStats::default();
    };
    fs::read_to_string(path)
        .map(|content| UsageStats::from_tsv(&content))
        .unwrap_or_default()
}

/// Saves usage stats to `%APPDATA%\cuty\usage.tsv`, creating the directory if needed.
pub fn save_usage_stats(stats: &UsageStats) {
    let Some(path) = usage_stats_path() else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let _ = fs::write(path, stats.to_tsv());
}

fn usage_stats_path() -> Option<PathBuf> {
    std::env::var("APPDATA")
        .ok()
        .map(|dir| PathBuf::from(dir).join("cuty").join("usage.tsv"))
}

fn collect_shortcuts(
    dir: &Path,
    depth: usize,
    seen: &mut HashSet<String>,
    out: &mut Vec<LauncherItem>,
) {
    if depth > MAX_SCAN_DEPTH {
        return;
    }

    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };

    for entry in entries.flatten() {
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_symlink() {
            continue;
        }

        let path = entry.path();
        if file_type.is_dir() {
            if !is_noisy_directory(&path) {
                collect_shortcuts(&path, depth + 1, seen, out);
            }
            continue;
        }

        let is_lnk = path
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("lnk"));

        if !is_lnk {
            continue;
        }

        let Some(title) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };

        if is_noisy_shortcut(title) {
            continue;
        }

        let key = title.to_lowercase();
        if !seen.insert(key) {
            continue;
        }

        let id = path.to_string_lossy().into_owned();
        out.push(LauncherItem {
            action: ItemAction::Launch(id.clone()),
            id,
            title: title.to_owned(),
            subtitle: "Application".to_owned(),
        });
    }
}

fn is_noisy_directory(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
        return false;
    };
    let lower = name.to_lowercase();

    const IGNORED_DIRS: &[&str] = &[
        "administrative tools",
        "windows administrative tools",
        "accessibility",
        "ease of access",
        "maintenance",
        "windows kits",
        "windows powershell",
        "visual studio tools",
        "startup",
        "sdk",
    ];

    IGNORED_DIRS.iter().any(|ignored| lower.contains(ignored))
}

fn is_noisy_shortcut(title: &str) -> bool {
    let lower = title.to_lowercase();

    const IGNORED_KEYWORDS: &[&str] = &[
        "uninstall",
        "desinstalar",
        "(x86)",
        "module docs",
        "powershell ise",
        "administrative tools",
        "application verifier",
        "character map",
        "developer command prompt",
        "developer powershell",
        "x64 native tools",
        "x86 native tools",
        "x64_x86 cross tools",
        "x86_x64 cross tools",
        "documentation",
        "release notes",
        "readme",
        "manual",
        "help",
        "repair",
        "modify",
        "website",
        "web site",
        "license",
        "narrator",
        "magnifier",
        "on-screen keyboard",
        "steps recorder",
        "speech recognition",
        "live captions",
        "voice access",
        "windows fax",
        "windows media player legacy",
        "quick assist",
        "recovery drive",
        "odbc data sources",
        "iscsi initiator",
        "component services",
        "computer management",
        "defragment",
        "disk cleanup",
        "event viewer",
        "performance monitor",
        "print management",
        "registry editor",
        "resource monitor",
        "services",
        "system configuration",
        "system information",
        "windows defender firewall",
        "windows memory diagnostic",
        "windows tools",
        "debuggable",
        "diagnostic",
        "check for updates",
    ];

    IGNORED_KEYWORDS.iter().any(|kw| lower.contains(kw))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn launcher_rejects_empty_and_nul_targets() {
        assert!(launch_target("   ").is_err());
        assert!(launch_target("app\0.exe").is_err());
    }

    #[test]
    fn parses_custom_and_fallback_hotkeys() {
        assert_eq!(parse_hotkey("Alt+Space"), (0x4001, 0x20));
        assert_eq!(parse_hotkey("Ctrl+Space"), (0x4002, 0x20));
        assert_eq!(parse_hotkey("Ctrl+Alt+K"), (0x4003, b'K' as u32));
        assert_eq!(parse_hotkey("invalid"), (0x4001, 0x20));
    }

    #[cfg(all(target_os = "windows", target_pointer_width = "64"))]
    #[test]
    fn win64_abi_struct_sizes_match() {
        assert_eq!(std::mem::size_of::<ShellExecuteInfoW>(), 112);
        assert_eq!(std::mem::size_of::<NotifyIconDataW>(), 976);
    }

    #[test]
    fn filters_out_windows_internal_noise() {
        assert!(is_noisy_shortcut("Application Verifier (X64)"));
        assert!(is_noisy_shortcut("Administrative Tools"));
        assert!(is_noisy_shortcut("Character Map"));
        assert!(is_noisy_shortcut("Uninstall Node.js"));
        assert!(is_noisy_directory(Path::new(
            "C:\\Start Menu\\Programs\\Windows Kits"
        )));
    }

    #[test]
    fn keeps_primary_user_applications() {
        assert!(!is_noisy_shortcut("Brave"));
        assert!(!is_noisy_shortcut("Visual Studio Code"));
        assert!(!is_noisy_shortcut("Command Prompt"));
        assert!(!is_noisy_shortcut("Windows Terminal"));
        assert!(!is_noisy_shortcut("Steam"));
    }
}
