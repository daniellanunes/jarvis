// Microsoft 365 tab helpers (src/jarvis/microsoft_util.ts).

import { test } from "node:test";
import assert from "node:assert/strict";
import { byDay, dayLabel, dueLabel, sizeLabel, timeSpan } from "../src/jarvis/microsoft_util.ts";

const today = new Date(2026, 11, 3); // quinta, 03/12/2026

test("days read naturally", () => {
  assert.equal(dayLabel("2026-12-03", today), "Hoje");
  assert.equal(dayLabel("2026-12-04", today), "Amanhã");
  assert.equal(dayLabel("2026-12-05", today), "sábado, 05/12");
});

test("events grouped by day and their times", () => {
  const e = (id, start, end, allDay = false) => ({ id, title: id, start, end, allDay, location: "", online: false });
  const g = byDay([e("b", "2026-12-04T10:00", "2026-12-04T11:00"), e("a", "2026-12-03T09:30", "2026-12-03T09:45"), e("c", "2026-12-04T08:00", "2026-12-04T08:30")]);
  assert.deepEqual(g.map((d) => [d.day, d.events.map((x) => x.id)]), [["2026-12-03", ["a"]], ["2026-12-04", ["c", "b"]]]);
  assert.equal(timeSpan(e("x", "2026-12-03T09:30", "2026-12-03T09:45")), "09:30–09:45");
  assert.equal(timeSpan(e("x", "2026-12-03T23:00", "2026-12-04T01:00")), "23:00");
  assert.equal(timeSpan(e("x", "2026-12-25T00:00", "2026-12-26T00:00", true)), "Dia todo");
});

test("sizes and due dates", () => {
  assert.equal(sizeLabel(0), "");
  assert.equal(sizeLabel(512), "512 B");
  assert.equal(sizeLabel(1288490), "1,2 MB");
  assert.deepEqual(dueLabel("2026-12-10", today), { text: "até 10/12", late: false });
  assert.deepEqual(dueLabel("2026-12-01", today), { text: "venceu 01/12", late: true });
  assert.deepEqual(dueLabel("", today), { text: "", late: false });
});
