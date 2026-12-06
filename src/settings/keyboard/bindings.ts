/* eslint-disable @typescript-eslint/no-explicit-any */
import type { CatalogEntry, Config, PresetDef } from "../../shared/ipc";
import { canonicalKey, comboLabel, normCombo } from "../../shared/keys";
import { describeAction, shortAction } from "../ActionPicker";

export type Source = "user" | "tool" | "desktop" | "preset" | "remap";

export type Binding = {
  source: Source;
  sourceLabel: string;
  /** normalized combo for hotkeys, key name for remaps */
  combo: string;
  layer: string;
  kind: "send" | "action" | "remap" | "taphold" | "disable";
  label: string;
  detail: string;
  condition: string | null;
  disabled?: boolean;
  color: string;
  ref:
    | { t: "userHotkey"; index: number; layer: string }
    | { t: "userRemap"; index: number; layer: string }
    | { t: "preset"; preset: string; id: string }
    | { t: "tool"; tool: string }
    | { t: "desktop" };
};

/** Monochrome markers shown on keycaps and in the legend. */
export const COLORS: Record<string, string> = {
  user: "●",
  preset: "⌘",
  tool: "↗",
  desktop: "▦",
  remap: "⇄",
  taphold: "⇅",
};
export const MARK_TITLES: [string, string][] = [
  ["●", "Your shortcut"],
  ["⌘", "macOS preset"],
  ["↗", "Launcher"],
  ["▦", "Virtual desktop"],
  ["⇄", "Remap"],
  ["⇅", "Tap / Hold"],
];

function cond(when: any): string | null {
  if (!when) return null;
  const parts: string[] = [];
  if (when.process?.length) parts.push(`only in ${when.process.join(", ")}`);
  if (when.title) parts.push(`title ~ ${when.title}`);
  if (when.class) parts.push(`class ~ ${when.class}`);
  if (when.not?.process?.length) parts.push(`except ${when.not.process.join(", ")}`);
  return parts.join(" · ") || null;
}

function remapLabel(r: any): { kind: Binding["kind"]; label: string; detail: string } {
  const show = (t: string) => (t?.startsWith("layer:") ? `⇪ ${t.slice(6)}` : t === "Hyper" ? "Hyper" : comboLabel(t));
  if (r.to && /^(none|disabled)$/i.test(r.to)) return { kind: "disable", label: "Off", detail: "Disabled" };
  if (r.tap && r.hold) return { kind: "taphold", label: `${show(r.tap)} / ${show(r.hold)}`, detail: `Tap: ${show(r.tap)} · Hold: ${show(r.hold)}` };
  return { kind: "remap", label: show(r.to ?? ""), detail: `Acts as ${show(r.to ?? "")}` };
}

