/* eslint-disable @typescript-eslint/no-explicit-any */
import { useEffect, useMemo, useState } from "react";
import { ChevronDown, ChevronRight, Hand, Layers, Mouse as MouseIcon, Plus, RefreshCw, Trash2 } from "lucide-react";
import { useStore } from "../store";
import { api, type MouseDevice } from "../../shared/ipc";
import { Badge, Button, Card, Kbd, KeyCapture, NumberInput, Row, Select, Slider, TagInput, TextInput, Toggle } from "../../shared/ui";
import { RuleOutputEditor, collectLayerNames, describeRuleOutput } from "../components/RuleOutputEditor";
import { GestureCompass } from "../components/GestureCompass";
import { DragAnywhereCard, ZonesCard } from "./Windows";

function uid(prefix: string) {
  return `${prefix}_${Date.now().toString(36)}_${Math.random().toString(36).slice(2, 6)}`;
}

const MOUSE_BUTTONS: [string, string][] = [
  ["XButton1", "Side 1 (Back / XButton1)"],
  ["XButton2", "Side 2 (Forward / XButton2)"],
  ["MButton", "Middle button"],
  ["RButton", "Right button"],
];

const CHORD_TRIGGERS: [string, string][] = [
  ["WheelUp", "Scroll Wheel Up"],
  ["WheelDown", "Scroll Wheel Down"],
  ["WheelLeft", "Scroll Wheel Left"],
  ["WheelRight", "Scroll Wheel Right"],
  ["LButton", "Left Click"],
  ["RButton", "Right Click"],
  ["MButton", "Middle Click"],
  ["XButton1", "Side 1 (XButton1)"],
  ["XButton2", "Side 2 (XButton2)"],
];

function buttonShort(b: string) {
  switch (b) {
    case "XButton1":
      return "Side 1";
    case "XButton2":
      return "Side 2";
    case "MButton":
      return "Middle";
    case "RButton":
      return "Right";
    default:
      return b;
  }
}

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
    <div className="rounded-xl border border-line bg-panel-2 p-3.5 flex flex-col gap-2">
      <div className="flex items-center gap-2">
        <MouseIcon size={16} className="text-fg" />
        <TextInput value={p.name ?? ""} placeholder="Profile name" width={200} onChange={(v) => set((x) => (x.name = v))} />
        <span className="text-[12px] text-muted">{matchLabel(p.match)}</span>
        <span className="flex-1" />
        <Button small kind="ghost" onClick={() => update((c) => c.mouse.devices.splice(i, 1))}>
          <Trash2 size={13} />
        </Button>
      </div>

      {/* Pointer / Cursor section — always prominent */}
      <div className="rounded-xl bg-panel border border-line/70 px-3 py-1">
        <Row label={<span className="font-medium">Cursor speed & pointer</span>} desc="Turn off only if you want Windows default settings for this mouse.">
          <Toggle
            value={!!ptr}
            onChange={(v) => set((x) => (v ? (x.pointer = { speed: 10, acceleration: true, multiplier: 1 }) : delete x.pointer))}
          />
        </Row>
        {ptr && (
          <>
            <Row label="Cursor speed" desc="Windows pointer speed 1–20 (10 = Windows default).">
              <Slider value={ptr.speed ?? 10} min={1} max={20} onChange={(v) => set((x) => (x.pointer.speed = v))} />
            </Row>
            <Row label="Acceleration" desc="Windows “Enhance pointer precision”.">
              <Toggle value={!!ptr.acceleration} disabled={custom} onChange={(v) => set((x) => (x.pointer.acceleration = v))} />
            </Row>
            <Row label="Raw multiplier (linear mode)" desc="≠ 1.0 applies Tachyon's 1:1 linear scaling (turns Windows acceleration off).">
              <NumberInput value={ptr.multiplier ?? 1} step={0.05} min={0.1} max={8} onChange={(v) => set((x) => (x.pointer.multiplier = v))} />
            </Row>
          </>
        )}
      </div>

      {/* Scrolling section */}
      <div className="rounded-xl bg-panel border border-line/70 px-3 py-1">
        <Row label={<span className="font-medium">Scrolling</span>}>
          <Toggle
            value={!!p.scroll}
            onChange={(v) => set((x) => (v ? (x.scroll = { reverse: false, reverseHorizontal: false, speed: 1 }) : delete x.scroll))}
          />
        </Row>
        {p.scroll && (
          <>
            <Row label="Scroll speed">
              <Slider value={p.scroll.speed ?? 1} min={0.25} max={4} step={0.25} suffix="×" onChange={(v) => set((x) => (x.scroll.speed = v))} />
            </Row>
            <Row label="Natural scrolling" desc="Reverse the vertical scroll wheel (macOS style).">
              <Toggle value={!!p.scroll.reverse} onChange={(v) => set((x) => (x.scroll.reverse = v))} />
            </Row>
            <Row label="Reverse horizontal scrolling">
              <Toggle value={!!p.scroll.reverseHorizontal} onChange={(v) => set((x) => (x.scroll.reverseHorizontal = v))} />
            </Row>
          </>
        )}
      </div>
    </div>
  );
}

