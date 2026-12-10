# Cuty

A Windows-first, ultra-low-resource desktop launcher built 100% in Rust with [`gpui`](https://www.gpui.rs/) and Hexagonal Architecture.

Cuty stays resident in the Windows system tray. Resource use depends on the machine and visibility state; see the latest recorded run below or use the benchmark script to measure your own system.

![Cuty live demo](assets/cuty-demo.gif)

## Quick Start

### Prerequisites

- Windows 10/11 (x64)
- Rust toolchain (`stable-x86_64-pc-windows-msvc`) with Visual Studio C++ Build Tools

### Build & Install

```powershell
# 1. Build optimized release binary
cargo build --release -p cuty-ui

# 2. Install to a fixed local folder
New-Item -ItemType Directory -Force "$env:LOCALAPPDATA\cuty" | Out-Null
Copy-Item .\target\release\cuty.exe "$env:LOCALAPPDATA\cuty\cuty.exe" -Force

# 3. Launch Cuty silently in the system tray
Start-Process "$env:LOCALAPPDATA\cuty\cuty.exe" -ArgumentList "--background"
```

Press `Alt+Space` to toggle Cuty. Type `settings` to pick your theme, window size, global hotkey, dimmed backdrop, glass opacity (`40%–100%`), or enable **Launch at Windows startup**.

## Features

Everything is accessible directly from the floating capsule search bar — no `/` command prefixes required.

| Category | Capabilities |
|----------|--------------|
| **App Launcher** | Fuzzy search with matched-character highlighting, frecency ranking, real cached `.ico` icons, instant launch via Win32 STA `ShellExecuteExW`, and `Tab` context actions (`Run as Administrator`, `Open File Location`, `Copy Path`). |
| **Custom Quicklinks** | Create, edit, and delete **Folder** & **Web Link** shortcuts from inside Cuty (`Create Quicklink` / `Manage Quicklinks`) with invisible comma-separated aliases, native Windows folder picker (`Ctrl+O`), background-cached PNG favicons, **`{query}` dynamic search** (one-line `yt lofi` or inline `[YouTube]` argument mode), and `Tab` actions (`Open`, `Open in Terminal`, `Edit`, `Copy Path/URL`, `Delete`). |
| **Simple Markdown Notes** | Split-view keyboard-first scratchpad (`Notes` / `notas`) with optional title, soft-wrapped multiline editor, auto-save to `%APPDATA%\cuty\notes\*.md`, instant zero-friction quick capture (`note <text>` / `nota <text>`), Pin (`Ctrl+P`), Copy (`Ctrl+Shift+C`), and inline delete (`Ctrl+D`). |
| **Timer & Stopwatch** | Inline quick countdowns (`timer 5m coffee` / `temporizador`) with Windows alarm chime + dedicated **Timer** and **Stopwatch** views with laps and live footer badge. |
| **Calculator & Currency** | Safe inline math parser (`+ - * / % ^`, parentheses, `pi`, `tau`, `e`) + live Argentina USD rates (**Oficial**, **Blue**, **Cripto** with Venta/Compra via `dolarapi.com` and 15-min local cache). |
| **Clipboard History** | Event-driven Win32 `AddClipboardFormatListener` (0% idle CPU) with searchable text history, mouse-wheel and keyboard navigation, selected-item preview, and persistence in `%APPDATA%\cuty\clipboard.txt`. |
| **System Resource Monitor** | Live CPU/RAM usage and top 12 memory processes via native Win32 APIs (`GetSystemTimes`, `GlobalMemoryStatusEx`, Toolhelp32) with `Del` to terminate processes. |
| **Color Picker & Converter** | Floating live Win32 color preview pill (`swatch + #HEX`) following the cursor + inline & dedicated `HEX ↔ RGB ↔ HSL` conversion. |
| **Screen QR & Screenshot** | Local virtual-screen capture (`BitBlt`) for offline QR decoding (`rqrr`, multi-QR with screen-region tags) and instant **Screenshot to Clipboard** (`shot` → `CF_BITMAP`). |
| **System & Web Tools** | Inline **Toggle Bluetooth** (`● ON` / `○ OFF` via WinRT Radio API), live **Toggle Mute / Unmute** (`● 72%` / `● MUTED` via Windows Core Audio `IAudioEndpointVolume`), direct Google web search (`g <query>` or fallback with Google `G` logo), and **101 Emojis & Symbols** (Greek letters, logic/programming operators, emojis). |
| **In-App Settings & Vector Icons** | Keyboard-navigable (`↑`/`↓`, `←`/`→`) live switching for **Themes** (`Obsidian`, `Midnight`, `Nord`, `Rose`), **Window Size** (`Compact`, `Standard`, `Large`), **Global Hotkey**, **Dim Background** (`Off`, `Subtle`, `Strong`), **Glass Opacity** slider (`40%–100%`), **Launch at startup** (`--background`), and **20 embedded Lucide-style monochrome SVG icons** tinted to the active theme. |

## Keyboard Shortcuts

| Context | Key | Action |
|---------|-----|--------|
| **Global** | `Alt+Space` *(configurable)* | Toggle Cuty |
| **Launcher** | `↑` / `↓` | Navigate results |
| **Launcher** | `Enter` | Launch app / execute command / enter `{query}` argument mode / copy result |
| **Launcher** | `Tab` / `Ctrl+Enter` | Open contextual actions menu (apps, folders & web quicklinks) |
| **Launcher** | `Esc` | Exit `{query}` mode or hide window (trims idle working set) |
| **Launcher** | `Ctrl+Q` | Quit Cuty and remove tray icon |
| **Notes** | `Ctrl+N`, `Tab`, `Ctrl+P`, `Ctrl+⇧C`, `Ctrl+D` | New note, switch panes (List/Title/Body), Pin, Copy, Delete |
| **Quicklinks** | `Ctrl+N`, `Tab`/`Ctrl+E`, `Ctrl+D`, `Ctrl+O` | New quicklink, Edit, Delete, Browse native folder picker |
| **Settings** | `↑` / `↓` and `←` / `→` | Navigate sections and adjust theme, size, hotkey, backdrop, or opacity live |
| **Sub-views** | `Esc` | Cancel confirmation → clear filter / unfocus editor → return to main search |
| **Clipboard / Sysmon** | `Del` | Remove clipboard entry / terminate selected process |
| **Clipboard** | Mouse wheel | Navigate history |
| **Clipboard** | `Esc` | Cancel “Clear all” confirmation / return to search |

## Architecture

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/architecture-dark.png">
  <img src="assets/architecture.png" alt="Cuty Hexagonal Architecture: User triggers cuty-ui (GPUI D3D11) via Alt+Space, which queries cuty-core (search, notes, calc) and dispatches actions through cuty-platform (Win32/COM FFI) to Windows 11 OS, Local Storage (config.toml, notes & cache), and async Web APIs over winhttp" width="100%">
</picture>

Cuty follows Hexagonal Architecture (Ports & Adapters) across three modular workspace crates:

| Crate | Responsibility |
|-------|----------------|
| [`crates/cuty-core`](crates/cuty-core) | Pure domain logic (`config.rs`, `search.rs`, `quicklinks.rs`, `notes.rs`, `timer.rs`, `calc.rs`, `color.rs`, `currency.rs`, `clipboard.rs`, `symbols.rs`, `input.rs`). Fully unit-tested with zero OS dependencies. |
| [`crates/cuty-platform`](crates/cuty-platform) | Windows OS adapters (`apps.rs`, `folder_dialog.rs`, `window.rs`, `tray.rs`, `storage.rs`, `clipboard.rs`, `picker.rs`, `system.rs`, `icons.rs`, `qr.rs`, `rates.rs`, `sysmon.rs`) covering Win32/COM FFI (`IFileOpenDialog`, `IAudioEndpointVolume`), layered backdrop, working-set trimming, and `winhttp.dll`. |
| [`crates/cuty-ui`](crates/cuty-ui) | Modular GPUI interface: floating capsule + translucent glass sheets (`theme.rs`, `icons.rs`, `components.rs`, and `views/{launcher,quicklinks,notes,timer,clipboard,sysmon,color,qr,settings}.rs`). |

## Performance Benchmarks

The table records one 60-second run per phase on the release binary on 2026-12-10 (60 samples per phase). The phases used separate Cuty processes, so treat the comparison as indicative rather than paired. These are host-specific observations, not performance guarantees. Working set is resident memory; private bytes are committed private memory. The script reports memory in MiB. Older Task Manager readings of 4.9 MB idle and 24.8 MB visible used private working set, so they are not directly comparable to these columns.

| Metric | Cuty (`cuty.exe`) | Notes |
|---|---|---|
| **Release Binary Size** | **6.73 MiB** | Single self-contained `.exe` (`opt-level = "s"`, `lto = "fat"`, `codegen-units = 1`, stripped) |
| **Background-idle working set** | **6.17 MiB median / 6.30 MiB p95** | 60-second capture after a 30-second startup warm-up |
| **Visible working set** | **27.64 MiB median / 27.66 MiB p95** | 60-second capture with the launcher visible and focused |
| **Background-idle private bytes** | **35.95 MiB median / 35.95 MiB p95** | Committed private memory |
| **Visible private bytes** | **37.39 MiB median / 37.59 MiB p95** | Committed private memory |
| **Background-idle CPU** | **0.039% average / 0.194% p95** | Normalized to all logical processors |
| **Visible CPU** | **0.729% average / 1.54% p95** | Normalized to all logical processors |
| **Unit Test Suite (`cuty-core` + `cuty-platform` + `cuty-ui`)** | **58 tests in < 0.06s** | Pure Rust fuzzy search, `{query}` quicklinks, Markdown notes, calculator, currency, clipboard & Win32 ABI checks |

### Reproduce resource measurements

Build the release executable and start exactly one Cuty process. Keep the app in the named state for each run; the script records working set, private bytes, and CPU normalized to all logical processors.

```powershell
cargo build --release -p cuty-ui
# Close any running Cuty instance first, so the script sees exactly one process.
Start-Process -FilePath .\target\release\cuty.exe -ArgumentList '--background'
$run = Get-Date -Format 'yyyyMMdd-HHmmss'
.\scripts\benchmark.ps1 -Phase background-idle -StartDelaySeconds 30 -DurationSeconds 60 -CsvPath ".\target\bench-idle-$run.csv"
# During this 15-second delay, press Alt+Space to show Cuty; leave it visible and focused:
.\scripts\benchmark.ps1 -Phase visible -StartDelaySeconds 15 -DurationSeconds 60 -CsvPath ".\target\bench-visible-$run.csv"
# After sampling, press Alt+Space again to hide Cuty and return to the PowerShell output.
```

Close any other Cuty instances before starting; the script requires exactly one process. Wait through the idle warm-up so startup is excluded. During the visible capture, keep Cuty focused: it hides itself when another window becomes active. Run both phases on the same machine and build, and compare the medians and p95 values in the summary output; the CSV files contain raw samples. The script does not inspect window visibility, and hotkey-to-visible latency is not measured automatically.

## Engineering Highlights

| Goal | Implementation & Measured Result |
|------|----------------------------------|
| **Low idle memory** | On `hide()`, Cuty drops transient buffers (`Vec::new()`), cancels view-specific async tasks, compacts the process heap (`HeapCompact`), and trims unused working-set pages (`SetProcessWorkingSetSizeEx`). The latest run measured **6.17 MiB working set** and **35.95 MiB private bytes** in the background-idle phase. |
| **Low Idle CPU** | The latest background-idle capture averaged **0.039% CPU**. There are no polling loops: global hotkeys (`RegisterHotKey`), system tray (`Shell_NotifyIconW`), and clipboard history (`AddClipboardFormatListener`) run on a single Win32 message loop (`GetMessageW`), while cursor blink, clock, and System Monitor timers only exist while their views are visible. |
| **Native Windows Polish (No Electron)** | Frameless translucent GPUI Direct3D11 window with Win32 DWM attributes (`DWMNCRP_DISABLED`, `DWMWCP_DONOTROUND`, `DWMWA_COLOR_NONE`), optional click-through dimmed Win32 backdrop (`WS_EX_LAYERED`), hidden from Taskbar/`Alt+Tab`, embedded monochrome SVG `AssetSource`, and STA COM `ShellExecuteExW` + `AllowSetForegroundWindow`. |
| **Zero-Dependency Local Utilities** | Offline QR decoding (`BitBlt` + `rqrr`), direct `CF_BITMAP` screenshots, native Win32/GDI floating eyedropper preview pill, native `IFileOpenDialog` folder picker, Core Audio `IAudioEndpointVolume` live mute/volume, WinRT Bluetooth radio state/toggle, and `winhttp.dll` currency & favicon fetching — keeping the release binary under **~7 MB** (`opt-level = "s"`, thin LTO, stripped). |

## Configuration

Settings and quicklinks are automatically persisted to `%APPDATA%\cuty\config.toml`:

```toml
hotkey = "Alt+Space"
launch_at_login = false
theme = "obsidian"
size = "standard"
backdrop = "subtle"
opacity = 80

[[quicklinks]]
id = "ql:1"
kind = "folder"
name = "Projects"
target = 'C:\Users\Dardo\Documents\projects'
aliases = ["proj", "code"]

[[quicklinks]]
id = "ql:2"
kind = "link"
name = "YouTube"
target = 'https://www.youtube.com/results?search_query={query}'
aliases = ["yt"]
```

Runtime data is stored alongside it in `%APPDATA%\cuty\` (`notes/*.md`, `clipboard.txt`, `usage.tsv`, `rates.tsv`, `icons/`).

## Development & Verification

```powershell
# Run core and platform unit tests
cargo test -p cuty-core -p cuty-platform

# Fast workspace typecheck
cargo check --workspace

# Run in dev mode
cargo run -p cuty-ui
```

## Roadmap

See [ROADMAP.md](ROADMAP.md) for completed milestones and upcoming ideas (Ask Gemini, Plugin System, and MCP Server).

## License

MIT
