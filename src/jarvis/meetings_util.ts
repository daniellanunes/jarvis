// Pure helpers for the Reuniões tab (no DOM, tested in Node).

import type { Meeting, MeetingTask } from "../core/bridge";

const pad = (n: number) => String(n).padStart(2, "0");

/** "12:34" or "1:02:03". */
export function clockOf(secs: number): string {
  const s = Math.max(0, Math.floor(secs));
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  return h ? `${h}:${pad(m)}:${pad(s % 60)}` : `${pad(m)}:${pad(s % 60)}`;
}

/** What the list says about a meeting's state. */
export function statusLabel(m: Pick<Meeting, "status" | "progress" | "tasks"> & { trelloPending?: boolean }): string {
  switch (m.status) {
    case "recording":
      return "Gravando…";
    case "transcribing":
      return m.progress || "Transcrevendo…";
    case "summarizing":
      return m.progress || "Resumindo…";
    case "error":
      return "Não terminou";
    default: {
      const n = m.tasks.filter((t) => !t.skip).length;
      if (m.trelloPending) return n === 1 ? "1 tarefa para revisar" : `${n} tarefas para revisar`;
      return n === 1 ? "1 tarefa" : `${n} tarefas`;
    }
  }
}

/** The tasks that would go to Trello now: not left out, not sent yet. */
export function toSend(tasks: Pick<MeetingTask, "skip" | "cardUrl" | "text">[]): number {
  return tasks.filter((t) => !t.skip && !t.cardUrl && t.text.trim()).length;
}

/** "Bia · até 04/12/2026 · disse: Você" under a task. */
export function taskMeta(t: Pick<MeetingTask, "owner" | "due" | "from">): string {
  const due = /^\d{4}-\d{2}-\d{2}$/.test(t.due) ? `até ${t.due.split("-").reverse().join("/")}` : "";
  return [t.owner, due, t.from ? `disse: ${t.from}` : ""].filter(Boolean).join(" · ");
}
