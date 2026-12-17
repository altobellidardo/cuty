use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use cuty_core::clipboard::ClipboardHistory;
use cuty_core::{Config, Note, UsageStats};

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

/// Returns `%APPDATA%\cuty\clipboard_images\`.
pub fn clipboard_images_dir() -> Option<PathBuf> {
    std::env::var("APPDATA")
        .ok()
        .map(|dir| PathBuf::from(dir).join("cuty").join("clipboard_images"))
}

/// Resolves a safe single-segment clipboard image filename inside `%APPDATA%\cuty\clipboard_images\`.
pub fn clipboard_image_path(file_name: &str) -> Option<PathBuf> {
    if file_name.is_empty()
        || file_name.contains('/')
        || file_name.contains('\\')
        || file_name.contains("..")
    {
        return None;
    }
    clipboard_images_dir().map(|dir| dir.join(file_name))
}

/// Saves RGBA pixels as an uncompressed PNG in `%APPDATA%\cuty\clipboard_images\` and returns
/// `(file_name, byte_len)` on success.
pub fn save_clipboard_image(
    hash: u64,
    width: u32,
    height: u32,
    rgba: &[u8],
) -> Option<(String, u64)> {
    let dir = clipboard_images_dir()?;
    let _ = fs::create_dir_all(&dir);
    let file_name = format!("clip_{hash:016x}.png");
    let path = dir.join(&file_name);
    if !path.exists() {
        crate::icons::write_uncompressed_rgba_png(&path, width, height, rgba).ok()?;
    }
    let byte_len = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
    Some((file_name, byte_len))
}

/// Deletes cached clipboard image PNG files by filename.
pub fn delete_clipboard_images(file_names: &[String]) {
    for name in file_names {
        if let Some(path) = clipboard_image_path(name) {
            let _ = fs::remove_file(path);
        }
    }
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

/// Returns `%APPDATA%\cuty\notes`.
pub fn notes_dir() -> Option<PathBuf> {
    std::env::var("APPDATA")
        .ok()
        .map(|dir| PathBuf::from(dir).join("cuty").join("notes"))
}

/// Generates a unique timestamp-based note identifier (`note-<epoch_millis>`).
pub fn new_note_id() -> String {
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    format!("note-{millis}")
}

/// Returns the current Unix epoch time in seconds.
pub fn now_epoch_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Loads all `.md` notes from `%APPDATA%\cuty\notes\`, sorted pinned-first then newest-first.
pub fn load_notes() -> Vec<Note> {
    let Some(dir) = notes_dir() else {
        return Vec::new();
    };
    load_notes_from_dir(&dir)
}

/// Persists a single note to `%APPDATA%\cuty\notes\<id>.md`.
pub fn save_note(note: &Note) {
    let Some(dir) = notes_dir() else {
        return;
    };
    save_note_in_dir(&dir, note);
}

/// Deletes `%APPDATA%\cuty\notes\<id>.md` if `id` is a valid note filename stem.
pub fn delete_note_file(id: &str) {
    let Some(dir) = notes_dir() else {
        return;
    };
    delete_note_in_dir(&dir, id);
}

fn is_safe_note_id(id: &str) -> bool {
    !id.is_empty()
        && !id.contains('/')
        && !id.contains('\\')
        && !id.contains("..")
        && !id.contains('\0')
}

fn load_notes_from_dir(dir: &Path) -> Vec<Note> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut notes = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("md"))
        {
            continue;
        }
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        if !is_safe_note_id(stem) {
            continue;
        }
        let Ok(content) = fs::read_to_string(&path) else {
            continue;
        };
        let updated_at = entry
            .metadata()
            .ok()
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0);
        notes.push(Note::from_markdown(stem.to_owned(), &content, updated_at));
    }
    sort_notes(&mut notes);
    notes
}

fn save_note_in_dir(dir: &Path, note: &Note) {
    if !is_safe_note_id(&note.id) {
        return;
    }
    let _ = fs::create_dir_all(dir);
    let path = dir.join(format!("{}.md", note.id));
    let _ = fs::write(path, note.to_markdown());
}

fn delete_note_in_dir(dir: &Path, id: &str) {
    if !is_safe_note_id(id) {
        return;
    }
    let path = dir.join(format!("{id}.md"));
    let _ = fs::remove_file(path);
}

fn sort_notes(notes: &mut [Note]) {
    notes.sort_unstable_by(|a, b| {
        b.pinned
            .cmp(&a.pinned)
            .then_with(|| b.updated_at.cmp(&a.updated_at))
            .then_with(|| b.id.cmp(&a.id))
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saves_loads_and_deletes_markdown_notes_safely() {
        let dir = std::env::temp_dir().join(format!("cuty_notes_test_{}", new_note_id()));
        let _ = fs::remove_dir_all(&dir);

        let n1 = Note {
            id: "note-a".into(),
            title: String::new(),
            body: "Plain note body".into(),
            pinned: false,
            updated_at: 100,
        };
        let n2 = Note {
            id: "note-b".into(),
            title: "Pinned".into(),
            body: "Important".into(),
            pinned: true,
            updated_at: 50,
        };
        save_note_in_dir(&dir, &n1);
        save_note_in_dir(&dir, &n2);

        let loaded = load_notes_from_dir(&dir);
        assert_eq!(loaded.len(), 2);
        assert_eq!(loaded[0].id, "note-b");
        assert!(loaded[0].pinned);
        assert_eq!(loaded[1].id, "note-a");
        assert_eq!(loaded[1].body, "Plain note body");

        assert!(!is_safe_note_id("../evil"));
        assert!(!is_safe_note_id("a\\b"));

        delete_note_in_dir(&dir, "note-a");
        assert_eq!(load_notes_from_dir(&dir).len(), 1);
        let _ = fs::remove_dir_all(&dir);
    }
}
