/* eslint-disable @typescript-eslint/no-explicit-any */
import { useMemo, useState } from "react";
import { ChevronDown, ChevronRight, Copy, Layers, Mouse as MouseIcon, Plus, Search, Sparkles, Trash2 } from "lucide-react";
import { useStore } from "../store";
import { Badge, Button, Card, Kbd, KeyCapture, NumberInput, Row, Select, Slider, TagInput, TextInput, Toggle, inputCls } from "../../shared/ui";
import { comboLabel } from "../../shared/keys";
import { RuleOutputEditor, collectLayerNames, describeRuleOutput } from "../components/RuleOutputEditor";
import { GestureCompass } from "../components/GestureCompass";
import { WindowOptions } from "./Windows";
import { Desktops } from "./Desktops";

function uid() {
  return `r_${Date.now().toString(36)}_${Math.random().toString(36).slice(2, 6)}`;
}

function activatedLayersOf(rule: any): string[] {
  const out: string[] = [];
  for (const o of [rule?.to, rule?.toIfHeldDown, rule?.toIfAlone]) {
    if (o?.kind === "layer" && o.layer && !out.includes(o.layer)) out.push(o.layer);
  }
  return out;
}

function WhenEditor({ when, onChange }: { when: any; onChange: (w: any) => void }) {
  const only: string[] = when?.process ?? [];
  const excl: string[] = when?.not?.process ?? [];
  const updateWhen = (nextOnly: string[], nextExcl: string[]) => {
    const w: any = {};
    if (nextOnly.length) w.process = nextOnly;
    if (nextExcl.length) w.not = { process: nextExcl };
    onChange(Object.keys(w).length ? w : undefined);
  };
  return (
    <div className="grid grid-cols-1 md:grid-cols-2 gap-3">
      <div>
        <div className="text-[11.5px] text-muted mb-1">Only in these apps (optional)</div>
        <TagInput values={only} onChange={(v) => updateWhen(v, excl)} placeholder="chrome.exe, Code.exe…" />
      </div>
      <div>
        <div className="text-[11.5px] text-muted mb-1">Not in these apps (optional)</div>
        <TagInput values={excl} onChange={(v) => updateWhen(only, v)} placeholder="WindowsTerminal.exe…" />
      </div>
    </div>
  );
}

