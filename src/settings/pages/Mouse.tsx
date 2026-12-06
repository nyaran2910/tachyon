/* eslint-disable @typescript-eslint/no-explicit-any */
import { useEffect, useState } from "react";
import { ArrowDown, ArrowDownLeft, ArrowDownRight, ArrowLeft, ArrowRight, ArrowUp, ArrowUpLeft, ArrowUpRight, Mouse as MouseIcon, Plus, RefreshCw, Trash2 } from "lucide-react";
import { useStore } from "../store";
import { api, type MouseDevice } from "../../shared/ipc";
import { Badge, Button, Card, NumberInput, Row, Select, Slider, TextInput, Toggle } from "../../shared/ui";
import { ActionPicker, describeAction } from "../ActionPicker";
import { DragAnywhereCard, ZonesCard } from "./Windows";

const DIRS: [string, typeof ArrowUp][] = [
  ["UpLeft", ArrowUpLeft], ["Up", ArrowUp], ["UpRight", ArrowUpRight],
  ["Left", ArrowLeft], ["", ArrowUp], ["Right", ArrowRight],
  ["DownLeft", ArrowDownLeft], ["Down", ArrowDown], ["DownRight", ArrowDownRight],
];

function matchLabel(m: any) {
  if (m?.default) return "All other mice";
  return [m?.nameContains && `“${m.nameContains}”`, m?.vid && `VID ${m.vid}`, m?.pid && `PID ${m.pid}`].filter(Boolean).join(" · ") || "(no match rule)";
}

function Profile({ i }: { i: number }) {
  const { cfg, update } = useStore();
  const p = cfg.mouse.devices[i];
  const set = (fn: (p: any) => void) => update((c) => fn(c.mouse.devices[i]));
  const ptr = p.pointer;
  const custom = ptr && ((ptr.curve?.length ?? 0) > 0 || (ptr.multiplier ?? 1) !== 1);
  return (
    <div className="rounded-xl border border-line bg-panel-2 p-3 flex flex-col gap-1">
      <div className="flex items-center gap-2">
        <MouseIcon size={16} className="text-fg" />
        <TextInput value={p.name ?? ""} placeholder="Profile name" width={200} onChange={(v) => set((x) => (x.name = v))} />
        <span className="text-[12px] text-muted">{matchLabel(p.match)}</span>
        <span className="flex-1" />
        <Button small kind="ghost" onClick={() => update((c) => c.mouse.devices.splice(i, 1))}>
          <Trash2 size={13} />
        </Button>
      </div>
      <Row label="Custom pointer settings" desc="Off = this mouse uses your normal Windows settings.">
        <Toggle value={!!ptr} onChange={(v) => set((x) => (v ? (x.pointer = { speed: 10, acceleration: true, multiplier: 1 }) : delete x.pointer))} />
      </Row>
      {ptr && (
        <>
          <Row label="Pointer speed" desc="Windows scale 1–20 (10 = default).">
            <Slider value={ptr.speed ?? 10} min={1} max={20} onChange={(v) => set((x) => (x.pointer.speed = v))} />
          </Row>
          <Row label="Acceleration" desc="Windows “Enhance pointer precision”.">
            <Toggle value={!!ptr.acceleration} disabled={custom} onChange={(v) => set((x) => (x.pointer.acceleration = v))} />
          </Row>
          <Row label="Raw multiplier (custom mode)" desc="≠ 1.0 switches to Tachyon's own linear 1:1 pipeline with this multiplier (acceleration off).">
            <NumberInput value={ptr.multiplier ?? 1} step={0.05} min={0.1} max={8} onChange={(v) => set((x) => (x.pointer.multiplier = v))} />
          </Row>
        </>
      )}
      <Row label="Custom scrolling">
        <Toggle value={!!p.scroll} onChange={(v) => set((x) => (v ? (x.scroll = { reverse: false, reverseHorizontal: false, speed: 1 }) : delete x.scroll))} />
      </Row>
      {p.scroll && (
        <>
          <Row label="Natural scrolling" desc="Reverse the vertical wheel (like macOS).">
            <Toggle value={!!p.scroll.reverse} onChange={(v) => set((x) => (x.scroll.reverse = v))} />
          </Row>
          <Row label="Reverse horizontal scrolling">
            <Toggle value={!!p.scroll.reverseHorizontal} onChange={(v) => set((x) => (x.scroll.reverseHorizontal = v))} />
          </Row>
          <Row label="Scroll speed">
            <Slider value={p.scroll.speed ?? 1} min={0.25} max={4} step={0.25} suffix="×" onChange={(v) => set((x) => (x.scroll.speed = v))} />
          </Row>
        </>
      )}
    </div>
  );
}

