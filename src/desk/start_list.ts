// What the Start menu (start.ts) finds and how it says when.

export interface Entry { id: string; name: string; at: number }

const plain = (s: string) => s.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();

/** Best first: the name starts with it, then a word does, then it is inside. */
export function search(list: Entry[], text: string): Entry[] {
  const q = plain(text.trim());
  if (!q) return [];
  const rank = (e: Entry) => {
    const n = plain(e.name);
    return n.startsWith(q) ? 0 : n.split(/[^\p{L}\p{N}]+/u).some((w) => w.startsWith(q)) ? 1 : n.includes(q) ? 2 : 3;
  };
  return list.map((e) => [rank(e), e] as const).filter(([r]) => r < 3).sort((a, b) => a[0] - b[0] || a[1].name.length - b[1].name.length).map(([, e]) => e);
}

export function when(at: number, now = Date.now()): string {
  const [d, n] = [new Date(at), new Date(now)];
  const hour = d.toLocaleTimeString("pt-BR", { hour: "2-digit", minute: "2-digit" });
  const days = Math.round((new Date(n.getFullYear(), n.getMonth(), n.getDate()).getTime() - new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime()) / 86400000);
  if (days <= 0) return `Hoje às ${hour}`;
  if (days === 1) return `Ontem às ${hour}`;
  if (days < 7) return `${d.toLocaleDateString("pt-BR", { weekday: "long" }).replace("-feira", "")} às ${hour}`;
  return d.toLocaleDateString("pt-BR", { day: "numeric", month: "short" }).replace(/\./g, "");
}
