import { useMemo, useState } from "react";
import type { CatalogEntry } from "../shared/ipc";
import { inputCls, KeyCapture } from "../shared/ui";
import { comboLabel } from "../shared/keys";

/* eslint-disable @typescript-eslint/no-explicit-any */

const SPECIAL = [
  ["__send", "Send keys…"],
  ["__run", "Run program…"],
  ["__open", "Open URL / file / folder…"],
  ["__text", "Type text…"],
  ["__json", "Custom JSON…"],
] as const;

function norm(a: unknown): string {
  if (typeof a === "string") return JSON.stringify({ type: a });
  return JSON.stringify(a);
}

export function describeAction(a: any, catalog: CatalogEntry[]): string {
  if (a == null) return "—";
  const hit = catalog.find((c) => norm(c.action) === norm(a));
  if (hit) return hit.title;
  const t = typeof a === "string" ? a : a.type;
  switch (t) {
    case "keys.send":
      return `Send ${comboLabel(a.keys)}`;
    case "run":
      return `Run ${String(a.path).split(/[\\/]/).pop()}`;
    case "open":
      return `Open ${a.target}`;
    case "text.type":
      return `Type “${String(a.text).slice(0, 20)}”`;
    case "window.snap":
      return `Snap ${a.layout}`;
    case "macro":
      return `Macro (${a.steps?.length ?? 0} steps)`;
    case "tool.open":
      return `Open ${a.tool}`;
    default:
      return t ?? "Action";
  }
}

/** Short label for keycaps. */
export function shortAction(a: any, catalog: CatalogEntry[]): string {
  const t = typeof a === "string" ? a : a?.type;
  if (t === "desktop.switch") return `Desk ${a.index}`;
  if (t === "desktop.moveWindow") return `→Desk ${a.index}`;
  if (t === "tool.open") return String(a.tool).replace(/^\w/, (c: string) => c.toUpperCase());
  if (t === "window.snap") return String(a.layout).replace(/([A-Z])/g, " $1").replace(/^\w/, (c: string) => c.toUpperCase());
  if (t === "keys.send") return comboLabel(a.keys);
  return describeAction(a, catalog).replace(/^(Switch to |Move Window to |Search |Toggle )/, "");
}

export function ActionPicker({ value, onChange, catalog }: { value: any; onChange: (a: any) => void; catalog: CatalogEntry[] }) {
  const current = useMemo(() => {
    if (value == null) return "";
    const i = catalog.findIndex((c) => norm(c.action) === norm(value));
    if (i >= 0) return String(i);
    const t = typeof value === "string" ? value : value.type;
    if (t === "keys.send") return "__send";
    if (t === "run") return "__run";
    if (t === "open") return "__open";
    if (t === "text.type") return "__text";
    return "__json";
  }, [value, catalog]);
  const [json, setJson] = useState(() => JSON.stringify(value ?? {}, null, 2));
  const [jsonErr, setJsonErr] = useState<string>();

  const groups = useMemo(() => {
    const g = new Map<string, [number, CatalogEntry][]>();
    catalog.forEach((c, i) => {
      if (!g.has(c.category)) g.set(c.category, []);
      g.get(c.category)!.push([i, c]);
    });
    return [...g.entries()];
  }, [catalog]);

  const pick = (v: string) => {
    if (v === "__send") onChange({ type: "keys.send", keys: "" });
    else if (v === "__run") onChange({ type: "run", path: "" });
    else if (v === "__open") onChange({ type: "open", target: "" });
    else if (v === "__text") onChange({ type: "text.type", text: "" });
    else if (v === "__json") {
      setJson(JSON.stringify(value ?? { type: "macro", steps: [] }, null, 2));
      onChange(value ?? { type: "macro", steps: [] });
    } else onChange(catalog[Number(v)].action);
  };

  return (
    <div className="flex flex-col gap-2 w-full">
      <select className={inputCls} value={current} onChange={(e) => pick(e.target.value)}>
        <option value="" disabled>
          Choose an action…
        </option>
        {groups.map(([cat, list]) => (
          <optgroup key={cat} label={cat}>
            {list.map(([i, c]) => (
              <option key={i} value={String(i)}>
                {c.title}
              </option>
            ))}
          </optgroup>
        ))}
        <optgroup label="Other">
          {SPECIAL.map(([v, l]) => (
            <option key={v} value={v}>
              {l}
            </option>
          ))}
        </optgroup>
      </select>
      {current === "__send" && (
        <div className="flex items-center gap-2 text-[12.5px] text-muted">
          Keys <KeyCapture value={value.keys ?? ""} onChange={(k) => onChange({ ...value, keys: k })} />
        </div>
      )}
      {current === "__run" && (
        <div className="flex flex-col gap-1.5">
          <input className={inputCls} placeholder="Program (e.g. wt.exe or C:\\Tools\\app.exe)" value={value.path ?? ""} onChange={(e) => onChange({ ...value, path: e.target.value })} />
          <input
            className={inputCls}
            placeholder="Arguments (space separated)"
            value={(value.args ?? []).join(" ")}
            onChange={(e) => onChange({ ...value, args: e.target.value.split(" ").filter(Boolean) })}
          />
          <label className="flex items-center gap-2 text-[12px] text-muted">
            <input type="checkbox" checked={!!value.elevated} onChange={(e) => onChange({ ...value, elevated: e.target.checked })} /> Run as administrator (asks once)
          </label>
        </div>
      )}
      {current === "__open" && <input className={inputCls} placeholder="https://… or C:\\path" value={value.target ?? ""} onChange={(e) => onChange({ ...value, target: e.target.value })} />}
      {current === "__text" && <textarea className={`${inputCls} h-20 py-1.5`} value={value.text ?? ""} onChange={(e) => onChange({ ...value, text: e.target.value })} />}
      {current === "__json" && (
        <>
          <textarea
            className={`${inputCls} h-32 py-1.5 font-mono text-[12px]`}
            value={json}
            spellCheck={false}
            onChange={(e) => {
              setJson(e.target.value);
              try {
                onChange(JSON.parse(e.target.value));
                setJsonErr(undefined);
              } catch (err) {
                setJsonErr(String(err));
              }
            }}
          />
          {jsonErr && <div className="text-bad text-[11.5px]">{jsonErr}</div>}
        </>
      )}
    </div>
  );
}
