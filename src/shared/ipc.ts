import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

export type Accessory = { text: string; tone: "default" | "accent" | "warn" | "muted" | string };
export type ItemAction = { id: string; title: string; shortcut: string };
export type Item = {
  id: string;
  title: string;
  subtitle?: string;
  icon?: string;
  iconKey?: string;
  accessories: Accessory[];
  highlight: number[];
  highlightSubtitle: boolean;
  actions: ItemAction[];
  detail?: string;
  section?: string;
};
export type QueryResponse = { seq: number; items: Item[]; status?: string };
export type ExecResult = { close: boolean; refresh: boolean; message?: string };
export type Translation = { text: string; source: string; target: string; detectedBy: string };

export type ConfigError = { path: string; line: number; column: number; message: string };
export type Status = {
  configError: ConfigError | null;
  snippetsError: string | null;
  warnings: string[];
  hooksPaused: boolean;
  elevated: boolean;
  virtualDesktopsOk: boolean;
  virtualDesktopsError: string | null;
};

export type PresetBinding = {
  id: string;
  kind: "hotkey" | "remap";
  keys?: string;
  send?: string;
  action?: unknown;
  from?: string;
  to?: string;
  tap?: string;
  hold?: string;
  onlyProcesses: string[];
  description: string;
};
export type PresetDef = { id: string; group: string; title: string; description: string; bindings: PresetBinding[] };

// eslint-disable-next-line @typescript-eslint/no-explicit-any
export type Config = any;

export type AppState = {
  version: string;
  config: Config;
  configPath: string;
  configDir: string;
  dataDir: string;
  status: Status;
  presets: PresetDef[];
  keyboardKind: "jis" | "ansi";
  desktopCount: number | null;
  currentDesktop: number | null;
  hiddenWindows: number;
  autostartRegistered: boolean;
};

export type MouseDevice = {
  path: string;
  product?: string;
  vid?: string;
  pid?: string;
  active: boolean;
  filtered?: boolean;
  filterReason?: string;
};
export type MonitorDetail = {
  name: string;
  deviceName: string;
  primary: boolean;
  x: number;
  y: number;
  width: number;
  height: number;
  workWidth: number;
  workHeight: number;
  dpi: number;
  orientation: "portrait" | "ultrawide" | "landscape";
  autoLayout: string;
};
export type CatalogEntry = { title: string; category: string; action: unknown };
export type Snippet = { id?: string; name: string; keyword?: string; text: string; tags?: string[] };
export type SnippetsFile = { $schema?: string; snippets: Snippet[] };

export const api = {
  getState: () => invoke<AppState>("get_state"),
  saveConfig: (config: Config) => invoke<void>("save_config", { config }),
  getConfigText: () => invoke<string>("get_config_text"),
  saveConfigText: (text: string) => invoke<void>("save_config_text", { text }),
  getSnippets: () => invoke<SnippetsFile>("get_snippets"),
  saveSnippets: (file: SnippetsFile) => invoke<void>("save_snippets", { file }),
  listMice: (includeAll?: boolean) => invoke<MouseDevice[]>("list_mice", { includeAll: !!includeAll }),
  listMonitors: () => invoke<MonitorDetail[]>("list_monitors"),
  setKeyTester: (on: boolean) => invoke<void>("set_key_tester", { on }),
  setKeyCapture: (on: boolean) => invoke<void>("set_key_capture", { on }),
  openPath: (kind: string) => invoke<void>("open_path", { kind }),
  openUrl: (url: string) => invoke<void>("open_url", { url }),
  runAction: (action: unknown) => invoke<void>("run_action_json", { action }),
  actionCatalog: () => invoke<CatalogEntry[]>("action_catalog"),
  languages: () => invoke<[string, string][]>("languages"),
  popupHide: (restore: boolean) => invoke<void>("popup_hide", { restore }),
  toolQuery: (tool: string, query: string, seq: number) => invoke<QueryResponse>("tool_query", { tool, query, seq }),
  toolExecute: (tool: string, id: string, action: string) => invoke<ExecResult>("tool_execute", { tool, id, action }),
  toolIcons: (keys: string[]) => invoke<Record<string, string>>("tool_icons", { keys }),
  toolDetail: (tool: string, id: string) => invoke<string | null>("tool_detail", { tool, id }),
  translate: (text: string, from?: string, to?: string) => invoke<Translation>("translate", { text, from, to }),
  copyText: (text: string) => invoke<void>("copy_text", { text }),
  pasteText: (text: string) => invoke<void>("paste_text", { text }),
  clipboardClear: () => invoke<void>("clipboard_clear"),
  setHooksPaused: (paused: boolean) => invoke<void>("set_hooks_paused", { paused }),
};

export type KeyEvent = { vk: number; name: string; down: boolean };

export function on<T>(event: string, cb: (payload: T) => void): () => void {
  let un: UnlistenFn | null = null;
  let cancelled = false;
  listen<T>(event, (e) => cb(e.payload)).then((u) => {
    if (cancelled) u();
    else un = u;
  });
  return () => {
    cancelled = true;
    un?.();
  };
}