function RuleRow({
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
      const r = c.keyboard.rules?.[idx];
      if (r) fn(r);
    });

  const isSingle = rule.from && !rule.from.includes("+") && !rule.simultaneous;
  const hasTapHold = !!(rule.toIfAlone || rule.toIfHeldDown);
  const onlyApps: string[] = rule.when?.process ?? [];
  const exclApps: string[] = rule.when?.not?.process ?? [];

  return (
    <div className={`rounded-xl border transition-colors ${expanded ? "border-accent/50 bg-panel" : "border-line bg-panel-2"} ${rule.enabled === false ? "opacity-55" : ""}`}>
      <div className="flex items-center gap-2.5 px-3 py-2.5">
        <Toggle value={rule.enabled !== false} onChange={(v) => patch((r) => (r.enabled = v))} />
        <button type="button" onClick={onToggleExpand} className="text-muted hover:text-fg">
          {expanded ? <ChevronDown size={15} /> : <ChevronRight size={15} />}
        </button>
        <button type="button" onClick={onToggleExpand} className="flex-1 min-w-0 flex items-center gap-2.5 text-left flex-wrap">
          <span className="inline-flex items-center gap-1">
            <Kbd combo={rule.from} />
            {rule.simultaneous && (
              <>
                <span className="text-[11px] text-faint px-0.5">⊕</span>
                <Kbd combo={rule.simultaneous} />
              </>
            )}
          </span>
          <span className="text-faint text-[12px]">→</span>
          <span className="flex items-center gap-1.5 flex-wrap text-[12.5px]">
            {rule.to && !hasTapHold && <Badge strong>{describeRuleOutput(rule.to, catalog)}</Badge>}
            {rule.toIfAlone && <Badge>Tap: {describeRuleOutput(rule.toIfAlone, catalog)}</Badge>}
            {rule.toIfHeldDown && <Badge strong>Hold: {describeRuleOutput(rule.toIfHeldDown, catalog)}</Badge>}
            {rule.toAfterKeyUp && <Badge>Up: {describeRuleOutput(rule.toAfterKeyUp, catalog)}</Badge>}
            {!rule.to && !hasTapHold && !rule.toAfterKeyUp && <span className="text-faint">Unassigned</span>}
          </span>
          {rule.name && <span className="text-[12px] text-muted truncate">· {rule.name}</span>}
          {(onlyApps.length > 0 || exclApps.length > 0) && (
            <Badge>{onlyApps.length ? `Only: ${onlyApps.join(", ")}` : `Except: ${exclApps.join(", ")}`}</Badge>
          )}
        </button>
        <Button
          small
          kind="ghost"
          title="Duplicate rule"
          onClick={() =>
            update((c) => {
              const copy = JSON.parse(JSON.stringify(c.keyboard.rules[idx]));
              copy.id = uid();
              c.keyboard.rules.splice(idx + 1, 0, copy);
            })
          }
        >
          <Copy size={13} />
        </Button>
        <Button small kind="ghost" title="Delete rule" onClick={() => update((c) => c.keyboard.rules.splice(idx, 1))}>
          <Trash2 size={13} />
        </Button>
      </div>

      {expanded && (
        <div className="px-4 pb-4 pt-2 border-t border-line/60 flex flex-col gap-3.5">
          <div className="grid grid-cols-1 md:grid-cols-2 gap-3">
            <div>
              <div className="text-[11.5px] text-muted mb-1">Description / label</div>
              <TextInput value={rule.name ?? ""} placeholder="e.g. Open Process Manager" width={280} onChange={(v) => patch((r) => (v ? (r.name = v) : delete r.name))} />
            </div>
            <div>
              <div className="text-[11.5px] text-muted mb-1">Parent layer</div>
              <div className="flex items-center gap-2">
                <input
                  list="tachyon-parent-layers"
                  className={`${inputCls} w-48`}
                  value={rule.layer ?? ""}
                  placeholder="Base (always active)"
                  spellCheck={false}
                  onChange={(e) => patch((r) => (e.target.value.trim() ? (r.layer = e.target.value.trim()) : delete r.layer))}
                />
                <datalist id="tachyon-parent-layers">
                  {layers.map((l) => (
                    <option key={l} value={l} />
                  ))}
                </datalist>
                {rule.layer && (
                  <Button small kind="ghost" onClick={() => patch((r) => delete r.layer)}>
                    Base
                  </Button>
                )}
              </div>
            </div>
          </div>

          <div className="grid grid-cols-1 md:grid-cols-2 gap-3">
            <div>
              <div className="text-[11.5px] text-muted mb-1">Trigger key or combo (any key can be a modifier, e.g. F13+V)</div>
              <div className="flex items-center gap-2">
                <KeyCapture
                  value={rule.from ?? ""}
                  allowModifierOnly
                  onChange={(v) => patch((r) => (r.from = v))}
                  placeholder="Record key or combo…"
                />
                <input
                  className={`${inputCls} flex-1 min-w-[110px] font-mono text-[12px]`}
                  value={rule.from ?? ""}
                  placeholder="F13+V"
                  spellCheck={false}
                  onChange={(e) => patch((r) => (r.from = e.target.value))}
                />
              </div>
            </div>
            <div>
              <div className="text-[11.5px] text-muted mb-1">Simultaneous 2nd key (optional chord, e.g. J + K)</div>
              <div className="flex items-center gap-2">
                <KeyCapture
                  value={rule.simultaneous ?? ""}
                  singleKeyOnly
                  onChange={(v) => patch((r) => (v ? (r.simultaneous = v) : delete r.simultaneous))}
                  placeholder="None"
                />
              </div>
            </div>
          </div>

          {!hasTapHold && (
            <div className="rounded-xl bg-panel-2 border border-line/70 p-3 flex flex-col gap-2">
              <div className="flex items-center justify-between">
                <div className="text-[12px] font-medium">On press</div>
                {isSingle && (
                  <Button
                    small
                    kind="ghost"
                    onClick={() =>
                      patch((r) => {
                        r.toIfAlone = r.to ?? { kind: "key", key: r.from || "Escape" };
                        r.toIfHeldDown = { kind: "layer", layer: "nav", toggle: false };
                        delete r.to;
                      })
                    }
                  >
                    Split into Tap / Hold
                  </Button>
                )}
              </div>
              <RuleOutputEditor
                value={rule.to}
                onChange={(v) => patch((r) => (v ? (r.to = v) : delete r.to))}
                catalog={catalog}
                layers={layers}
                allowKeyRemap={!!isSingle}
                allowLayerHold={!!isSingle}
              />
            </div>
          )}

          {(hasTapHold || isSingle) && (
            <div className="rounded-xl bg-panel-2 border border-line/70 p-3 flex flex-col gap-3">
              <div className="flex items-center justify-between">
                <div>
                  <div className="text-[12px] font-medium">Tap / Hold behavior</div>
                  <div className="text-[11.5px] text-muted">Use different actions when tapped alone vs held down (e.g. hold F13 for a layer, tap for Esc).</div>
                </div>
                {hasTapHold && (
                  <Button
                    small
                    kind="ghost"
                    onClick={() =>
                      patch((r) => {
                        r.to = r.toIfHeldDown ?? r.toIfAlone ?? { kind: "none" };
                        delete r.toIfAlone;
                        delete r.toIfHeldDown;
                        delete r.tapMs;
                      })
                    }
                  >
                    Use simple press
                  </Button>
                )}
              </div>
              {hasTapHold && (
                <>
                  <div>
                    <div className="text-[11.5px] text-muted mb-1">If tapped alone (toIfAlone)</div>
                    <RuleOutputEditor
                      value={rule.toIfAlone}
                      onChange={(v) => patch((r) => (v ? (r.toIfAlone = v) : delete r.toIfAlone))}
                      catalog={catalog}
                      layers={layers}
                      allowUnset
                      unsetLabel="Original key"
                      allowLayerHold={false}
                    />
                  </div>
                  <div>
                    <div className="text-[11.5px] text-muted mb-1">If held down (toIfHeldDown)</div>
                    <RuleOutputEditor
                      value={rule.toIfHeldDown}
                      onChange={(v) => patch((r) => (v ? (r.toIfHeldDown = v) : delete r.toIfHeldDown))}
                      catalog={catalog}
                      layers={layers}
                      allowUnset
                      unsetLabel="Original key"
                      allowLayerHold
                    />
                  </div>
                  <div className="flex items-center gap-2 text-[12px] text-muted">
                    <span>Custom tap threshold (optional):</span>
                    <NumberInput
                      value={rule.tapMs ?? 0}
                      min={0}
                      max={1000}
                      step={10}
                      width={80}
                      onChange={(v) => patch((r) => (v > 0 ? (r.tapMs = v) : delete r.tapMs))}
                    />
                    <span>ms (0 = global default)</span>
                  </div>
                </>
              )}
            </div>
          )}

          <div className="rounded-xl bg-panel-2 border border-line/70 p-3 flex flex-col gap-2">
            <div className="text-[12px] font-medium">After key up (optional)</div>
            <RuleOutputEditor
              value={rule.toAfterKeyUp}
              onChange={(v) => patch((r) => (v ? (r.toAfterKeyUp = v) : delete r.toAfterKeyUp))}
              catalog={catalog}
              layers={layers}
              allowUnset
              unsetLabel="Nothing on release"
              allowLayerHold={false}
              allowKeyRemap={false}
            />
          </div>

          <WhenEditor when={rule.when} onChange={(w) => patch((r) => (w ? (r.when = w) : delete r.when))} />
        </div>
      )}
    </div>
  );
}

