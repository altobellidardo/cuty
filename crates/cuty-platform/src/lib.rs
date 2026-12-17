pub mod apps;
pub mod clipboard;
pub mod folder_dialog;
pub mod http;
pub mod icons;
pub mod instant;
pub mod picker;
pub mod qr;
pub mod rates;
pub mod storage;
pub mod sysmon;
pub mod system;
pub mod translate;
pub mod tray;
pub mod window;

pub use apps::{
    discover_apps, launch_target, launch_target_as_admin, open_file_location, open_in_terminal,
    resolve_target_path,
};
pub use clipboard::{
    ClipboardCapture, capture_screen_to_clipboard, copy_image_to_clipboard, copy_to_clipboard,
    read_clipboard_content, read_from_clipboard,
};
pub use folder_dialog::pick_folder_blocking;
pub use icons::load_or_fetch_favicons;
pub use picker::pick_screen_color_blocking;
pub use storage::{
    clipboard_image_path, config_path, delete_clipboard_images, delete_note_file,
    load_clipboard_history, load_notes, load_or_create_config, load_usage_stats, new_note_id,
    notes_dir, now_epoch_secs, save_clipboard_history, save_clipboard_image, save_config,
    save_note, save_usage_stats, sync_launch_at_login,
};
pub use system::{
    AudioMuteState, BluetoothState, get_audio_mute_state, get_bluetooth_state, play_timer_alert,
    set_audio_mute, set_bluetooth_state, stop_timer_alert, toggle_mute,
};
pub use tray::{
    BackgroundEvent, cleanup_tray, parse_hotkey, start_background_controller, update_global_hotkey,
};
pub use window::{
    cleanup_backdrop, configure_launcher_window, hide_window, resize_and_center_window,
    set_window_cloaked, show_window, sync_backdrop, trim_process_memory,
};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::apps::{ShellExecuteInfoW, is_noisy_directory, is_noisy_shortcut};
    use crate::tray::NotifyIconDataW;
    use std::path::Path;

    #[test]
    fn launcher_rejects_empty_and_nul_targets() {
        assert!(launch_target("   ").is_err());
        assert!(launch_target("app\0.exe").is_err());
        assert!(launch_target_as_admin("ms-settings:").is_err());
        assert!(launch_target_as_admin("https://google.com").is_err());
    }

    #[test]
    fn resolves_builtin_and_rejects_uri_paths() {
        assert!(resolve_target_path("ms-settings:").is_none());
        assert!(resolve_target_path("https://example.com").is_none());
        assert!(resolve_target_path("   ").is_none());
        assert!(open_file_location("ms-settings:").is_err());
        #[cfg(target_os = "windows")]
        {
            let notepad = resolve_target_path("notepad");
            assert!(notepad.is_some());
            assert!(notepad.unwrap().ends_with("notepad.exe"));
        }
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
