// How an AI account's usage and limits read in Ajustes → IA & Voz → Contas.
// No DOM: the numbers and words only (ai_usage.rs records them).

export interface AiLimit {
  label: string;
  remaining: number | null;
  limit: number | null;
  /** 0–100, for limits given as a share (a Claude plan). */
  percentUsed: number | null;
  /** Unix ms. */
  resetsAt: number | null;
}

export interface AiUsage {
  day: string;
  requestsToday: number;
  tokensToday: number;
  lastUsed: number;
  limits: AiLimit[];
  limitsAt: number;
  outUntil: number;
  outReason: string;
}

/** 950 → "950", 41234 → "41,2 mil", 2500000 → "2,5 mi". */
export function count(n: number): string {
  const one = (v: number) => v.toLocaleString("pt-BR", { maximumFractionDigits: v < 10 ? 1 : 0 });
  if (n >= 1_000_000) return `${one(n / 1_000_000)} mi`;
  if (n >= 10_000) return `${one(n / 1000)} mil`;
  return n.toLocaleString("pt-BR");
}

/** Limits read better whole: 14377 → "14.377" (millions still shortened). */
const exact = (n: number) => (n >= 1_000_000 ? count(n) : Math.round(n).toLocaleString("pt-BR"));

const hhmm = (d: Date) => `${String(d.getHours()).padStart(2, "0")}:${String(d.getMinutes()).padStart(2, "0")}`;

/** When something renews: "em instantes", "às 14:05", "amanhã às 05:00", "08/12 às 05:00". */
export function when(ms: number, now: Date = new Date()): string {
  const diff = ms - now.getTime();
  if (diff <= 90_000) return "em instantes";
  const d = new Date(ms);
  const day = (x: Date) => `${x.getFullYear()}-${x.getMonth()}-${x.getDate()}`;
  if (day(d) === day(now)) return `às ${hhmm(d)}`;
  const tomorrow = new Date(now.getTime() + 86_400_000);
  if (day(d) === day(tomorrow)) return `amanhã às ${hhmm(d)}`;
  return `${String(d.getDate()).padStart(2, "0")}/${String(d.getMonth() + 1).padStart(2, "0")} às ${hhmm(d)}`;
}

/** "agora", "há 5 min", "há 2 h", "ontem". */
export function ago(ms: number, now: Date = new Date()): string {
  const min = Math.floor((now.getTime() - ms) / 60_000);
  if (min < 1) return "agora";
  if (min < 60) return `há ${min} min`;
  const h = Math.floor(min / 60);
  if (h < 24) return `há ${h} h`;
  return h < 48 ? "ontem" : `há ${Math.floor(h / 24)} dias`;
}

/** One limit as a line and a bar: how much is LEFT (100 = all of it). */
export function limitView(l: AiLimit, now: Date = new Date()): { text: string; left: number | null; low: boolean } {
  const renewed = l.resetsAt != null && l.resetsAt <= now.getTime();
  let text: string;
  let left: number | null = null;
  if (l.percentUsed != null) {
    const used = renewed ? 0 : Math.round(l.percentUsed);
    left = 100 - used;
    text = `${l.label}: ${used}% usado`;
  } else if (l.limit != null && l.limit > 0) {
    const remaining = renewed ? l.limit : Math.max(0, l.remaining ?? l.limit);
    left = Math.round((remaining / l.limit) * 100);
    text = `${l.label}: ${exact(remaining)} de ${exact(l.limit)} restantes`;
  } else {
    text = `${l.label}: ${l.remaining != null ? `${exact(l.remaining)} restantes` : "sem dado"}`;
  }
  if (renewed) text += " · já renovou";
  else if (l.resetsAt != null) text += ` · renova ${when(l.resetsAt, now)}`;
  return { text, left, low: left != null && left < 15 };
}

/** Today's line ("Hoje: 23 pedidos · 41,2 mil tokens"). */
export function todayLine(u: AiUsage | undefined, now: Date = new Date()): string {
  const today = `${now.getFullYear()}-${String(now.getMonth() + 1).padStart(2, "0")}-${String(now.getDate()).padStart(2, "0")}`;
  if (!u || u.day !== today || (!u.requestsToday && !u.tokensToday)) return "Ainda não usada hoje";
  const req = `${count(u.requestsToday)} pedido${u.requestsToday === 1 ? "" : "s"}`;
  return u.tokensToday ? `Hoje: ${req} · ${count(u.tokensToday)} tokens` : `Hoje: ${req}`;
}

/** Out of quota right now: "Cota do dia do Google acabou — volta amanhã às 05:00". */
export function outLine(u: AiUsage | undefined, now: Date = new Date()): string {
  if (!u || !u.outUntil || u.outUntil <= now.getTime()) return "";
  return `${u.outReason || "Indisponível"} — volta ${when(u.outUntil, now)}`;
}

/** What to say when an AI sends no limits. */
export function noLimitsNote(provider: string): string {
  if (provider === "gemini") return "O Google não informa quanto da cota resta: aqui aparece o uso de hoje e o aviso quando a cota acabar.";
  return "Clique em Verificar para ler os limites desta conta.";
}