export function Mouse() {
  const { cfg, update, catalog } = useStore();
  const [mice, setMice] = useState<MouseDevice[]>([]);
  const [dir, setDir] = useState<string>("Up");
  const load = () => api.listMice().then(setMice);
  useEffect(() => {
    load();
  }, []);
  const g = cfg.mouse.gestures;
  const addProfile = (m?: MouseDevice) =>
    update((c) => {
      c.mouse.devices ??= [];
      const match = m ? { ...(m.vid ? { vid: m.vid } : {}), ...(m.pid ? { pid: m.pid } : {}), ...(!m.vid ? { nameContains: m.product ?? m.path } : {}) } : { default: true };
      const profile = { name: m?.product ?? "All mice", match, scroll: { reverse: false, reverseHorizontal: false, speed: 1 } };
      // keep the catch-all profile last
      const di = c.mouse.devices.findIndex((d: any) => d.match?.default);
      if (m && di >= 0) c.mouse.devices.splice(di, 0, profile);
      else c.mouse.devices.push(profile);
    });
  return (
    <div className="flex flex-col gap-4">
      <Card title="Mice" desc="Each mouse can have its own speed, acceleration and scrolling. Tachyon switches settings the moment a different mouse moves." right={<Toggle value={cfg.mouse.enabled} onChange={(v) => update((c) => (c.mouse.enabled = v))} />}>
        <div className="flex items-center gap-2 mb-2">
          <span className="text-[12.5px] text-muted flex-1">Connected devices</span>
          <Button small kind="ghost" onClick={load}>
            <RefreshCw size={13} /> Refresh
          </Button>
        </div>
        <div className="flex flex-col gap-1.5 mb-4">
          {mice.map((m) => (
            <div key={m.path} className="flex items-center gap-3 px-3 py-2 rounded-xl bg-panel-2">
              <MouseIcon size={16} className="text-muted" />
              <div className="flex-1 min-w-0">
                <div className="text-[13px] font-medium truncate">{m.product ?? "Unknown mouse"}</div>
                <div className="text-[11px] text-faint truncate font-mono">{m.vid ? `VID ${m.vid} · PID ${m.pid}` : m.path}</div>
              </div>
              {m.active && <Badge strong>in use</Badge>}
              <Button small onClick={() => addProfile(m)}>
                <Plus size={13} /> Profile
              </Button>
            </div>
          ))}
          {mice.length === 0 && <div className="text-[12.5px] text-muted">No mice found.</div>}
        </div>
        <div className="flex flex-col gap-2">
          {(cfg.mouse.devices ?? []).map((_: any, i: number) => (
            <Profile key={i} i={i} />
          ))}
          <div>
            <Button small onClick={() => addProfile()}>
              <Plus size={13} /> Profile for all other mice
            </Button>
          </div>
        </div>
      </Card>

      <Card title="Mouse gestures" desc="Hold the trigger and move the mouse in one of 8 directions." right={<Toggle value={g.enabled} onChange={(v) => update((c) => (c.mouse.gestures.enabled = v))} />}>
        <Row label="Trigger">
          <Select value={g.trigger} onChange={(v) => update((c) => (c.mouse.gestures.trigger = v))} options={[["Shift", "Hold Shift"], ["Ctrl", "Hold Ctrl"], ["Alt", "Hold Alt"], ["Win", "Hold Win"], ["RButton", "Right button drag"], ["MButton", "Middle button drag"]]} />
        </Row>
        <Row label="Minimum distance">
          <Slider value={g.thresholdPx} min={20} max={300} step={5} suffix="px" onChange={(v) => update((c) => (c.mouse.gestures.thresholdPx = v))} />
        </Row>
        <div className="flex gap-6 mt-3">
          <div className="grid grid-cols-3 gap-1.5 w-[260px] shrink-0">
            {DIRS.map(([d, Icon], i) =>
              d ? (
                <button
                  key={i}
                  onClick={() => setDir(d)}
                  className={`h-[74px] rounded-xl border flex flex-col items-center justify-center gap-1 px-1 ${dir === d ? "border-accent ring-1 ring-accent bg-panel" : "border-line bg-panel-2 hover:bg-panel-3"}`}
                >
                  <Icon size={18} className={g.bindings?.[d] ? "text-fg" : "text-faint"} />
                  <span className="text-[10.5px] leading-tight text-center line-clamp-2 text-muted">{g.bindings?.[d] ? describeAction(g.bindings[d], catalog) : "—"}</span>
                </button>
              ) : (
                <div key={i} className="h-[74px] rounded-full grid place-items-center text-faint">
                  <MouseIcon size={22} />
                </div>
              ),
            )}
          </div>
          <div className="flex-1 flex flex-col gap-2">
            <div className="font-medium">{dir}</div>
            <ActionPicker value={g.bindings?.[dir] ?? null} onChange={(a) => update((c) => ((c.mouse.gestures.bindings ??= {})[dir] = a))} catalog={catalog} />
            {g.bindings?.[dir] && (
              <div>
                <Button small kind="ghost" onClick={() => update((c) => delete c.mouse.gestures.bindings[dir])}>
                  <Trash2 size={13} /> Clear
                </Button>
              </div>
            )}
          </div>
        </div>
      </Card>
      <DragAnywhereCard />
      <ZonesCard />
    </div>
  );
}