function RulesView() {
  const { cfg, update, catalog } = useStore();
  const rules: any[] = cfg.keyboard.rules ?? [];
  const layers = useMemo(() => collectLayerNames(cfg), [cfg]);
  const [search, setSearch] = useState("");
  const [layerFilter, setLayerFilter] = useState<string>("__all");
  const [expanded, setExpanded] = useState<Record<string, boolean>>({});

  const toggle = (id: string) => setExpanded((e) => ({ ...e, [id]: !e[id] }));

  const addRule = (template: any) => {
    const id = uid();
    update((c) => {
      c.keyboard.rules ??= [];
      c.keyboard.rules.push({ id, enabled: true, ...template });
    });
    setExpanded((e) => ({ ...e, [id]: true }));
  };

  const matchesSearch = (r: any) => {
    const q = search.trim().toLowerCase();
    if (!q) return true;
    const hay = [
      r.name,
      r.from,
      r.simultaneous,
      r.layer,
      describeRuleOutput(r.to, catalog),
      describeRuleOutput(r.toIfAlone, catalog),
      describeRuleOutput(r.toIfHeldDown, catalog),
      ...(r.when?.process ?? []),
    ]
      .filter(Boolean)
      .join(" ")
      .toLowerCase();
    return hay.includes(q);
  };

  // Group rules into:
  // 1) Parent layer groups (rules that activate a layer + their child rules in that layer)
  // 2) Orphan layer groups (layers referenced by Mouse holdLayer or child rules without a keyboard parent)
  // 3) Plain base rules
  const indexed = rules.map((r, idx) => ({ r, idx })).filter(({ r }) => matchesSearch(r));
  const childByLayer = new Map<string, { r: any; idx: number }[]>();
  const parentLayers = new Set<string>();
  const parentGroups: { parent: { r: any; idx: number }; layerNames: string[] }[] = [];
  const baseStandalone: { r: any; idx: number }[] = [];

  for (const item of indexed) {
    const l = item.r.layer?.trim();
    if (l && l !== "base") {
      if (!childByLayer.has(l)) childByLayer.set(l, []);
      childByLayer.get(l)!.push(item);
      continue;
    }
    const acts = activatedLayersOf(item.r);
    if (acts.length > 0) {
      acts.forEach((a) => parentLayers.add(a));
      parentGroups.push({ parent: item, layerNames: acts });
    } else {
      baseStandalone.push(item);
    }
  }

  // Layers defined on Mouse button rules or child rules with no keyboard parent
  const mouseLayers = new Set<string>(
    (cfg.mouse?.buttonRules ?? [])
      .map((b: any) => b.holdLayer)
      .filter((x: any): x is string => typeof x === "string" && x.length > 0),
  );
  const orphanLayers = layers.filter((l) => !parentLayers.has(l) && (childByLayer.has(l) || mouseLayers.has(l)));

  const showBase = layerFilter === "__all" || layerFilter === "base";

  return (
    <div className="flex flex-col gap-4">
      <Card
        title="Keyboard rules"
        desc="Define individual Karabiner-style records. Any key (including F13, Space, CapsLock) can act as a modifier, tap/hold key, or parent layer."
        right={
          <div className="flex items-center gap-1.5 flex-wrap">
            <Button
              small
              kind="primary"
              onClick={() =>
                addRule({
                  from: "",
                  to: { kind: "action", action: { type: "tool.open", tool: "processes" } },
                })
              }
            >
              <Plus size={13} /> Key / Combo
            </Button>
            <Button
              small
              onClick={() =>
                addRule({
                  from: "F13",
                  name: "F13 layer",
                  toIfAlone: { kind: "key", key: "F13" },
                  toIfHeldDown: { kind: "layer", layer: "f13", toggle: false },
                })
              }
            >
              <Layers size={13} /> Layer key
            </Button>
            <Button
              small
              onClick={() =>
                addRule({
                  from: "J",
                  simultaneous: "K",
                  name: "Chord",
                  to: { kind: "key", key: "Escape" },
                })
              }
            >
              <Sparkles size={13} /> Chord
            </Button>
          </div>
        }
      >
        <div className="flex items-center gap-2 mb-3 flex-wrap">
          <div className="relative flex-1 min-w-[200px]">
            <Search size={14} className="absolute left-2.5 top-2 text-faint pointer-events-none" />
            <input
              className={`${inputCls} w-full pl-8`}
              value={search}
              placeholder="Search rules, keys, actions, layers…"
              onChange={(e) => setSearch(e.target.value)}
            />
          </div>
          <div className="flex items-center gap-1 flex-wrap">
            {[["__all", "All"], ["base", "Base"], ...layers.map((l) => [l, `Layer: ${l}`])].map(([id, label]) => (
              <button
                key={id}
                type="button"
                onClick={() => setLayerFilter(id)}
                className={`px-2.5 h-7 rounded-full text-[12px] ${
                  layerFilter === id ? "bg-accent text-accent-fg" : "bg-panel-2 border border-line text-muted hover:text-fg"
                }`}
              >
                {label}
              </button>
            ))}
          </div>
        </div>

        {rules.length === 0 && orphanLayers.length === 0 && (
          <div className="rounded-xl border border-dashed border-line p-6 text-center flex flex-col items-center gap-2">
            <div className="text-[13.5px] font-medium">No keyboard rules yet</div>
            <div className="text-[12.5px] text-muted max-w-md">
              All keybindings start clean. Click <span className="text-fg font-medium">+ Key / Combo</span> to bind any shortcut like <span className="kbd">F13</span>+<span className="kbd">V</span> → Processes, or <span className="text-fg font-medium">+ Layer key</span> to derive child keys from a parent key.
            </div>
          </div>
        )}

        <div className="flex flex-col gap-3">
          {/* Parent Layer Groups (Karabiner-style Parent -> Children tree) */}
          {parentGroups
            .filter((g) => layerFilter === "__all" || layerFilter === "base" || g.layerNames.includes(layerFilter))
            .map(({ parent, layerNames }) => (
              <div key={parent.r.id || parent.idx} className="rounded-2xl border border-line bg-panel/60 p-3 flex flex-col gap-2.5">
                <div className="flex items-center gap-2 text-[11.5px] text-muted px-1">
                  <Layers size={13} />
                  <span>Parent layer: {layerNames.join(", ")}</span>
                </div>
                <RuleRow
                  idx={parent.idx}
                  rule={parent.r}
                  layers={layers}
                  expanded={!!expanded[parent.r.id || String(parent.idx)]}
                  onToggleExpand={() => toggle(parent.r.id || String(parent.idx))}
                />
                {layerNames.map((lname) => {
                  const kids = childByLayer.get(lname) ?? [];
                  return (
                    <div key={lname} className="ml-4 pl-3.5 border-l-2 border-line flex flex-col gap-2">
                      <div className="flex items-center justify-between">
                        <span className="text-[11.5px] text-muted font-medium">
                          Keys while <span className="text-fg">{lname}</span> is active ({kids.length})
                        </span>
                        <Button
                          small
                          kind="ghost"
                          onClick={() =>
                            addRule({
                              layer: lname,
                              from: "",
                              to: { kind: "action", action: { type: "tool.open", tool: "processes" } },
                            })
                          }
                        >
                          <Plus size={12} /> Add key in “{lname}”
                        </Button>
                      </div>
                      {kids.length === 0 && (
                        <div className="text-[12px] text-faint py-1">No child keys in “{lname}” yet.</div>
                      )}
                      {kids.map(({ r, idx }) => (
                        <RuleRow
                          key={r.id || idx}
                          idx={idx}
                          rule={r}
                          layers={layers}
                          expanded={!!expanded[r.id || String(idx)]}
                          onToggleExpand={() => toggle(r.id || String(idx))}
                        />
                      ))}
                    </div>
                  );
                })}
              </div>
            ))}

          {/* Layers activated by Mouse or standalone child layers */}
          {orphanLayers
            .filter((l) => layerFilter === "__all" || layerFilter === l)
            .map((lname) => {
              const kids = childByLayer.get(lname) ?? [];
              return (
                <div key={lname} className="rounded-2xl border border-line bg-panel/60 p-3 flex flex-col gap-2">
                  <div className="flex items-center justify-between px-1">
                    <div className="flex items-center gap-2 text-[12px] font-medium">
                      <Layers size={13} className="text-muted" />
                      <span>Layer: {lname}</span>
                      {mouseLayers.has(lname) && <Badge>Mouse hold layer</Badge>}
                    </div>
                    <Button
                      small
                      kind="ghost"
                      onClick={() =>
                        addRule({
                          layer: lname,
                          from: "",
                          to: { kind: "send", keys: "" },
                        })
                      }
                    >
                      <Plus size={12} /> Add key in “{lname}”
                    </Button>
                  </div>
                  <div className="ml-3 pl-3 border-l-2 border-line flex flex-col gap-2">
                    {kids.length === 0 && <div className="text-[12px] text-faint py-1">No keys in “{lname}” yet.</div>}
                    {kids.map(({ r, idx }) => (
                      <RuleRow
                        key={r.id || idx}
                        idx={idx}
                        rule={r}
                        layers={layers}
                        expanded={!!expanded[r.id || String(idx)]}
                        onToggleExpand={() => toggle(r.id || String(idx))}
                      />
                    ))}
                  </div>
                </div>
              );
            })}

          {/* Base standalone rules */}
          {showBase && baseStandalone.length > 0 && (
            <div className="flex flex-col gap-2">
              {(parentGroups.length > 0 || orphanLayers.length > 0) && (
                <div className="text-[11.5px] text-muted font-medium px-1 pt-1">Base rules ({baseStandalone.length})</div>
              )}
              {baseStandalone.map(({ r, idx }) => (
                <RuleRow
                  key={r.id || idx}
                  idx={idx}
                  rule={r}
                  layers={layers}
                  expanded={!!expanded[r.id || String(idx)]}
                  onToggleExpand={() => toggle(r.id || String(idx))}
                />
              ))}
            </div>
          )}
        </div>
      </Card>
    </div>
  );
}