function MouseButtonRuleCard({
  idx,
  rule,
  layers,
  expanded,
  onToggleExpand,
}: {
  idx: number;
  rule: any;
  layers: string[];
  expanded: boolean;
  onToggleExpand: () => void;
}) {
  const { update, catalog } = useStore();
  const patch = (fn: (r: any) => void) =>
    update((c) => {
      const r = c.mouse.buttonRules?.[idx];
      if (r) fn(r);
    });

  const moveMode = rule.onMove?.mode ?? "none";
  const moveSummary =
    moveMode === "pan"
      ? "Pan scroll"
      : moveMode === "gesture"
        ? `Gesture (${Object.keys(rule.onMove?.bindings ?? {}).length})`
        : moveMode === "windowMove"
          ? "Move window"
          : moveMode === "windowResize"
            ? "Resize window"
            : null;
  const tapSummary = rule.onTap ? describeRuleOutput(rule.onTap, catalog) : `Normal ${buttonShort(rule.button)}`;
  const chordCount = (rule.chords ?? []).length;

  return (
    <div className={`rounded-xl border transition-colors ${expanded ? "border-accent/50 bg-panel" : "border-line bg-panel-2"} ${rule.enabled === false ? "opacity-55" : ""}`}>
      <div className="flex items-center gap-2.5 px-3 py-2.5">
        <Toggle value={rule.enabled !== false} onChange={(v) => patch((r) => (r.enabled = v))} />
        <button type="button" onClick={onToggleExpand} className="text-muted hover:text-fg">
          {expanded ? <ChevronDown size={15} /> : <ChevronRight size={15} />}
        </button>
        <button type="button" onClick={onToggleExpand} className="flex-1 min-w-0 flex items-center gap-2 text-left flex-wrap">
          <span className="inline-flex items-center gap-1">
            {rule.modifier && (
              <>
                <Kbd combo={rule.modifier} />
                <span className="text-faint text-[11px]">+</span>
              </>
            )}
            <Badge strong>{buttonShort(rule.button)}</Badge>
          </span>
          <span className="text-faint text-[12px]">→</span>
          <Badge>Tap: {tapSummary}</Badge>
          {moveSummary && <Badge strong>Drag: {moveSummary}</Badge>}
          {rule.holdLayer && <Badge strong>Layer: {rule.holdLayer}</Badge>}
          {chordCount > 0 && <Badge>{chordCount} {chordCount === 1 ? "chord" : "chords"}</Badge>}
          {rule.name && <span className="text-[12px] text-muted truncate">· {rule.name}</span>}
        </button>
        <Button small kind="ghost" onClick={() => update((c) => c.mouse.buttonRules.splice(idx, 1))}>
          <Trash2 size={13} />
        </Button>
      </div>

      {expanded && (
        <div className="px-4 pb-4 pt-2 border-t border-line/60 flex flex-col gap-3.5">
          {/* Trigger header */}
          <div className="grid grid-cols-1 md:grid-cols-3 gap-3">
            <div>
              <div className="text-[11.5px] text-muted mb-1">Mouse button</div>
              <Select value={rule.button} onChange={(v) => patch((r) => (r.button = v))} options={MOUSE_BUTTONS} />
            </div>
            <div>
              <div className="text-[11.5px] text-muted mb-1">Optional modifier / key (e.g. F13, Ctrl)</div>
              <KeyCapture
                value={rule.modifier ?? ""}
                allowModifierOnly
                onChange={(v) => patch((r) => (v ? (r.modifier = v) : delete r.modifier))}
                placeholder="Any (no modifier)"
              />
            </div>
            <div>
              <div className="text-[11.5px] text-muted mb-1">Label</div>
              <TextInput value={rule.name ?? ""} placeholder="e.g. Side button pan & chords" width={220} onChange={(v) => patch((r) => (v ? (r.name = v) : delete r.name))} />
            </div>
          </div>

          {/* Branch 1: Quick Tap */}
          <div className="rounded-xl bg-panel-2 border border-line/70 p-3 flex flex-col gap-2">
            <div className="flex items-center justify-between flex-wrap gap-2">
              <div>
                <div className="text-[12.5px] font-medium">1 · Quick tap (without moving or chording)</div>
                <div className="text-[11.5px] text-muted">Released within the tap threshold without dragging or pressing another key/button.</div>
              </div>
              <div className="flex items-center gap-1.5 text-[12px] text-muted">
                <span>Tap window</span>
                <NumberInput value={rule.tapMs ?? 250} min={80} max={1000} step={25} width={74} onChange={(v) => patch((r) => (r.tapMs = v))} />
                <span>ms</span>
              </div>
            </div>
            <RuleOutputEditor
              value={rule.onTap}
              onChange={(v) => patch((r) => (v ? (r.onTap = v) : delete r.onTap))}
              catalog={catalog}
              layers={layers}
              allowUnset
              unsetLabel={`Normal ${buttonShort(rule.button)} click (pass through)`}
              allowLayerHold={false}
              allowKeyRemap={false}
            />
          </div>

          {/* Branch 2: Hold + Move */}
          <div className="rounded-xl bg-panel-2 border border-line/70 p-3 flex flex-col gap-3">
            <div className="flex items-center justify-between flex-wrap gap-2">
              <div>
                <div className="text-[12.5px] font-medium">2 · Hold & move mouse</div>
                <div className="text-[11.5px] text-muted">What happens when you hold this button and move the cursor.</div>
              </div>
              <div className="flex gap-1 p-0.5 rounded-full bg-panel border border-line">
                {(
                  [
                    ["none", "Off"],
                    ["pan", "Pan scroll"],
                    ["gesture", "8-Dir Gesture"],
                    ["windowMove", "Move Window"],
                    ["windowResize", "Resize Window"],
                  ] as const
                ).map(([m, label]) => (
                  <button
                    key={m}
                    type="button"
                    onClick={() =>
                      patch((r) => {
                        if (m === "none") r.onMove = { mode: "none" };
                        else if (m === "pan") r.onMove = { mode: "pan", speed: 1.0, reverse: true, horizontal: true, lockCursor: true };
                        else if (m === "gesture") r.onMove = { mode: "gesture", thresholdPx: 60, bindings: r.onMove?.bindings ?? {} };
                        else r.onMove = { mode: m };
                      })
                    }
                    className={`px-2.5 h-6 rounded-full text-[11.5px] ${moveMode === m ? "bg-accent text-accent-fg" : "text-muted hover:text-fg"}`}
                  >
                    {label}
                  </button>
                ))}
              </div>
            </div>

            {moveMode === "pan" && (
              <div className="flex flex-col">
                <Row label="Pan sensitivity">
                  <Slider value={rule.onMove.speed ?? 1} min={0.2} max={4} step={0.1} suffix="×" onChange={(v) => patch((r) => (r.onMove.speed = v))} />
                </Row>
                <Row label="Grab-the-page direction" desc="Drag down to pull the page down (natural pan).">
                  <Toggle value={rule.onMove.reverse !== false} onChange={(v) => patch((r) => (r.onMove.reverse = v))} />
                </Row>
                <Row label="Horizontal panning">
                  <Toggle value={rule.onMove.horizontal !== false} onChange={(v) => patch((r) => (r.onMove.horizontal = v))} />
                </Row>
                <Row label="Lock cursor in place while panning" desc="Keeps the pointer over the scrolled area so it never drifts away.">
                  <Toggle value={rule.onMove.lockCursor !== false} onChange={(v) => patch((r) => (r.onMove.lockCursor = v))} />
                </Row>
                <Row label="Drag start threshold">
                  <NumberInput value={rule.dragThresholdPx ?? 8} min={2} max={40} width={72} onChange={(v) => patch((r) => (r.dragThresholdPx = v))} /> px
                </Row>
              </div>
            )}

            {moveMode === "gesture" && (
              <div className="flex flex-col gap-3">
                <Row label="Minimum gesture distance">
                  <Slider value={rule.onMove.thresholdPx ?? 60} min={20} max={300} step={5} suffix="px" onChange={(v) => patch((r) => (r.onMove.thresholdPx = v))} />
                </Row>
                <GestureCompass
                  bindings={rule.onMove.bindings ?? {}}
                  onChange={(next) => patch((r) => (r.onMove.bindings = next))}
                  catalog={catalog}
                />
              </div>
            )}
          </div>

          {/* Branch 3: Hold + Simultaneous Chords & Layer */}
          <div className="rounded-xl bg-panel-2 border border-line/70 p-3 flex flex-col gap-3">
            <div className="flex items-center justify-between">
              <div>
                <div className="text-[12.5px] font-medium">3 · Hold + press key / wheel / button (Chords & Layer)</div>
                <div className="text-[11.5px] text-muted">Trigger simultaneous combos or unlock a full keyboard layer while holding this button.</div>
              </div>
              <Button
                small
                onClick={() =>
                  patch((r) => {
                    r.chords ??= [];
                    r.chords.push({ with: "WheelUp", output: { kind: "send", keys: "VolumeUp" } });
                  })
                }
              >
                <Plus size={12} /> Add chord
              </Button>
            </div>

            <Row label={<span className="flex items-center gap-1.5"><Layers size={13} /> Hold keyboard layer</span>} desc="Activate a named Keyboard layer while this mouse button is held down.">
              <input
                list="tachyon-mouse-layers"
                className="bg-panel border border-line rounded-lg px-2.5 h-8 text-[13px] w-44 outline-none"
                value={rule.holdLayer ?? ""}
                placeholder="None (optional)"
                spellCheck={false}
                onChange={(e) => patch((r) => (e.target.value.trim() ? (r.holdLayer = e.target.value.trim()) : delete r.holdLayer))}
              />
              <datalist id="tachyon-mouse-layers">
                {layers.map((l) => (
                  <option key={l} value={l} />
                ))}
              </datalist>
            </Row>

            {(rule.chords ?? []).length > 0 && (
              <div className="flex flex-col gap-2">
                {(rule.chords ?? []).map((ch: any, ci: number) => {
                  const isPresetMouse = CHORD_TRIGGERS.some(([k]) => k === ch.with);
                  return (
                    <div key={ci} className="rounded-lg bg-panel border border-line/70 p-2.5 flex flex-col gap-2">
                      <div className="flex items-center gap-2 flex-wrap">
                        <Badge>{buttonShort(rule.button)}</Badge>
                        <span className="text-faint text-[12px]">+</span>
                        {isPresetMouse ? (
                          <Select
                            value={ch.with}
                            onChange={(v) => patch((r) => (r.chords[ci].with = v))}
                            options={CHORD_TRIGGERS}
                            width={165}
                          />
                        ) : (
                          <KeyCapture
                            compact
                            singleKeyOnly
                            value={ch.with}
                            onChange={(v) => patch((r) => (r.chords[ci].with = v || "WheelUp"))}
                            placeholder="Key…"
                          />
                        )}
                        <Button
                          small
                          kind="ghost"
                          onClick={() => patch((r) => (r.chords[ci].with = isPresetMouse ? "C" : "WheelUp"))}
                        >
                          {isPresetMouse ? "Use key" : "Use wheel/button"}
                        </Button>
                        <span className="flex-1" />
                        <Button small kind="ghost" onClick={() => patch((r) => r.chords.splice(ci, 1))}>
                          <Trash2 size={12} />
                        </Button>
                      </div>
                      <RuleOutputEditor
                        value={ch.output}
                        onChange={(v) => patch((r) => (r.chords[ci].output = v ?? { kind: "none" }))}
                        catalog={catalog}
                        layers={layers}
                        allowLayerHold={false}
                        allowKeyRemap={false}
                      />
                    </div>
                  );
                })}
              </div>
            )}

            <div className="pt-1 border-t border-line/50">
              <div className="text-[11.5px] text-muted mb-1">On button release (optional, e.g. toggle or switch layer)</div>
              <RuleOutputEditor
                value={rule.onRelease}
                onChange={(v) => patch((r) => (v ? (r.onRelease = v) : delete r.onRelease))}
                catalog={catalog}
                layers={layers}
                allowUnset
                unsetLabel="Nothing extra on release"
                allowLayerHold={false}
                allowKeyRemap={false}
              />
            </div>
          </div>

          {/* App condition */}
          <div className="grid grid-cols-1 md:grid-cols-2 gap-3">
            <div>
              <div className="text-[11.5px] text-muted mb-1">Only in these apps (optional)</div>
              <TagInput
                values={rule.when?.process ?? []}
                onChange={(v) =>
                  patch((r) => {
                    const excl = r.when?.not?.process ?? [];
                    const w: any = {};
                    if (v.length) w.process = v;
                    if (excl.length) w.not = { process: excl };
                    if (Object.keys(w).length) r.when = w;
                    else delete r.when;
                  })
                }
                placeholder="brave.exe, Code.exe…"
              />
            </div>
            <div>
              <div className="text-[11.5px] text-muted mb-1">Not in these apps (optional)</div>
              <TagInput
                values={rule.when?.not?.process ?? []}
                onChange={(v) =>
                  patch((r) => {
                    const only = r.when?.process ?? [];
                    const w: any = {};
                    if (only.length) w.process = only;
                    if (v.length) w.not = { process: v };
                    if (Object.keys(w).length) r.when = w;
                    else delete r.when;
                  })
                }
                placeholder="game.exe…"
              />
            </div>
          </div>
        </div>
      )}
    </div>
  );
}

