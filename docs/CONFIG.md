# Configuration reference

Tachyon reads `%APPDATA%\Tachyon\config.json` and `%APPDATA%\Tachyon\snippets.json`.
Both are watched: saving either file (from the settings window, an editor, a script or
an AI agent) applies it within ~150 ms. A file that fails to parse or validate is
**not** applied; the previous configuration keeps running and the error is shown in
*Preferences* and the tray tooltip.

`config.schema.json` / `snippets.schema.json` are written next to them on every start —
point your editor at them (the default `config.json` already has `"$schema"`) for
completion and validation. Missing sections fall back to the defaults in
[`crates/core/src/default_config.json`](../crates/core/src/default_config.json).

## Keys and combos

Combos are written `Mod+Mod+Key`: `Ctrl+Alt+Left`, `Alt+Shift+Z`, `Hyper+H`.

- Modifiers: `Ctrl`, `Alt`, `Shift`, `Win`, and the virtual `Hyper` (produced by a remap target `"Hyper"`).
- Letters/digits: `A`…`Z`, `0`…`9`; `F1`…`F24`.
- Named keys: `Escape` (`Esc`), `Enter`, `Tab`, `Space`, `Backspace`, `Delete`, `Insert`, `Home`, `End`, `PageUp`, `PageDown`, `Left`, `Right`, `Up`, `Down`, `CapsLock`, `PrintScreen`, `Apps`, media keys (`VolumeUp`, `MediaPlayPause`…).
- Side-specific (remaps): `LCtrl`, `RCtrl`, `LAlt`, `RAlt`, `LShift`, `RShift`, `LWin`, `RWin`.
- Punctuation uses US names: `Minus`, `Equal`, `LBracket`, `RBracket`, `Backslash`, `Semicolon`, `Quote`, `Comma`, `Period`, `Slash`, `Backquote`.
- JIS keys: `ZenkakuHankaku`, `Eisu`, `Muhenkan`, `Henkan`, `Hiragana`, `Ro`, `IMEOn`, `IMEOff`.
- Raw codes: `VK_1D` or `0x1D`.

Sequences (for `send`) are comma separated: `"Shift+End, Ctrl+X"`.

## `keyboard`

```jsonc
"keyboard": {
  "enabled": true,
  "layout": "keychron-b1-pro",          // drawing only: keychron-b1-pro(-ansi|-jis)
  "timing": { "tapHoldMs": 200, "chordMs": 50 },
  "presets": {                          // built-in presets, see below
    "macCommand": { "enabled": true, "excludeProcesses": ["mstsc.exe"], "disabled": ["cmd-q"] }
  },
  "remaps": [
    { "from": "CapsLock", "tap": "Escape", "hold": "Ctrl" },
    { "from": "RAlt", "to": "layer:nav" },
    { "from": "Apps", "to": "None" }
  ],
  "chords": [ { "keys": ["J", "K"], "send": "Escape" } ],
  "layers": {
    "nav": { "remaps": [ { "from": "H", "to": "Left" } ], "hotkeys": [] }
  },
  "hotkeys": [
    { "keys": "Ctrl+Alt+Left", "action": { "type": "window.snap", "layout": "leftHalf", "cycle": true } },
    { "keys": "Ctrl+H", "send": "Backspace", "when": { "process": ["notepad.exe"] } },
    { "keys": "F13", "action": "app.toggleHooks", "when": { "not": { "process": ["game.exe"] } } }
  ]
}
```

Remap targets: a key, a combo, `Hyper`, `layer:<name>` or `None`.
Priority: your `hotkeys` → launcher hotkeys → desktop hotkeys → presets. The first match whose
`when` condition holds wins. `when` supports `process` (any of), `title` / `class` (regex,
case-insensitive) and `not`.

### Presets

| id | What it does |
|---|---|
| `macCommand` | Alt as ⌘: `Alt+<letter>` → `Ctrl+<letter>`, `Alt+Shift+<letter>` → `Ctrl+Shift+<letter>`, `Alt+1…9` tabs, `Alt+Q` quit, `Alt+H/M` minimize, `Alt+←/→/↑/↓` line/document navigation, `Alt+[`/`]` back/forward, screenshots on `Alt+Shift+3/4/5`, `Ctrl+Alt+Q` lock. Terminals get `Ctrl+Shift+C/V/T/W/F/N`. |
| `macEmacs` | `Ctrl+A/E/F/B/N/P/H/D/K/Y/O/V` like macOS text fields (off in terminals and editors by default). |
| `macOption` | Win as ⌥: `Win+←/→` word, `Win+Backspace/Delete` word delete. |
| `macIme` | Tap left Alt = 英数 (IME off), tap right Alt = かな (IME on); `Muhenkan`/`Henkan` likewise. Holding Alt still works as Alt. |

Every binding has an id (see the settings window) that can be listed in `disabled`.

## Actions

An action is either a bare string (no arguments) or an object with `type`.

