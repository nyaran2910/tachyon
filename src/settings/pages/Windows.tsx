/* eslint-disable @typescript-eslint/no-explicit-any */
import { Plus, Trash2 } from "lucide-react";
import { useStore } from "../store";
import { Button, Card, Row, Select, Slider, TextInput, Toggle, inputCls } from "../../shared/ui";

function zoneRects(l: any): { x: number; y: number; w: number; h: number }[] {
  if (!l) return [];
  if (l.type === "columns" || l.type === "rows") {
    const t = (l.ratios ?? []).reduce((a: number, b: number) => a + b, 0) || 1;
    let o = 0;
    return (l.ratios ?? []).map((r: number) => {
      const f = r / t;
      const z = l.type === "columns" ? { x: o, y: 0, w: f, h: 1 } : { x: 0, y: o, w: 1, h: f };
      o += f;
      return z;
    });
  }
  if (l.type === "grid") {
    const out = [];
    for (let y = 0; y < l.rows; y++) for (let x = 0; x < l.cols; x++) out.push({ x: x / l.cols, y: y / l.rows, w: 1 / l.cols, h: 1 / l.rows });
    return out;
  }
  return l.zones ?? [];
}

function ZonePreview({ layout, active }: { layout: any; active?: boolean }) {
  return (
    <div className={`relative w-[150px] h-[86px] rounded-xl border ${active ? "border-accent ring-1 ring-accent" : "border-line"} bg-panel-2 overflow-hidden`}>
      {zoneRects(layout).map((z, i) => (
        <div
          key={i}
          className="absolute rounded-[5px] bg-panel-3 border border-line grid place-items-center text-[10px] text-muted"
          style={{ left: `calc(${z.x * 100}% + 3px)`, top: `calc(${z.y * 100}% + 3px)`, width: `calc(${z.w * 100}% - 6px)`, height: `calc(${z.h * 100}% - 6px)` }}
        >
          {i + 1}
        </div>
      ))}
    </div>
  );
}

export function WindowOptions() {
  const { cfg, update } = useStore();
  const wm = cfg.windowManager;
  return (
    <Card title="Window management" desc="Snap, center, hide, move between displays — assign these to keys above (pick “Run action” → Window). Repeating a half shortcut cycles ½ → ⅔ → ⅓ when “cycle” is on.">
      <Row label="Gap between windows">
        <Slider value={wm.gap} min={0} max={40} suffix="px" onChange={(v) => update((c) => (c.windowManager.gap = v))} />
      </Row>
      <Row label="“Almost maximize” size">
        <Slider value={Math.round(wm.almostMaximizeRatio * 100)} min={50} max={100} suffix="%" onChange={(v) => update((c) => (c.windowManager.almostMaximizeRatio = v / 100))} />
      </Row>
      <Row label="Show hidden windows when Tachyon quits" desc="Windows hidden with “Hide Window” come back on exit (and after a crash, on next start).">
        <Toggle value={wm.restoreHiddenOnExit} onChange={(v) => update((c) => (c.windowManager.restoreHiddenOnExit = v))} />
      </Row>
    </Card>
  );
}

export function DragAnywhereCard() {
  const { cfg, update } = useStore();
  const wm = cfg.windowManager;
  return (
    <Card title="Move & resize anywhere" desc="Hold a modifier and drag anywhere inside a window to move it; right-drag to resize from the nearest corner." right={<Toggle value={wm.dragAnywhere.enabled} onChange={(v) => update((c) => (c.windowManager.dragAnywhere.enabled = v))} />}>
      <Row label="Modifier">
        <Select value={wm.dragAnywhere.modifier} onChange={(v) => update((c) => (c.windowManager.dragAnywhere.modifier = v))} options={["Win", "Alt", "Ctrl+Alt", "Ctrl+Win", "Alt+Shift"]} />
      </Row>
      <Row label="Right-drag resizes">
        <Toggle value={wm.dragAnywhere.resizeWithRightButton} onChange={(v) => update((c) => (c.windowManager.dragAnywhere.resizeWithRightButton = v))} />
      </Row>
    </Card>
  );
}

