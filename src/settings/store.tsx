import { createContext, useCallback, useContext, useEffect, useRef, useState, type ReactNode } from "react";
import { api, on, type AppState, type CatalogEntry, type Config } from "../shared/ipc";
import { applyTheme } from "../shared/theme";

type Ctx = {
  state: AppState;
  cfg: Config;
  update: (fn: (c: Config) => void) => void;
  refresh: () => Promise<void>;
  saveError?: string;
  saving: boolean;
  catalog: CatalogEntry[];
};

const C = createContext<Ctx | null>(null);

export function useStore() {
  const c = useContext(C);
  if (!c) throw new Error("store");
  return c;
}

export function StoreProvider({ children }: { children: ReactNode }) {
  const [state, setState] = useState<AppState | null>(null);
  const [cfg, setCfg] = useState<Config>(null);
  const [saveError, setSaveError] = useState<string>();
  const [saving, setSaving] = useState(false);
  const [catalog, setCatalog] = useState<CatalogEntry[]>([]);
  const pending = useRef<ReturnType<typeof setTimeout> | null>(null);
  const latest = useRef<Config>(null);

  const refresh = useCallback(async () => {
    const s = await api.getState();
    setState(s);
    if (!pending.current) {
      setCfg(s.config);
      latest.current = s.config;
    }
    applyTheme(s.config?.general?.theme);
  }, []);

  useEffect(() => {
    refresh();
    api.actionCatalog().then(setCatalog);
    const un1 = on("config-changed", () => refresh());
    const un2 = on("status-changed", () => refresh());
    return () => {
      un1();
      un2();
    };
  }, [refresh]);

  const update = useCallback((fn: (c: Config) => void) => {
    const next = structuredClone(latest.current);
    fn(next);
    latest.current = next;
    setCfg(next);
    setSaving(true);
    if (pending.current) clearTimeout(pending.current);
    pending.current = setTimeout(async () => {
      pending.current = null;
      try {
        await api.saveConfig(latest.current);
        setSaveError(undefined);
      } catch (e) {
        setSaveError(String(e));
      } finally {
        setSaving(false);
      }
    }, 350);
  }, []);

  if (!state || !cfg) return <div className="h-full grid place-items-center text-muted">Loading…</div>;
  return <C.Provider value={{ state, cfg, update, refresh, saveError, saving, catalog }}>{children}</C.Provider>;
}
