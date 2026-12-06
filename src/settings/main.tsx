import { StrictMode, useEffect, useState } from "react";
import { createRoot } from "react-dom/client";
import { Keyboard as KeyboardIcon, Mouse as MouseIcon, Search, Settings2 } from "lucide-react";
import "../shared/styles.css";
import { StoreProvider, useStore } from "./store";
import { on } from "../shared/ipc";
import { General } from "./pages/General";
import { Keyboard } from "./pages/Keyboard";
import { Mouse } from "./pages/Mouse";
import { Launchers } from "./pages/Launchers";

const MAIN = [
  { id: "keyboard", title: "Keyboard", icon: KeyboardIcon, C: Keyboard },
  { id: "mouse", title: "Mouse", icon: MouseIcon, C: Mouse },
  { id: "launchers", title: "Launchers", icon: Search, C: Launchers },
];
const PREFS = { id: "preferences", title: "Preferences", icon: Settings2, C: General };
const PAGES = [...MAIN, PREFS];

function Shell() {
  const { state, saving, saveError } = useStore();
  const [page, setPage] = useState(() => {
    try {
      const p = localStorage.getItem("tachyon.page") ?? "keyboard";
      return ["keyboard", "mouse", "launchers", "preferences"].includes(p) ? p : "keyboard";
    } catch {
      return "keyboard";
    }
  });
  useEffect(() => on<string>("settings-page", (id) => PAGES.some((p) => p.id === id) && go(id)), []);
  const P = PAGES.find((p) => p.id === page) ?? PAGES[0];
  const go = (id: string) => {
    setPage(id);
    try {
      localStorage.setItem("tachyon.page", id);
    } catch {
      /* ignore */
    }
  };
  return (
    <div className="h-full flex">
      <nav className="w-[210px] shrink-0 flex flex-col pt-3">
        <div className="flex items-center gap-2.5 px-5 h-14">
          <img src="/logo.svg" className="w-7 h-7 rounded-[8px] shadow-sm" />
          <div className="font-semibold tracking-[-0.01em]">Tachyon</div>
        </div>
        <div className="flex flex-col gap-0.5 px-2.5 mt-1">
          {MAIN.map((p) => (
            <button key={p.id} onClick={() => go(p.id)} className={`flex items-center gap-2.5 px-3 h-9 rounded-lg text-[13.5px] ${page === p.id ? "bg-accent-soft text-fg font-medium" : "text-muted hover:text-fg hover:bg-panel-2"}`}>
              <p.icon size={16} strokeWidth={page === p.id ? 2.2 : 1.8} />
              {p.title}
            </button>
          ))}
        </div>
        <div className="flex-1" />
        <div className="px-2.5 pb-3 flex flex-col gap-2">
          <div className="px-3 text-[11px] text-faint leading-relaxed">
            <div className={saveError ? "text-bad" : ""}>{saveError ? "Not saved — see error" : saving ? "Saving…" : "All changes saved"}</div>
            <div>
              {state.status.hooksPaused ? "Paused" : state.status.elevated ? "Running · administrator" : "Running"} · v{state.version}
            </div>
          </div>
          <button onClick={() => go(PREFS.id)} className={`flex items-center gap-2.5 px-3 h-9 rounded-lg text-[13px] ${page === PREFS.id ? "bg-accent-soft text-fg font-medium" : "text-muted hover:text-fg hover:bg-panel-2"}`}>
            <Settings2 size={15} strokeWidth={1.8} />
            Preferences
          </button>
        </div>
      </nav>
      <main className="flex-1 overflow-y-auto bg-app border-l border-line rounded-tl-2xl">
        <div className="max-w-[1080px] mx-auto px-8 py-7">
          <h1 className="text-[26px] font-semibold tracking-[-0.02em] mb-5">{P.title}</h1>
          {saveError && <div className="mb-4 rounded-lg border border-bad/50 bg-bad/10 p-3 text-[12.5px] text-bad font-mono">{saveError}</div>}
          <P.C />
        </div>
      </main>
    </div>
  );
}

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <StoreProvider>
      <Shell />
    </StoreProvider>
  </StrictMode>,
);
