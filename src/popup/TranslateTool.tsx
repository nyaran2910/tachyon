import { useEffect, useRef, useState } from "react";
import { ArrowLeftRight, Copy, Languages, CornerDownLeft } from "lucide-react";
import { api, type Translation } from "../shared/ipc";

export function TranslateTool({ initial }: { initial: string }) {
  const [text, setText] = useState(initial);
  const [from, setFrom] = useState("auto");
  const [to, setTo] = useState("auto");
  const [res, setRes] = useState<Translation | null>(null);
  const [err, setErr] = useState<string>();
  const [busy, setBusy] = useState(false);
  const [langs, setLangs] = useState<[string, string][]>([]);
  const [toast, setToast] = useState<string>();
  const ta = useRef<HTMLTextAreaElement>(null);
  const seq = useRef(0);

  useEffect(() => {
    api.languages().then(setLangs);
    const f = () => ta.current?.focus();
    window.addEventListener("focus", f);
    f();
    const raf = requestAnimationFrame(f);
    const t = setTimeout(f, 40);
    ta.current?.select();
    return () => {
      window.removeEventListener("focus", f);
      cancelAnimationFrame(raf);
      clearTimeout(t);
    };
  }, []);

  useEffect(() => {
    if (!text.trim()) {
      setRes(null);
      setErr(undefined);
      return;
    }
    const s = ++seq.current;
    const t = setTimeout(async () => {
      setBusy(true);
      try {
        const r = await api.translate(text, from, to);
        if (s === seq.current) {
          setRes(r);
          setErr(undefined);
        }
      } catch (e) {
        if (s === seq.current) setErr(String(e));
      } finally {
        if (s === seq.current) setBusy(false);
      }
    }, 350);
    return () => clearTimeout(t);
  }, [text, from, to]);

  const name = (code?: string) => langs.find(([c]) => c.split("-")[0] === code?.split("-")[0])?.[1] ?? code ?? "";
  const flash = (m: string) => {
    setToast(m);
    setTimeout(() => setToast(undefined), 1800);
  };

  const copy = () => {
    if (!res?.text) return;
    api.copyText(res.text);
    flash("Copied translation");
  };
  const paste = () => res?.text && api.pasteText(res.text);
  const swap = () => {
    if (!res) return;
    setFrom(res.target);
    setTo(res.source);
    setText(res.text);
  };

  const onKey = (e: React.KeyboardEvent) => {
    const kl = e.code?.startsWith("Key") && e.code.length === 4 ? e.code[3].toUpperCase() : e.key.toUpperCase();
    if (e.ctrlKey && e.key === "Enter") {
      e.preventDefault();
      paste();
    } else if (e.ctrlKey && e.shiftKey && kl === "C") {
      e.preventDefault();
      copy();
    } else if (e.ctrlKey && !e.shiftKey && kl === "S") {
      e.preventDefault();
      swap();
    } else if (e.ctrlKey && !e.altKey && !e.shiftKey && ta.current) {
      const el = ta.current;
      const s = el.selectionStart ?? text.length;
      const end = el.selectionEnd ?? text.length;
      const move = (pos: number) => requestAnimationFrame(() => el.setSelectionRange(pos, pos));
      if (kl === "H") {
        e.preventDefault();
        if (s !== end) {
          setText(text.slice(0, s) + text.slice(end));
          move(s);
        } else if (s > 0) {
          setText(text.slice(0, s - 1) + text.slice(s));
          move(s - 1);
        }
      } else if (kl === "D") {
        e.preventDefault();
        if (s !== end) {
          setText(text.slice(0, s) + text.slice(end));
          move(s);
        } else if (s < text.length) {
          setText(text.slice(0, s) + text.slice(s + 1));
          move(s);
        }
      } else if (kl === "B") {
        e.preventDefault();
        move(s !== end ? s : Math.max(0, s - 1));
      } else if (kl === "F") {
        e.preventDefault();
        move(s !== end ? end : Math.min(text.length, end + 1));
      } else if (kl === "E") {
        e.preventDefault();
        const nl = text.indexOf("\n", end);
        move(nl === -1 ? text.length : nl);
      } else if (kl === "U") {
        e.preventDefault();
        const lineStart = text.lastIndexOf("\n", Math.max(0, s - 1)) + 1;
        setText(text.slice(0, lineStart) + text.slice(end));
        move(lineStart);
      } else if (kl === "W") {
        e.preventDefault();
        const left = text.slice(0, s);
        const trimmed = left.replace(/\S+\s*$/, "");
        setText(trimmed + text.slice(end));
        move(trimmed.length);
      }
    }
  };

  const sel = "bg-panel-2 border border-line rounded-full px-2.5 py-1 text-[12.5px] outline-none";
  return (
    <div className="h-full flex flex-col bg-app" onKeyDown={onKey}>
      <div className="h-[52px] flex items-center gap-2 px-4 border-b border-line shrink-0">
        <Languages size={20} className="text-fg" />
        <span className="font-semibold mr-2">Translate</span>
        <select className={sel} value={from} onChange={(e) => setFrom(e.target.value)}>
          <option value="auto">{res && from === "auto" ? `Auto · ${name(res.source)}` : "Detect language"}</option>
          {langs.map(([c, n]) => (
            <option key={c} value={c}>
              {n}
            </option>
          ))}
        </select>
        <button className="p-1.5 rounded-md hover:bg-panel-2 text-muted" title="Swap (Ctrl+S)" onClick={swap}>
          <ArrowLeftRight size={16} />
        </button>
        <select className={sel} value={to} onChange={(e) => setTo(e.target.value)}>
          <option value="auto">{res && to === "auto" ? `Auto · ${name(res.target)}` : "Priority languages"}</option>
          {langs.map(([c, n]) => (
            <option key={c} value={c}>
              {n}
            </option>
          ))}
        </select>
        <span className="flex-1" />
        {busy && <span className="text-[12px] text-faint">Translating…</span>}
      </div>
      <div className="flex-1 grid grid-cols-2 min-h-0">
        <textarea
          ref={ta}
          value={text}
          onChange={(e) => setText(e.target.value)}
          placeholder="Type or paste text…"
          spellCheck={false}
          className="resize-none bg-transparent outline-none p-4 text-[15px] leading-relaxed border-r border-line placeholder:text-faint"
        />
        <div className="p-4 overflow-auto text-[15px] leading-relaxed select-text whitespace-pre-wrap">
          {err ? <span className="text-bad text-[13px]">{err}</span> : res?.text ? res.text : <span className="text-faint">Translation</span>}
        </div>
      </div>
      <div className="h-[38px] shrink-0 border-t border-line flex items-center px-3 gap-3 text-[12px] text-muted bg-panel-2">
        <span className="flex-1 truncate">
          {toast ?? (res ? `${name(res.source)} → ${name(res.target)}${res.detectedBy === "local" ? " · detected locally" : ""}` : "Priority-language translation")}
        </span>
        <button className="flex items-center gap-1.5 hover:text-fg" onClick={copy}>
          <Copy size={13} /> Copy <span className="kbd">Ctrl Shift C</span>
        </button>
        <button className="flex items-center gap-1.5 hover:text-fg" onClick={paste}>
          <CornerDownLeft size={13} /> Paste <span className="kbd">Ctrl ↵</span>
        </button>
      </div>
    </div>
  );
}
