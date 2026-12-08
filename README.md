# Cuty

A Windows-first, ultra-low-resource desktop launcher built 100% in Rust with [`gpui`](https://www.gpui.rs/) and Hexagonal Architecture.

Cuty stays resident in the Windows system tray at **~2 MB RAM idle (~5 MB active)** and **0% idle CPU**, opening instantaneously with a global hotkey (`Alt+Space`).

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
| **Clipboard History** | Event-driven Win32 `AddClipboardFormatListener` (0% idle CPU) with zero-clone searchable history persisted in `%APPDATA%\cuty\clipboard.txt`. |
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

Measured on Windows 11 (x64) with the optimized release build (`cargo build --release -p cuty-ui`, `WorkingSetPrivate` / Task Manager Memory column):

| Metric | Cuty (`cuty.exe`) | Notes |
|---|---|---|
| **Release Binary Size** | **6.67 MB** | Single self-contained `.exe` (`opt-level = "s"`, `lto = "fat"`, `codegen-units = 1`, stripped) |
| **Idle RAM (`--background`)** | **4.9 MB** | Private Working Set (Task Manager) after async startup trim (`HeapCompact` + `SetProcessWorkingSetSizeEx`) |
| **Active RAM (visible)** | **24.8 MB** | Full Direct3D11 GPUI floating glass window with cached icons & favicons |
| **Idle CPU** | **0.0%** | Steady-state idle; event-driven Win32 message loop, zero polling |
| **Unit Test Suite (`cuty-core` + `cuty-platform`)** | **55 tests in < 0.05s** | Pure Rust fuzzy search, `{query}` quicklinks, Markdown notes, calculator, currency & Win32 ABI checks |

## Engineering Highlights

| Goal | Implementation & Measured Result |
|------|----------------------------------|
| **~2 MB Idle RAM / ~5 MB Active** | On `hide()`, Cuty drops transient buffers (`Vec::new()`), cancels all async tasks, compacts the process heap (`HeapCompact`), and trims unused working-set pages (`SetProcessWorkingSetSizeEx`) — dropping idle RAM from ~25 MB to **~2 MB** with instant reopen. |
| **0% Idle CPU** | Zero polling loops: global hotkeys (`RegisterHotKey`), system tray (`Shell_NotifyIconW`), and clipboard history (`AddClipboardFormatListener`) run on a single Win32 message loop (`GetMessageW`), while cursor blink, clock, and System Monitor timers only exist while their views are visible. |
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
