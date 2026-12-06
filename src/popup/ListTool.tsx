import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { api, type Item, type ItemAction } from "../shared/ipc";
import { ItemIcon } from "../shared/Icon";
import { Highlight } from "../shared/Highlight";

const TOOL_META: Record<string, { title: string; placeholder: string; icon: string; detail?: boolean; debounce?: number; refreshMs?: number }> = {
  apps: { title: "Apps", placeholder: "Search applications…", icon: "lucide:app-window" },
  commands: { title: "Commands", placeholder: "Run a command — window, desktop, system…", icon: "lucide:zap" },
  windows: { title: "Windows", placeholder: "Switch to window…", icon: "lucide:layout-grid" },
  processes: { title: "Processes", placeholder: "Find a process — Enter to force quit", icon: "lucide:cpu", refreshMs: 1500 },
  folders: { title: "Folders", placeholder: "Search folders…", icon: "lucide:folder", debounce: 30 },
  browser: { title: "Bookmarks", placeholder: "Search bookmarks & reading list, or the web…", icon: "lucide:bookmark", debounce: 20 },
  clipboard: { title: "Clipboard", placeholder: "Search clipboard history…", icon: "lucide:files", detail: true },
  snippets: { title: "Snippets", placeholder: "Search snippets…", icon: "lucide:text-cursor-input", detail: true },
};

function shortcutOf(e: React.KeyboardEvent): string {
  const parts: string[] = [];
  if (e.ctrlKey) parts.push("Ctrl");
  if (e.shiftKey) parts.push("Shift");
  if (e.altKey) parts.push("Alt");
  const k = e.key === "Enter" ? "Enter" : e.key.length === 1 ? e.key.toUpperCase() : e.key;
  parts.push(k);
  return parts.join("+");
}

const TONE: Record<string, string> = {
  accent: "text-fg bg-panel-3 font-medium",
  warn: "text-fg bg-panel-3 font-semibold",
  muted: "text-faint",
  default: "text-muted bg-panel-2",
};

