# Architecture

Tachyon is a Tauri v2 app: a Rust backend that does all the work and two small
React views (launcher popup, settings window).

## Crates

- **`crates/core` (`tachyon-core`)** — no OS dependencies. Config model (`serde` +
  `schemars` → `config.schema.json`), key names, the **keymap engine** (a pure state
  machine), built-in presets, the command catalog, fuzzy ranking (`nucleo-matcher` +
  `rayon`), language detection for the translator, and window layout math. Unit tested
  with `cargo test -p tachyon-core` on any platform.
- **`src-tauri` (`tachyon`)** — everything Windows: hooks, raw input, window and virtual
  desktop control, native overlays, launcher back ends, clipboard, config hot reload,
  tray, autostart.

## Threads

```
main            Tauri / WebView2 event loop (UI only)
tachyon-hooks   WH_KEYBOARD_LL + WH_MOUSE_LL and their message loop (TIME_CRITICAL)
tachyon-events  message-only window: Raw Input, clipboard listener, WinEvents
                (foreground, move/size, name change, show) + native OSD / zone overlays
tachyon-dispatch executes actions (window ops, desktops, launching, pasting…)
worker threads  folder indexer, app enumeration, process sampling, config watcher
```

Low-level hooks must return quickly or Windows silently removes them, so the hook
callbacks only run the engine and push work to the dispatcher over a channel.
Configuration is published through `ArcSwap`, so the hook reads the compiled keymap
without locking. Window moves from the hook thread use `SWP_ASYNCWINDOWPOS`.

## Keymap engine

`Engine::on_key(compiled, vk, down, env) -> Decision { suppress, effects }` where effects
are keystrokes to inject, actions to run and timer requests. Pipeline for a key-down:

1. emergency stop → 2. pending tap/hold or chord resolution → 3. single-key remap
(active layers first) → 4. chord start → 5. hotkey match on the *logical* key with the
current modifiers (exact match, first rule whose condition holds) → 6. pass through or inject.

Details that make it feel native:
- Sending a combo temporarily releases held modifiers that are not part of it and
  re-presses them afterwards (like AutoHotkey's `Send`).
- Alt/Win releases after a consumed shortcut get a "mask" keystroke (unassigned VK
  `0xE8`) first, so the menu bar / Start menu does not pop up.
- Key-ups always mirror what was done on key-down, so config reloads and layer changes
  never leave keys stuck.
- Injected events carry a marker in `dwExtraInfo` and are ignored by our own hooks.

## Elevation

Release builds embed `requireAdministrator` so shortcuts and window management also
work on elevated windows (UIPI). Consequences handled in code:

- Autostart uses a Task Scheduler task with *highest privileges* (the Run key cannot
  start elevated apps).
- Programs are launched **un-elevated** through the desktop shell
  (`IShellDispatch2::ShellExecute` via `IShellWindows`), unless explicitly requested.
- Because `config.json` is user-writable, `"elevated": true` run actions need a one-time
  confirmation stored under `%ProgramData%\Tachyon` (admin-owned).
- The process launcher refuses to kill critical system processes.

## Per-device mouse settings

Raw Input identifies which mouse is moving. On a device change Tachyon switches the
session pointer settings (`SPI_SETMOUSESPEED`, `SPI_SETMOUSE`; never persisted) to that
device's profile, so Windows' own pointer pipeline applies them. A custom multiplier or
curve sets Windows to 1:1 and the mouse hook rescales movement. The user's original
settings are restored on exit and when paused.

## Launchers

One popup window is created hidden at startup and reused by every launcher, so opening
one is just "position, emit event, show". Queries run in Rust (`spawn_blocking`), return
ranked items with match indices; icons (including Store apps, via
`IShellItemImageFactory`) are resolved lazily and cached.

## Overlays

The OSD and the zone guide are native layered windows drawn with GDI — a WebView would
cost tens of MB for a few rectangles.
