# Cuty

A Windows-first, ultra-low-resource desktop launcher built 100% in Rust with [`gpui`](https://www.gpui.rs/) and Hexagonal Architecture.

Cuty stays resident in the Windows system tray at **~2 MB RAM idle (~5 MB active)** and **0% idle CPU**, opening instantaneously with a global hotkey (`Alt+Space`).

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

# 3. Launch Cuty
Start-Process "$env:LOCALAPPDATA\cuty\cuty.exe"
```

Press `Alt+Space` to toggle Cuty. Type `settings` to pick your theme, window size, global hotkey, or enable **Launch at Windows startup**.

## Features

Everything is accessible directly from the unified search bar — no `/` command prefixes required.

| Category | Capabilities |
|----------|--------------|
| **App Launcher** | Fuzzy search with matched-character highlighting, frecency ranking, real cached `.ico` icons, and instant launch via Win32 STA `ShellExecuteExW`. |
| **Calculator & Currency** | Safe inline math parser (`+ - * / % ^`, parentheses, `pi`, `tau`, `e`) + live Argentina USD rates (**Oficial**, **Blue**, **Cripto** with Venta/Compra via `dolarapi.com` and 15-min local cache). |
| **Clipboard History** | Event-driven Win32 `AddClipboardFormatListener` (0% idle CPU) with searchable history persisted in `%APPDATA%\cuty\clipboard.txt`. |
| **System Resource Monitor** | Live CPU/RAM usage and top 12 memory processes via native Win32 APIs (`GetSystemTimes`, `GlobalMemoryStatusEx`, Toolhelp32) with `Del` to terminate processes. |
| **Color Picker & Converter** | Floating live Win32 color preview pill (`swatch + #HEX`) following the cursor + inline & dedicated `HEX ↔ RGB ↔ HSL` conversion. |
| **Screen QR Code Reader** | Local virtual-screen capture (`BitBlt`) + offline decoding (`rqrr`), listing multiple QR codes with screen-region tags (`Top-Left`, `Center`, etc.), copy, and URL open. |
| **System & Web Tools** | One-keystroke **Toggle Bluetooth** (WinRT Radio API), **Toggle Mute**, direct Google web search (`g <query>` or fallback), and searchable **Emojis & Symbols** (`@`, `Ω`, `π`, arrows, etc.). |
| **In-App Settings** | Live switching for **Themes** (`Obsidian`, `Midnight`, `Nord`, `Rose`), **Window Size** (`Compact`, `Standard`, `Large`), **Global Hotkey** (`Alt+Space`, `Ctrl+Space`, `Ctrl+Alt+Space`), and **Launch at login**. |

## Keyboard Shortcuts

| Context | Key | Action |
|---------|-----|--------|
| **Global** | `Alt+Space` *(configurable)* | Toggle Cuty |
| **Launcher** | `↑` / `↓` | Navigate results |
| **Launcher** | `Enter` | Launch app / execute command / copy result |
| **Launcher** | `Esc` | Hide window (trims idle working set) |
| **Launcher** | `Ctrl+Q` | Quit Cuty and remove tray icon |
| **Sub-views** | `Esc` / `Backspace` | Return to main search *(in Clipboard, `Backspace` goes back when filter is empty)* |
| **Clipboard / Sysmon** | `Del` | Remove clipboard entry / terminate selected process |

## Architecture

Cuty follows Hexagonal Architecture (Ports & Adapters) across three workspace crates:

| Crate | Responsibility |
|-------|----------------|
| [`crates/cuty-core`](crates/cuty-core) | Pure domain logic: fuzzy search, frecency ranking, math parser, color converter, currency parser, clipboard history, symbols catalog, text input, and `config.toml` parsing. Fully unit-tested with zero OS dependencies. |
| [`crates/cuty-platform`](crates/cuty-platform) | Windows OS adapters: Win32 hotkey & tray controller, `AddClipboardFormatListener`, STA app launcher, icon extractor/cache, `winhttp.dll` rate fetcher, live color preview pill, `BitBlt` QR scanner, Win32 system monitor, and working-set memory trimming. |
| [`crates/cuty-ui`](crates/cuty-ui) | GPUI desktop interface: frameless double-bezel dark window, themes, keyboard navigation, and on-demand async tasks (zero background timers while hidden). |

## Configuration

Settings are automatically persisted to `%APPDATA%\cuty\config.toml`:

```toml
hotkey = "Alt+Space"
launch_at_login = false
theme = "obsidian"
size = "standard"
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
