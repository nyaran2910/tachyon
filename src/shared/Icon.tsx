import {
  AppWindow, BookOpen, Bookmark, Cpu, FileText, Files, Folder, Image, LayoutGrid, Power, Search, SquareTerminal,
  TextCursorInput, Zap, type LucideIcon,
} from "lucide-react";

const MAP: Record<string, LucideIcon> = {
  "app-window": AppWindow,
  "layout-grid": LayoutGrid,
  search: Search,
  zap: Zap,
  power: Power,
  folder: Folder,
  "terminal-square": SquareTerminal,
  bookmark: Bookmark,
  "book-open": BookOpen,
  image: Image,
  files: Files,
  text: FileText,
  "text-cursor-input": TextCursorInput,
  cpu: Cpu,
};

export function ItemIcon({ icon, size = 22 }: { icon?: string; size?: number }) {
  if (icon?.startsWith("data:")) {
    return <img src={icon} width={size} height={size} className="object-contain shrink-0" style={{ width: size, height: size }} />;
  }
  const name = icon?.startsWith("lucide:") ? icon.slice(7) : "";
  const C = MAP[name] ?? AppWindow;
  return (
    <div className="shrink-0 grid place-items-center rounded-[7px] bg-panel-3 text-fg/80" style={{ width: size, height: size }}>
      <C size={Math.round(size * 0.6)} strokeWidth={1.8} />
    </div>
  );
}