function KeyboardGesturesView() {
  const { cfg, update, catalog } = useStore();
  const sets: any[] = cfg.keyboard.gestures ?? [];
  const layers = useMemo(() => collectLayerNames(cfg), [cfg]);
  const [openIdx, setOpenIdx] = useState<number | null>(0);

  const addSet = () => {
    const nextIdx = sets.length;
    update((c) => {
      c.keyboard.gestures ??= [];
      c.keyboard.gestures.push({
        id: uid(),
        enabled: true,
        name: `Gesture set ${nextIdx + 1}`,
        trigger: "F13",
        thresholdPx: 60,
        bindings: {},
      });
    });
    setOpenIdx(nextIdx);
  };

  return (
    <Card
      title="Keyboard-triggered mouse gestures"
      desc="Hold any key, modifier (e.g. F13, Alt, Shift, Space), or layer and move the mouse in 8 directions. Add as many triggers as you like."
      right={
        <Button small kind="primary" onClick={addSet}>
          <Plus size={13} /> Add gesture set
        </Button>
      }
    >
      {sets.length === 0 && (
        <div className="rounded-xl border border-dashed border-line p-6 text-center text-[12.5px] text-muted">
          No keyboard gesture sets yet. Click <span className="text-fg font-medium">+ Add gesture set</span> to trigger 8-direction mouse gestures while holding any key (like <span className="kbd">F13</span> or <span className="kbd">Alt</span>).
        </div>
      )}
      <div className="flex flex-col gap-3">
        {sets.map((g, i) => {
          const isOpen = openIdx === i;
          const count = Object.keys(g.bindings ?? {}).length;
          const isLayerTrig = String(g.trigger ?? "").startsWith("layer:");
          const patch = (fn: (x: any) => void) => update((c) => fn(c.keyboard.gestures[i]));
          return (
            <div key={g.id || i} className="rounded-xl border border-line bg-panel-2">
              <div className="flex items-center gap-2.5 px-3 py-2.5">
                <Toggle value={g.enabled !== false} onChange={(v) => patch((x) => (x.enabled = v))} />
                <button type="button" onClick={() => setOpenIdx(isOpen ? null : i)} className="text-muted hover:text-fg">
                  {isOpen ? <ChevronDown size={15} /> : <ChevronRight size={15} />}
                </button>
                <button type="button" onClick={() => setOpenIdx(isOpen ? null : i)} className="flex-1 flex items-center gap-2 text-left min-w-0">
                  <MouseIcon size={14} className="text-muted shrink-0" />
                  <Kbd combo={g.trigger || ""} />
                  <span className="text-[13px] font-medium truncate">{g.name || "Untitled gesture set"}</span>
                  <Badge>{count} {count === 1 ? "direction" : "directions"}</Badge>
                </button>
                <Button small kind="ghost" onClick={() => update((c) => c.keyboard.gestures.splice(i, 1))}>
                  <Trash2 size={13} />
                </Button>
              </div>
              {isOpen && (
                <div className="px-4 pb-4 pt-2 border-t border-line/60 flex flex-col gap-3">
                  <div className="grid grid-cols-1 md:grid-cols-2 gap-3">
                    <div>
                      <div className="text-[11.5px] text-muted mb-1">Name</div>
                      <TextInput value={g.name ?? ""} placeholder="Window gestures" width={240} onChange={(v) => patch((x) => (x.name = v))} />
                    </div>
                    <div>
                      <div className="text-[11.5px] text-muted mb-1">Hold trigger (any key, modifier, or layer)</div>
                      <div className="flex items-center gap-2 flex-wrap">
                        {!isLayerTrig ? (
                          <KeyCapture value={g.trigger ?? ""} allowModifierOnly onChange={(v) => patch((x) => (x.trigger = v))} placeholder="Record key…" />
                        ) : (
                          <Select
                            value={g.trigger.slice(6)}
                            onChange={(l) => patch((x) => (x.trigger = `layer:${l}`))}
                            options={layers.length ? layers : ["nav"]}
                            width={150}
                          />
                        )}
                        {layers.length > 0 && (
                          <Button
                            small
                            kind="ghost"
                            onClick={() => patch((x) => (x.trigger = isLayerTrig ? "F13" : `layer:${layers[0]}`))}
                          >
                            {isLayerTrig ? "Use key" : "Use layer"}
                          </Button>
                        )}
                      </div>
                    </div>
                  </div>
                  <Row label="Minimum distance" desc="Cursor must travel at least this far before release.">
                    <Slider value={g.thresholdPx ?? 60} min={20} max={300} step={5} suffix="px" onChange={(v) => patch((x) => (x.thresholdPx = v))} />
                  </Row>
                  <GestureCompass
                    bindings={g.bindings ?? {}}
                    onChange={(next) => patch((x) => (x.bindings = next))}
                    catalog={catalog}
                  />
                  <WhenEditor when={g.when} onChange={(w) => patch((x) => (w ? (x.when = w) : delete x.when))} />
                </div>
              )}
            </div>
          );
        })}
      </div>
    </Card>
  );
}