export function collectBindings(cfg: Config, presets: PresetDef[], catalog: CatalogEntry[]): Binding[] {
  const out: Binding[] = [];
  const kb = cfg.keyboard ?? {};

  const addUser = (layer: string, hotkeys: any[], remaps: any[]) => {
    (remaps ?? []).forEach((r: any, index: number) => {
      const k = canonicalKey(r.from ?? "") ?? r.from;
      const l = remapLabel(r);
      out.push({ source: "remap", sourceLabel: "Your remap", combo: k, layer, ...l, condition: cond(r.when), color: l.kind === "taphold" ? COLORS.taphold : COLORS.remap, ref: { t: "userRemap", index, layer } });
    });
    (hotkeys ?? []).forEach((h: any, index: number) => {
      const isSend = h.send != null;
      out.push({
        source: "user",
        sourceLabel: "Your shortcut",
        combo: normCombo(h.keys ?? ""),
        layer,
        kind: isSend ? "send" : "action",
        label: isSend ? comboLabel(h.send) : shortAction(h.action, catalog),
        detail: isSend ? `Sends ${comboLabel(h.send)}` : describeAction(h.action, catalog),
        condition: cond(h.when),
        color: COLORS.user,
        ref: { t: "userHotkey", index, layer },
      });
    });
  };
  addUser("base", kb.hotkeys, kb.remaps);
  for (const [name, layer] of Object.entries<any>(kb.layers ?? {})) addUser(name, layer.hotkeys, layer.remaps);

  // launcher hotkeys
  for (const [tool, t] of Object.entries<any>(cfg.tools ?? {})) {
    if (!t?.hotkey) continue;
    const title = catalog.find((c: any) => c.action?.type === "tool.open" && c.action?.tool === tool)?.title ?? tool;
    out.push({ source: "tool", sourceLabel: "Launcher", combo: normCombo(t.hotkey), layer: "base", kind: "action", label: tool.replace(/^\w/, (c) => c.toUpperCase()), detail: title, condition: null, color: COLORS.tool, ref: { t: "tool", tool } });
  }

  // virtual desktops
  const vd = cfg.virtualDesktops;
  if (vd?.enabled) {
    const excl = vd.excludeProcesses?.length ? `except ${vd.excludeProcesses.length} apps (browsers…)` : null;
    const n = Math.min(9, Math.max(1, vd.count ?? 1));
    for (let i = 1; i <= n; i++) {
      const t = (s: string) => s.replace("{n}", String(i));
      if (vd.hotkeys?.switch) out.push({ source: "desktop", sourceLabel: "Virtual desktops", combo: normCombo(t(vd.hotkeys.switch)), layer: "base", kind: "action", label: `Desk ${i}`, detail: `Switch to Desktop ${i}`, condition: excl, color: COLORS.desktop, ref: { t: "desktop" } });
      if (vd.hotkeys?.moveWindow) out.push({ source: "desktop", sourceLabel: "Virtual desktops", combo: normCombo(t(vd.hotkeys.moveWindow)), layer: "base", kind: "action", label: `→Desk ${i}`, detail: `Move window to Desktop ${i}`, condition: excl, color: COLORS.desktop, ref: { t: "desktop" } });
      if (vd.hotkeys?.moveAndFollow) out.push({ source: "desktop", sourceLabel: "Virtual desktops", combo: normCombo(t(vd.hotkeys.moveAndFollow)), layer: "base", kind: "action", label: `⇢Desk ${i}`, detail: `Move window to Desktop ${i} and follow`, condition: excl, color: COLORS.desktop, ref: { t: "desktop" } });
    }
    if (vd.hotkeys?.next) out.push({ source: "desktop", sourceLabel: "Virtual desktops", combo: normCombo(vd.hotkeys.next), layer: "base", kind: "action", label: "Next Desk", detail: "Next desktop", condition: excl, color: COLORS.desktop, ref: { t: "desktop" } });
    if (vd.hotkeys?.prev) out.push({ source: "desktop", sourceLabel: "Virtual desktops", combo: normCombo(vd.hotkeys.prev), layer: "base", kind: "action", label: "Prev Desk", detail: "Previous desktop", condition: excl, color: COLORS.desktop, ref: { t: "desktop" } });
  }

  // presets
  for (const p of presets) {
    const pc = kb.presets?.[p.id];
    if (!pc?.enabled) continue;
    const excl = pc.excludeProcesses?.length ? `except ${pc.excludeProcesses.length} apps` : null;
    for (const b of p.bindings) {
      const disabled = (pc.disabled ?? []).includes(b.id);
      const only = b.onlyProcesses.length ? `only in ${b.onlyProcesses.slice(0, 3).join(", ")}${b.onlyProcesses.length > 3 ? "…" : ""}` : null;
      const condition = [only, excl].filter(Boolean).join(" · ") || null;
      if (b.kind === "remap") {
        const l = remapLabel(b);
        out.push({ source: "preset", sourceLabel: `macOS · ${p.title}`, combo: canonicalKey(b.from ?? "") ?? b.from ?? "", layer: "base", ...l, detail: b.description, condition, disabled, color: COLORS.preset, ref: { t: "preset", preset: p.id, id: b.id } });
      } else {
        out.push({
          source: "preset",
          sourceLabel: `macOS · ${p.title}`,
          combo: normCombo(b.keys ?? ""),
          layer: "base",
          kind: b.send ? "send" : "action",
          label: b.send ? comboLabel(b.send).replace("Shift+Home, Backspace", "⌫ line") : shortAction(b.action, catalog),
          detail: b.description + (b.send ? ` — sends ${b.send}` : ""),
          condition,
          disabled,
          color: COLORS.preset,
          ref: { t: "preset", preset: p.id, id: b.id },
        });
      }
    }
  }
  return out;
}
