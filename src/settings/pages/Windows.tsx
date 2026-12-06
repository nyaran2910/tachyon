/* eslint-disable @typescript-eslint/no-explicit-any */
import { useEffect, useState } from "react";
import { Monitor, Plus, RefreshCw, Sparkles, Trash2 } from "lucide-react";
import { useStore } from "../store";
import { api, type MonitorDetail } from "../../shared/ipc";
import { Badge, Button, Card, Row, Select, Slider, Toggle, inputCls } from "../../shared/ui";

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

function fallbackLayout(name: string) {
  switch (name) {
    case "rows2":
      return { type: "rows", ratios: [1, 1] };
    case "rows3":
      return { type: "rows", ratios: [1, 1, 1] };
    case "halves":
      return { type: "columns", ratios: [1, 1] };
    case "grid":
      return { type: "grid", cols: 2, rows: 2 };
    default:
      return { type: "columns", ratios: [1, 1, 1] };
  }
}

function ZonePreview({
  layout,
  active,
  portrait,
  size = "md",
}: {
  layout: any;
  active?: boolean;
  portrait?: boolean;
  size?: "sm" | "md";
}) {
  const dims =
    size === "sm"
      ? portrait
        ? "w-[56px] h-[94px]"
        : "w-[110px] h-[64px]"
      : portrait
        ? "w-[86px] h-[140px]"
        : "w-[144px] h-[84px]";
  return (
    <div className={`relative ${dims} rounded-xl border shrink-0 ${active ? "border-accent ring-1 ring-accent" : "border-line"} bg-panel-2 overflow-hidden`}>
      {zoneRects(layout).map((z, i) => (
        <div
          key={i}
          className="absolute rounded-[4px] bg-panel-3 border border-line grid place-items-center text-[10px] text-muted"
          style={{
            left: `calc(${z.x * 100}% + 2px)`,
            top: `calc(${z.y * 100}% + 2px)`,
            width: `calc(${z.w * 100}% - 4px)`,
            height: `calc(${z.h * 100}% - 4px)`,
          }}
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
    <Card title="Window management" desc="Snap, center, hide, move between displays — assign these in Keyboard Rules (Run action → Window).">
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
    <Card
      title="Move & resize anywhere"
      desc="Hold a modifier and drag anywhere inside a window to move it; right-drag to resize from the nearest corner."
      right={<Toggle value={wm.dragAnywhere.enabled} onChange={(v) => update((c) => (c.windowManager.dragAnywhere.enabled = v))} />}
    >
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
  const [monitors, setMonitors] = useState<MonitorDetail[]>([]);
  const [adding, setAdding] = useState(false);
  const [newName, setNewName] = useState("");
  const [newType, setNewType] = useState<"columns" | "rows" | "grid">("columns");

  const loadMonitors = () => api.listMonitors().then(setMonitors).catch(() => setMonitors([]));
  useEffect(() => {
    loadMonitors();
  }, []);

  const layoutNames = Object.keys(z.layouts ?? {});
  const defaultLayout = z.monitors?.default ?? "auto";

  const createLayout = () => {
    const n = newName.trim();
    if (!n) return;
    update((c) => {
      c.windowManager.zones.layouts ??= {};
      c.windowManager.zones.layouts[n] =
        newType === "columns"
          ? { type: "columns", ratios: [1, 1] }
          : newType === "rows"
            ? { type: "rows", ratios: [1, 1] }
            : { type: "grid", cols: 2, rows: 2 };
    });
    setNewName("");
    setAdding(false);
  };

  return (
    <Card
      title="Window zones"
      desc="Snap windows by dragging into display zones — automatically adapts to landscape, portrait, and ultrawide monitors."
      right={<Toggle value={z.enabled} onChange={(v) => update((c) => (c.windowManager.zones.enabled = v))} />}
    >
      {/* Clear 3-step guide */}
      <div className="grid grid-cols-1 sm:grid-cols-3 gap-2 mb-3">
        <div className="rounded-xl bg-panel-2 border border-line/70 px-3 py-2">
          <div className="text-[11px] font-semibold uppercase tracking-wide text-faint">1 · Drag window</div>
          <div className="text-[12px] text-muted mt-0.5">
            Drag any window by its title bar and hold <span className="kbd !text-fg">{z.activationKey}</span> to reveal zones.
          </div>
        </div>
        <div className="rounded-xl bg-panel-2 border border-line/70 px-3 py-2">
          <div className="text-[11px] font-semibold uppercase tracking-wide text-faint">2 · Span zones (optional)</div>
          <div className="text-[12px] text-muted mt-0.5">
            Hold <span className="kbd !text-fg">{z.spanKey}</span> too and drag across adjacent zones to merge them.
          </div>
        </div>
        <div className="rounded-xl bg-panel-2 border border-line/70 px-3 py-2">
          <div className="text-[11px] font-semibold uppercase tracking-wide text-faint">3 · Drop to snap</div>
          <div className="text-[12px] text-muted mt-0.5">Release the mouse button to fit the window into the highlighted area.</div>
        </div>
      </div>

      <Row label="Activation key" desc="Hold while dragging a window to show the zone overlay.">
        <Select value={z.activationKey} onChange={(v) => update((c) => (c.windowManager.zones.activationKey = v))} options={["Shift", "Ctrl", "Alt", "Win"]} />
      </Row>
      <Row label="Span multiple zones key" desc="Hold together with activation key to merge adjacent zones.">
        <Select value={z.spanKey} onChange={(v) => update((c) => (c.windowManager.zones.spanKey = v))} options={["Ctrl", "Shift", "Alt", "Win"]} />
      </Row>
      <Row label="Default layout for displays" desc="“Auto” picks rows for portrait monitors and columns for landscape/ultrawide monitors automatically.">
        <Select
          value={defaultLayout}
          onChange={(v) => update((c) => ((c.windowManager.zones.monitors ??= {}).default = v))}
          options={[["auto", "Auto (by display orientation)"], ...layoutNames.map((n): [string, string] => [n, n])]}
          width={230}
        />
      </Row>

      {/* Live detected monitors */}
      <div className="mt-4">
        <div className="flex items-center justify-between mb-2">
          <div className="text-[12.5px] font-medium flex items-center gap-1.5">
            <Monitor size={14} className="text-muted" /> Connected displays ({monitors.length})
          </div>
          <div className="flex items-center gap-1.5">
            <Button
              small
              kind="ghost"
              onClick={() =>
                update((c) => {
                  c.windowManager.zones.monitors = { default: "auto" };
                })
              }
            >
              <Sparkles size={12} /> Auto-fit all
            </Button>
            <Button small kind="ghost" onClick={loadMonitors}>
              <RefreshCw size={12} /> Refresh
            </Button>
          </div>
        </div>

        <div className="grid grid-cols-1 md:grid-cols-2 gap-2.5">
          {monitors.map((m) => {
            const assigned = z.monitors?.[m.name] ?? z.monitors?.[m.deviceName] ?? "";
            const effectiveName = !assigned || assigned === "auto" ? (defaultLayout === "auto" ? m.autoLayout : defaultLayout) : assigned;
            const effectiveLayout = z.layouts?.[effectiveName] ?? fallbackLayout(effectiveName);
            const isPortrait = m.orientation === "portrait";
            return (
              <div key={m.deviceName} className="rounded-xl border border-line bg-panel-2 p-3 flex items-center gap-3.5">
                <ZonePreview layout={effectiveLayout} portrait={isPortrait} size="sm" active />
                <div className="flex-1 min-w-0 flex flex-col gap-1.5">
                  <div className="flex items-center gap-1.5 flex-wrap">
                    <span className="font-medium text-[13px]">{m.name}</span>
                    {m.primary && <Badge strong>Primary</Badge>}
                    <Badge>{m.orientation}</Badge>
                  </div>
                  <div className="text-[11.5px] text-muted font-mono">
                    {m.width} × {m.height} · {Math.round((m.dpi / 96) * 100)}%
                  </div>
                  <Select
                    value={assigned || "auto"}
                    onChange={(v) =>
                      update((c) => {
                        c.windowManager.zones.monitors ??= { default: "auto" };
                        if (v === "auto") delete c.windowManager.zones.monitors[m.name];
                        else c.windowManager.zones.monitors[m.name] = v;
                      })
                    }
                    options={[
                      ["auto", `Auto (${m.autoLayout})`],
                      ...layoutNames.map((n): [string, string] => [n, n]),
                    ]}
                  />
                </div>
              </div>
            );
          })}
          {monitors.length === 0 && <div className="text-[12.5px] text-muted">No displays detected.</div>}
        </div>
      </div>

      {/* Layout presets & custom editor */}
      <div className="mt-5">
        <div className="flex items-center justify-between mb-2">
          <div className="text-[12.5px] font-medium">Available zone layouts</div>
          {!adding && (
            <Button small onClick={() => setAdding(true)}>
              <Plus size={12} /> New layout
            </Button>
          )}
        </div>

        {adding && (
          <div className="rounded-xl border border-line bg-panel-2 p-3 mb-3 flex items-center gap-2 flex-wrap">
            <input
              className={`${inputCls} w-40`}
              value={newName}
              placeholder="Layout name"
              onChange={(e) => setNewName(e.target.value)}
              onKeyDown={(e) => e.key === "Enter" && createLayout()}
            />
            <Select
              value={newType}
              onChange={(v) => setNewType(v as any)}
              options={[
                ["columns", "Columns (side by side)"],
                ["rows", "Rows (stacked for portrait)"],
                ["grid", "Grid (cols × rows)"],
              ]}
            />
            <Button small kind="primary" onClick={createLayout}>
              Create
            </Button>
            <Button small kind="ghost" onClick={() => setAdding(false)}>
              Cancel
            </Button>
          </div>
        )}

        <div className="flex flex-wrap gap-3">
          {Object.entries<any>(z.layouts ?? {}).map(([name, l]) => (
            <div key={name} className="flex flex-col gap-1.5">
              <ZonePreview layout={l} active={defaultLayout === name} portrait={l.type === "rows"} />
              <div className="flex items-center gap-1">
                <span className={`text-[12px] flex-1 ${defaultLayout === name ? "text-fg font-semibold" : "text-muted"}`}>{name}</span>
                <button
                  type="button"
                  className="text-faint hover:text-bad"
                  title="Delete layout"
                  onClick={() => update((c) => delete c.windowManager.zones.layouts[name])}
                >
                  <Trash2 size={12} />
                </button>
              </div>
              {(l.type === "columns" || l.type === "rows") && (
                <input
                  className={`${inputCls} !h-7 w-[144px] font-mono text-[11px]`}
                  defaultValue={(l.ratios ?? []).join(" ")}
                  title="Ratios, e.g. 1 2 1"
                  onBlur={(e) => {
                    const r = e.target.value
                      .split(/[\s,]+/)
                      .map(Number)
                      .filter((n) => n > 0);
                    if (r.length) update((c) => (c.windowManager.zones.layouts[name].ratios = r));
                  }}
                />
              )}
              {l.type === "grid" && (
                <div className="flex gap-1 items-center text-[11px] text-muted">
                  <input
                    className={`${inputCls} !h-7 w-14`}
                    type="number"
                    min={1}
                    max={8}
                    value={l.cols}
                    onChange={(e) => update((c) => (c.windowManager.zones.layouts[name].cols = Number(e.target.value)))}
                  />
                  ×
                  <input
                    className={`${inputCls} !h-7 w-14`}
                    type="number"
                    min={1}
                    max={8}
                    value={l.rows}
                    onChange={(e) => update((c) => (c.windowManager.zones.layouts[name].rows = Number(e.target.value)))}
                  />
                </div>
              )}
            </div>
          ))}
        </div>
      </div>
    </Card>
  );
}
