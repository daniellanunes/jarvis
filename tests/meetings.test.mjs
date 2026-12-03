// Reuniões tab helpers (src/jarvis/meetings_util.ts).

import { test } from "node:test";
import assert from "node:assert/strict";
import { clockOf, statusLabel, taskMeta, toSend } from "../src/jarvis/meetings_util.ts";

test("the recording clock", () => {
  assert.equal(clockOf(0), "00:00");
  assert.equal(clockOf(754), "12:34");
  assert.equal(clockOf(3723), "1:02:03");
  assert.equal(clockOf(-5), "00:00");
});

test("what the list says about each meeting", () => {
  assert.equal(statusLabel({ status: "transcribing", progress: "Transcrevendo 2 de 3…", tasks: [] }), "Transcrevendo 2 de 3…");
  assert.equal(statusLabel({ status: "summarizing", progress: "", tasks: [] }), "Resumindo…");
  assert.equal(statusLabel({ status: "error", progress: "", tasks: [] }), "Não terminou");
  assert.equal(statusLabel({ status: "done", progress: "", tasks: [{}] }), "1 tarefa");
  assert.equal(statusLabel({ status: "done", progress: "", tasks: [{}, {}] }), "2 tarefas");
});

test("tasks waiting for review, and what goes to Trello", () => {
  const tasks = [
    { text: "Enviar o relatório", skip: false, cardUrl: "" },
    { text: "Ideia solta", skip: true, cardUrl: "" },
    { text: "Revisar o login", skip: false, cardUrl: "https://trello.com/c/x" },
    { text: "  ", skip: false, cardUrl: "" },
  ];
  assert.equal(toSend(tasks), 1);
  assert.equal(statusLabel({ status: "done", progress: "", tasks, trelloPending: true }), "3 tarefas para revisar");
  assert.equal(statusLabel({ status: "done", progress: "", tasks: [tasks[0]], trelloPending: true }), "1 tarefa para revisar");
  assert.equal(statusLabel({ status: "done", progress: "", tasks }), "3 tarefas");
});

test("the line under a task", () => {
  assert.equal(taskMeta({ owner: "Bia", due: "2026-12-04", from: "Outros" }), "Bia · até 04/12/2026 · disse: Outros");
  assert.equal(taskMeta({ owner: "", due: "sexta", from: "" }), "");
});
