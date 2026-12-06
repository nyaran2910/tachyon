/* eslint-disable @typescript-eslint/no-explicit-any */
import { useEffect, useMemo, useRef, useState } from "react";
import { Plus, Trash2, Keyboard as KbIcon } from "lucide-react";
import { useStore } from "../store";
import { api, on, type KeyEvent } from "../../shared/ipc";
import { MOD_ORDER, canonicalKey, comboLabel, formatCombo, keyLabel, modOfKey, normCombo, type Mod } from "../../shared/keys";
import { Badge, Button, KeyCapture, Select, TagInput, Toggle, inputCls } from "../../shared/ui";
import { ActionPicker } from "../ActionPicker";
import { LAYOUTS, pickLayout, type KeyDef } from "./layouts";
import { MARK_TITLES, collectBindings, type Binding } from "./bindings";

const MOD_VIEWS: { id: string; mods: Mod[]; label: string }[] = [
  { id: "", mods: [], label: "No modifier" },
  { id: "Alt", mods: ["Alt"], label: "Alt (⌘)" },
  { id: "Ctrl", mods: ["Ctrl"], label: "Ctrl" },
  { id: "Win", mods: ["Win"], label: "Win (⌥)" },
  { id: "Shift", mods: ["Shift"], label: "Shift" },
  { id: "Alt+Shift", mods: ["Alt", "Shift"], label: "Alt+Shift" },
  { id: "Ctrl+Alt", mods: ["Ctrl", "Alt"], label: "Ctrl+Alt" },
  { id: "Ctrl+Shift", mods: ["Ctrl", "Shift"], label: "Ctrl+Shift" },
  { id: "Ctrl+Alt+Shift", mods: ["Ctrl", "Alt", "Shift"], label: "Ctrl+Alt+Shift" },
  { id: "Hyper", mods: ["Hyper"], label: "Hyper" },
];

const PRIORITY: Record<string, number> = { remap: 0, user: 1, tool: 2, desktop: 3, preset: 4 };

type Placed = KeyDef & { x: number; y: number; h: number };

function place(rows: KeyDef[][]): Placed[] {
  const out: Placed[] = [];
  rows.forEach((r, ri) => {
    let x = 0;
    const y = ri === 0 ? 0 : ri + 0.25;
    for (const k of r) {
      if (k.sub === "__enter") {
        x += k.w;
        continue;
      }
      if (k.half === "top") out.push({ ...k, x, y, h: 0.5 });
      else if (k.half === "bottom") {
        out.push({ ...k, x, y: y + 0.5, h: 0.5 });
        x += k.w;
      } else {
        out.push({ ...k, x, y, h: k.tall ? 2 : 1 });
        x += k.w;
      }
    }
  });
  return out;
}

function whenFrom(mode: string, apps: string[]) {
  if (!apps.length || mode === "all") return undefined;
  return mode === "only" ? { process: apps } : { not: { process: apps } };
}
function whenMode(w: any): [string, string[]] {
  if (!w) return ["all", []];
  if (w.process?.length) return ["only", w.process];
  if (w.not?.process?.length) return ["except", w.not.process];
  return ["all", []];
}

