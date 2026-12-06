<p align="center">
  <img src="assets/logo.svg" width="96" alt="Tachyon" />
</p>

<h1 align="center">Tachyon</h1>

<p align="center">
  <b>Keyboard remapping, mouse control, window management and Raycast-style launchers for Windows — in one lightweight process.</b><br/>
  Configured with plain JSON (hot-reloaded, schema-validated, AI-agent friendly) or a clean visual editor.
</p>

<p align="center">
  <a href="https://github.com/nyaran2910/tachyon/releases">Download</a> ·
  <a href="docs/CONFIG.md">Configuration</a> ·
  <a href="docs/ARCHITECTURE.md">Architecture</a> ·
  <a href="#日本語">日本語</a>
</p>

<p align="center">
  <img src="docs/images/settings-keyboard.png" width="860" alt="Keyboard editor" />
</p>

---

Tachyon replaces a handful of tools — AutoHotkey, PowerToys FancyZones, Rectangle-style snapping, a per-device mouse tuner and a launcher — with a single Rust + Tauri app that idles at a few tens of MB.

## Features

### ⌨️ Keyboard (AutoHotkey-class, without a script language)
- **Visual keyboard editor** — see the whole keyboard (Keychron B1 Pro ANSI/JIS built in), pick a modifier layer, click (or just press) a key and assign: another key, a key combo, a tap/hold dual role, a layer, or any action.
- Remaps, **tap / hold** (e.g. CapsLock: tap = Esc, hold = Ctrl), **chords** (J+K → Esc), **layers**, **per-app conditions** (`only in` / `except` process, title or class regex), **macros**.
- **macOS preset** (each part can be switched off, per app or per shortcut):
  - `⌘` — Alt acts as Command: `Alt+C/V/X/Z/A/S/T/W/Q…`, `Alt+1…9` tabs, `Alt+←/→` line start/end, terminals get `Ctrl+Shift+C/V`.
  - Emacs/Cocoa text editing on Ctrl: `Ctrl+A/E/F/B/N/P/H/D/K/Y`.
  - `⌥` — Win acts as Option for word movement (`Win+←`, `Win+Backspace`).
  - 英数 / かな — tap left/right Alt (or 無変換/変換) to switch the IME, like a Mac JIS keyboard.
- Text **snippets** that expand as you type (`;date`, `;sig` …) with `{date}` `{clipboard}` `{cursor}` placeholders.
- **Emergency stop** (`Ctrl+Alt+Shift+Esc`) turns every hook off instantly.

### 🪟 Windows & desktops (assigned to keys)
- Rectangle Pro–style snapping: halves (cycling ½ → ⅔ → ⅓), quarters, thirds, sixths, eighths, almost-maximize, center, next display, always-on-top, hide/unhide. Invisible DWM borders are compensated, mixed-DPI monitors handled.
- **Virtual desktops like macOS Spaces**: `Ctrl+1…6` switch, `Ctrl+Shift+n` move window, `Ctrl+Alt+n` move & follow, `Ctrl+←/→` next/previous — ignored in browsers so `Ctrl+1` still selects tabs. Missing desktops are created; per-app rules send windows to a desktop or pin them to all.

### 🖱️ Mouse
- **Per-device settings** (LinearMouse-style, no driver): speed, acceleration on/off, a raw multiplier / custom curve, natural scrolling and scroll speed — switched the moment another mouse moves.
- **8-direction gestures** while holding a modifier (default Shift) or the right/middle button.
- **Move & resize from anywhere** with `Win`+drag / `Win`+right-drag.
- **FancyZones-style zones**: hold Shift while dragging a window, drop it into a zone (Ctrl to span zones).

