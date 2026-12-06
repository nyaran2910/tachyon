import { StrictMode, useEffect, useState } from "react";
import { createRoot } from "react-dom/client";
import "../shared/styles.css";
import { api, on } from "../shared/ipc";
import { applyTheme } from "../shared/theme";
import { ListTool } from "./ListTool";
import { TranslateTool } from "./TranslateTool";

function PopupApp() {
  const [tool, setTool] = useState("apps");
  const [text, setText] = useState("");
  const [openId, setOpenId] = useState(0);

  useEffect(() => {
    const loadTheme = () => api.getState().then((s) => applyTheme(s.config?.general?.theme)).catch(() => applyTheme("system"));
    loadTheme();
    const un1 = on<{ tool: string; text?: string }>("popup:open", (p) => {
      setTool(p.tool);
      setText(p.text ?? "");
      setOpenId((x) => x + 1);
    });
    const un2 = on("config-changed", loadTheme);
    const esc = (e: KeyboardEvent) => {
      if (e.key === "Escape" && !e.defaultPrevented) {
        e.preventDefault();
        api.popupHide(true);
      }
    };
    window.addEventListener("keydown", esc);
    return () => {
      un1();
      un2();
      window.removeEventListener("keydown", esc);
    };
  }, []);

  return (
    <div className="h-full overflow-hidden">
      {tool === "translate" ? <TranslateTool key={openId} initial={text} /> : <ListTool key={openId} tool={tool} />}
    </div>
  );
}

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <PopupApp />
  </StrictMode>,
);
