// Pure helpers for the Trello tab (no DOM, tested in Node).

const pad = (n: number) => String(n).padStart(2, "0");
const MONTHS = ["jan", "fev", "mar", "abr", "mai", "jun", "jul", "ago", "set", "out", "nov", "dez"];

/** "29 nov" / "29 nov, 14:00" and the chip's state, like Trello's due badge. */
export function dueInfo(due: string, done: boolean, now = new Date()): { text: string; state: "done" | "overdue" | "soon" | "" } {
  const d = new Date(due);
  if (Number.isNaN(d.getTime())) return { text: "", state: "" };
  const hasTime = d.getHours() !== 0 || d.getMinutes() !== 0;
  const text = `${d.getDate()} ${MONTHS[d.getMonth()]}${hasTime ? `, ${pad(d.getHours())}:${pad(d.getMinutes())}` : ""}`;
  if (done) return { text, state: "done" };
  const ms = d.getTime() - now.getTime();
  if (ms < 0) return { text, state: "overdue" };
  if (ms < 24 * 3600_000) return { text, state: "soon" };
  return { text, state: "" };
}

/**
 * Trello position for a card dropped between `prev` and `next` (either may be
 * missing): the midpoint, half of the first, or after the last.
 */
export function dropPos(prev: number | null, next: number | null): string {
  if (prev == null && next == null) return "bottom";
  if (prev == null) return String(next! / 2);
  if (next == null) return String(prev + 65536);
  return String((prev + next) / 2);
}
