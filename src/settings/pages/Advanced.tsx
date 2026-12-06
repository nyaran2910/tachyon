import { useEffect, useState } from "react";
import { Save, RotateCcw } from "lucide-react";
import { api } from "../../shared/ipc";
import { useStore } from "../store";
import { Button, Card } from "../../shared/ui";

export function Advanced() {
  const { state, refresh } = useStore();
  const [text, setText] = useState("");
  const [orig, setOrig] = useState("");
  const [err, setErr] = useState<string>();
  const [ok, setOk] = useState(false);
  const load = () =>
    api.getConfigText().then((t) => {
      setText(t);
      setOrig(t);
    });
  useEffect(() => {
    load();
  }, []);
  const save = async () => {
    try {
      await api.saveConfigText(text);
      setErr(undefined);
      setOrig(text);
      setOk(true);
      setTimeout(() => setOk(false), 1500);
      refresh();
    } catch (e) {
      setErr(String(e));
    }
  };
  return (
    <Card
      title="config.json"
      desc={`The whole configuration as JSON (${state.configPath}). Saving validates first — an invalid file is never applied. The schema next to it (config.schema.json) gives editors and AI agents completion and validation.`}
      right={
        <div className="flex gap-2">
          <Button small kind="ghost" onClick={load}>
            <RotateCcw size={13} /> Reload
          </Button>
          <Button small kind="primary" disabled={text === orig} onClick={save}>
            <Save size={13} /> {ok ? "Saved" : "Save"}
          </Button>
        </div>
      }
    >
      {err && <div className="mb-2 text-bad text-[12.5px] font-mono">{err}</div>}
      <textarea
        className="w-full h-[640px] bg-panel-2 border border-line rounded-lg p-3 font-mono text-[12px] leading-relaxed outline-none focus:border-accent resize-none"
        value={text}
        spellCheck={false}
        onChange={(e) => setText(e.target.value)}
        onKeyDown={(e) => {
          if (e.ctrlKey && e.key.toLowerCase() === "s") {
            e.preventDefault();
            save();
          }
        }}
      />
    </Card>
  );
}
