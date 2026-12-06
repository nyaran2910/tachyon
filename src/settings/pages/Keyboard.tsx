/* eslint-disable @typescript-eslint/no-explicit-any */
import { useState } from "react";
import { ChevronDown, ChevronRight, Plus, Trash2 } from "lucide-react";
import { useStore } from "../store";
import { Button, Card, KeyCapture, NumberInput, Row, TagInput, Toggle, inputCls } from "../../shared/ui";
import { comboLabel } from "../../shared/keys";
import { KeyboardEditor } from "../keyboard/KeyboardEditor";
import { ActionPicker } from "../ActionPicker";
import { WindowOptions } from "./Windows";
import { Desktops } from "./Desktops";

function PresetCard({ id }: { id: string }) {
  const { cfg, update, state } = useStore();
  const def = state.presets.find((p) => p.id === id)!;
  const pc = cfg.keyboard.presets?.[id] ?? { enabled: false, excludeProcesses: [], disabled: [] };
  const [open, setOpen] = useState(false);
  const set = (fn: (p: any) => void) =>
    update((c) => {
      c.keyboard.presets ??= {};
      c.keyboard.presets[id] ??= { enabled: false, excludeProcesses: [], disabled: [] };
      fn(c.keyboard.presets[id]);
    });
  return (
    <div className="rounded-xl border border-line bg-panel-2">
      <div className="flex items-center gap-3 p-3">
        <button className="text-muted" onClick={() => setOpen(!open)}>
          {open ? <ChevronDown size={16} /> : <ChevronRight size={16} />}
        </button>
        <div className="flex-1 min-w-0">
          <div className="font-medium">{def.title}</div>
          <div className="text-[12px] text-muted">{def.description}</div>
        </div>
        <span className="text-[11.5px] text-faint">{def.bindings.length - (pc.disabled?.length ?? 0)} active</span>
        <Toggle value={!!pc.enabled} onChange={(v) => set((p) => (p.enabled = v))} />
      </div>
      {open && (
        <div className="px-3 pb-3 flex flex-col gap-3">
          <div>
            <div className="text-[12px] text-muted mb-1">Turned off in these apps</div>
            <TagInput values={pc.excludeProcesses ?? []} onChange={(v) => set((p) => (p.excludeProcesses = v))} placeholder="WindowsTerminal.exe…" />
          </div>
          <div className="grid grid-cols-2 gap-x-4 max-h-72 overflow-auto">
            {def.bindings.map((b) => {
              const off = (pc.disabled ?? []).includes(b.id);
              return (
                <label key={b.id} className={`flex items-center gap-2 py-1 text-[12.5px] ${off ? "opacity-50" : ""}`}>
                  <input
                    type="checkbox"
                    checked={!off}
                    onChange={(e) =>
                      set((p) => {
                        p.disabled = (p.disabled ?? []).filter((x: string) => x !== b.id);
                        if (!e.target.checked) p.disabled.push(b.id);
                      })
                    }
                  />
                  <span className="kbd !text-fg">{b.kind === "remap" ? b.from : comboLabel(b.keys ?? "")}</span>
                  <span className="truncate">{b.description}</span>
                  {b.onlyProcesses.length > 0 && <span className="text-faint text-[11px]">(app)</span>}
                </label>
              );
            })}
          </div>
        </div>
      )}
    </div>
  );
}

function Chords() {
  const { cfg, update, catalog } = useStore();
  const chords: any[] = cfg.keyboard.chords ?? [];
  return (
    <Card
      title="Simultaneous keys (chords)"
      desc={`Two keys pressed within ${cfg.keyboard.timing.chordMs} ms trigger something else (e.g. J+K → Escape).`}
      right={
        <Button small onClick={() => update((c) => (c.keyboard.chords ??= []).push({ keys: ["J", "K"], send: "Escape" }))}>
          <Plus size={13} /> Add chord
        </Button>
      }
    >
      {chords.length === 0 && <div className="text-[13px] text-muted">No chords.</div>}
      {chords.map((ch, i) => (
        <div key={i} className="flex items-start gap-2 py-2 border-b border-line/60 last:border-0">
          <input className={`${inputCls} w-16`} value={ch.keys?.[0] ?? ""} onChange={(e) => update((c) => (c.keyboard.chords[i].keys[0] = e.target.value))} />
          <span className="pt-1.5">+</span>
          <input className={`${inputCls} w-16`} value={ch.keys?.[1] ?? ""} onChange={(e) => update((c) => (c.keyboard.chords[i].keys[1] = e.target.value))} />
          <span className="pt-1.5 text-muted">→</span>
          <div className="flex-1">
            {ch.send != null ? (
              <KeyCapture value={ch.send} onChange={(v) => update((c) => (c.keyboard.chords[i].send = v))} />
            ) : (
              <ActionPicker value={ch.action} onChange={(a) => update((c) => (c.keyboard.chords[i].action = a))} catalog={catalog} />
            )}
          </div>
          <Button
            small
            kind="ghost"
            onClick={() =>
              update((c) => {
                const x = c.keyboard.chords[i];
                if (x.send != null) {
                  delete x.send;
                  x.action = "window.maximize";
                } else {
                  delete x.action;
                  x.send = "Escape";
                }
              })
            }
          >
            {ch.send != null ? "Use action" : "Use keys"}
          </Button>
          <Button small kind="ghost" onClick={() => update((c) => c.keyboard.chords.splice(i, 1))}>
            <Trash2 size={13} />
          </Button>
        </div>
      ))}
    </Card>
  );
}

export function Keyboard() {
  const { cfg, update, state } = useStore();
  const groups = [...new Set(state.presets.map((p) => p.group))];
  return (
    <div className="flex flex-col gap-4">
      <Card
        title="Keyboard"
        desc="Click a key (or just press it) to see and change what it does — remaps, shortcuts, window snapping, desktop switching, launchers. Pick a modifier to see that layer of shortcuts."
        right={<Toggle value={cfg.keyboard.enabled} onChange={(v) => update((c) => (c.keyboard.enabled = v))} />}
      >
        <KeyboardEditor />
      </Card>
      {groups.map((g) => (
        <Card key={g} title={`${g} preset`} desc="Make a Windows keyboard behave like a Mac. Each part can be turned off, per app or per shortcut.">
          <div className="flex flex-col gap-2">
            {state.presets
              .filter((p) => p.group === g)
              .map((p) => (
                <PresetCard key={p.id} id={p.id} />
              ))}
          </div>
        </Card>
      ))}
      <Chords />
      <WindowOptions />
      <Desktops />
      <Card title="Timing">
        <Row label="Tap / hold threshold" desc="Hold a tap/hold key longer than this to get its hold function.">
          <NumberInput value={cfg.keyboard.timing.tapHoldMs} min={80} max={1000} step={10} onChange={(v) => update((c) => (c.keyboard.timing.tapHoldMs = v))} /> ms
        </Row>
        <Row label="Chord window" desc="Max delay between the keys of a chord.">
          <NumberInput value={cfg.keyboard.timing.chordMs} min={10} max={300} step={5} onChange={(v) => update((c) => (c.keyboard.timing.chordMs = v))} /> ms
        </Row>
      </Card>
    </div>
  );
}
