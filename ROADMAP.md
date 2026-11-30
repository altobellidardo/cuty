# Cuty — Roadmap

Windows-first desktop launcher built 100% in Rust with `gpui` and Hexagonal Architecture (`cuty-core`, `cuty-platform`, `cuty-ui`).

## Architecture & Design Principles

- **Ultra-low resource footprint**: solid opaque dark UI (no expensive blur/translucency), crisp 1px borders, rounded corners, clear typography, matched-character highlighting, real app icons, and keycap hints.
- **Background-first UX**: hidden from taskbar and `Alt+Tab`, hides automatically on focus loss, stays resident in the system tray, opens instantly via global hotkey.
- **Clean boundaries**: pure domain logic in `cuty-core` (unit-tested), OS integration in `cuty-platform`, rendering and interaction in `cuty-ui`.

## Planned Features

### Phase 1 — Core Launcher & Configuration
- [x] **#1 App Launcher (Core)**: Fuzzy search with scoring, matched-character highlighting, frecency/usage ranking, noise filtering for Windows internal tools, scrollable results, and launching Windows apps on `Enter`.
- [x] **Real App Icons**: Extract Windows `.ico` icons asynchronously in a background thread (`SHGetFileInfoW`) and cache small PNGs in `%APPDATA%\cuty\icons\`.
- [x] **Unified Direct Search**: Everything (apps, commands, calculator, symbols, emojis) appears directly as you type — no `/` prefixes required.
- [x] **Background Lifecycle (Core)**: Global hotkey (`Alt+Space`), hide on focus loss (`Alt+Tab` / click outside), excluded from taskbar/`Alt+Tab`, zero redraws while hidden, `Ctrl+Q` to exit.
- [x] **System Tray Icon**: Embedded `cuty.ico` tray icon with left-click toggle and right-click menu (`Open Cuty`, `Reload Apps`, `Open Config`, `Quit`).
- [x] **Configuration (`config.toml`)**: Auto-created `%APPDATA%\cuty\config.toml` supporting custom `hotkey` and Windows `launch_at_login` (`HKCU\...\Run`).
- [x] **In-App Settings UI**: Change fixed window size (`Compact`/`Standard`/`Large`), color theme (`Obsidian`/`Midnight`/`Nord`/`Rose`), and Windows startup toggle live inside Cuty (persisted to `config.toml`).

### Phase 2 — Daily Utilities
- [x] **#2 Live Calculator & Currency Converter**:
  - [x] Expression parser (no `eval`) for math (`+ - * / % ^`, parentheses, `pi`, `tau`, `e`) inline with dedicated Raycast-style result card.
  - [x] Up-to-date currency converter with **Argentina rates**: USD Oficial, USD Blue, and USD Cripto via native `winhttp.dll` (`dolarapi.com`) with 15-min local cache & offline fallback.
- [x] **Web Search**: Direct Google search fallback when typing any query (plus instant `g <query>` / `google <query>` shortcut) opened in the default browser.
- [ ] **Ask Gemini (Policy-Compliant)**: Fast inline Q&A supporting two official backends — (1) local official Google **Gemini CLI** (`gemini -p "<prompt>" --output-format json`, works with your Google AI Pro/Ultra subscription login without scraping or touching OAuth tokens) or (2) official Gemini REST API (`generativelanguage.googleapis.com`, BYOK via `GEMINI_API_KEY`).
- [x] **#3 Clipboard History**: Persistent searchable history (`%APPDATA%\cuty\clipboard.txt`) via event-driven Win32 `AddClipboardFormatListener` (0% idle CPU) with instant copy, delete, and clear.

### Phase 3 — System, Visual & Symbol Tools
- [x] **System Resource Monitor**: Lightweight live view of CPU/RAM usage and top processes directly inside Cuty (native Win32 `GetSystemTimes` + `GlobalMemoryStatusEx` + Toolhelp32, `Del` to kill).
- [x] **Bluetooth & Audio Mute Toggle**: One-keystroke `Toggle Bluetooth` (WinRT Radio API) and `Toggle Mute / Unmute` (`VK_VOLUME_MUTE`) directly from search.
- [x] **#11 Color Picker & Converter**: Screen pixel eyedropper (click anywhere on screen, `Esc` to cancel) + live `HEX ↔ RGB ↔ HSL` conversion inline and in dedicated picker view.
- [x] **Screen QR Code Reader**: Capture virtual screen locally via Win32 `BitBlt`, decode visible QR codes with `rqrr`, and copy or open URLs directly.
- [x] **#12 Emoji & Symbols Picker**: Direct search for emojis and technical/math symbols (`@`, `Ω`, `π`, `τ`, arrows, operators, etc.) with instant clipboard copy.
- [x] **Contextual Result Actions (`Tab` / `Ctrl+Enter`)**: Secondary action popover on applications (`Run as Administrator` via Win32 `runas`, `Open File Location`, `Copy Path`).
- [x] **Timer & Stopwatch**: Quick natural-language countdowns (`timer 5m coffee`), presets, `+1m` adjustment, looping Windows alarm chime, and stopwatch with fastest/slowest lap splits.
- [x] **Folder Shortcuts (`[folders]`)**: User-defined folder shortcuts in `config.toml` searchable alongside apps.

### Phase 4 — Extensibility & AI Agents
- [ ] **Localhost Portal (`local`)**: Detect active local dev servers (`localhost:<port>`) with process name & PID — `Enter` to open in browser, `Tab` to copy URL or terminate the process.
- [ ] **Direct Web Search & Quicklinks (`yt`, `gh`, `mdn`, ...)**: Instant site-specific search prefixes (e.g. `yt <query>` for YouTube, `gh <query>` for GitHub, configurable in `config.toml`) alongside `g <query>`.
- [ ] **#15 Plugin / Extension System**: Extensible command contract for external plugins (CLI/JSON or sandboxed WASM).
- [ ] **MCP Server (`cuty --mcp`)**: Expose Cuty capabilities (launch apps, currency rates, system toggles, clipboard, QR reader) over stdio Model Context Protocol so AI agents can control Cuty safely.
