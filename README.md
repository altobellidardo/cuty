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
| **App Launcher** | Fuzzy search with matched-character highlighting, frecency ranking, real cached `.ico` icons, and instant launch via Win32 STA `ShellExecuteExW`. |
| **Calculator & Currency** | Safe inline math parser (`+ - * / % ^`, parentheses, `pi`, `tau`, `e`) + live Argentina USD rates (**Oficial**, **Blue**, **Cripto** with Venta/Compra via `dolarapi.com` and 15-min local cache). |
| **Clipboard History** | Event-driven Win32 `AddClipboardFormatListener` (0% idle CPU) with zero-clone searchable history persisted in `%APPDATA%\cuty\clipboard.txt`. |
| **System Resource Monitor** | Live CPU/RAM usage and top 12 memory processes via native Win32 APIs (`GetSystemTimes`, `GlobalMemoryStatusEx`, Toolhelp32) with `Del` to terminate processes. |
| **Color Picker & Converter** | Floating live Win32 color preview pill (`swatch + #HEX`) following the cursor + inline & dedicated `HEX ↔ RGB ↔ HSL` conversion. |
| **Screen QR & Screenshot** | Local virtual-screen capture (`BitBlt`) for offline QR decoding (`rqrr`, multi-QR with screen-region tags) and instant **Screenshot to Clipboard** (`shot` → `CF_BITMAP`). |
| **System & Web Tools** | Inline **Toggle Bluetooth** with live `● ON` / `○ OFF` badge (WinRT Radio API), **Toggle Mute**, direct Google web search (`g <query>` or fallback with Google `G` logo), and **101 Emojis & Symbols** (Greek letters, logic/programming operators, emojis). |
| **In-App Settings** | Keyboard-navigable (`↑`/`↓`, `←`/`→`) live switching for **Themes** (`Obsidian`, `Midnight`, `Nord`, `Rose`), **Window Size** (`Compact`, `Standard`, `Large`), **Global Hotkey**, **Dim Background** (`Off`, `Subtle`, `Strong`), **Glass Opacity** slider (`40%–100%`), and **Launch at startup** (`--background`). |

## Keyboard Shortcuts

| Context | Key | Action |
|---------|-----|--------|
| **Global** | `Alt+Space` *(configurable)* | Toggle Cuty |
| **Launcher** | `↑` / `↓` | Navigate results |
| **Launcher** | `Enter` | Launch app / execute command / copy result |
| **Launcher** | `Esc` | Hide window (trims idle working set) |
| **Launcher** | `Ctrl+Q` | Quit Cuty and remove tray icon |
| **Settings** | `↑` / `↓` and `←` / `→` | Navigate sections and adjust theme, size, hotkey, backdrop, or opacity live |
| **Sub-views** | `Esc` / `Backspace` | Return to main search *(in Clipboard, `Backspace` goes back when filter is empty)* |
| **Clipboard / Sysmon** | `Del` | Remove clipboard entry / terminate selected process |

## Architecture

Cuty follows Hexagonal Architecture (Ports & Adapters) across three modular workspace crates:

| Crate | Responsibility |
|-------|----------------|
| [`crates/cuty-core`](crates/cuty-core) | Pure domain logic (`config.rs`, `search.rs`, `calc.rs`, `color.rs`, `currency.rs`, `clipboard.rs`, `symbols.rs`, `input.rs`). Fully unit-tested with zero OS dependencies. |
| [`crates/cuty-platform`](crates/cuty-platform) | Windows OS adapters (`apps.rs`, `window.rs`, `tray.rs`, `storage.rs`, `clipboard.rs`, `picker.rs`, `system.rs`, `icons.rs`, `qr.rs`, `rates.rs`, `sysmon.rs`) covering Win32 FFI, layered backdrop, working-set trimming, and `winhttp.dll`. |
| [`crates/cuty-ui`](crates/cuty-ui) | Modular GPUI interface: floating capsule + translucent glass sheets (`theme.rs`, `components.rs`, and `views/{launcher,clipboard,sysmon,color,qr,settings}.rs`). |

## Engineering Highlights

| Goal | Implementation & Measured Result |
|------|----------------------------------|
| **~2 MB Idle RAM / ~5 MB Active** | On `hide()`, Cuty drops transient buffers (`Vec::new()`), cancels all async tasks, compacts the process heap (`HeapCompact`), and trims unused working-set pages (`SetProcessWorkingSetSizeEx`) — dropping idle RAM from ~25 MB to **~2 MB** with instant reopen. |
| **0% Idle CPU** | Zero polling loops: global hotkeys (`RegisterHotKey`), system tray (`Shell_NotifyIconW`), and clipboard history (`AddClipboardFormatListener`) run on a single Win32 message loop (`GetMessageW`), while cursor blink and System Monitor timers only exist while their views are visible. |
| **Native Windows Polish (No Electron)** | Frameless translucent GPUI Direct3D11 window with Win32 DWM attributes (`DWMNCRP_DISABLED`, `DWMWCP_DONOTROUND`, `DWMWA_COLOR_NONE`), optional click-through dimmed Win32 backdrop (`WS_EX_LAYERED`), hidden from Taskbar/`Alt+Tab`, and STA COM `ShellExecuteExW` + `AllowSetForegroundWindow`. |
| **Zero-Dependency Local Utilities** | Offline QR decoding (`BitBlt` + `rqrr`), direct `CF_BITMAP` screenshots, native Win32/GDI floating eyedropper preview pill, WinRT Bluetooth radio state/toggle, and `winhttp.dll` currency fetching — keeping the release binary under **~7 MB** (`opt-level = "s"`, thin LTO, stripped). |

## Configuration

Settings are automatically persisted to `%APPDATA%\cuty\config.toml`:

```toml
hotkey = "Alt+Space"
launch_at_login = false
theme = "obsidian"
size = "standard"
backdrop = "subtle"
opacity = 80
```

Runtime data is stored alongside it in `%APPDATA%\cuty\` (`clipboard.txt`, `usage.tsv`, `rates_cache.json`, `icons/`).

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
