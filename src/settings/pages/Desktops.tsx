/* eslint-disable @typescript-eslint/no-explicit-any */
import { Plus, Trash2, CircleAlert } from "lucide-react";
import { useStore } from "../store";
import { Badge, Button, Card, NumberInput, Row, TagInput, TextInput, Toggle, inputCls } from "../../shared/ui";
import { comboLabel } from "../../shared/keys";

function Template({ value, onChange }: { value: string; onChange: (v: string) => void }) {
  return (
    <div className="flex items-center gap-2">
      <TextInput value={value} onChange={onChange} width={170} mono placeholder="(off)" />
      <span className="text-[11.5px] text-faint w-32">{value ? `e.g. ${comboLabel(value.replace("{n}", "1"))}` : ""}</span>
    </div>
  );
}

export function Desktops() {
  const { cfg, update, state } = useStore();
  const vd = cfg.virtualDesktops;
  const hk = vd.hotkeys;
  return (
    <div className="flex flex-col gap-4">
      <Card
        title="Virtual desktops"
        desc="Switch desktops like macOS Spaces: Ctrl+1…6 (shown on the keyboard above). Tachyon creates missing desktops automatically."
        right={<Toggle value={vd.enabled} onChange={(v) => update((c) => (c.virtualDesktops.enabled = v))} />}
      >
        <div className="flex items-center gap-2 mb-3 text-[12.5px]">
          {state.status.virtualDesktopsOk || state.desktopCount != null ? (
            <Badge>
              {state.desktopCount} desktops · current: {state.currentDesktop}
            </Badge>
          ) : (
            <span className="flex items-center gap-1.5 text-muted">
              <CircleAlert size={14} /> Virtual desktop API unavailable{state.status.virtualDesktopsError ? `: ${state.status.virtualDesktopsError}` : ""} — switching falls back to Ctrl+Win+Arrow.
            </span>
          )}
        </div>
        <Row label="Number of desktops">
          <NumberInput value={vd.count} min={1} max={9} onChange={(v) => update((c) => (c.virtualDesktops.count = Math.max(1, Math.min(9, v))))} />
        </Row>
        <Row label="Wrap around" desc="Next/previous jumps from the last desktop to the first.">
          <Toggle value={vd.wrapAround} onChange={(v) => update((c) => (c.virtualDesktops.wrapAround = v))} />
        </Row>
        <div className="mt-3 text-[12.5px] text-muted mb-1.5">Names</div>
        <div className="grid grid-cols-3 gap-2">
          {Array.from({ length: vd.count }, (_, i) => (
            <div key={i} className="flex items-center gap-2">
              <span className="text-faint text-[12px] w-5">{i + 1}</span>
              <input
                className={`${inputCls} flex-1`}
                defaultValue={vd.names?.[i] ?? ""}
                placeholder={`Desktop ${i + 1}`}
                onBlur={(e) =>
                  update((c) => {
                    const n = (c.virtualDesktops.names ??= []);
                    while (n.length <= i) n.push("");
                    n[i] = e.target.value;
                  })
                }
              />
            </div>
          ))}
        </div>
      </Card>

      <Card title="Desktop shortcuts" desc="Templates: {n} becomes 1, 2, 3…">
        <Row label="Switch to desktop n">
          <Template value={hk.switch} onChange={(v) => update((c) => (c.virtualDesktops.hotkeys.switch = v))} />
        </Row>
        <Row label="Move window to desktop n">
          <Template value={hk.moveWindow} onChange={(v) => update((c) => (c.virtualDesktops.hotkeys.moveWindow = v))} />
        </Row>
        <Row label="Move window and follow">
          <Template value={hk.moveAndFollow} onChange={(v) => update((c) => (c.virtualDesktops.hotkeys.moveAndFollow = v))} />
        </Row>
        <Row label="Next desktop">
          <Template value={hk.next} onChange={(v) => update((c) => (c.virtualDesktops.hotkeys.next = v))} />
        </Row>
        <Row label="Previous desktop">
          <Template value={hk.prev} onChange={(v) => update((c) => (c.virtualDesktops.hotkeys.prev = v))} />
        </Row>
        <div className="mt-3">
          <div className="text-[13px]">Not in these apps</div>
          <div className="text-[12px] text-muted mb-1.5">Desktop shortcuts are ignored here so the app keeps its own Ctrl+1… (browser tabs). With the macOS preset, Alt+1… switches tabs anyway.</div>
          <TagInput values={vd.excludeProcesses ?? []} onChange={(v) => update((c) => (c.virtualDesktops.excludeProcesses = v))} />
        </div>
      </Card>

      <Card
        title="Desktop app rules"
        desc="Send new windows of an app to a desktop, or show them on all desktops."
        right={
          <Button small onClick={() => update((c) => (c.virtualDesktops.rules ??= []).push({ process: "", desktop: 2 }))}>
            <Plus size={13} /> Add rule
          </Button>
        }
      >
        {(vd.rules ?? []).length === 0 && <div className="text-[13px] text-muted">No rules.</div>}
        {(vd.rules ?? []).map((r: any, i: number) => (
          <div key={i} className="flex items-center gap-3 py-1.5">
            <TextInput value={r.process} placeholder="Slack.exe" width={200} onChange={(v) => update((c) => (c.virtualDesktops.rules[i].process = v))} />
            <span className="text-[12.5px] text-muted">→ desktop</span>
            <NumberInput value={r.desktop ?? 1} min={1} max={9} width={70} onChange={(v) => update((c) => (c.virtualDesktops.rules[i].desktop = v))} />
            <label className="flex items-center gap-1.5 text-[12.5px] text-muted">
              <input type="checkbox" checked={!!r.pin} onChange={(e) => update((c) => (c.virtualDesktops.rules[i].pin = e.target.checked))} /> all desktops
            </label>
            <span className="flex-1" />
            <Button small kind="ghost" onClick={() => update((c) => c.virtualDesktops.rules.splice(i, 1))}>
              <Trash2 size={13} />
            </Button>
          </div>
        ))}
      </Card>
    </div>
  );
}