function HotkeyForm({ initial, combo, onSave, onCancel }: { initial?: any; combo: string; onSave: (h: any) => void; onCancel: () => void }) {
  const { catalog } = useStore();
  const [mode, setMode] = useState<"send" | "action">(initial?.action ? "action" : "send");
  const [send, setSend] = useState<string>(initial?.send ?? "");
  const [action, setAction] = useState<any>(initial?.action ?? null);
  const [wm, setWm] = useState(whenMode(initial?.when));
  const ok = mode === "send" ? !!send : action != null;
  return (
    <div className="rounded-xl border border-line bg-panel-2 p-3 flex flex-col gap-2.5">
      <div className="flex items-center gap-2 text-[12.5px]">
        <span className="text-muted w-16">When</span> <Badge strong>{comboLabel(combo)}</Badge>
      </div>
      <div className="flex items-center gap-2 text-[12.5px]">
        <span className="text-muted w-16">Do</span>
        <Select value={mode} onChange={(v) => setMode(v as any)} options={[["send", "Send keys"], ["action", "Run action"]]} />
      </div>
      {mode === "send" ? (
        <div className="flex items-center gap-2 text-[12.5px]">
          <span className="text-muted w-16">Keys</span>
          <KeyCapture value={send} onChange={setSend} />
          <input className={`${inputCls} flex-1`} value={send} placeholder="or type: Shift+End, Ctrl+X" onChange={(e) => setSend(e.target.value)} />
        </div>
      ) : (
        <div className="flex items-start gap-2 text-[12.5px]">
          <span className="text-muted w-16 pt-1.5">Action</span>
          <ActionPicker value={action} onChange={setAction} catalog={catalog} />
        </div>
      )}
      <div className="flex items-start gap-2 text-[12.5px]">
        <span className="text-muted w-16 pt-1.5">Apps</span>
        <div className="flex-1 flex flex-col gap-1.5">
          <Select value={wm[0]} onChange={(v) => setWm([v, wm[1]])} options={[["all", "All apps"], ["only", "Only in…"], ["except", "All apps except…"]]} />
          {wm[0] !== "all" && <TagInput values={wm[1]} onChange={(v) => setWm([wm[0], v])} placeholder="chrome.exe, Code.exe…" />}
        </div>
      </div>
      <div className="flex gap-2 justify-end">
        <Button kind="ghost" small onClick={onCancel}>
          Cancel
        </Button>
        <Button
          kind="primary"
          small
          disabled={!ok}
          onClick={() => {
            const h: any = { keys: combo };
            if (mode === "send") h.send = send;
            else h.action = action;
            const w = whenFrom(wm[0], wm[1]);
            if (w) h.when = w;
            if (initial?.description) h.description = initial.description;
            onSave(h);
          }}
        >
          Save shortcut
        </Button>
      </div>
    </div>
  );
}

function RemapForm({ initial, keyName, layers, onSave, onCancel }: { initial?: any; keyName: string; layers: string[]; onSave: (r: any) => void; onCancel: () => void }) {
  const [mode, setMode] = useState<string>(initial?.tap ? "taphold" : initial?.to && /^(none|disabled)$/i.test(initial.to) ? "disable" : "key");
  const [to, setTo] = useState<string>(initial?.to ?? "");
  const [tap, setTap] = useState<string>(initial?.tap ?? "");
  const [hold, setHold] = useState<string>(initial?.hold ?? "");
  const holdOpts: [string, string][] = [["", "Choose…"], ["Ctrl", "Ctrl"], ["Shift", "Shift"], ["Alt", "Alt"], ["LWin", "Win"], ["Hyper", "Hyper (Ctrl+Alt+Shift+Win)"], ...layers.map((l) => [`layer:${l}`, `Layer: ${l}`] as [string, string])];
  return (
    <div className="rounded-xl border border-line bg-panel-2 p-3 flex flex-col gap-2.5 text-[12.5px]">
      <div className="flex items-center gap-2">
        <span className="text-muted w-16">Key</span> <Badge strong>{keyLabel(keyName)}</Badge>
      </div>
      <div className="flex items-center gap-2">
        <span className="text-muted w-16">Becomes</span>
        <Select value={mode} onChange={setMode} options={[["key", "Another key"], ["taphold", "Tap / Hold"], ["disable", "Nothing (disable)"]]} />
      </div>
      {mode === "key" && (
        <div className="flex items-center gap-2">
          <span className="text-muted w-16">Key</span>
          <KeyCapture value={to} onChange={setTo} allowModifierOnly />
          <Select value={holdOpts.some(([v]) => v === to) ? to : ""} onChange={(v) => v && setTo(v)} options={holdOpts} width={170} />
        </div>
      )}
      {mode === "taphold" && (
        <>
          <div className="flex items-center gap-2">
            <span className="text-muted w-16">Tap</span>
            <KeyCapture value={tap} onChange={setTap} />
          </div>
          <div className="flex items-center gap-2">
            <span className="text-muted w-16">Hold</span>
            <Select value={hold} onChange={setHold} options={holdOpts} width={220} />
          </div>
        </>
      )}
      <div className="flex gap-2 justify-end">
        <Button kind="ghost" small onClick={onCancel}>
          Cancel
        </Button>
        <Button
          kind="primary"
          small
          disabled={mode === "key" ? !to : mode === "taphold" ? !tap || !hold : false}
          onClick={() => onSave(mode === "disable" ? { from: keyName, to: "None" } : mode === "key" ? { from: keyName, to } : { from: keyName, tap, hold })}
        >
          Save remap
        </Button>
      </div>
    </div>
  );
}

