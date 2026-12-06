/** Render `text` with fuzzy-matched char indices emphasized. */
export function Highlight({ text, indices, className }: { text: string; indices: number[]; className?: string }) {
  if (!indices.length) return <span className={className}>{text}</span>;
  const set = new Set(indices);
  const chars = Array.from(text);
  const parts: { s: string; hit: boolean }[] = [];
  chars.forEach((c, i) => {
    const hit = set.has(i);
    const last = parts[parts.length - 1];
    if (last && last.hit === hit) last.s += c;
    else parts.push({ s: c, hit });
  });
  return (
    <span className={className}>
      {parts.map((p, i) =>
        p.hit ? (
          <span key={i} className="text-fg font-bold underline decoration-[1.5px] underline-offset-[3px] decoration-faint">
            {p.s}
          </span>
        ) : (
          <span key={i}>{p.s}</span>
        ),
      )}
    </span>
  );
}
