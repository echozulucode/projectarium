import React from "react";

// README preview. Every piece of user content stays text: no HTML, no links
// to follow, no images or other remote content. Block and inline formatting
// are mapped to plain elements. The caller bounds the input size.

type Align = "left" | "center" | "right" | undefined;

function inline(text: string, key: string): React.ReactNode[] {
  const out: React.ReactNode[] = [];
  // Code spans first, so their contents are never formatted.
  const pattern =
    /(`+)([^`]|[^`][\s\S]*?[^`])\1(?!`)|!\[([^\]]*)\]\([^)]*\)|\[([^\]]+)\]\(([^)]*)\)|\*\*([^*]+)\*\*|__([^_]+)__|\*([^*\s][^*]*)\*|_([^_\s][^_]*)_|~~([^~]+)~~/g;
  let last = 0;
  let n = 0;
  for (const m of text.matchAll(pattern)) {
    const at = m.index ?? 0;
    if (at > last) out.push(text.slice(last, at));
    const k = key + "-" + n++;
    if (m[2] !== undefined) out.push(<code key={k}>{m[2]}</code>);
    else if (m[3] !== undefined)
      out.push(
        <span key={k} className="md-image">
          [image{m[3] ? ": " + m[3] : ""}]
        </span>,
      );
    else if (m[4] !== undefined)
      out.push(
        <span key={k} className="md-link" title={m[5]}>
          {inline(m[4], k)}
        </span>,
      );
    else if (m[6] !== undefined || m[7] !== undefined)
      out.push(<strong key={k}>{inline(m[6] ?? m[7], k)}</strong>);
    else if (m[8] !== undefined || m[9] !== undefined)
      out.push(<em key={k}>{inline(m[8] ?? m[9], k)}</em>);
    else if (m[10] !== undefined) out.push(<s key={k}>{inline(m[10], k)}</s>);
    last = at + m[0].length;
  }
  if (last < text.length) out.push(text.slice(last));
  return out;
}

const cells = (line: string) => {
  let t = line.trim();
  if (t.startsWith("|")) t = t.slice(1);
  if (t.endsWith("|") && !t.endsWith("\\|")) t = t.slice(0, -1);
  return t.split(/(?<!\\)\|/).map((c) => c.trim().replace(/\\\|/g, "|"));
};
const separator = (line: string) =>
  /^\s*\|?\s*:?-{1,}:?\s*(\|\s*:?-{1,}:?\s*)*\|?\s*$/.test(line) &&
  line.includes("-");
const alignment = (cell: string): Align =>
  cell.startsWith(":") && cell.endsWith(":")
    ? "center"
    : cell.endsWith(":")
      ? "right"
      : cell.startsWith(":")
        ? "left"
        : undefined;

export function Markdown({ text }: { text: string }) {
  const lines = text.split(/\r?\n/);
  const blocks: React.ReactNode[] = [];
  let i = 0;
  let paragraph: string[] = [];
  const flush = () => {
    if (paragraph.length) {
      const k = "p" + blocks.length;
      blocks.push(<p key={k}>{inline(paragraph.join(" "), k)}</p>);
      paragraph = [];
    }
  };
  while (i < lines.length) {
    const line = lines[i];
    const k = "b" + blocks.length;
    const fence = line.match(/^\s*(```|~~~)/);
    if (fence) {
      flush();
      const body: string[] = [];
      i++;
      while (i < lines.length && !lines[i].trim().startsWith(fence[1]))
        body.push(lines[i++]);
      i++;
      blocks.push(<pre key={k}>{body.join("\n")}</pre>);
      continue;
    }
    if (!line.trim()) {
      flush();
      i++;
      continue;
    }
    const h = line.match(/^\s{0,3}(#{1,6})\s+(.+?)\s*#*\s*$/);
    if (h) {
      flush();
      const level = h[1].length;
      blocks.push(
        level === 1 ? (
          <h2 key={k}>{inline(h[2], k)}</h2>
        ) : level === 2 ? (
          <h3 key={k}>{inline(h[2], k)}</h3>
        ) : (
          <h4 key={k}>{inline(h[2], k)}</h4>
        ),
      );
      i++;
      continue;
    }
    if (/^\s{0,3}([-*_])(\s*\1){2,}\s*$/.test(line)) {
      flush();
      blocks.push(<hr key={k} />);
      i++;
      continue;
    }
    if (line.includes("|") && i + 1 < lines.length && separator(lines[i + 1])) {
      flush();
      const head = cells(line);
      const align = cells(lines[i + 1]).map(alignment);
      i += 2;
      const rows: string[][] = [];
      while (i < lines.length && lines[i].includes("|") && lines[i].trim())
        rows.push(cells(lines[i++]));
      blocks.push(
        <div className="md-table" key={k}>
          <table>
            <thead>
              <tr>
                {head.map((c, j) => (
                  <th key={j} style={{ textAlign: align[j] }}>
                    {inline(c, k + "h" + j)}
                  </th>
                ))}
              </tr>
            </thead>
            <tbody>
              {rows.map((row, r) => (
                <tr key={r}>
                  {head.map((_, j) => (
                    <td key={j} style={{ textAlign: align[j] }}>
                      {inline(row[j] ?? "", k + r + "c" + j)}
                    </td>
                  ))}
                </tr>
              ))}
            </tbody>
          </table>
        </div>,
      );
      continue;
    }
    const list = line.match(/^(\s*)([-*+]|\d+[.)])\s+(.*)$/);
    if (list) {
      flush();
      const ordered = /\d/.test(list[2]);
      const items: React.ReactNode[] = [];
      while (i < lines.length) {
        const m = lines[i].match(/^(\s*)([-*+]|\d+[.)])\s+(.*)$/);
        if (!m || /\d/.test(m[2]) !== ordered) break;
        const task = m[3].match(/^\[([ xX])\]\s+(.*)$/);
        const depth = Math.min(Math.floor(m[1].length / 2), 4);
        items.push(
          <li key={i} style={depth ? { marginLeft: depth + "em" } : undefined}>
            {task ? (task[1] === " " ? "☐ " : "☑ ") : null}
            {inline(task ? task[2] : m[3], k + "l" + i)}
          </li>,
        );
        i++;
      }
      blocks.push(
        ordered ? <ol key={k}>{items}</ol> : <ul key={k}>{items}</ul>,
      );
      continue;
    }
    if (/^\s*>/.test(line)) {
      flush();
      const quote: string[] = [];
      while (i < lines.length && /^\s*>/.test(lines[i]))
        quote.push(lines[i++].replace(/^\s*>\s?/, ""));
      blocks.push(
        <blockquote key={k}>{inline(quote.join(" "), k)}</blockquote>,
      );
      continue;
    }
    if (/^\s*</.test(line)) {
      // Raw HTML stays visible as text, one line per line.
      flush();
      blocks.push(
        <div key={k} className="md-html">
          {line}
        </div>,
      );
      i++;
      continue;
    }
    paragraph.push(line.trim());
    i++;
  }
  flush();
  return <>{blocks}</>;
}