function PresetCard({ id }: { id: string }) {
  const { cfg, update, state } = useStore();
  const def = state.presets.find((p) => p.id === id)!;
  const pc = cfg.keyboard.presets?.[id] ?? { enabled: false, excludeProcesses: [], disabled: [] };
  const [open, setOpen] = useState(false);
  const set = (fn: (p: any) => void) =>
    update((c) => {
      c.keyboard.presets ??= {};
      c.keyboard.presets[id] ??= { enabled: false, excludeProcesses: [], disabled: [] };
      fn(c.keyboard.presets[id]);
    });
  return (
    <div className="rounded-xl border border-line bg-panel-2">
      <div className="flex items-center gap-3 p-3">
        <button type="button" className="text-muted" onClick={() => setOpen(!open)}>
          {open ? <ChevronDown size={16} /> : <ChevronRight size={16} />}
        </button>
        <div className="flex-1 min-w-0">
          <div className="font-medium">{def.title}</div>
          <div className="text-[12px] text-muted">{def.description}</div>
        </div>
        <span className="text-[11.5px] text-faint">{def.bindings.length - (pc.disabled?.length ?? 0)} bindings</span>
        <Toggle value={!!pc.enabled} onChange={(v) => set((p) => (p.enabled = v))} />
      </div>
      {open && (
        <div className="px-3 pb-3 flex flex-col gap-3">
          <div>
            <div className="text-[12px] text-muted mb-1">Turned off in these apps</div>
            <TagInput values={pc.excludeProcesses ?? []} onChange={(v) => set((p) => (p.excludeProcesses = v))} placeholder="WindowsTerminal.exe…" />
          </div>
          <div className="grid grid-cols-2 gap-x-4 max-h-72 overflow-auto">
            {def.bindings.map((b) => {
              const off = (pc.disabled ?? []).includes(b.id);
              return (
                <label key={b.id} className={`flex items-center gap-2 py-1 text-[12.5px] ${off ? "opacity-50" : ""}`}>
                  <input
                    type="checkbox"
                    checked={!off}
                    onChange={(e) =>
                      set((p) => {
                        p.disabled = (p.disabled ?? []).filter((x: string) => x !== b.id);
                        if (!e.target.checked) p.disabled.push(b.id);
                      })
                    }
                  />
                  <span className="kbd !text-fg">{b.kind === "remap" ? b.from : comboLabel(b.keys ?? "")}</span>
                  <span className="truncate">{b.description}</span>
                  {b.onlyProcesses.length > 0 && <span className="text-faint text-[11px]">(app)</span>}
                </label>
              );
            })}
          </div>
        </div>
      )}
    </div>
  );
}

