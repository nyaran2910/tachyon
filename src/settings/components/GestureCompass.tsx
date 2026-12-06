/* eslint-disable @typescript-eslint/no-explicit-any */
import { useState } from "react";
import { ArrowDown, ArrowDownLeft, ArrowDownRight, ArrowLeft, ArrowRight, ArrowUp, ArrowUpLeft, ArrowUpRight, Mouse as MouseIcon, Trash2 } from "lucide-react";
import { ActionPicker, describeAction } from "../ActionPicker";
import { Button } from "../../shared/ui";
import type { CatalogEntry } from "../../shared/ipc";

const DIRS: [string, typeof ArrowUp][] = [
  ["UpLeft", ArrowUpLeft], ["Up", ArrowUp], ["UpRight", ArrowUpRight],
  ["Left", ArrowLeft], ["", ArrowUp], ["Right", ArrowRight],
  ["DownLeft", ArrowDownLeft], ["Down", ArrowDown], ["DownRight", ArrowDownRight],
];

export function GestureCompass({
  bindings,
  onChange,
  catalog,
}: {
  bindings: Record<string, any>;
  onChange: (next: Record<string, any>) => void;
  catalog: CatalogEntry[];
}) {
  const [dir, setDir] = useState("Up");
  const cur = bindings?.[dir] ?? null;

  return (
    <div className="flex gap-5 items-start flex-wrap sm:flex-nowrap">
      <div className="grid grid-cols-3 gap-1.5 w-[240px] shrink-0">
        {DIRS.map(([d, Icon], i) =>
          d ? (
            <button
              type="button"
              key={i}
              onClick={() => setDir(d)}
              className={`h-[68px] rounded-xl border flex flex-col items-center justify-center gap-1 px-1 transition-colors ${
                dir === d ? "border-accent ring-1 ring-accent bg-panel" : "border-line bg-panel-2 hover:bg-panel-3"
              }`}
            >
              <Icon size={16} className={bindings?.[d] ? "text-fg" : "text-faint"} />
              <span className="text-[10px] leading-tight text-center line-clamp-2 text-muted">
                {bindings?.[d] ? describeAction(bindings[d], catalog) : "—"}
              </span>
            </button>
          ) : (
            <div key={i} className="h-[68px] rounded-full grid place-items-center text-faint">
              <MouseIcon size={20} />
            </div>
          ),
        )}
      </div>
      <div className="flex-1 min-w-[220px] flex flex-col gap-2">
        <div className="flex items-center justify-between">
          <div className="text-[13px] font-medium">Direction: {dir}</div>
          {cur && (
            <Button
              small
              kind="ghost"
              onClick={() => {
                const next = { ...(bindings ?? {}) };
                delete next[dir];
                onChange(next);
              }}
            >
              <Trash2 size={12} /> Clear
            </Button>
          )}
        </div>
        <ActionPicker
          value={cur}
          onChange={(a) => onChange({ ...(bindings ?? {}), [dir]: a })}
          catalog={catalog}
        />
      </div>
    </div>
  );
}
