import { useEffect, useMemo, useState } from "react";
import { Plus, Search, Trash2 } from "lucide-react";
import { api, on, type Snippet, type SnippetsFile } from "../../shared/ipc";
import { Button, Card, TagInput, inputCls } from "../../shared/ui";

export function Snippets() {
  const [file, setFile] = useState<SnippetsFile | null>(null);
  const [sel, setSel] = useState(0);
  const [q, setQ] = useState("");
  const [err, setErr] = useState<string>();
  const [dirty, setDirty] = useState(false);

  const load = () => api.getSnippets().then((f) => setFile({ ...f, snippets: f.snippets ?? [] }));
  useEffect(() => {
    load();
    return on("config-changed", () => !dirty && load());
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  useEffect(() => {
    if (!dirty || !file) return;
    const t = setTimeout(async () => {
      try {
        await api.saveSnippets(file);
        setErr(undefined);
        setDirty(false);
      } catch (e) {
        setErr(String(e));
      }
    }, 500);
    return () => clearTimeout(t);
  }, [file, dirty]);

  const list = useMemo(() => (file?.snippets ?? []).map((s, i) => [s, i] as const).filter(([s]) => !q || `${s.name} ${s.keyword ?? ""} ${s.text}`.toLowerCase().includes(q.toLowerCase())), [file, q]);
  if (!file) return null;
  const cur = file.snippets[sel];
  const set = (fn: (s: Snippet) => void) => {
    const next = structuredClone(file);
    fn(next.snippets[sel]);
    setFile(next);
    setDirty(true);
  };

  return (
    <Card
      title="Snippets"
      desc="Placeholders: {date} {time} {datetime} {date:%Y/%m/%d} {clipboard} {cursor}. Saved to snippets.json."
      right={
        <Button
          small
          kind="primary"
          onClick={() => {
            const next = structuredClone(file);
            next.snippets.unshift({ name: "New snippet", keyword: "", text: "" });
            setFile(next);
            setSel(0);
            setDirty(true);
          }}
        >
          <Plus size={13} /> New
        </Button>
      }
    >
      {err && <div className="text-bad text-[12.5px] mb-2">{err}</div>}
      <div className="flex gap-4 h-[560px]">
        <div className="w-[280px] flex flex-col gap-2 shrink-0">
          <div className="flex items-center gap-2 px-2 rounded-md bg-panel-2 border border-line">
            <Search size={14} className="text-faint" />
            <input className="bg-transparent outline-none h-8 flex-1 text-[13px]" placeholder="Filter…" value={q} onChange={(e) => setQ(e.target.value)} />
          </div>
          <div className="flex-1 overflow-auto flex flex-col gap-0.5">
            {list.map(([s, i]) => (
              <button key={i} onClick={() => setSel(i)} className={`text-left px-2.5 py-1.5 rounded-md ${i === sel ? "bg-accent-soft" : "hover:bg-panel-2"}`}>
                <div className="text-[13px] truncate">{s.name || "Untitled"}</div>
                <div className="text-[11.5px] text-faint truncate font-mono">{s.keyword || "—"}</div>
              </button>
            ))}
          </div>
        </div>
        {cur ? (
          <div className="flex-1 flex flex-col gap-2.5 min-w-0">
            <div className="flex gap-2">
              <input className={`${inputCls} flex-1`} value={cur.name} placeholder="Name" onChange={(e) => set((s) => (s.name = e.target.value))} />
              <input className={`${inputCls} w-40 font-mono`} value={cur.keyword ?? ""} placeholder=";keyword" onChange={(e) => set((s) => (s.keyword = e.target.value || undefined))} />
              <Button
                kind="danger"
                small
                onClick={() => {
                  const next = structuredClone(file);
                  next.snippets.splice(sel, 1);
                  setFile(next);
                  setSel(Math.max(0, sel - 1));
                  setDirty(true);
                }}
              >
                <Trash2 size={13} />
              </Button>
            </div>
            <textarea className={`${inputCls} flex-1 py-2 font-mono text-[13px] resize-none h-auto`} value={cur.text} onChange={(e) => set((s) => (s.text = e.target.value))} spellCheck={false} />
            <TagInput values={cur.tags ?? []} onChange={(v) => set((s) => (s.tags = v.length ? v : undefined))} placeholder="Tags…" />
          </div>
        ) : (
          <div className="flex-1 grid place-items-center text-muted">No snippet selected</div>
        )}
      </div>
    </Card>
  );
}
