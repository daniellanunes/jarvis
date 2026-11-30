// Pure helpers for the Reuniões tab (no DOM, tested in Node).

import type { Meeting } from "../core/bridge";

const pad = (n: number) => String(n).padStart(2, "0");

/** "12:34" or "1:02:03". */
export function clockOf(secs: number): string {
  const s = Math.max(0, Math.floor(secs));
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  return h ? `${h}:${pad(m)}:${pad(s % 60)}` : `${pad(m)}:${pad(s % 60)}`;
}

/** What the list says about a meeting's state. */
export function statusLabel(m: Pick<Meeting, "status" | "progress" | "tasks">): string {
  switch (m.status) {
    case "recording":
      return "Gravando…";
    case "transcribing":
      return m.progress || "Transcrevendo…";
    case "summarizing":
      return m.progress || "Resumindo…";
    case "error":
      return "Não terminou";
    default:
      return m.tasks.length === 1 ? "1 tarefa" : `${m.tasks.length} tarefas`;
  }
}
