use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use cuty_core::{ItemAction, LauncherItem};

const MAX_SCAN_DEPTH: usize = 4;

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
pub(crate) struct ShellExecuteInfoW {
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

pub(crate) fn is_noisy_directory(path: &Path) -> bool {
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

pub(crate) fn is_noisy_shortcut(title: &str) -> bool {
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

