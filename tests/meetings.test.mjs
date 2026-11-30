// Reuniões tab helpers (src/jarvis/meetings_util.ts).

import { test } from "node:test";
import assert from "node:assert/strict";
import { clockOf, statusLabel } from "../src/jarvis/meetings_util.ts";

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
