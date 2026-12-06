/* eslint-disable @typescript-eslint/no-explicit-any */
import { useEffect, useState } from "react";
import { ArrowDown, ArrowUp, Plus, Trash2, X } from "lucide-react";
import { useStore } from "../store";
import { Snippets } from "./Snippets";
import { api } from "../../shared/ipc";
import { Button, Card, KeyCapture, NumberInput, Row, Select, TagInput, TextInput, Toggle, inputCls } from "../../shared/ui";

function Hotkey({ tool }: { tool: string }) {
  const { cfg, update } = useStore();
  return (
    <Row label="Shortcut">
      <KeyCapture value={cfg.tools[tool].hotkey} onChange={(v) => update((c) => (c.tools[tool].hotkey = v))} />
      <Button small kind="ghost" onClick={() => api.runAction({ type: "tool.open", tool })}>
        Open
      </Button>
    </Row>
  );
}

function Languages() {
  const { cfg, update } = useStore();
  const [langs, setLangs] = useState<[string, string][]>([]);
  useEffect(() => {
    api.languages().then(setLangs);
  }, []);
  const pri: string[] = cfg.tools.translate.priorityLanguages ?? [];
  const name = (c: string) => langs.find(([x]) => x === c)?.[1] ?? c;
  const set = (v: string[]) => update((c) => (c.tools.translate.priorityLanguages = v));
  return (
    <div className="flex flex-col gap-1.5">
      {pri.map((l, i) => (
        <div key={l} className="flex items-center gap-2 px-2.5 h-9 rounded-xl bg-panel-2">
          <span className="text-faint text-[12px] w-4">{i + 1}</span>
          <span className="flex-1">{name(l)}</span>
          <span className="font-mono text-[11px] text-faint">{l}</span>
          <button className="text-muted hover:text-fg disabled:opacity-30" disabled={i === 0} onClick={() => set(pri.map((x, j) => (j === i - 1 ? l : j === i ? pri[i - 1] : x)))}>
            <ArrowUp size={14} />
          </button>
          <button className="text-muted hover:text-fg disabled:opacity-30" disabled={i === pri.length - 1} onClick={() => set(pri.map((x, j) => (j === i + 1 ? l : j === i ? pri[i + 1] : x)))}>
            <ArrowDown size={14} />
          </button>
          <button className="text-faint hover:text-bad" onClick={() => set(pri.filter((x) => x !== l))}>
            <X size={14} />
          </button>
        </div>
      ))}
      <select className={inputCls} value="" onChange={(e) => e.target.value && set([...pri, e.target.value])}>
        <option value="">Add language…</option>
        {langs
          .filter(([c]) => !pri.includes(c))
          .map(([c, n]) => (
            <option key={c} value={c}>
              {n}
            </option>
          ))}
      </select>
    </div>
  );
}

const TABS: [string, string][] = [
  ["apps", "Apps"],
  ["commands", "Commands"],
  ["windows", "Windows"],
  ["processes", "Processes"],
  ["folders", "Folders"],
  ["browser", "Bookmarks"],
  ["translate", "Translate"],
  ["clipboard", "Clipboard"],
  ["snippets", "Snippets"],
  ["window", "Layout"],
];

