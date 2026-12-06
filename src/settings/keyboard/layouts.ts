/**
 * Physical layouts drawn in the keyboard editor.
 * Each key: [keyName, label, widthUnits?, opts?]. keyName is the Tachyon key
 * name (crates/core keys.rs). `null` keyName = not visible to Windows (Fn).
 *
 * Keychron B1 Pro: ultra-slim 75%, 77 keys (ANSI), Apple-like bottom row with
 * half-height up/down arrows. The JIS variant follows the Windows JIS key set.
 */

export type KeyDef = {
  name: string | null;
  label: string;
  w: number;
  /** half-height key stacked with the next one (arrow up/down) */
  half?: "top" | "bottom";
  /** ISO/JIS enter spanning two rows */
  tall?: boolean;
  sub?: string;
};

export type Layout = { id: string; title: string; width: number; rows: KeyDef[][] };

type K = [string | null, string, number?, Partial<KeyDef>?];
const row = (keys: K[]): KeyDef[] => keys.map(([name, label, w = 1, o]) => ({ name, label, w, ...o }));

const fnRow: K[] = [
  ["Escape", "esc", 1.5],
  ["F1", "F1"], ["F2", "F2"], ["F3", "F3"], ["F4", "F4"], ["F5", "F5"], ["F6", "F6"],
  ["F7", "F7"], ["F8", "F8"], ["F9", "F9"], ["F10", "F10"], ["F11", "F11"], ["F12", "F12"],
  ["Delete", "del", 1.5],
];

const letters = (s: string): K[] => s.split("").map((c) => [c, c]);

export const B1_ANSI: Layout = {
  id: "keychron-b1-pro-ansi",
  title: "Keychron B1 Pro (ANSI)",
  width: 15,
  rows: [
    row(fnRow),
    row([["Backquote", "`", 1, { sub: "~" }], ...letters("1234567890").map(([n, l]) => [n, l] as K), ["Minus", "-", 1, { sub: "_" }], ["Equal", "=", 1, { sub: "+" }], ["Backspace", "backspace", 2]]),
    row([["Tab", "tab", 1.5], ...letters("QWERTYUIOP"), ["LBracket", "[", 1, { sub: "{" }], ["RBracket", "]", 1, { sub: "}" }], ["Backslash", "\\", 1.5, { sub: "|" }]]),
    row([["CapsLock", "caps lock", 1.75], ...letters("ASDFGHJKL"), ["Semicolon", ";", 1, { sub: ":" }], ["Quote", "'", 1, { sub: '"' }], ["Enter", "enter", 2.25]]),
    row([["LShift", "shift", 2.25], ...letters("ZXCVBNM"), ["Comma", ",", 1, { sub: "<" }], ["Period", ".", 1, { sub: ">" }], ["Slash", "/", 1, { sub: "?" }], ["RShift", "shift", 2.75]]),
    row([
      ["LCtrl", "ctrl", 1.25], ["LWin", "win", 1.25], ["LAlt", "alt", 1.25], ["Space", "", 5.75], ["RAlt", "alt", 1.25], [null, "fn", 1.25],
      ["Left", "←"], ["Up", "↑", 1, { half: "top" }], ["Down", "↓", 1, { half: "bottom" }], ["Right", "→"],
    ]),
  ],
};

export const B1_JIS: Layout = {
  id: "keychron-b1-pro-jis",
  title: "Keychron B1 Pro (JIS)",
  width: 15,
  rows: [
    row(fnRow),
    row([["ZenkakuHankaku", "半/全"], ...letters("1234567890").map(([n, l]) => [n, l] as K), ["Minus", "-", 1, { sub: "=" }], ["Quote", "^", 1, { sub: "~" }], ["Backslash", "¥", 1, { sub: "|" }], ["Backspace", "bs", 1]]),
    row([["Tab", "tab", 1.5], ...letters("QWERTYUIOP"), ["Backquote", "@", 1, { sub: "`" }], ["LBracket", "[", 1, { sub: "{" }], ["Enter", "enter", 1.5, { tall: true }]]),
    row([["Eisu", "英数", 1.5, { sub: "caps" }], ...letters("ASDFGHJKL"), ["Equal", ";", 1, { sub: "+" }], ["Semicolon", ":", 1, { sub: "*" }], ["RBracket", "]", 1, { sub: "}" }], [null, "", 1.5, { sub: "__enter" }]]),
    row([["LShift", "shift", 2.25], ...letters("ZXCVBNM"), ["Comma", ",", 1, { sub: "<" }], ["Period", ".", 1, { sub: ">" }], ["Slash", "/", 1, { sub: "?" }], ["Ro", "\\", 1, { sub: "ろ" }], ["RShift", "shift", 1.75]]),
    row([
      ["LCtrl", "ctrl", 1.25], ["LWin", "win"], ["LAlt", "alt"], ["Muhenkan", "無変換"], ["Space", "", 3.75], ["Henkan", "変換"], ["Hiragana", "かな"], ["RAlt", "alt"], [null, "fn"],
      ["Left", "←"], ["Up", "↑", 1, { half: "top" }], ["Down", "↓", 1, { half: "bottom" }], ["Right", "→"],
    ]),
  ],
};

export const LAYOUTS = [B1_ANSI, B1_JIS];

export function pickLayout(setting: string, kind: "jis" | "ansi"): Layout {
  if (setting === "keychron-b1-pro-jis") return B1_JIS;
  if (setting === "keychron-b1-pro-ansi") return B1_ANSI;
  return kind === "jis" ? B1_JIS : B1_ANSI;
}