function StandaloneMouseGestures() {
  const { cfg, update, catalog } = useStore();
  const sets: any[] = cfg.mouse.gestureSets ?? [];
  const [openIdx, setOpenIdx] = useState<number | null>(null);

  const addSet = () => {
    const next = sets.length;
    update((c) => {
      c.mouse.gestureSets ??= [];
      c.mouse.gestureSets.push({
        id: uid("mg"),
        enabled: true,
        name: `Mouse gesture ${next + 1}`,
        trigger: "RButton",
        thresholdPx: 60,
        bindings: {},
      });
    });
    setOpenIdx(next);
  };

  return (
    <Card
      title="Mouse button gestures"
      desc="Quickly add 8-direction gesture sets on any mouse button (Right, Middle, Side 1, Side 2). For tap + pan + chords together, use Mouse Buttons above."
      right={
        <Button small onClick={addSet}>
          <Plus size={13} /> Add gesture set
        </Button>
      }
    >
      {sets.length === 0 && <div className="text-[12.5px] text-muted">No standalone mouse gesture sets.</div>}
      <div className="flex flex-col gap-2.5">
        {sets.map((g, i) => {
          const isOpen = openIdx === i;
          const count = Object.keys(g.bindings ?? {}).length;
          const patch = (fn: (x: any) => void) => update((c) => fn(c.mouse.gestureSets[i]));
          return (
            <div key={g.id || i} className="rounded-xl border border-line bg-panel-2">
              <div className="flex items-center gap-2.5 px-3 py-2.5">
                <Toggle value={g.enabled !== false} onChange={(v) => patch((x) => (x.enabled = v))} />
                <button type="button" onClick={() => setOpenIdx(isOpen ? null : i)} className="text-muted hover:text-fg">
                  {isOpen ? <ChevronDown size={15} /> : <ChevronRight size={15} />}
                </button>
                <button type="button" onClick={() => setOpenIdx(isOpen ? null : i)} className="flex-1 flex items-center gap-2 text-left min-w-0">
                  <Badge strong>{buttonShort(g.trigger)}</Badge>
                  <span className="text-[13px] font-medium truncate">{g.name || "Untitled"}</span>
                  <Badge>{count} {count === 1 ? "direction" : "directions"}</Badge>
                </button>
                <Button small kind="ghost" onClick={() => update((c) => c.mouse.gestureSets.splice(i, 1))}>
                  <Trash2 size={13} />
                </Button>
              </div>
              {isOpen && (
                <div className="px-4 pb-4 pt-2 border-t border-line/60 flex flex-col gap-3">
                  <Row label="Trigger button">
                    <Select value={g.trigger} onChange={(v) => patch((x) => (x.trigger = v))} options={MOUSE_BUTTONS} />
                  </Row>
                  <Row label="Minimum distance">
                    <Slider value={g.thresholdPx ?? 60} min={20} max={300} step={5} suffix="px" onChange={(v) => patch((x) => (x.thresholdPx = v))} />
                  </Row>
                  <GestureCompass bindings={g.bindings ?? {}} onChange={(next) => patch((x) => (x.bindings = next))} catalog={catalog} />
                </div>
              )}
            </div>
          );
        })}
      </div>
    </Card>
  );
}

