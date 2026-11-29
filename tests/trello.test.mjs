// Trello tab helpers (src/jarvis/trello_util.ts): the due badge and where a
// dragged card lands.

import { test } from "node:test";
import assert from "node:assert/strict";
import { dropPos, dueInfo } from "../src/jarvis/trello_util.ts";

const now = new Date(2026, 10, 29, 9, 0);

test("the due badge reads like Trello's", () => {
  assert.deepEqual(dueInfo(new Date(2026, 10, 29, 14, 0).toISOString(), false, now), { text: "29 nov, 14:00", state: "soon" });
  assert.deepEqual(dueInfo(new Date(2026, 10, 28, 8, 0).toISOString(), false, now), { text: "28 nov, 08:00", state: "overdue" });
  assert.deepEqual(dueInfo(new Date(2026, 11, 5, 0, 0).toISOString(), false, now), { text: "5 dez", state: "" });
  assert.equal(dueInfo(new Date(2026, 10, 28, 8, 0).toISOString(), true, now).state, "done");
  assert.equal(dueInfo("nada", false, now).text, "");
});

test("a dropped card goes between its neighbours", () => {
  assert.equal(dropPos(null, null), "bottom");
  assert.equal(dropPos(null, 1000), "500");
  assert.equal(dropPos(1000, null), "66536");
  assert.equal(dropPos(1000, 3000), "2000");
});
