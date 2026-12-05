// Notion tab helpers (src/jarvis/notion_util.ts).

import { test } from "node:test";
import assert from "node:assert/strict";
import { dueText, editedLabel, inline, mdBlocks, parseTarget, targetOf } from "../src/jarvis/notion_util.ts";

test("a page's Markdown becomes simple blocks, never HTML", () => {
  const md = [
    "# Viagem",
    "",
    "Ideias para **dezembro**, ver [o guia](https://x.com).",
    "",
    "## Levar",
    "- Protetor",
    "* Chapéu",
    "- [ ] Reservar hotel",
    "- [x] Comprar passagem",
    "1. Primeiro dia",
    "> Lembrar do passaporte",
    "<callout>Importante: <page url=\"https://notion.so/a\">Documentos</page></callout>",
    "```",
    "código <b>aqui</b>",
    "```",
    "",
    "",
  ].join("\n");
  assert.deepEqual(mdBlocks(md), [
    { kind: "h1", text: "Viagem" },
    { kind: "gap" },
    { kind: "p", text: "Ideias para dezembro, ver o guia." },
    { kind: "gap" },
    { kind: "h2", text: "Levar" },
    { kind: "bullet", text: "Protetor" },
    { kind: "bullet", text: "Chapéu" },
    { kind: "todo", text: "Reservar hotel", done: false },
    { kind: "todo", text: "Comprar passagem", done: true },
    { kind: "number", text: "Primeiro dia" },
    { kind: "quote", text: "Lembrar do passaporte" },
    { kind: "p", text: "Importante: Documentos" },
    { kind: "code", text: "código <b>aqui</b>" },
  ]);
  assert.deepEqual(mdBlocks("#### Bem fundo"), [{ kind: "h3", text: "Bem fundo" }]);
  assert.deepEqual(mdBlocks(""), []);
});

test("inline marks go away, the words stay", () => {
  assert.equal(inline("**negrito** e _itálico_ e `code` e ~~riscado~~"), "negrito e itálico e code e riscado");
  assert.equal(inline("snake_case_name fica"), "snake_case_name fica");
  assert.equal(inline("![foto](a.png) legenda"), "foto legenda");
});

test("when a page was edited, in words", () => {
  const now = new Date("2026-12-05T12:00:00");
  assert.equal(editedLabel("2026-12-05T11:59:40", now), "agora");
  assert.equal(editedLabel("2026-12-05T11:30:00", now), "há 30 min");
  assert.equal(editedLabel("2026-12-05T09:00:00", now), "há 3 h");
  assert.equal(editedLabel("2026-12-04T10:00:00", now), "ontem");
  assert.equal(editedLabel("2026-12-01T10:00:00", now), "há 4 dias");
  assert.equal(editedLabel("2026-11-12T10:00:00", now), "12/11");
  assert.equal(editedLabel("", now), "");
});

test("task due dates", () => {
  const now = new Date("2026-12-05T12:00:00");
  assert.deepEqual(dueText("2026-12-05", now), { text: "hoje", late: false });
  assert.deepEqual(dueText("2026-12-10", now), { text: "até 10/12", late: false });
  assert.deepEqual(dueText("2026-12-01", now), { text: "até 01/12", late: true });
  assert.deepEqual(dueText("", now), { text: "", late: false });
});

test("Ajustes targets", () => {
  assert.equal(targetOf("page", "a1"), "page:a1");
  assert.deepEqual(parseTarget("data_source:d1"), { kind: "data_source", id: "d1" });
  assert.equal(parseTarget(""), null);
  assert.equal(parseTarget("page:"), null);
  assert.equal(parseTarget("block:x"), null);
  assert.equal(parseTarget(undefined), null);
});
