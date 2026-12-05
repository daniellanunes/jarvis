// AI account usage and limits as read in Ajustes (src/jarvis/ai_usage_util.ts).

import { test } from "node:test";
import assert from "node:assert/strict";
import { ago, count, limitView, noLimitsNote, outLine, todayLine, when } from "../src/jarvis/ai_usage_util.ts";

const now = new Date("2026-12-05T14:00:00");
const at = (s) => new Date(s).getTime();
const usage = (o = {}) => ({ day: "2026-12-05", requestsToday: 0, tokensToday: 0, lastUsed: 0, limits: [], limitsAt: 0, outUntil: 0, outReason: "", ...o });

test("numbers in Portuguese, short when large", () => {
  assert.equal(count(950), "950");
  assert.equal(count(9500), "9.500");
  assert.equal(count(41234), "41 mil");
  assert.equal(count(1_204_000), "1,2 mi");
});

test("when a limit renews, and how long ago it was read", () => {
  assert.equal(when(at("2026-12-05T14:01:00"), now), "em instantes");
  assert.equal(when(at("2026-12-05T18:19:00"), now), "às 18:19");
  assert.equal(when(at("2026-12-06T05:00:00"), now), "amanhã às 05:00");
  assert.equal(when(at("2026-12-08T05:00:00"), now), "08/12 às 05:00");
  assert.equal(ago(at("2026-12-05T13:58:00"), now), "há 2 min");
  assert.equal(ago(at("2026-12-05T13:59:40"), now), "agora");
});

test("a limit shows what is left, exact, with a bar", () => {
  const v = limitView({ label: "Pedidos por dia", remaining: 14377, limit: 14400, percentUsed: null, resetsAt: at("2026-12-05T18:19:00") }, now);
  assert.equal(v.text, "Pedidos por dia: 14.377 de 14.400 restantes · renova às 18:19");
  assert.equal(v.left, 100);
  assert.equal(v.low, false);
  const low = limitView({ label: "Tokens por minuto", remaining: 500, limit: 6000, percentUsed: null, resetsAt: null }, now);
  assert.equal(low.left, 8);
  assert.equal(low.low, true);
});

test("a limit whose window already passed reads as renewed", () => {
  const v = limitView({ label: "Tokens por minuto", remaining: 0, limit: 6000, percentUsed: null, resetsAt: at("2026-12-05T13:00:00") }, now);
  assert.equal(v.text, "Tokens por minuto: 6.000 de 6.000 restantes · já renovou");
  assert.equal(v.left, 100);
});

test("a Claude plan shows the share used", () => {
  const v = limitView({ label: "Limite de 5 horas", remaining: null, limit: null, percentUsed: 42.4, resetsAt: at("2026-12-05T16:00:00") }, now);
  assert.equal(v.text, "Limite de 5 horas: 42% usado · renova às 16:00");
  assert.equal(v.left, 58);
});

test("today's use and being out of quota", () => {
  assert.equal(todayLine(undefined, now), "Ainda não usada hoje");
  assert.equal(todayLine(usage({ day: "2026-12-04", requestsToday: 9 }), now), "Ainda não usada hoje");
  assert.equal(todayLine(usage({ requestsToday: 1 }), now), "Hoje: 1 pedido");
  assert.equal(todayLine(usage({ requestsToday: 23, tokensToday: 41234 }), now), "Hoje: 23 pedidos · 41 mil tokens");
  assert.equal(outLine(usage({ outUntil: at("2026-12-06T05:00:00"), outReason: "Cota do dia do Google acabou" }), now), "Cota do dia do Google acabou — volta amanhã às 05:00");
  assert.equal(outLine(usage({ outUntil: at("2026-12-05T13:00:00"), outReason: "x" }), now), "");
  assert.match(noLimitsNote("gemini"), /Google não informa/);
  assert.match(noLimitsNote("groq"), /Verificar/);
});