### 🔎 Launchers (each on its own shortcut, fzf-style fuzzy search in Rust)
| Launcher | Default | What it does |
|---|---|---|
| Apps | `Alt+Space` | Start-menu + Store apps, ranked by usage |
| Commands | `Ctrl+Alt+Space` | Every window / desktop / system / Tachyon command |
| Windows | ``Alt+` `` | Switch to any window on any virtual desktop |
| Processes | `Alt+Win+Esc` | A keyboard Task Manager — Enter force-quits, Shift+Enter kills the tree |
| Folders | `Ctrl+Alt+O` | Background index of your profile, drives and WSL paths |
| Bookmarks | `Ctrl+Alt+B` | Brave/Chrome/Edge bookmarks **and reading list**, else web search |
| Translate | `Ctrl+Alt+T` | Google Translate with a **priority language list** (kanji-only Japanese stays Japanese) |
| Clipboard | `Alt+Shift+V` | Text / image / file history with preview; respects password-manager opt-outs |
| Snippets | `Ctrl+Alt+S` | Search and paste snippets |

`Ctrl+K` in any launcher shows all actions for the selected item.

### 🧩 Configuration that tools and AI agents can edit
- Everything lives in `%APPDATA%\Tachyon\config.json` (+ `snippets.json`), next to a generated **`config.schema.json`** for editor completion and validation.
- Changes from the GUI, a text editor or an AI agent apply in ~150 ms. Invalid JSON is never applied — the last good config keeps running and the error (with JSON path and line) is shown.
- Scriptable from the command line: `tachyon.exe --action '{"type":"window.snap","layout":"leftHalf"}'`, `tachyon.exe --open processes`.

## Install

1. Download the installer (`Tachyon_x.y.z_x64-setup.exe`) from [Releases](https://github.com/nyaran2910/tachyon/releases).
2. Run it. Tachyon **runs as administrator** so shortcuts and window management also work in elevated apps; it registers a Task Scheduler entry to start at logon without a UAC prompt (toggle in *Preferences*).
3. Open settings from the tray icon.

Requirements: Windows 10/11 x64 (virtual-desktop control needs Windows 11 24H2 or newer), WebView2 runtime (preinstalled on Windows 11).

> Programs started from Tachyon run **un-elevated** (through the desktop shell). Actions in `config.json` that ask for `"elevated": true` require a one-time confirmation that is stored in an admin-only location.

## Build from source

```powershell
# Windows: Rust (MSVC), Node 20+, VS Build Tools
npm ci
npx tauri build          # installer in target/release/bundle/nsis
```

Cross-compiling from Linux/WSL works too (used during development):

```bash
rustup target add x86_64-pc-windows-msvc && cargo install cargo-xwin   # + clang, lld, llvm, nsis
npm ci && npx tauri build --runner cargo-xwin --target x86_64-pc-windows-msvc
```

The OS-independent core (config model, keymap engine, fuzzy search, language detection, layout math) has unit tests that run anywhere:

```bash
cargo test -p tachyon-core
```

Debug builds and `TACHYON_AS_INVOKER=1` builds run without elevation. `TACHYON_CONFIG_DIR` / `TACHYON_DATA_DIR` redirect config and data (handy for testing).

## Project layout

```
crates/core      OS-independent logic: config schema, keymap state machine, presets,
                 fuzzy ranking, language detection, window layout math (unit-tested)
src-tauri        Windows app: low-level hooks, raw input, window/desktop control,
                 overlays, launchers backends, config hot reload, tray
src/popup        Launcher UI (one pre-created window reused by every launcher)
src/settings     Settings UI (keyboard editor, mouse, launchers, preferences)
```

See [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) for the threading model and design decisions.

## Status & known limitations

Tachyon is young (0.x). Things to know:
- Virtual desktops use the undocumented `IVirtualDesktopManagerInternal` interface (via [`winvd`](https://github.com/Ciantic/VirtualDesktopAccessor)); on unsupported builds switching falls back to `Ctrl+Win+Arrow`.
- The reading list is read from the browser's sync LevelDB (best effort); bookmarks are always supported.
- The default translator uses Google's free web endpoint; set `"provider": "googleCloud"` and an API key for the official API.
- Per-device mouse settings switch the session pointer settings when another mouse moves; moving two mice at the same time is not supported.

Issues and pull requests are welcome — see [CONTRIBUTING.md](CONTRIBUTING.md).

## License

[MIT](LICENSE)

---

## 日本語

**Tachyon** は Windows 向けの常駐ユーティリティです。キーボードのリマップ（AutoHotkey 相当）、マウスのデバイス別設定とジェスチャー、ウィンドウ配置（Rectangle Pro / FancyZones 相当）、仮想デスクトップ切り替え（Ctrl+1〜6、macOS の Spaces 風）、Raycast 風のミニランチャー群（アプリ・コマンド・ウィンドウ・プロセス・フォルダ・ブックマーク・翻訳・クリップボード履歴・スニペット）を、1つの軽量プロセスにまとめています。

- 設定は `%APPDATA%\Tachyon\config.json` の JSON で、エディタや AI が書き換えても即座に反映（不正な JSON は適用されず、エラー箇所を表示）。
- 設定画面ではキーボード全体を見ながら、キーごとに割り当てを決められます（Keychron B1 Pro の ANSI / JIS 配列を内蔵、JIS は自動判定）。
- **macOS 風プリセット**：Alt を ⌘ として使う（Alt+C でコピー、Alt+A で全選択…）、Ctrl で Emacs 風の文字操作（Ctrl+H で削除など）、Win を ⌥ として単語移動、左右 Alt の単押しで英数/かな。アプリごと・ショートカットごとに無効化できます。
- 翻訳は優先言語リスト方式（例：`[日本語, 英語]` なら、韓国語→日本語、日本語→英語。漢字だけの日本語も中国語と誤判定しません）。
- 管理者権限で常駐し（管理者アプリにもショートカットが効く）、そこから起動するアプリは通常権限で起動します。`Ctrl+Alt+Shift+Esc` で全機能を即停止できます。