const MOUSE_TABS: [string, string][] = [
  ["devices", "Speed & Scroll"],
  ["buttons", "Buttons & Gestures"],
  ["zones", "Zones & Drag"],
];

export function Mouse() {
  const { cfg, update } = useStore();
  const [tab, setTab] = useState("devices");
  const [mice, setMice] = useState<MouseDevice[]>([]);
  const [showAllHid, setShowAllHid] = useState(false);
  const [openBtn, setOpenBtn] = useState<Record<string, boolean>>({});
  const layers = useMemo(() => collectLayerNames(cfg), [cfg]);

  const load = (all = showAllHid) => api.listMice(all).then(setMice);
  useEffect(() => {
    load(showAllHid);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [showAllHid]);

  const addProfile = (m?: MouseDevice) =>
    update((c) => {
      c.mouse.devices ??= [];
      const match = m
        ? { ...(m.vid ? { vid: m.vid } : {}), ...(m.pid ? { pid: m.pid } : {}), ...(!m.vid ? { nameContains: m.product ?? m.path } : {}) }
        : { default: true };
      const profile = {
        name: m?.product ?? "All mice",
        match,
        pointer: { speed: 10, acceleration: true, multiplier: 1 },
        scroll: { reverse: false, reverseHorizontal: false, speed: 1 },
      };
      const di = c.mouse.devices.findIndex((d: any) => d.match?.default);
      if (m && di >= 0) c.mouse.devices.splice(di, 0, profile);
      else c.mouse.devices.push(profile);
    });

  const addButtonRule = (button: string, preset: "pan" | "gesture" | "chords") => {
    const id = uid("mb");
    update((c) => {
      c.mouse.buttonRules ??= [];
      c.mouse.buttonRules.push({
        id,
        enabled: true,
        name: preset === "pan" ? `${buttonShort(button)} pan scroll` : preset === "gesture" ? `${buttonShort(button)} gestures` : `${buttonShort(button)} chords`,
        button,
        tapMs: 250,
        dragThresholdPx: 8,
        onMove:
          preset === "pan"
            ? { mode: "pan", speed: 1.0, reverse: true, horizontal: true, lockCursor: true }
            : preset === "gesture"
              ? { mode: "gesture", thresholdPx: 60, bindings: {} }
              : { mode: "none" },
        chords: preset === "chords" ? [{ with: "WheelUp", output: { kind: "send", keys: "VolumeUp" } }] : [],
      });
    });
    setOpenBtn((o) => ({ ...o, [id]: true }));
  };

  const btnRules: any[] = cfg.mouse.buttonRules ?? [];

  return (
    <div className="flex flex-col gap-4">
      <div className="flex items-center justify-between gap-4 flex-wrap">
        <div className="flex flex-wrap gap-1 p-1 rounded-full bg-panel-2 border border-line">
          {MOUSE_TABS.map(([id, title]) => (
            <button
              key={id}
              type="button"
              onClick={() => setTab(id)}
              className={`px-3.5 h-7 rounded-full text-[12.5px] ${tab === id ? "bg-accent text-accent-fg" : "text-muted hover:text-fg"}`}
            >
              {title}
            </button>
          ))}
        </div>
        <div className="flex items-center gap-2.5 text-[13px] text-muted">
          <span>Mouse engine</span>
          <Toggle value={cfg.mouse.enabled} onChange={(v) => update((c) => (c.mouse.enabled = v))} />
        </div>
      </div>

      {tab === "devices" && (
        <Card
          title="Mice & pointer speed"
          desc="Each physical mouse gets its own cursor speed, acceleration, and scrolling. Keyboards and game controllers are filtered out automatically."
        >
          <div className="flex items-center gap-3 mb-2">
            <span className="text-[12.5px] text-muted flex-1">Connected mice</span>
            <label className="flex items-center gap-1.5 text-[11.5px] text-faint select-none">
              <input type="checkbox" checked={showAllHid} onChange={(e) => setShowAllHid(e.target.checked)} />
              Show filtered HID devices
            </label>
            <Button small kind="ghost" onClick={() => load(showAllHid)}>
              <RefreshCw size={13} /> Refresh
            </Button>
          </div>

          <div className="flex flex-col gap-1.5 mb-4">
            {mice.map((m) => (
              <div key={m.path} className={`flex items-center gap-3 px-3 py-2 rounded-xl bg-panel-2 ${m.filtered ? "opacity-55" : ""}`}>
                <MouseIcon size={16} className="text-muted shrink-0" />
                <div className="flex-1 min-w-0">
                  <div className="text-[13px] font-medium truncate flex items-center gap-2">
                    <span>{m.product ?? "HID Mouse"}</span>
                    {m.filtered && <Badge>Filtered: {m.filterReason}</Badge>}
                  </div>
                  <div className="text-[11px] text-faint truncate font-mono">{m.vid ? `VID ${m.vid} · PID ${m.pid}` : m.path}</div>
                </div>
                {m.active && <Badge strong>in use</Badge>}
                <Button small onClick={() => addProfile(m)}>
                  <Plus size={13} /> Profile
                </Button>
              </div>
            ))}
            {mice.length === 0 && <div className="text-[12.5px] text-muted">No mice detected. Move your mouse and click Refresh.</div>}
          </div>

          <div className="flex flex-col gap-3">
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
      )}

      {tab === "buttons" && (
        <>
          <Card
            title="Mouse button rules (X-Mouse + Karabiner)"
            desc="Give any mouse button 3 parallel behaviors: quick tap (< 250ms), hold + drag (pan scroll / 8-dir gesture / window drag), and hold + wheel/key chords or keyboard layer."
            right={
              <div className="flex items-center gap-1.5 flex-wrap">
                <Button small kind="primary" onClick={() => addButtonRule("XButton1", "pan")}>
                  <Hand size={13} /> + Pan / Button rule
                </Button>
                <Button small onClick={() => addButtonRule("XButton2", "gesture")}>
                  <Plus size={13} /> + Gesture button
                </Button>
              </div>
            }
          >
            {btnRules.length === 0 && (
              <div className="rounded-xl border border-dashed border-line p-6 text-center text-[12.5px] text-muted">
                No mouse button rules yet. For example: quick-tap <span className="kbd">Side 1</span> for normal Back, hold + move to <span className="text-fg font-medium">Pan scroll</span>, or hold + scroll wheel / key for simultaneous chords.
              </div>
            )}
            <div className="flex flex-col gap-2.5">
              {btnRules.map((r, i) => {
                const k = r.id || String(i);
                return (
                  <MouseButtonRuleCard
                    key={k}
                    idx={i}
                    rule={r}
                    layers={layers}
                    expanded={!!openBtn[k]}
                    onToggleExpand={() => setOpenBtn((o) => ({ ...o, [k]: !o[k] }))}
                  />
                );
              })}
            </div>
          </Card>

          <StandaloneMouseGestures />
        </>
      )}

      {tab === "zones" && (
        <>
          <ZonesCard />
          <DragAnywhereCard />
        </>
      )}
    </div>
  );
}
