// What the log may keep (src/core/privacy.ts).

import { test } from "node:test";
import assert from "node:assert/strict";
import { forLog } from "../src/core/privacy.ts";

test("personal text goes into the log only with details on", () => {
  assert.equal(forLog("toca Blinding Lights", false), "[20 caracteres]");
  assert.equal(forLog("toca Blinding Lights", true), "toca Blinding Lights");
  assert.equal(forLog("", false), "[0 caracteres]");
});
