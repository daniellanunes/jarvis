import assert from "node:assert/strict";
import { test } from "node:test";
import { search, when } from "../src/desk/start_list.ts";

const list = ["Navegação privativa do Firefox", "Firefox", "Ação rápida", "Configurações"].map((name) => ({ id: name, name, at: 0 }));

test("the best match of the Start menu comes first, accents or not", () => {
  assert.deepEqual(search(list, "fire").map((e) => e.name), ["Firefox", "Navegação privativa do Firefox"]);
  assert.deepEqual(search(list, "ACAO").map((e) => e.name), ["Ação rápida", "Navegação privativa do Firefox"]);
  assert.equal(search(list, "configuracoes")[0].name, "Configurações");
  assert.deepEqual(search(list, "  "), []);
});

test("recent files say today, yesterday, the weekday, then the date", () => {
  const now = new Date(2026, 11, 27, 9).getTime();
  assert.match(when(new Date(2026, 11, 27, 8, 5).getTime(), now), /^Hoje às 08:05$/);
  assert.match(when(new Date(2026, 11, 26, 23, 59).getTime(), now), /^Ontem às 23:59$/);
  assert.match(when(new Date(2026, 11, 24, 10).getTime(), now), /^quinta às/);
  assert.match(when(new Date(2026, 11, 1).getTime(), now), /dez/);
});