export function ZonesCard() {
  const { cfg, update } = useStore();
  const z = cfg.windowManager.zones;
  const defaultLayout = z.monitors?.default ?? Object.keys(z.layouts ?? {})[0];
  return (
    <Card title="Window zones" desc="While dragging a window, hold the activation key to show zones and drop the window into one. Hold the span key too to cover several zones." right={<Toggle value={z.enabled} onChange={(v) => update((c) => (c.windowManager.zones.enabled = v))} />}>
        <Row label="Activation key">
          <Select value={z.activationKey} onChange={(v) => update((c) => (c.windowManager.zones.activationKey = v))} options={["Shift", "Ctrl", "Alt", "Win"]} />
        </Row>
        <Row label="Span key">
          <Select value={z.spanKey} onChange={(v) => update((c) => (c.windowManager.zones.spanKey = v))} options={["Ctrl", "Shift", "Alt", "Win"]} />
        </Row>
        <div className="mt-3 text-[12.5px] text-muted mb-2">Layouts — click one to use it on all monitors</div>
        <div className="flex flex-wrap gap-3">
          {Object.entries<any>(z.layouts ?? {}).map(([name, l]) => (
            <div key={name} className="flex flex-col gap-1.5">
              <button onClick={() => update((c) => ((c.windowManager.zones.monitors ??= {}).default = name))}>
                <ZonePreview layout={l} active={defaultLayout === name} />
              </button>
              <div className="flex items-center gap-1">
                <span className={`text-[12px] flex-1 ${defaultLayout === name ? "text-fg font-semibold" : "text-muted"}`}>{name}</span>
                <button className="text-faint hover:text-bad" onClick={() => update((c) => delete c.windowManager.zones.layouts[name])}>
                  <Trash2 size={12} />
                </button>
              </div>
              {(l.type === "columns" || l.type === "rows") && (
                <input
                  className={`${inputCls} !h-7 w-[150px] font-mono text-[11px]`}
                  defaultValue={(l.ratios ?? []).join(" ")}
                  title="Ratios, e.g. 1 2 1"
                  onBlur={(e) => {
                    const r = e.target.value.split(/[\s,]+/).map(Number).filter((n) => n > 0);
                    if (r.length) update((c) => (c.windowManager.zones.layouts[name].ratios = r));
                  }}
                />
              )}
              {l.type === "grid" && (
                <div className="flex gap-1 items-center text-[11px] text-muted">
                  <input className={`${inputCls} !h-7 w-14`} type="number" min={1} max={8} value={l.cols} onChange={(e) => update((c) => (c.windowManager.zones.layouts[name].cols = Number(e.target.value)))} />×
                  <input className={`${inputCls} !h-7 w-14`} type="number" min={1} max={8} value={l.rows} onChange={(e) => update((c) => (c.windowManager.zones.layouts[name].rows = Number(e.target.value)))} />
                </div>
              )}
            </div>
          ))}
          <div className="flex flex-col gap-1.5">
            <button
              className="w-[150px] h-[86px] rounded-md border border-dashed border-line text-faint hover:text-fg grid place-items-center"
              onClick={() => {
                const name = prompt("Layout name")?.trim();
                if (name) update((c) => (c.windowManager.zones.layouts[name] = { type: "columns", ratios: [1, 1] }));
              }}
            >
              <Plus />
            </button>
          </div>
        </div>
        <div className="mt-4">
          <div className="text-[12.5px] text-muted mb-1">Per-monitor layouts (monitor device name such as DISPLAY2 → layout)</div>
          {Object.entries<any>(z.monitors ?? {})
            .filter(([k]) => k !== "default")
            .map(([mon, lay]) => (
              <div key={mon} className="flex items-center gap-2 py-1">
                <span className="font-mono text-[12px] w-32">{mon}</span>
                <Select value={lay} onChange={(v) => update((c) => (c.windowManager.zones.monitors[mon] = v))} options={Object.keys(z.layouts ?? {})} />
                <Button small kind="ghost" onClick={() => update((c) => delete c.windowManager.zones.monitors[mon])}>
                  <Trash2 size={13} />
                </Button>
              </div>
            ))}
          <AddMonitor layouts={Object.keys(z.layouts ?? {})} onAdd={(m, l) => update((c) => ((c.windowManager.zones.monitors ??= {})[m] = l))} />
        </div>
      </Card>
  );
}

function AddMonitor({ layouts, onAdd }: { layouts: string[]; onAdd: (m: string, l: string) => void }) {
  return (
    <div className="flex items-center gap-2 mt-1">
      <TextInput value="" placeholder="DISPLAY2" width={130} onChange={(v) => v && layouts[0] && onAdd(v.toUpperCase(), layouts[0])} />
      <span className="text-[11.5px] text-faint">type a monitor name and press Enter</span>
    </div>
  );
}