export function KeyboardEditor() {
  const { cfg, update, state, catalog } = useStore();
  const [modView, setModView] = useState("");
  const [layer, setLayer] = useState("base");
  const [sel, setSel] = useState<string | null>("C");
  const [pressed, setPressed] = useState<Set<string>>(new Set());
  const [follow, setFollow] = useState(true);
  const [editing, setEditing] = useState<null | { t: "hotkey" | "remap"; index?: number }>(null);
  const editingRef = useRef(editing);
  editingRef.current = editing;
  const layout = pickLayout(cfg.keyboard?.layout ?? "keychron-b1-pro", state.keyboardKind);
  const placed = useMemo(() => place(layout.rows), [layout]);
  const all = useMemo(() => collectBindings(cfg, state.presets, catalog), [cfg, state.presets, catalog]);
  const layers = Object.keys(cfg.keyboard?.layers ?? {});
  const mods = MOD_VIEWS.find((m) => m.id === modView)?.mods ?? [];

  useEffect(() => {
    api.setKeyTester(true);
    const held = new Set<string>();
    const un = on<KeyEvent>("key-event", (e) => {
      const n = canonicalKey(e.name) ?? e.name;
      if (e.down) held.add(n);
      else held.delete(n);
      setPressed(new Set(held));
      const typing = ["INPUT", "TEXTAREA", "SELECT"].includes(document.activeElement?.tagName ?? "");
      if (follow && !editingRef.current && !typing && e.down && !modOfKey(n)) {
        setSel(n);
        const ms = MOD_ORDER.filter((m) => [...held].some((h) => modOfKey(h) === m));
        const id = ms.join("+");
        setModView(MOD_VIEWS.some((v) => v.id === id) ? id : "");
        setEditing(null);
      }
    });
    return () => {
      un();
      api.setKeyTester(false);
    };
  }, [follow]);

  const bindingsFor = (keyName: string): Binding[] => {
    if (!keyName) return [];
    const res: Binding[] = [];
    if (mods.length === 0) res.push(...all.filter((b) => (b.source === "remap" || (b.source === "preset" && (b.kind === "remap" || b.kind === "taphold" || b.kind === "disable"))) && b.combo === keyName && b.layer === layer));
    const combo = formatCombo({ mods, key: canonicalKey(keyName) ?? keyName });
    res.push(...all.filter((b) => b.source !== "remap" && !(b.source === "preset" && (b.kind === "remap" || b.kind === "taphold")) && b.combo === combo && b.layer === layer));
    return res.sort((a, b) => PRIORITY[a.source] - PRIORITY[b.source]);
  };

  const selected = sel ? bindingsFor(sel) : [];
  const selCombo = sel ? formatCombo({ mods, key: canonicalKey(sel) ?? sel }) : "";

  // config mutations
  const hotkeysOf = (c: any) => (layer === "base" ? (c.keyboard.hotkeys ??= []) : ((c.keyboard.layers[layer].hotkeys ??= [])));
  const remapsOf = (c: any) => (layer === "base" ? (c.keyboard.remaps ??= []) : ((c.keyboard.layers[layer].remaps ??= [])));
  const saveHotkey = (h: any, index?: number) =>
    update((c) => {
      const list = hotkeysOf(c);
      if (index == null) list.unshift(h);
      else list[index] = h;
    });
  const delHotkey = (index: number) => update((c) => hotkeysOf(c).splice(index, 1));
  const saveRemap = (r: any, index?: number) =>
    update((c) => {
      const list = remapsOf(c);
      if (index == null) list.unshift(r);
      else list[index] = r;
    });
  const delRemap = (index: number) => update((c) => remapsOf(c).splice(index, 1));
  const togglePreset = (preset: string, id: string, enable: boolean) =>
    update((c) => {
      const p = (c.keyboard.presets[preset] ??= { enabled: true, excludeProcesses: [], disabled: [] });
      p.disabled = (p.disabled ?? []).filter((x: string) => x !== id);
      if (!enable) p.disabled.push(id);
    });

  const U = 100 / layout.width;
  const rowsH = 6.25;

  return (
    <div className="flex flex-col gap-4">
      <div className="flex flex-wrap items-center gap-2">
        <div className="flex gap-1 p-1 rounded-full bg-panel-2 border border-line">
          {["base", ...layers].map((l) => (
            <button key={l} onClick={() => setLayer(l)} className={`px-3 h-7 rounded-full text-[12.5px] ${layer === l ? "bg-accent text-accent-fg" : "text-muted hover:text-fg"}`}>
              {l === "base" ? "Base layer" : `Layer: ${l}`}
            </button>
          ))}
          <button
            className="px-2 h-7 rounded-md text-muted hover:text-fg"
            title="Add layer"
            onClick={() => {
              const name = prompt("New layer name (e.g. nav)")?.trim();
              if (name) update((c) => ((c.keyboard.layers ??= {})[name] = { remaps: [], hotkeys: [] }));
            }}
          >
            <Plus size={14} />
          </button>
        </div>
        <span className="flex-1" />
        <label className="flex items-center gap-2 text-[12.5px] text-muted">
          <Toggle value={follow} onChange={setFollow} /> Select key by pressing it
        </label>
        <Select
          value={cfg.keyboard?.layout ?? "keychron-b1-pro"}
          onChange={(v) => update((c) => (c.keyboard.layout = v))}
          options={[["keychron-b1-pro", `Keychron B1 Pro (auto: ${state.keyboardKind.toUpperCase()})`], ...LAYOUTS.map((l) => [l.id, l.title] as [string, string])]}
        />
      </div>

      <div className="flex flex-wrap gap-1.5">
        {MOD_VIEWS.map((m) => (
          <button
            key={m.id}
            onClick={() => {
              setModView(m.id);
              setEditing(null);
            }}
            className={`px-3 h-7 rounded-full text-[12.5px] border ${modView === m.id ? "border-transparent bg-accent text-accent-fg" : "border-line text-muted hover:text-fg"}`}
          >
            {m.label}
          </button>
        ))}
      </div>

      <div className="rounded-[22px] p-4 bg-panel-2 border border-line">
        <div className="relative w-full" style={{ aspectRatio: `${layout.width} / ${rowsH}` }}>
          {placed.map((k, i) => {
            const isMod = mods.some((m) => modOfKey(k.name ?? "") === m) || (mods.includes("Hyper") && false);
            const b = k.name ? bindingsFor(k.name).filter((x) => !x.disabled) : [];
            const top = b[0];
            const isSel = sel === k.name && !!k.name;
            const isDown = !!k.name && pressed.has(k.name);
            const color = top?.color;
            return (
              <button
                key={i}
                disabled={!k.name}
                onClick={() => {
                  if (!k.name) return;
                  setSel(k.name);
                  setEditing(null);
                }}
                className="absolute p-[2px]"
                style={{ left: `${k.x * U}%`, top: `${(k.y / rowsH) * 100}%`, width: `${k.w * U}%`, height: `${(k.h / rowsH) * 100}%` }}
              >
                <div
                  className={`w-full h-full rounded-[8px] border relative overflow-hidden flex flex-col items-center justify-center text-center transition-all ${isSel ? "ring-2 ring-accent" : ""} ${isDown ? "translate-y-[1px]" : ""}`}
                  style={{
                    background: isMod || isDown ? "var(--accent-soft)" : top ? "var(--key-on)" : "var(--key)",
                    borderColor: isDown ? "var(--accent)" : "var(--key-edge)",
                    boxShadow: top ? "inset 0 -2px 0 rgba(0,0,0,.12), 0 1px 2px rgba(0,0,0,.08)" : "inset 0 -2px 0 rgba(0,0,0,.10)",
                    opacity: k.name ? 1 : 0.4,
                  }}
                >
                  <span className="absolute top-[3px] left-[5px] text-[9px] leading-none text-faint">{k.sub && k.sub !== "__enter" ? k.sub : ""}</span>
                  {top ? (
                    <>
                      <span className="text-[8.5px] leading-none text-faint absolute top-[3px] right-[5px]">{k.label}</span>
                      <span className="text-[10.5px] leading-tight font-semibold px-0.5 line-clamp-2 text-fg">{top.label}</span>
                      <span className="absolute bottom-[2px] left-[5px] text-[9px] leading-none text-muted">{color}</span>
                    </>
                  ) : (
                    <span className={`text-[11px] ${k.h < 1 ? "text-[9px]" : ""} ${isMod ? "text-fg font-semibold" : "text-muted"}`}>{k.label}</span>
                  )}
                  {b.length > 1 && <span className="absolute bottom-[3px] right-[5px] w-1.5 h-1.5 rounded-full bg-muted" title="More bindings (app-specific)" />}
                </div>
              </button>
            );
          })}
        </div>
        <div className="flex flex-wrap gap-4 mt-3 text-[11.5px] text-muted">
          {MARK_TITLES.map(([m, l]) => (
            <span key={l} className="flex items-center gap-1.5">
              <span className="text-fg">{m}</span>
              {l}
            </span>
          ))}
          <span className="flex items-center gap-1.5">
            <span className="w-2.5 h-2.5 rounded-sm border-2 border-accent" />
            Pressed now
          </span>
        </div>
      </div>

      {sel && (
        <div className="rounded-2xl border border-line bg-panel-2 p-4 flex flex-col gap-3">
          <div className="flex items-center gap-2">
            <KbIcon size={16} className="text-fg" />
            <span className="font-semibold">{mods.length ? comboLabel(selCombo) : keyLabel(sel)}</span>
            <span className="text-[12px] text-muted">{layer !== "base" ? `in layer ${layer}` : ""}</span>
            <span className="flex-1" />
            {mods.length === 0 && (
              <Button small onClick={() => setEditing({ t: "remap" })}>
                <Plus size={13} /> Remap key
              </Button>
            )}
            <Button small kind="primary" onClick={() => setEditing({ t: "hotkey" })}>
              <Plus size={13} /> Add shortcut for {comboLabel(selCombo)}
            </Button>
          </div>

          {editing?.t === "hotkey" && (
            <HotkeyForm
              key={`h${editing.index}`}
              combo={selCombo}
              initial={editing.index != null ? hotkeysOf(cfg)[editing.index] : undefined}
              onCancel={() => setEditing(null)}
              onSave={(h) => {
                saveHotkey(h, editing.index);
                setEditing(null);
              }}
            />
          )}
          {editing?.t === "remap" && (
            <RemapForm
              key={`r${editing.index}`}
              keyName={sel}
              layers={layers}
              initial={editing.index != null ? remapsOf(cfg)[editing.index] : undefined}
              onCancel={() => setEditing(null)}
              onSave={(r) => {
                saveRemap(r, editing.index);
                setEditing(null);
              }}
            />
          )}

          {selected.length === 0 && !editing && <div className="text-[13px] text-muted">No binding — the key works normally.</div>}
          {selected.map((b, i) => {
            const active = !b.disabled && selected.findIndex((x) => !x.disabled) === i;
            return (
              <div key={i} className={`flex items-center gap-3 px-3 py-2 rounded-xl border ${active ? "border-line bg-panel" : "border-transparent"} ${b.disabled ? "opacity-50" : ""}`}>
                <span className="w-5 text-center text-fg">{b.color}</span>
                <div className="flex-1 min-w-0">
                  <div className="text-[13px] font-medium">{b.detail}</div>
                  <div className="text-[11.5px] text-muted flex gap-2 flex-wrap">
                    <span>{b.sourceLabel}</span>
                    {b.condition && <span>· {b.condition}</span>}
                    {active && <Badge strong>active</Badge>}
                    {!active && !b.disabled && i > 0 && <span>· shadowed or app-specific</span>}
                  </div>
                </div>
                {b.ref.t === "preset" && (
                  <Toggle value={!b.disabled} onChange={(v) => togglePreset((b.ref as any).preset, (b.ref as any).id, v)} />
                )}
                {b.ref.t === "userHotkey" && (
                  <>
                    <Button small kind="ghost" onClick={() => setEditing({ t: "hotkey", index: (b.ref as any).index })}>
                      Edit
                    </Button>
                    <Button small kind="ghost" onClick={() => delHotkey((b.ref as any).index)}>
                      <Trash2 size={13} />
                    </Button>
                  </>
                )}
                {b.ref.t === "userRemap" && (
                  <>
                    <Button small kind="ghost" onClick={() => setEditing({ t: "remap", index: (b.ref as any).index })}>
                      Edit
                    </Button>
                    <Button small kind="ghost" onClick={() => delRemap((b.ref as any).index)}>
                      <Trash2 size={13} />
                    </Button>
                  </>
                )}
                {b.ref.t === "tool" && <span className="text-[11.5px] text-faint">Change in Launchers</span>}
                {b.ref.t === "desktop" && <span className="text-[11.5px] text-faint">Change in Desktops</span>}
              </div>
            );
          })}
        </div>
      )}
    </div>
  );
}

export { normCombo };
