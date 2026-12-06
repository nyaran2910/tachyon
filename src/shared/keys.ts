/** Key names mirror crates/core/src/keys.rs (Windows VK based, US semantics). */

const NAMES = [
  "Backspace", "Tab", "Enter", "Pause", "CapsLock", "Kana", "IMEOn", "Kanji", "IMEOff", "Escape", "Henkan", "Muhenkan",
  "Space", "PageUp", "PageDown", "End", "Home", "Left", "Up", "Right", "Down", "PrintScreen", "Insert", "Delete",
  "0", "1", "2", "3", "4", "5", "6", "7", "8", "9",
  ..."ABCDEFGHIJKLMNOPQRSTUVWXYZ".split(""),
  "LWin", "RWin", "Apps", "Sleep",
  "Num0", "Num1", "Num2", "Num3", "Num4", "Num5", "Num6", "Num7", "Num8", "Num9",
  "NumMultiply", "NumAdd", "NumSeparator", "NumSubtract", "NumDecimal", "NumDivide",
  ...Array.from({ length: 24 }, (_, i) => `F${i + 1}`),
  "NumLock", "ScrollLock", "LShift", "RShift", "LCtrl", "RCtrl", "LAlt", "RAlt",
  "BrowserBack", "BrowserForward", "BrowserRefresh", "BrowserStop", "BrowserSearch", "BrowserFavorites", "BrowserHome",
  "VolumeMute", "VolumeDown", "VolumeUp", "MediaNext", "MediaPrev", "MediaStop", "MediaPlayPause",
  "LaunchMail", "LaunchMedia", "LaunchApp1", "LaunchApp2",
  "Semicolon", "Equal", "Comma", "Minus", "Period", "Slash", "Backquote", "LBracket", "Backslash", "RBracket", "Quote",
  "Oem8", "Ro", "Mask", "Eisu", "Hiragana", "ZenkakuHankaku", "Shift", "Ctrl", "Alt",
];

const ALIASES: Record<string, string> = {
  esc: "Escape", return: "Enter", del: "Delete", ins: "Insert", pgup: "PageUp", pgdn: "PageDown", bs: "Backspace",
  caps: "CapsLock", prtsc: "PrintScreen", menu: "Apps", control: "Ctrl", lcontrol: "LCtrl", rcontrol: "RCtrl",
  option: "Alt", cmd: "Alt", command: "Alt", win: "LWin", super: "LWin", meta: "LWin", lmenu: "LAlt", rmenu: "RAlt",
  altgr: "RAlt", convert: "Henkan", nonconvert: "Muhenkan", yen: "Backslash", at: "Backquote", caret: "Quote",
  colon: "Semicolon", plus: "Equal", intlbackslash: "Ro", hankaku: "ZenkakuHankaku", zenkaku: "ZenkakuHankaku",
  zenkakuhankaku2: "ZenkakuHankaku",
  ";": "Semicolon", "=": "Equal", ",": "Comma", "-": "Minus", ".": "Period", "/": "Slash", "`": "Backquote",
  "[": "LBracket", "\\": "Backslash", "]": "RBracket", "'": "Quote",
};

const LOWER = new Map(NAMES.map((n) => [n.toLowerCase(), n]));

export function canonicalKey(name: string): string | null {
  const n = name.trim();
  if (!n) return null;
  return LOWER.get(n.toLowerCase()) ?? ALIASES[n.toLowerCase()] ?? null;
}

export const MOD_ORDER = ["Hyper", "Ctrl", "Alt", "Shift", "Win"] as const;
export type Mod = (typeof MOD_ORDER)[number];

const MOD_ALIASES: Record<string, Mod> = {
  ctrl: "Ctrl", control: "Ctrl", lctrl: "Ctrl", rctrl: "Ctrl",
  alt: "Alt", lalt: "Alt", ralt: "Alt", option: "Alt", opt: "Alt", cmd: "Alt", command: "Alt",
  shift: "Shift", lshift: "Shift", rshift: "Shift",
  win: "Win", lwin: "Win", rwin: "Win", super: "Win", meta: "Win",
  hyper: "Hyper",
};

export type Combo = { mods: Mod[]; extraMods?: string[]; key: string };

/** Parse "Ctrl+Alt+Left" or arbitrary-key triggers like "F13+V" / "Ctrl+F13+V". Returns null when invalid. */
export function parseCombo(s: string): Combo | null {
  const parts = s.split("+").map((p) => p.trim());
  if (!parts.length || parts.some((p) => !p)) return null;
  const mods = new Set<Mod>();
  const extraMods: string[] = [];
  let key = "";
  parts.forEach((p, i) => {
    const last = i === parts.length - 1;
    const m = MOD_ALIASES[p.toLowerCase()];
    if (m && (!last || parts.length > 1)) mods.add(m);
    else if (m && last) key = canonicalKey(p) ?? p;
    else if (!last) {
      const ck = canonicalKey(p) ?? p;
      if (!extraMods.includes(ck)) extraMods.push(ck);
    } else key = canonicalKey(p) ?? p;
  });
  if (!key && mods.size === 0 && extraMods.length === 0) return null;
  return { mods: MOD_ORDER.filter((m) => mods.has(m)), extraMods, key };
}

export function formatCombo(c: Combo): string {
  return [...MOD_ORDER.filter((m) => c.mods.includes(m)), ...(c.extraMods ?? []), ...(c.key ? [c.key] : [])].join("+");
}

/** Canonical form for comparing two combo strings. */
export function normCombo(s: string): string {
  const c = parseCombo(s);
  return c ? formatCombo(c) : s;
}

const LABELS: Record<string, string> = {
  Backquote: "`", Minus: "-", Equal: "=", LBracket: "[", RBracket: "]", Backslash: "\\", Semicolon: ";", Quote: "'",
  Comma: ",", Period: ".", Slash: "/", Escape: "Esc", Backspace: "⌫", Enter: "⏎", Delete: "Del", Left: "←", Right: "→",
  Up: "↑", Down: "↓", PageUp: "PgUp", PageDown: "PgDn", Space: "Space", CapsLock: "Caps", PrintScreen: "PrtSc",
  Henkan: "変換", Muhenkan: "無変換", Hiragana: "かな", Eisu: "英数", ZenkakuHankaku: "半/全", IMEOn: "かな", IMEOff: "英数",
  Ro: "ろ", LWin: "Win", RWin: "Win", LCtrl: "Ctrl", RCtrl: "Ctrl", LAlt: "Alt", RAlt: "Alt", LShift: "Shift", RShift: "Shift",
};

export function keyLabel(name: string): string {
  return LABELS[name] ?? name;
}

export function comboLabel(s: string): string {
  if (s.startsWith("layer:")) return `Layer: ${s.slice(6)}`;
  const c = parseCombo(s);
  if (!c) return s;
  return [...c.mods, ...(c.extraMods ?? []).map(keyLabel), ...(c.key ? [keyLabel(c.key)] : [])].join("+");
}

/** Generic modifier of a side-specific key name. */
export function modOfKey(name: string): Mod | null {
  switch (name) {
    case "LCtrl": case "RCtrl": case "Ctrl": return "Ctrl";
    case "LAlt": case "RAlt": case "Alt": return "Alt";
    case "LShift": case "RShift": case "Shift": return "Shift";
    case "LWin": case "RWin": return "Win";
    default: return null;
  }
}

/** VK -> canonical name (for key events coming from the hook). */
export function isModifierName(n: string) {
  return modOfKey(n) !== null;
}
