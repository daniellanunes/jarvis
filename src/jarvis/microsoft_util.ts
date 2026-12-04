// Pure helpers for the Microsoft 365 tab: no DOM, tested in Node.

import type { MsEvent } from "../core/bridge";

const WEEKDAYS = ["domingo", "segunda", "terça", "quarta", "quinta", "sexta", "sábado"];

/** "Hoje", "Amanhã", "sexta, 05/12" for a local "AAAA-MM-DD". */
export function dayLabel(day: string, today: Date = new Date()): string {
  const [y, m, d] = day.split("-").map(Number);
  const date = new Date(y, m - 1, d);
  const base = new Date(today.getFullYear(), today.getMonth(), today.getDate());
  const diff = Math.round((date.getTime() - base.getTime()) / 86_400_000);
  if (diff === 0) return "Hoje";
  if (diff === 1) return "Amanhã";
  return `${WEEKDAYS[date.getDay()]}, ${String(d).padStart(2, "0")}/${String(m).padStart(2, "0")}`;
}

/** Events grouped by day, in order. */
export function byDay(events: MsEvent[]): { day: string; events: MsEvent[] }[] {
  const out: { day: string; events: MsEvent[] }[] = [];
  for (const e of [...events].sort((a, b) => a.start.localeCompare(b.start))) {
    const day = e.start.slice(0, 10);
    const last = out[out.length - 1];
    if (last && last.day === day) last.events.push(e);
    else out.push({ day, events: [e] });
  }
  return out;
}

/** "09:30–10:00" or "Dia todo". */
export function timeSpan(e: Pick<MsEvent, "start" | "end" | "allDay">): string {
  if (e.allDay) return "Dia todo";
  const s = e.start.slice(11, 16);
  const f = e.end.slice(11, 16);
  return f && e.end.slice(0, 10) === e.start.slice(0, 10) ? `${s}–${f}` : s;
}

/** "1,2 MB" for a size in bytes ("" for folders / unknown). */
export function sizeLabel(bytes: number): string {
  if (!bytes) return "";
  const units = ["B", "KB", "MB", "GB"];
  let v = bytes;
  let i = 0;
  while (v >= 1024 && i < units.length - 1) {
    v /= 1024;
    i++;
  }
  return `${i === 0 ? v : v.toFixed(1).replace(".", ",")} ${units[i]}`;
}

/** "até 05/12" for "AAAA-MM-DD"; "atrasada" when past. */
export function dueLabel(due: string, today: Date = new Date()): { text: string; late: boolean } {
  if (!/^\d{4}-\d{2}-\d{2}$/.test(due)) return { text: "", late: false };
  const [y, m, d] = due.split("-").map(Number);
  const late = new Date(y, m - 1, d) < new Date(today.getFullYear(), today.getMonth(), today.getDate());
  return { text: `${late ? "venceu" : "até"} ${String(d).padStart(2, "0")}/${String(m).padStart(2, "0")}`, late };
}