const KB_TABS: [string, string][] = [
  ["rules", "Rules"],
  ["gestures", "Gestures"],
  ["presets", "Presets"],
  ["system", "Windows & Desktops"],
];

export function Keyboard() {
  const { cfg, update, state } = useStore();
  const [tab, setTab] = useState("rules");
  const groups = [...new Set(state.presets.map((p) => p.group))];

  return (
    <div className="flex flex-col gap-4">
      <div className="flex items-center justify-between gap-4 flex-wrap">
        <div className="flex flex-wrap gap-1 p-1 rounded-full bg-panel-2 border border-line">
          {KB_TABS.map(([id, title]) => (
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
          <span>Keyboard engine</span>
          <Toggle value={cfg.keyboard.enabled} onChange={(v) => update((c) => (c.keyboard.enabled = v))} />
        </div>
      </div>

      {tab === "rules" && <RulesView />}
      {tab === "gestures" && <KeyboardGesturesView />}
      {tab === "presets" && (
        <div className="flex flex-col gap-4">
          {groups.map((g) => (
            <Card key={g} title={`${g} presets`} desc="Optional ready-made shortcut bundles. All off by default — toggle on individually and customize per app.">
              <div className="flex flex-col gap-2">
                {state.presets
                  .filter((p) => p.group === g)
                  .map((p) => (
                    <PresetCard key={p.id} id={p.id} />
                  ))}
              </div>
            </Card>
          ))}
        </div>
      )}
      {tab === "system" && (
        <div className="flex flex-col gap-4">
          <WindowOptions />
          <Desktops />
          <Card title="Timing">
            <Row label="Tap / hold threshold" desc="Hold a tap/hold key longer than this to activate its hold behavior (overridable per rule).">
              <NumberInput value={cfg.keyboard.timing.tapHoldMs} min={50} max={1000} step={10} onChange={(v) => update((c) => (c.keyboard.timing.tapHoldMs = v))} /> ms
            </Row>
            <Row label="Chord window" desc="Max delay between simultaneous chord keys.">
              <NumberInput value={cfg.keyboard.timing.chordMs} min={10} max={300} step={5} onChange={(v) => update((c) => (c.keyboard.timing.chordMs = v))} /> ms
            </Row>
          </Card>
        </div>
      )}
    </div>
  );
}
