// Notion helpers with no DOM: the page's Markdown as simple blocks for the
// reader, "editada há 2 h", and the Ajustes targets ("page:<id>").

export type MdBlock =
  | { kind: "h1" | "h2" | "h3" | "p" | "quote" | "bullet" | "number"; text: string }
  | { kind: "todo"; text: string; done: boolean }
  | { kind: "code"; text: string }
  | { kind: "gap" };

/** Inline Markdown and Notion's own tags (<page>, <callout>…) down to plain text. */
export function inline(s: string): string {
  return s
    .replace(/<[^>]+>/g, "")
    .replace(/!\[([^\]]*)\]\([^)]*\)/g, "$1")
    .replace(/\[([^\]]+)\]\([^)]*\)/g, "$1")
    .replace(/(\*\*|__)(.+?)\1/g, "$2")
    .replace(/(^|[^*\w])[*_]([^*_]+)[*_](?=[^*\w]|$)/g, "$1$2")
    .replace(/~~(.+?)~~/g, "$1")
    .replace(/`([^`]+)`/g, "$1")
    .replace(/\\([\\`*_{}[\]()#+\-.!>])/g, "$1")
    .trim();
}

/** The page's Markdown as blocks to draw (no HTML is ever injected). */
export function mdBlocks(md: string): MdBlock[] {
  const out: MdBlock[] = [];
  let code: string[] | null = null;
  for (const raw of md.replace(/\r/g, "").split("\n")) {
    if (/^\s*```/.test(raw)) {
      if (code) {
        out.push({ kind: "code", text: code.join("\n") });
        code = null;
      } else code = [];
      continue;
    }
    if (code) {
      code.push(raw);
      continue;
    }
    const line = raw.trim();
    if (!line) {
      if (out.length && out[out.length - 1].kind !== "gap") out.push({ kind: "gap" });
      continue;
    }
    let m: RegExpMatchArray | null;
    if ((m = line.match(/^(#{1,6})\s+(.*)$/))) {
      const level = Math.min(m[1].length, 3);
      out.push({ kind: (["h1", "h2", "h3"] as const)[level - 1], text: inline(m[2]) });
    } else if ((m = line.match(/^[-*+]\s+\[([ xX])\]\s*(.*)$/))) {
      out.push({ kind: "todo", text: inline(m[2]), done: m[1] !== " " });
    } else if ((m = line.match(/^[-*+]\s+(.*)$/))) {
      out.push({ kind: "bullet", text: inline(m[1]) });
    } else if ((m = line.match(/^\d+[.)]\s+(.*)$/))) {
      out.push({ kind: "number", text: inline(m[1]) });
    } else if ((m = line.match(/^>\s?(.*)$/))) {
      out.push({ kind: "quote", text: inline(m[1]) });
    } else if (/^(-{3,}|\*{3,})$/.test(line)) {
      out.push({ kind: "gap" });
    } else {
      const text = inline(line);
      if (text) out.push({ kind: "p", text });
    }
  }
  if (code) out.push({ kind: "code", text: code.join("\n") });
  while (out.length && out[out.length - 1].kind === "gap") out.pop();
  while (out.length && out[0].kind === "gap") out.shift();
  return out;
}

/** "agora", "há 5 min", "há 2 h", "ontem", "há 3 dias", "12/11". */
export function editedLabel(iso: string, now: Date = new Date()): string {
  const t = Date.parse(iso);
  if (!Number.isFinite(t)) return "";
  const min = Math.floor((now.getTime() - t) / 60000);
  if (min < 1) return "agora";
  if (min < 60) return `há ${min} min`;
  const hours = Math.floor(min / 60);
  if (hours < 24) return `há ${hours} h`;
  const days = Math.floor(hours / 24);
  if (days === 1) return "ontem";
  if (days < 7) return `há ${days} dias`;
  const d = new Date(t);
  return `${String(d.getDate()).padStart(2, "0")}/${String(d.getMonth() + 1).padStart(2, "0")}`;
}

/** "AAAA-MM-DD" → "até 10/12" (and whether it is late). */
export function dueText(due: string, now: Date = new Date()): { text: string; late: boolean } {
  const m = due.match(/^(\d{4})-(\d{2})-(\d{2})/);
  if (!m) return { text: "", late: false };
  const today = `${now.getFullYear()}-${String(now.getMonth() + 1).padStart(2, "0")}-${String(now.getDate()).padStart(2, "0")}`;
  const iso = `${m[1]}-${m[2]}-${m[3]}`;
  if (iso === today) return { text: "hoje", late: false };
  return { text: `até ${m[3]}/${m[2]}`, late: iso < today };
}

/** Ajustes keep "page:<id>" / "data_source:<id>"; the tab and card speak items. */
export const targetOf = (kind: string, id: string) => `${kind}:${id}`;
export function parseTarget(s: string | undefined): { kind: string; id: string } | null {
  const i = (s ?? "").indexOf(":");
  if (i < 1) return null;
  const kind = s!.slice(0, i);
  const id = s!.slice(i + 1).trim();
  return (kind === "page" || kind === "data_source") && id ? { kind, id } : null;
}