| Action | Arguments |
|---|---|
| `window.snap` | `layout` (see below), `cycle` (bool) |
| `window.grid` | `cols`, `rows`, `x`, `y`, `w`, `h` |
| `window.maximize` `window.toggleMaximize` `window.almostMaximize` `window.minimize` `window.restore` `window.close` `window.center` `window.hide` `window.unhideAll` `window.nextMonitor` `window.prevMonitor` `window.toggleTopmost` | — |
| `window.nudge` | `dx`, `dy` |
| `desktop.switch` | `index` (1-based) |
| `desktop.moveWindow` | `index`, `follow` |
| `desktop.next` `desktop.prev` `desktop.togglePin` `desktop.create` `desktop.remove` | — |
| `desktop.moveWindowNext` `desktop.moveWindowPrev` | `follow` |
| `tool.open` | `tool`: `apps` `commands` `windows` `processes` `folders` `browser` `translate` `clipboard` `snippets` |
| `keys.send` | `keys` (sequence) |
| `text.type` | `text` |
| `macro` | `steps` (array of actions) |
| `delay` | `ms` |
| `layer.toggle` | `layer` |
| `run` | `path`, `args`, `cwd`, `elevated` |
| `open` | `target` (URL, file, folder, `shell:` path) |
| `process.kill` | `name` |
| `snippet.expand` | `id` |
| `clipboard.pastePlain` | — |
| `app.openSettings` `app.reloadConfig` `app.toggleHooks` `app.openConfigFolder` `app.quit` | — |
| `system.lock` `system.sleep` `system.shutdown` `system.restart` `system.signOut` `system.emptyRecycleBin` | — |

Snap layouts: `leftHalf` `rightHalf` `topHalf` `bottomHalf` `centerHalf`, `topLeft` `topRight`
`bottomLeft` `bottomRight`, `leftThird` `centerThird` `rightThird`, `leftTwoThirds`
`centerTwoThirds` `rightTwoThirds`, `leftQuarter` `rightQuarter` `leftThreeQuarters`
`rightThreeQuarters`, `topLeftSixth` … `bottomRightSixth`, `topFirstEighth` …
`bottomFourthEighth`, `maximize`.

## `mouse`

```jsonc
"mouse": {
  "enabled": true,
  "devices": [
    { "name": "MX Master", "match": { "vid": "046D", "pid": "B034" },
      "pointer": { "speed": 12, "acceleration": false },
      "scroll": { "reverse": true, "speed": 1.5 } },
    { "match": { "default": true }, "pointer": { "speed": 10, "acceleration": true, "multiplier": 1.4 } }
  ],
  "gestures": {
    "enabled": true, "trigger": "Shift", "thresholdPx": 80,
    "bindings": { "Up": "window.toggleMaximize", "DownRight": "desktop.next" }
  }
}
```

`pointer.speed` uses the Windows scale (1–20, 10 = default). A `multiplier` ≠ 1 or a
`curve` (`[[countsPerEvent, multiplier], …]`) switches that device to Tachyon's own
1:1 pipeline. Gesture `trigger`: `Shift` `Ctrl` `Alt` `Win` `RButton` `MButton`;
directions `Up` `Down` `Left` `Right` `UpLeft` `UpRight` `DownLeft` `DownRight`.

## `windowManager`

`gap`, `almostMaximizeRatio`, `restoreHiddenOnExit`,
`dragAnywhere: { enabled, modifier, resizeWithRightButton }`,
`zones: { enabled, activationKey, spanKey, layouts, monitors }` where layouts are
`{ "type": "columns" | "rows", "ratios": [1,2,1] }`, `{ "type": "grid", "cols": 2, "rows": 2 }`
or `{ "type": "custom", "zones": [{ "x": 0, "y": 0, "w": 0.5, "h": 1 }] }` and `monitors`
maps `default` or a device name like `DISPLAY2` to a layout.

## `virtualDesktops`

```jsonc
"virtualDesktops": {
  "enabled": true, "count": 6, "names": ["Main", "Dev"],
  "hotkeys": { "switch": "Ctrl+{n}", "moveWindow": "Ctrl+Shift+{n}", "moveAndFollow": "Ctrl+Alt+{n}",
               "next": "Ctrl+Right", "prev": "Ctrl+Left" },
  "excludeProcesses": ["brave.exe", "chrome.exe"],
  "wrapAround": false,
  "rules": [ { "process": "Slack.exe", "desktop": 3 }, { "process": "Spotify.exe", "pin": true } ]
}
```

## `tools`

Each launcher has a `hotkey`. Extra options: `apps.exclude` (globs),
`windows.currentDesktopOnly`, `processes.groupByName` / `protected`,
`folders.roots` (`path` with `%ENV%`, `maxDepth`, `enabled`) / `exclude` / `reindexMinutes`,
`browser.browser` (`brave` `chrome` `edge` `vivaldi` `chromium`) / `profile` / `sources`
(`bookmarks`, `readingList`) / `fallbackSearchUrl`, `translate.provider`
(`googleFree`, `googleCloud`) / `apiKey` / `priorityLanguages` / `useSelectedText`,
`clipboard.enabled` / `maxItems` / `types` / `ignoreProcesses`, `snippets.autoExpand`.

## `snippets.json`

```json
{ "snippets": [ { "name": "Signature", "keyword": ";sig", "text": "--\nName", "tags": ["mail"] } ] }
```

Placeholders: `{date}` `{time}` `{datetime}` `{date:%Y/%m/%d}` (`%Y %y %m %d %e %H %M %S %a %J`),
`{clipboard}`, `{cursor}`.

## Command line

```text
tachyon.exe --open <tool>            open a launcher
tachyon.exe --action '<json>'        run any action in the running instance
tachyon.exe --settings | --page keyboard|mouse|launchers|preferences
tachyon.exe --quit
```
