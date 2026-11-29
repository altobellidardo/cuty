use std::fs;
use std::path::PathBuf;

use cuty_core::clipboard::ClipboardHistory;
use cuty_core::{Config, UsageStats};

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
