import { CircleAlert, FolderOpen, ShieldCheck, TriangleAlert, FileJson, ScrollText } from "lucide-react";
import { useStore } from "../store";
import { Advanced } from "./Advanced";
import { api } from "../../shared/ipc";
import { Button, Card, KeyCapture, Row, Select, Toggle } from "../../shared/ui";

export function General() {
  const { cfg, update, state } = useStore();
  const s = state.status;
  return (
    <div className="flex flex-col gap-4">
      <Card title="Status">
        <div className="grid grid-cols-2 gap-3">
          <div className="rounded-xl bg-panel-2 p-3 flex items-center gap-3">
            <ShieldCheck className={s.elevated ? "text-fg" : "text-muted"} />
            <div>
              <div className="font-medium">{s.elevated ? "Running as administrator" : "Running as normal user"}</div>
              <div className="text-[12px] text-muted">{s.elevated ? "Shortcuts and window management also work in admin apps." : "Admin windows can't be controlled. Install the release build to run elevated."}</div>
            </div>
          </div>
          <div className="rounded-xl bg-panel-2 p-3 flex items-center gap-3">
            <div className={`w-2.5 h-2.5 rounded-full ${s.hooksPaused ? "bg-faint" : "bg-accent"}`} />
            <div className="flex-1">
              <div className="font-medium">{s.hooksPaused ? "Keyboard & mouse paused" : "Keyboard & mouse active"}</div>
              <div className="text-[12px] text-muted">Emergency stop: {cfg.general.emergencyStop}</div>
            </div>
            <Toggle value={!s.hooksPaused} onChange={(v) => api.setHooksPaused(!v)} />
          </div>
        </div>
        {s.configError && (
          <div className="mt-3 rounded-lg border border-bad/50 bg-bad/10 p-3 flex gap-2 text-[13px]">
            <CircleAlert size={18} className="text-bad shrink-0" />
            <div>
              <div className="font-medium text-bad">config.json has an error — the previous config is still active</div>
              <div className="font-mono text-[12px] mt-1">
                {s.configError.path} (line {s.configError.line}:{s.configError.column}) — {s.configError.message}
              </div>
            </div>
          </div>
        )}
        {s.snippetsError && <div className="mt-3 text-bad text-[13px]">snippets.json: {s.snippetsError}</div>}
        {s.warnings.length > 0 && (
          <div className="mt-3 rounded-xl border border-line bg-panel-2 p-3 text-[12.5px]">
            <div className="flex items-center gap-2 font-medium mb-1">
              <TriangleAlert size={16} /> {s.warnings.length} warning{s.warnings.length > 1 ? "s" : ""}
            </div>
            <ul className="list-disc pl-5 space-y-0.5 font-mono text-[11.5px] max-h-40 overflow-auto">
              {s.warnings.map((w, i) => (
                <li key={i}>{w}</li>
              ))}
            </ul>
          </div>
        )}
      </Card>

      <Card title="Startup & safety">
        <Row label="Launch at login" desc={state.status.elevated ? (state.autostartRegistered ? "Registered in Task Scheduler (runs elevated, no UAC prompt)." : "Will be registered in Task Scheduler.") : "Requires running as administrator."}>
          <Toggle value={cfg.general.launchAtLogin} onChange={(v) => update((c) => (c.general.launchAtLogin = v))} />
        </Row>
        <Row label="Emergency stop" desc="Turns all keyboard & mouse handling off/on instantly.">
          <KeyCapture value={cfg.general.emergencyStop} onChange={(v) => v && update((c) => (c.general.emergencyStop = v))} allowClear={false} />
        </Row>
        <Row label="On-screen messages" desc="Small overlay for desktop switches, gestures and status.">
          <Toggle value={cfg.general.osd} onChange={(v) => update((c) => (c.general.osd = v))} />
        </Row>
        <Row label="Log level">
          <Select value={cfg.general.logLevel} onChange={(v) => update((c) => (c.general.logLevel = v))} options={["error", "warn", "info", "debug", "trace"]} />
        </Row>
      </Card>

      <Card title="Files" desc="Everything is plain JSON. Edit it in any editor or let an AI agent change it — Tachyon reloads instantly and validates against config.schema.json.">
        <div className="font-mono text-[12px] text-muted mb-3">{state.configPath}</div>
        <div className="flex gap-2 flex-wrap">
          <Button onClick={() => api.openPath("configFile")}>
            <FileJson size={14} /> Open config.json
          </Button>
          <Button onClick={() => api.openPath("config")}>
            <FolderOpen size={14} /> Config folder
          </Button>
          <Button onClick={() => api.openPath("logs")}>
            <ScrollText size={14} /> Logs
          </Button>
        </div>
      </Card>
      <Advanced />
    </div>
  );
}
