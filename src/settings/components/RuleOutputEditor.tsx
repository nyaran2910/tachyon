/* eslint-disable @typescript-eslint/no-explicit-any */
import { ActionPicker, describeAction } from "../ActionPicker";
import { KeyCapture, Select, inputCls } from "../../shared/ui";
import { comboLabel } from "../../shared/keys";
import type { CatalogEntry } from "../../shared/ipc";

export type RuleOutput =
  | { kind: "key"; key: string }
  | { kind: "send"; keys: string }
  | { kind: "action"; action: any }
  | { kind: "layer"; layer: string; toggle?: boolean }
  | { kind: "none" };

export function describeRuleOutput(out: RuleOutput | null | undefined, catalog: CatalogEntry[]): string {
  if (!out) return "—";
  switch (out.kind) {
    case "key":
      return out.key ? comboLabel(out.key) : "(key)";
    case "send":
      return out.keys ? comboLabel(out.keys) : "(keys)";
    case "action":
      return describeAction(out.action, catalog);
    case "layer":
      return out.layer ? `${out.toggle ? "Toggle" : "Layer"}: ${out.layer}` : "(layer)";
    case "none":
      return "Disable / None";
    default:
      return "—";
  }
}

export function collectLayerNames(cfg: any): string[] {
  const set = new Set<string>();
  for (const k of Object.keys(cfg?.keyboard?.layers ?? {})) {
    if (k && k !== "base") set.add(k);
  }
  for (const r of cfg?.keyboard?.rules ?? []) {
    if (r?.layer && r.layer !== "base") set.add(r.layer);
    for (const o of [r?.to, r?.toIfAlone, r?.toIfHeldDown, r?.toAfterKeyUp]) {
      if (o?.kind === "layer" && o.layer) set.add(o.layer);
    }
  }
  for (const br of cfg?.mouse?.buttonRules ?? []) {
    if (br?.holdLayer) set.add(br.holdLayer);
    for (const o of [br?.onTap, br?.onRelease]) {
      if (o?.kind === "layer" && o.layer) set.add(o.layer);
    }
    for (const ch of br?.chords ?? []) {
      if (ch?.output?.kind === "layer" && ch.output.layer) set.add(ch.output.layer);
    }
  }
  return [...set].sort();
}

export function RuleOutputEditor({
  value,
  onChange,
  catalog,
  layers,
  allowUnset = false,
  unsetLabel = "Not set",
  allowLayerHold = true,
  allowKeyRemap = true,
}: {
  value: RuleOutput | null | undefined;
  onChange: (v: RuleOutput | undefined) => void;
  catalog: CatalogEntry[];
  layers: string[];
  allowUnset?: boolean;
  unsetLabel?: string;
  allowLayerHold?: boolean;
  allowKeyRemap?: boolean;
}) {
  const kind = value?.kind ?? "__unset";
  const options: [string, string][] = [
    ...(allowUnset ? ([["__unset", unsetLabel]] as [string, string][]) : []),
    ...(allowKeyRemap ? ([["key", "Remap to key"]] as [string, string][]) : []),
    ["send", "Send keys"],
    ["action", "Run action"],
    ["layer", allowLayerHold ? "Activate layer" : "Toggle layer"],
    ["none", "Disable / swallow"],
  ];

  const switchKind = (k: string) => {
    if (k === "__unset") onChange(undefined);
    else if (k === "key") onChange({ kind: "key", key: "Escape" });
    else if (k === "send") onChange({ kind: "send", keys: "" });
    else if (k === "action") onChange({ kind: "action", action: "window.toggleMaximize" });
    else if (k === "layer") onChange({ kind: "layer", layer: layers[0] ?? "nav", toggle: !allowLayerHold });
    else onChange({ kind: "none" });
  };

  return (
    <div className="flex flex-col gap-2 w-full">
      <div className="flex items-center gap-2 flex-wrap">
        <Select value={kind} onChange={switchKind} options={options} width={170} />
        {value?.kind === "key" && (
          <div className="flex items-center gap-1.5">
            <KeyCapture value={value.key} singleKeyOnly allowModifierOnly onChange={(k) => onChange({ kind: "key", key: k })} placeholder="Pick key…" />
            <Select
              value={["Hyper", "IMEOff", "IMEOn", "LCtrl", "LAlt", "LShift", "LWin"].includes(value.key) ? value.key : ""}
              onChange={(k) => k && onChange({ kind: "key", key: k })}
              options={[
                ["", "Special…"],
                ["Hyper", "Hyper"],
                ["IMEOff", "英数 (IME Off)"],
                ["IMEOn", "かな (IME On)"],
                ["LCtrl", "LCtrl"],
                ["LAlt", "LAlt"],
                ["LShift", "LShift"],
                ["LWin", "LWin"],
              ]}
              width={130}
            />
          </div>
        )}
        {value?.kind === "send" && (
          <div className="flex items-center gap-2 flex-1 min-w-[200px]">
            <KeyCapture value={value.keys} allowModifierOnly onChange={(k) => onChange({ kind: "send", keys: k })} placeholder="Record keys…" />
            <input
              className={`${inputCls} flex-1 min-w-[120px] font-mono text-[12px]`}
              value={value.keys}
              placeholder="e.g. Ctrl+C or Shift+End, Delete"
              spellCheck={false}
              onChange={(e) => onChange({ kind: "send", keys: e.target.value })}
            />
          </div>
        )}
        {value?.kind === "layer" && (
          <div className="flex items-center gap-2 flex-wrap">
            <input
              list="tachyon-layer-names"
              className={`${inputCls} w-40`}
              value={value.layer}
              placeholder="Layer name (e.g. nav)"
              spellCheck={false}
              onChange={(e) => onChange({ ...value, layer: e.target.value })}
            />
            <datalist id="tachyon-layer-names">
              {layers.map((l) => (
                <option key={l} value={l} />
              ))}
            </datalist>
            {allowLayerHold && (
              <label className="flex items-center gap-1.5 text-[12px] text-muted select-none">
                <input
                  type="checkbox"
                  checked={!!value.toggle}
                  onChange={(e) => onChange({ ...value, toggle: e.target.checked })}
                />
                Toggle (stay on after release)
              </label>
            )}
          </div>
        )}
      </div>
      {value?.kind === "action" && (
        <ActionPicker value={value.action} onChange={(a) => onChange({ kind: "action", action: a })} catalog={catalog} />
      )}
    </div>
  );
}
