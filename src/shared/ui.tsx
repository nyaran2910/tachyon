import { useEffect, useRef, useState, type ReactNode } from "react";
import { X } from "lucide-react";
import { api, on, type KeyEvent } from "./ipc";
import { MOD_ORDER, canonicalKey, comboLabel, modOfKey, type Mod } from "./keys";

export function Card({ title, desc, children, right }: { title?: ReactNode; desc?: ReactNode; children: ReactNode; right?: ReactNode }) {
  return (
    <section className="glass rounded-2xl">
      {(title || right) && (
        <header className="flex items-start gap-3 px-5 pt-4 pb-2">
          <div className="flex-1">
            {title && <h3 className="font-semibold text-[15px] tracking-[-0.01em]">{title}</h3>}
            {desc && <p className="text-[12.5px] text-muted mt-0.5">{desc}</p>}
          </div>
          {right}
        </header>
      )}
      <div className="px-5 pb-4 pt-1">{children}</div>
    </section>
  );
}

export function Row({ label, desc, children }: { label: ReactNode; desc?: ReactNode; children: ReactNode }) {
  return (
    <div className="flex items-center gap-6 py-2.5 border-b border-line/60 last:border-0">
      <div className="flex-1 min-w-0">
        <div className="text-[13.5px]">{label}</div>
        {desc && <div className="text-[12px] text-muted mt-0.5">{desc}</div>}
      </div>
      <div className="shrink-0 flex items-center gap-2">{children}</div>
    </div>
  );
}

export function Toggle({ value, onChange, disabled }: { value: boolean; onChange: (v: boolean) => void; disabled?: boolean }) {
  return (
    <button
      disabled={disabled}
      onClick={() => onChange(!value)}
      className={`w-[38px] h-[22px] rounded-full relative transition-colors ${value ? "bg-accent" : "bg-panel-3"} ${disabled ? "opacity-40" : ""}`}
    >
      <span className={`absolute top-[2px] w-[18px] h-[18px] rounded-full shadow-sm transition-all ${value ? "left-[18px] bg-accent-fg" : "left-[2px] bg-panel-solid"}`} />
    </button>
  );
}

export const inputCls = "bg-panel-2 border border-line rounded-lg px-2.5 h-8 text-[13px] outline-none focus:border-accent/60 focus:bg-panel";

export function TextInput({ value, onChange, placeholder, width = 260, mono }: { value: string; onChange: (v: string) => void; placeholder?: string; width?: number; mono?: boolean }) {
  const [v, setV] = useState(value);
  useEffect(() => setV(value), [value]);
  return (
    <input
      className={`${inputCls} ${mono ? "font-mono text-[12px]" : ""}`}
      style={{ width }}
      value={v}
      placeholder={placeholder}
      spellCheck={false}
      onChange={(e) => setV(e.target.value)}
      onBlur={() => v !== value && onChange(v)}
      onKeyDown={(e) => e.key === "Enter" && (e.target as HTMLInputElement).blur()}
    />
  );
}

export function NumberInput({ value, onChange, min, max, step = 1, width = 90 }: { value: number; onChange: (v: number) => void; min?: number; max?: number; step?: number; width?: number }) {
  return (
    <input
      type="number"
      className={inputCls}
      style={{ width }}
      value={value}
      min={min}
      max={max}
      step={step}
      onChange={(e) => {
        const n = Number(e.target.value);
        if (!Number.isNaN(n)) onChange(n);
      }}
    />
  );
}

export function Slider({ value, onChange, min, max, step = 1, suffix }: { value: number; onChange: (v: number) => void; min: number; max: number; step?: number; suffix?: string }) {
  return (
    <div className="flex items-center gap-2">
      <input type="range" className="w-44 accent-[var(--accent)]" value={value} min={min} max={max} step={step} onChange={(e) => onChange(Number(e.target.value))} />
      <span className="w-14 text-right text-[12.5px] text-muted tabular-nums">
        {value}
        {suffix}
      </span>
    </div>
  );
}

export function Select({ value, onChange, options, width }: { value: string; onChange: (v: string) => void; options: (string | [string, string])[]; width?: number }) {
  return (
    <select className={inputCls} style={{ width }} value={value} onChange={(e) => onChange(e.target.value)}>
      {options.map((o) => {
        const [v, l] = Array.isArray(o) ? o : [o, o];
        return (
          <option key={v} value={v}>
            {l}
          </option>
        );
      })}
    </select>
  );
}

export function Button({ children, onClick, kind = "default", small, disabled, title }: { children: ReactNode; onClick?: () => void; kind?: "default" | "primary" | "danger" | "ghost"; small?: boolean; disabled?: boolean; title?: string }) {
  const k = {
    default: "bg-panel-2 border border-line hover:bg-panel-3",
    primary: "bg-accent text-accent-fg hover:opacity-85",
    danger: "bg-panel-2 border border-line text-bad hover:bg-panel-3",
    ghost: "hover:bg-panel-2 text-muted hover:text-fg",
  }[kind];
  return (
    <button title={title} disabled={disabled} onClick={onClick} className={`${k} ${small ? "h-7 px-2.5 text-[12px]" : "h-8 px-3.5 text-[13px]"} rounded-full inline-flex items-center gap-1.5 disabled:opacity-40`}>
      {children}
    </button>
  );
}