export function Launchers() {
  const { cfg, update } = useStore();
  const t = cfg.tools;
  const [tab, setTab] = useState(() => {
    try {
      return localStorage.getItem("tachyon.launcherTab") ?? "apps";
    } catch {
      return "apps";
    }
  });
  const go = (id: string) => {
    setTab(id);
    try {
      localStorage.setItem("tachyon.launcherTab", id);
    } catch {
      /* ignore */
    }
  };
  return (
    <div className="flex flex-col gap-4">
      <div className="flex flex-wrap gap-1 p-1 rounded-full bg-panel-2 border border-line self-start">
        {TABS.map(([id, title]) => (
          <button key={id} onClick={() => go(id)} className={`px-3.5 h-7 rounded-full text-[12.5px] ${tab === id ? "bg-accent text-accent-fg" : "text-muted hover:text-fg"}`}>
            {title}
          </button>
        ))}
      </div>
      {tab === "window" && (
        <>
      <Card title="Launcher window">
        <Row label="Width">
          <NumberInput value={t.common.width} min={500} max={1400} step={20} onChange={(v) => update((c) => (c.tools.common.width = v))} /> px
        </Row>
        <Row label="Height">
          <NumberInput value={t.common.height} min={300} max={900} step={20} onChange={(v) => update((c) => (c.tools.common.height = v))} /> px
        </Row>
        <Row label="Max results">
          <NumberInput value={t.common.maxResults} min={10} max={500} step={10} onChange={(v) => update((c) => (c.tools.common.maxResults = v))} />
        </Row>
      </Card>
        </>
      )}
      {tab === "apps" && (
        <>
      <Card title="Applications" desc="Start menu apps and Store apps, ranked by how often you launch them.">
        <Hotkey tool="apps" />
        <div className="text-[12.5px] text-muted mt-2 mb-1">Hide apps matching (use * as wildcard)</div>
        <TagInput values={t.apps.exclude ?? []} onChange={(v) => update((c) => (c.tools.apps.exclude = v))} />
      </Card>
        </>
      )}
      {tab === "commands" && (
        <>
      <Card title="Command palette" desc="Every window, desktop, system and Tachyon command — type “left half”, “desktop 3”, “sleep”…">
        <Hotkey tool="commands" />
      </Card>
        </>
      )}
      {tab === "windows" && (
        <>
      <Card title="Window switcher">
        <Hotkey tool="windows" />
        <Row label="Only windows on the current desktop">
          <Toggle value={t.windows.currentDesktopOnly} onChange={(v) => update((c) => (c.tools.windows.currentDesktopOnly = v))} />
        </Row>
      </Card>
        </>
      )}
      {tab === "processes" && (
        <>
      <Card title="Processes" desc="A keyboard Task Manager: search, then Enter to force quit (Shift+Enter kills the whole tree).">
        <Hotkey tool="processes" />
        <Row label="Group processes by name" desc="chrome.exe ×24 — Enter kills them all.">
          <Toggle value={t.processes.groupByName} onChange={(v) => update((c) => (c.tools.processes.groupByName = v))} />
        </Row>
        <div className="text-[12.5px] text-muted mt-2 mb-1">Protected (never killed — these would crash Windows)</div>
        <TagInput values={t.processes.protected ?? []} onChange={(v) => update((c) => (c.tools.processes.protected = v))} />
      </Card>
        </>
      )}
      {tab === "folders" && (
        <>
      <Card
        title="Folders"
        desc="Indexed in the background. Enter opens Explorer, Ctrl+Enter a terminal, Ctrl+O VS Code."
        right={
          <Button small onClick={() => update((c) => c.tools.folders.roots.push({ path: "D:\\", maxDepth: 5, enabled: true }))}>
            <Plus size={13} /> Add root
          </Button>
        }
      >
        <Hotkey tool="folders" />
        <div className="text-[12.5px] text-muted mt-2 mb-1">Search roots</div>
        {t.folders.roots.map((r: any, i: number) => (
          <div key={i} className="flex items-center gap-2 py-1">
            <Toggle value={r.enabled} onChange={(v) => update((c) => (c.tools.folders.roots[i].enabled = v))} />
            <TextInput value={r.path} width={380} mono onChange={(v) => update((c) => (c.tools.folders.roots[i].path = v))} />
            <span className="text-[12px] text-muted">depth</span>
            <NumberInput value={r.maxDepth} min={1} max={30} width={64} onChange={(v) => update((c) => (c.tools.folders.roots[i].maxDepth = v))} />
            <Button small kind="ghost" onClick={() => update((c) => c.tools.folders.roots.splice(i, 1))}>
              <Trash2 size={13} />
            </Button>
          </div>
        ))}
        <div className="text-[11.5px] text-faint mt-1">%USERPROFILE%, drive roots like D:\ and WSL paths like \\wsl.localhost\Ubuntu\home all work.</div>
        <div className="text-[12.5px] text-muted mt-3 mb-1">Skip folders named</div>
        <TagInput values={t.folders.exclude ?? []} onChange={(v) => update((c) => (c.tools.folders.exclude = v))} />
        <Row label="Re-index every">
          <NumberInput value={t.folders.reindexMinutes} min={1} max={1440} onChange={(v) => update((c) => (c.tools.folders.reindexMinutes = v))} /> min
        </Row>
      </Card>
        </>
      )}
      {tab === "browser" && (
        <>
      <Card title="Bookmarks & reading list" desc="Search your browser's bookmarks and reading list; anything else becomes a web search.">
        <Hotkey tool="browser" />
        <Row label="Browser">
          <Select value={t.browser.browser} onChange={(v) => update((c) => (c.tools.browser.browser = v))} options={[["brave", "Brave"],
  ["chrome", "Google Chrome"],
  ["edge", "Microsoft Edge"],
  ["vivaldi", "Vivaldi"],
  ["chromium", "Chromium"]]} />
        </Row>
        <Row label="Profile folder" desc="“Default”, “Profile 1”…">
          <TextInput value={t.browser.profile} width={160} onChange={(v) => update((c) => (c.tools.browser.profile = v))} />
        </Row>
        <Row label="Include bookmarks">
          <Toggle value={t.browser.sources.includes("bookmarks")} onChange={(v) => update((c) => (c.tools.browser.sources = v ? [...c.tools.browser.sources, "bookmarks"] : c.tools.browser.sources.filter((s: string) => s !== "bookmarks")))} />
        </Row>
        <Row label="Include reading list">
          <Toggle value={t.browser.sources.includes("readingList")} onChange={(v) => update((c) => (c.tools.browser.sources = v ? [...c.tools.browser.sources, "readingList"] : c.tools.browser.sources.filter((s: string) => s !== "readingList")))} />
        </Row>
        <Row label="Web search URL" desc="{query} is replaced with your text.">
          <TextInput value={t.browser.fallbackSearchUrl} width={340} mono onChange={(v) => update((c) => (c.tools.browser.fallbackSearchUrl = v))} />
        </Row>
      </Card>
        </>
      )}
      {tab === "translate" && (
        <>
      <Card title="Translate" desc="Google Translate. Text is translated into the first language in this list that differs from the source — Japanese with only kanji is still read as Japanese.">
        <Hotkey tool="translate" />
        <Row label="Provider">
          <Select value={t.translate.provider} onChange={(v) => update((c) => (c.tools.translate.provider = v))} options={[["googleFree", "Google Translate (no key)"],
  ["googleCloud", "Google Cloud Translation API"]]} />
        </Row>
        {t.translate.provider === "googleCloud" && (
          <Row label="API key">
            <TextInput value={t.translate.apiKey ?? ""} width={320} mono onChange={(v) => update((c) => (c.tools.translate.apiKey = v || undefined))} />
          </Row>
        )}
        <Row label="Start with the selected text" desc="Copies the current selection when the translator opens.">
          <Toggle value={t.translate.useSelectedText} onChange={(v) => update((c) => (c.tools.translate.useSelectedText = v))} />
        </Row>
        <div className="text-[12.5px] text-muted mt-2 mb-1.5">Priority languages</div>
        <Languages />
      </Card>
        </>
      )}
      {tab === "clipboard" && (
        <>
      <Card title="Clipboard history" right={<Toggle value={t.clipboard.enabled} onChange={(v) => update((c) => (c.tools.clipboard.enabled = v))} />}>
        <Hotkey tool="clipboard" />
        <Row label="Keep">
          <NumberInput value={t.clipboard.maxItems} min={10} max={5000} step={10} onChange={(v) => update((c) => (c.tools.clipboard.maxItems = v))} /> items
        </Row>
        {(["text", "image", "files"] as const).map((k) => (
          <Row key={k} label={`Record ${k}`}>
            <Toggle value={t.clipboard.types.includes(k)} onChange={(v) => update((c) => (c.tools.clipboard.types = v ? [...c.tools.clipboard.types, k] : c.tools.clipboard.types.filter((x: string) => x !== k)))} />
          </Row>
        ))}
        <div className="text-[12.5px] text-muted mt-2 mb-1">Never record copies from (password managers are excluded automatically too)</div>
        <TagInput values={t.clipboard.ignoreProcesses ?? []} onChange={(v) => update((c) => (c.tools.clipboard.ignoreProcesses = v))} />
        <div className="mt-3">
          <Button kind="danger" small onClick={() => confirm("Delete all clipboard history except pinned items?") && api.clipboardClear()}>
            <Trash2 size={13} /> Clear history
          </Button>
        </div>
      </Card>
        </>
      )}
      {tab === "snippets" && (
        <>
      <Card title="Snippets">
        <Hotkey tool="snippets" />
        <Row label="Expand keywords as you type" desc="Typing a snippet keyword (e.g. ;date) anywhere replaces it with the snippet. Skipped while the Japanese IME is composing.">
          <Toggle value={t.snippets.autoExpand} onChange={(v) => update((c) => (c.tools.snippets.autoExpand = v))} />
        </Row>
      </Card>
        </>
      )}
      {tab === "snippets" && <Snippets />}
    </div>
  );
}
