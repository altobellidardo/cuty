# Cuty — Roadmap

Windows-first desktop launcher built 100% in Rust with `gpui` and Hexagonal Architecture (`cuty-core`, `cuty-platform`, `cuty-ui`).

## Architecture & Design Principles

- **Ultra-low resource footprint**: floating translucent glass UI (`40–100%` opacity, `Obsidian`/`Midnight`/`Nord`/`Rose` themes), crisp 1px borders, 20 embedded Lucide-style monochrome SVG icons, matched-character highlighting, real cached app/favicon PNGs, and keycap hints — running at **~4.9 MB idle RAM** and **0% idle CPU** in a **6.67 MB** self-contained binary.
- **Background-first UX**: hidden from taskbar and `Alt+Tab`, hides automatically on focus loss, stays resident in the system tray, opens instantly via global hotkey.
- **Clean boundaries**: pure domain logic in `cuty-core` (unit-tested), OS integration in `cuty-platform`, rendering and interaction in `cuty-ui`.

## Planned Features

### Phase 1 — Core Launcher & Configuration
- [x] **#1 App Launcher (Core)**: Fuzzy search with scoring, matched-character highlighting, frecency/usage ranking, noise filtering for Windows internal tools, scrollable results, and launching Windows apps on `Enter`.
- [x] **Real App Icons**: Extract Windows `.ico` icons asynchronously in a background thread (`SHGetFileInfoW`) and cache small PNGs in `%APPDATA%\cuty\icons\`.
- [x] **Unified Direct Search**: Everything (apps, commands, quicklinks, calculator, symbols, emojis) appears directly as you type — no `/` prefixes required.
- [x] **Background Lifecycle (Core)**: Global hotkey (`Alt+Space`), hide on focus loss (`Alt+Tab` / click outside), excluded from taskbar/`Alt+Tab`, zero redraws while hidden, `Ctrl+Q` to exit.
- [x] **System Tray Icon**: Embedded `cuty.ico` tray icon with left-click toggle and right-click menu (`Open Cuty`, `Reload Apps`, `Open Config`, `Quit`).
- [x] **Configuration (`config.toml`)**: Auto-created `%APPDATA%\cuty\config.toml` supporting custom `hotkey`, `launch_at_login` (`HKCU\...\Run`), `theme`, `size`, `backdrop`, `opacity`, and `[[quicklinks]]`.
- [x] **In-App Settings UI**: Change fixed window size (`Compact`/`Standard`/`Large`), color theme (`Obsidian`/`Midnight`/`Nord`/`Rose`), dimmed backdrop, glass opacity slider (`40–100%`), global hotkey, and Windows startup toggle live inside Cuty.

### Phase 2 — Daily Utilities
- [x] **#2 Live Calculator & Currency Converter**:
  - [x] Expression parser (no `eval`) for math (`+ - * / % ^`, parentheses, `pi`, `tau`, `e`) inline with dedicated Raycast-style result card.
  - [x] Up-to-date currency converter with **Argentina rates**: USD Oficial, USD Blue, and USD Cripto via native `winhttp.dll` (`dolarapi.com`) with 15-min local cache & offline fallback.
- [x] **Web Search**: Direct Google search fallback when typing any query (plus instant `g <query>` / `google <query>` shortcut) opened in the default browser.
- [x] **#3 Clipboard History**: Persistent searchable history (`%APPDATA%\cuty\clipboard.txt`) via event-driven Win32 `AddClipboardFormatListener` (0% idle CPU) with instant copy, delete, and clear.
- [x] **Simple Markdown Notes**: Split-view keyboard-first scratchpad (`Notes` / `notas`) auto-focused in the editor, optional title, soft-wrapped multiline editing, auto-save to `%APPDATA%\cuty\notes\*.md`, zero-friction quick capture (`note <text>` / `nota <text>`), Pin (`Ctrl+P`), Copy (`Ctrl+⇧C`), and inline Delete (`Ctrl+D`).
- [x] **Customizable Quicklinks (Folders & Dynamic `{query}` Links)**: In-app `Create Quicklink` & `Manage Quicklinks` views, native Windows folder picker (`IFileOpenDialog`), invisible comma-separated aliases, background-cached PNG favicons, **`{query}` dynamic search** (one-line `yt lofi` + inline `[YouTube]` argument mode with home fallback), and `Tab` actions (`Open`, `Open in Terminal`, `Edit`, `Copy Path/URL`, `Delete`).
- [ ] **Calendar & Natural Date Lookup**: Inline date intelligence & mini-calendar view (`10 dic`, `hoy`, `este jueves`, `próximo viernes`, `cuántos días faltan para...`, `25/12/2026 + 30d`) showing weekday, relative offset, days remaining/elapsed, and quick copy.
- [x] **Quick Translator**: Inline fast text translation (`tr <text>`) with automatic ES ↔ EN detection, 350ms debounce, and instant copy.
- [x] **Quick Search / Instant Answer Card**: Searching a topic/person (3+ chars, 450ms debounce) fetches a concise summary card (DuckDuckGo Instant Answer / Wikipedia Summary over native `winhttp.dll`) above local results with `Enter` to open in the browser.
- [ ] **Ask Gemini (Policy-Compliant)**: Fast inline Q&A supporting two official backends — (1) local official Google **Gemini CLI** (`gemini -p "<prompt>" --output-format json`, works with your Google AI Pro/Ultra subscription login without scraping or touching OAuth tokens) or (2) official Gemini REST API (`generativelanguage.googleapis.com`, BYOK via `GEMINI_API_KEY`).

### Phase 3 — System, Visual & Polish
- [x] **System Resource Monitor**: Lightweight live view of CPU/RAM usage and top processes directly inside Cuty (native Win32 `GetSystemTimes` + `GlobalMemoryStatusEx` + Toolhelp32, `Del` to kill).
- [x] **Bluetooth & Audio Mute Toggle (Live Status)**: One-keystroke inline `Toggle Bluetooth` (`● ON` / `● OFF` via WinRT Radio API) and `Toggle Mute / Unmute` (`● XX%` / `● MUTED` with dynamic speaker icon via Windows Core Audio `IAudioEndpointVolume`).
- [x] **#11 Color Picker & Converter**: Screen pixel eyedropper (click anywhere on screen, `Esc` to cancel) + live `HEX ↔ RGB ↔ HSL` conversion inline and in dedicated picker view.
- [x] **Screen QR Code Reader & Screenshot**: Capture virtual screen locally via Win32 `BitBlt`, decode visible QR codes with `rqrr`, and instant **Screenshot to Clipboard** (`shot`).
- [x] **#12 Emoji & Symbols Picker**: Direct search for emojis and technical/math symbols (`@`, `Ω`, `π`, `τ`, arrows, operators, etc.) with instant clipboard copy.
- [x] **Contextual Result Actions (`Tab` / `Ctrl+Enter`)**: Secondary action popover on applications (`Run as Administrator` via Win32 `runas`, `Open File Location`, `Copy Path`) and custom quicklinks (`Open`, `Open in Terminal`, `Edit`, `Copy Path/URL`, `Delete`).
- [x] **Timer & Stopwatch**: Quick natural-language countdowns (`timer 5m coffee`), presets, `+1m` adjustment, looping Windows alarm chime, and stopwatch with fastest/slowest lap splits.
- [x] **Embedded Vector Icon System**: 20 Lucide-style monochrome SVG icons served via in-memory GPUI `AssetSource`, dynamically tinted to the active theme.
- [x] **Performance & Memory Hardening**: Async Start Menu discovery, post-background `trim_process_memory()` (`~4.9 MB` idle RAM), zero-alias display cloning in search, cached soft-wrap lines in Notes, and `6.67 MB` fat-LTO release binary.
- [x] **Hide Apps from Launcher**: Hide unwanted apps from search results (`Tab` action, persisted in `config.toml`, with `Unhide` in Settings) without deleting Start Menu shortcuts.
- [ ] **Microsoft Store (UWP) Apps**: Discover and launch packaged Microsoft Store apps (`shell:AppsFolder`) alongside `.lnk` Start Menu shortcuts.
- [x] **Light Theme Preset**: Replaced `Rose` with the `Paper` light appearance preset alongside `Obsidian`, `Midnight`, and `Nord`.
- [ ] **Custom Theme**: Allow user-defined theme palettes (`surface`, `accent`, `text`, borders) in `config.toml` or via an in-app theme editor.

### Phase 4 — Extensibility, Dev Workflows & AI Agents
- [ ] **Widgets (Home Mini-Cards)**: Quick summary mini-cards on the empty Home view (USD rates, live system stats, active timer, and pinned notes).
- [ ] **Recent IDE Projects & Git Branch Badges**: Auto-discover recent Antigravity / VS Code / Cursor projects from `state.vscdb`, display live `.git/HEAD` branch badges on project folders, and add `Open in Antigravity / VS Code` to Folder `Tab` actions.
- [ ] **Localhost Portal (`local`)**: Detect active local dev servers (`localhost:<port>`) with process name & PID — `Enter` to open in browser, `Tab` to copy URL or terminate the process.
- [ ] **#15 Plugin / Extension System**: Extensible command contract for external plugins (CLI/JSON or sandboxed WASM).
- [ ] **MCP Server (`cuty --mcp`)**: Expose Cuty capabilities (launch apps, quicklinks, notes, currency rates, system toggles, clipboard, QR reader) over stdio Model Context Protocol so AI agents can control Cuty safely.