/** Editable list of short strings (process names, folders...). */
export function TagInput({ values, onChange, placeholder }: { values: string[]; onChange: (v: string[]) => void; placeholder?: string }) {
  const [draft, setDraft] = useState("");
  const add = () => {
    const t = draft.trim();
    if (t && !values.includes(t)) onChange([...values, t]);
    setDraft("");
  };
  return (
    <div className="flex flex-wrap gap-1.5 items-center p-1.5 rounded-lg bg-panel-2 border border-line min-h-8">
      {values.map((v) => (
        <span key={v} className="inline-flex items-center gap-1 pl-2 pr-1 h-6 rounded-full bg-panel-3 text-[12px]">
          {v}
          <button className="text-faint hover:text-bad" onClick={() => onChange(values.filter((x) => x !== v))}>
            <X size={12} />
          </button>
        </span>
      ))}
      <input
        className="bg-transparent outline-none text-[12.5px] flex-1 min-w-[140px] px-1"
        value={draft}
        placeholder={placeholder ?? "Add…"}
        onChange={(e) => setDraft(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === "Enter" || e.key === ",") {
            e.preventDefault();
            add();
          } else if (e.key === "Backspace" && !draft && values.length) onChange(values.slice(0, -1));
        }}
        onBlur={add}
      />
    </div>
  );
}

export function Kbd({ combo }: { combo: string }) {
  if (!combo) return <span className="text-faint text-[12px]">Not set</span>;
  return (
    <span className="inline-flex gap-1">
      {comboLabel(combo)
        .split("+")
        .map((p, i) => (
          <span key={i} className="kbd !text-fg">
            {p}
          </span>
        ))}
    </span>
  );
}

/**
 * Records a shortcut from the *physical* keys (via the hook), so presets and
 * remaps never interfere. Supports single keys (`F13`), standard combos (`Ctrl+Shift+T`),
 * AND arbitrary-key combos (`F13+V`, `Ctrl+F13+V`, `Space+H`).
 * Esc alone cancels, Backspace alone clears.
 */
export function KeyCapture({
  value,
  onChange,
  allowModifierOnly,
  singleKeyOnly,
  allowClear = true,
  placeholder,
  compact,
}: {
  value: string;
  onChange: (v: string) => void;
  allowModifierOnly?: boolean;
  singleKeyOnly?: boolean;
  allowClear?: boolean;
  placeholder?: string;
  compact?: boolean;
}) {
  const [rec, setRec] = useState(false);
  const heldMods = useRef(new Set<Mod>());
  const seenMods = useRef(new Set<Mod>());
  const heldKeys = useRef<string[]>([]);
  const seenKeys = useRef<string[]>([]);
  const done = useRef(false);
  const cb = useRef(onChange);
  cb.current = onChange;

  useEffect(() => {
    if (!rec) return;
    heldMods.current.clear();
    seenMods.current.clear();
    heldKeys.current = [];
    seenKeys.current = [];
    done.current = false;
    api.setKeyCapture(true);
    const finish = (v: string | null) => {
      if (done.current) return;
      done.current = true;
      setRec(false);
      api.setKeyCapture(false);
      if (v !== null) cb.current(v);
    };
    const un = on<KeyEvent>("key-event", (e) => {
      const name = canonicalKey(e.name) ?? e.name;
      const mod = modOfKey(name);

      if (singleKeyOnly) {
        if (!e.down) return;
        if (name === "Escape") return finish(null);
        if (name === "Backspace" && allowClear) return finish("");
        return finish(name);
      }

      if (mod) {
        if (e.down) {
          heldMods.current.add(mod);
          seenMods.current.add(mod);
        } else {
          heldMods.current.delete(mod);
          if (heldMods.current.size === 0 && heldKeys.current.length === 0 && seenKeys.current.length === 0 && allowModifierOnly && seenMods.current.size) {
            finish(MOD_ORDER.filter((m) => seenMods.current.has(m)).join("+"));
          }
        }
        return;
      }

      if (e.down) {
        const alone = heldMods.current.size === 0 && heldKeys.current.length === 0 && seenKeys.current.length === 0;
        if (alone && name === "Escape") return finish(null);
        if (alone && name === "Backspace" && allowClear) return finish("");
        if (!heldKeys.current.includes(name)) heldKeys.current.push(name);
        if (!seenKeys.current.includes(name)) seenKeys.current.push(name);
      } else {
        heldKeys.current = heldKeys.current.filter((k) => k !== name);
        if (seenKeys.current.length > 0) {
          const mods = MOD_ORDER.filter((m) => seenMods.current.has(m));
          finish([...mods, ...seenKeys.current].join("+"));
        }
      }
    });
    const t = setTimeout(() => finish(null), 15000);
    return () => {
      un();
      clearTimeout(t);
      api.setKeyCapture(false);
    };
  }, [rec, allowModifierOnly, singleKeyOnly, allowClear]);

  return (
    <button
      type="button"
      onClick={() => setRec((r) => !r)}
      className={`${compact ? "min-w-[110px] h-7 px-2" : "min-w-[150px] h-8 px-2.5"} rounded-lg border text-left flex items-center gap-2 ${rec ? "border-accent/60 bg-accent-soft" : "border-line bg-panel-2 hover:bg-panel-3"}`}
    >
      {rec ? (
        <span className="text-fg text-[12px] animate-pulse">Press key(s)… (Esc cancel)</span>
      ) : value ? (
        <Kbd combo={value} />
      ) : (
        <span className="text-faint text-[12px]">{placeholder ?? "Not set"}</span>
      )}
    </button>
  );
}

export function Badge({ children, strong }: { children: ReactNode; color?: string; strong?: boolean }) {
  return (
    <span className={`inline-flex items-center px-2 h-5 rounded-full text-[11px] font-medium ${strong ? "bg-accent text-accent-fg" : "bg-panel-3 text-muted"}`}>{children}</span>
  );
}