export function ListTool({ tool }: { tool: string }) {
  const meta = TOOL_META[tool] ?? TOOL_META.apps;
  const [query, setQuery] = useState("");
  const [items, setItems] = useState<Item[]>([]);
  const [sel, setSel] = useState(0);
  const [status, setStatus] = useState<string>();
  const [toast, setToast] = useState<string>();
  const [icons, setIcons] = useState<Record<string, string>>({});
  const [panel, setPanel] = useState(false);
  const [panelSel, setPanelSel] = useState(0);
  const [image, setImage] = useState<string | null>(null);
  const seq = useRef(0);
  const inputRef = useRef<HTMLInputElement>(null);
  const listRef = useRef<HTMLDivElement>(null);
  const selectedId = useRef<string | null>(null);

  const run = useCallback(
    async (q: string, keepSelection: boolean) => {
      const s = ++seq.current;
      const r = await api.toolQuery(tool, q, s);
      if (r.seq !== seq.current) return;
      setItems(r.items);
      setStatus(r.status);
      if (keepSelection && selectedId.current) {
        const i = r.items.findIndex((it) => it.id === selectedId.current);
        setSel((prev) => (i >= 0 ? i : Math.min(prev, Math.max(0, r.items.length - 1))));
      } else setSel(0);
    },
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [tool],
  );

  useEffect(() => {
    const d = meta.debounce ?? 0;
    const t = setTimeout(() => run(query, false), d);
    return () => clearTimeout(t);
  }, [query, run, meta.debounce]);

  useEffect(() => {
    if (!meta.refreshMs) return;
    const t = setInterval(() => run(query, true), meta.refreshMs);
    return () => clearInterval(t);
  }, [query, run, meta.refreshMs]);

  useEffect(() => {
    selectedId.current = items[sel]?.id ?? null;
  }, [items, sel]);

  // lazy icons
  useEffect(() => {
    const missing = Array.from(new Set(items.map((i) => i.iconKey).filter((k): k is string => !!k && !(k in icons))));
    if (!missing.length) return;
    api.toolIcons(missing).then((got) => {
      const next = { ...icons };
      for (const k of missing) next[k] = got[k] ?? "";
      setIcons(next);
    });
  }, [items, icons]);

  // image preview for clipboard images
  useEffect(() => {
    setImage(null);
    const it = items[sel];
    if (tool === "clipboard" && it && it.title.startsWith("Image")) {
      api.toolDetail(tool, it.id).then((d) => setImage(d ?? null));
    }
  }, [items, sel, tool]);

  useEffect(() => {
    const el = listRef.current?.querySelector<HTMLElement>(`[data-idx="${sel}"]`);
    el?.scrollIntoView({ block: "nearest" });
  }, [sel]);

  useEffect(() => {
    const f = () => inputRef.current?.focus();
    window.addEventListener("focus", f);
    f();
    const raf = requestAnimationFrame(f);
    const t = setTimeout(f, 40);
    return () => {
      window.removeEventListener("focus", f);
      cancelAnimationFrame(raf);
      clearTimeout(t);
    };
  }, []);

  const flash = (m?: string) => {
    if (!m) return;
    setToast(m);
    setTimeout(() => setToast(undefined), 2200);
  };

  const exec = async (item: Item | undefined, action: ItemAction | undefined) => {
    if (!item || !action) return;
    setPanel(false);
    const r = await api.toolExecute(tool, item.id, action.id);
    flash(r.message);
    if (r.refresh) run(query, true);
  };

  const current = items[sel];
  const onKey = (e: React.KeyboardEvent) => {
    if (panel) {
      const acts = current?.actions ?? [];
      if (e.key === "ArrowDown") setPanelSel((s) => (s + 1) % Math.max(1, acts.length));
      else if (e.key === "ArrowUp") setPanelSel((s) => (s - 1 + acts.length) % Math.max(1, acts.length));
      else if (e.key === "Enter") exec(current, acts[panelSel]);
      else if (e.key === "Escape" || (e.ctrlKey && e.key.toLowerCase() === "k")) setPanel(false);
      else return;
      e.preventDefault();
      e.stopPropagation();
      return;
    }
    if (e.key === "ArrowDown") {
      setSel((s) => (items.length ? (s + 1) % items.length : 0));
    } else if (e.key === "ArrowUp") {
      setSel((s) => (items.length ? (s - 1 + items.length) % items.length : 0));
    } else if (e.key === "PageDown") {
      setSel((s) => Math.min(items.length - 1, s + 8));
    } else if (e.key === "PageUp") {
      setSel((s) => Math.max(0, s - 8));
    } else if ((e.ctrlKey || e.altKey) && e.key.toLowerCase() === "k") {
      setPanelSel(0);
      setPanel(true);
    } else {
      const sc = shortcutOf(e);
      if (sc === "Ctrl+C" && (inputRef.current?.selectionEnd ?? 0) > (inputRef.current?.selectionStart ?? 0)) return;
      const a = current?.actions.find((x) => x.shortcut === sc);
      if (!a) {
        if (sc === "Enter" && !current) e.preventDefault();
        return;
      }
      exec(current, a);
    }
    e.preventDefault();
  };

  const sections = useMemo(() => items.map((it, i) => (it.section && it.section !== items[i - 1]?.section ? it.section : null)), [items]);
  const primary = current?.actions[0];

  return (
    <div className="h-full flex flex-col bg-app text-fg" onKeyDown={onKey}>
      <div className="flex items-center gap-3 px-4 h-[58px] border-b border-line shrink-0">
        <ItemIcon icon={meta.icon} size={24} />
        <input
          ref={inputRef}
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          placeholder={meta.placeholder}
          spellCheck={false}
          className="flex-1 bg-transparent outline-none text-[17px] placeholder:text-faint"
        />
        <span className="kbd">{meta.title}</span>
      </div>

      <div className="flex-1 flex min-h-0">
        <div ref={listRef} className={`${meta.detail ? "w-[46%] border-r border-line" : "w-full"} overflow-y-auto py-1.5`}>
          {items.length === 0 && <div className="text-center text-faint mt-16">No results</div>}
          {items.map((it, i) => (
            <div key={it.id + i}>
              {sections[i] && <div className="px-4 pt-2 pb-1 text-[11px] font-semibold uppercase tracking-wide text-faint">{sections[i]}</div>}
              <div
                data-idx={i}
                onMouseMove={() => sel !== i && setSel(i)}
                onClick={() => exec(it, it.actions[0])}
                className={`mx-1.5 px-2.5 h-[46px] flex items-center gap-3 rounded-xl cursor-default ${i === sel ? "bg-accent-soft" : ""}`}
              >
                <ItemIcon icon={it.icon ?? (it.iconKey ? icons[it.iconKey] || undefined : undefined) ?? "lucide:app-window"} size={26} />
                <div className="min-w-0 flex-1 flex items-baseline gap-2">
                  <Highlight text={it.title} indices={it.highlightSubtitle ? [] : it.highlight} className="truncate font-medium" />
                  {it.subtitle && (
                    <Highlight text={it.subtitle} indices={it.highlightSubtitle ? it.highlight : []} className="truncate text-[12.5px] text-muted min-w-0" />
                  )}
                </div>
                {!meta.detail &&
                  it.accessories.map((a, j) => (
                    <span key={j} className={`text-[11.5px] px-1.5 py-0.5 rounded-md whitespace-nowrap ${TONE[a.tone] ?? TONE.default}`}>
                      {a.text}
                    </span>
                  ))}
              </div>
            </div>
          ))}
        </div>
        {meta.detail && (
          <div className="flex-1 min-w-0 p-4 overflow-auto">
            {current && (
              <div className="h-full flex flex-col gap-3">
                {image ? (
                  <img src={image} className="max-h-[70%] object-contain rounded-lg border border-line self-start" />
                ) : (
                  <pre className="flex-1 whitespace-pre-wrap break-words font-mono text-[12.5px] leading-relaxed text-fg/90 select-text">{current.detail ?? current.title}</pre>
                )}
                <div className="flex flex-wrap gap-1.5 border-t border-line pt-2">
                  {current.subtitle && <span className="text-[11.5px] text-muted">{current.subtitle}</span>}
                  {current.accessories.map((a, j) => (
                    <span key={j} className={`text-[11px] px-1.5 py-0.5 rounded-md ${TONE[a.tone] ?? TONE.default}`}>
                      {a.text}
                    </span>
                  ))}
                </div>
              </div>
            )}
          </div>
        )}
      </div>

      <div className="h-[38px] shrink-0 border-t border-line flex items-center px-3 gap-3 text-[12px] text-muted bg-panel-2 relative">
        <span className="truncate flex-1">{toast ?? status ?? ""}</span>
        {primary && (
          <button className="flex items-center gap-1.5 hover:text-fg" onClick={() => exec(current, primary)}>
            {primary.title} <span className="kbd">↵</span>
          </button>
        )}
        <span className="w-px h-4 bg-line" />
        <button className="flex items-center gap-1.5 hover:text-fg" onClick={() => setPanel((p) => !p)}>
          Actions <span className="kbd">Ctrl K</span>
        </button>
        {panel && current && (
          <div className="absolute right-2 bottom-[44px] w-[320px] rounded-2xl glass !bg-panel-solid/95 p-1.5">
            <div className="px-2.5 py-1.5 text-[11px] text-faint truncate">{current.title}</div>
            {current.actions.map((a, i) => (
              <div
                key={a.id}
                onMouseMove={() => setPanelSel(i)}
                onClick={() => exec(current, a)}
                className={`flex items-center justify-between px-2.5 h-8 rounded-xl ${i === panelSel ? "bg-accent-soft text-fg" : "text-fg/90"}`}
              >
                <span>{a.title}</span>
                <span className="kbd">{a.shortcut.replace("Enter", "↵")}</span>
              </div>
            ))}
          </div>
        )}
      </div>
    </div>
  );
}
