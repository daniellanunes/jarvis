// Mascot characters (src/mochi/species.ts): the picker's list, the outlines
// and the pixel-art filter.

import { test } from "node:test";
import assert from "node:assert/strict";
import { SPECIES, outlinePoint, parseSpecies, pixelate } from "../src/mochi/species.ts";

test("every character is known, Mochi is the fallback", () => {
  assert.equal(SPECIES.length, 20);
  assert.equal(new Set(SPECIES.map((s) => s.id)).size, 20);
  assert.deepEqual(SPECIES.slice(0, 7).map((s) => s.id), ["mochi", "cat", "fox", "robot", "ghost", "slime", "owl"]);
  assert.equal(parseSpecies("fox"), "fox");
  assert.equal(parseSpecies("dragon"), "dragon");
  assert.equal(parseSpecies("unknown"), "mochi");
  assert.equal(parseSpecies(undefined), "mochi");
});

test("outlines stay around the body and finite", () => {
  for (const sp of SPECIES.map((s) => s.id).filter((s) => s !== "mochi" && s !== "robot")) {
    for (let i = 0; i < 72; i++) {
      const a = (i / 72) * Math.PI * 2;
      const p = outlinePoint(sp, Math.cos(a), Math.sin(a), 34, 26, 30, 1.3);
      assert.ok(Number.isFinite(p.x) && Number.isFinite(p.y), `${sp} ${i}`);
      assert.ok(Math.abs(p.x) < 34 * 1.3 && Math.abs(p.y) < 26 * 1.3, `${sp} ${i} out of bounds`);
    }
  }
});

test("pixel art: hard edges and fewer colours", () => {
  const d = new Uint8ClampedArray([10, 200, 130, 60, 250, 9, 120, 200]);
  pixelate(d, 16);
  assert.equal(d[3], 0, "a faint edge pixel disappears");
  assert.equal(d[7], 255, "a solid pixel becomes fully opaque");
  for (const v of d.slice(4, 7)) assert.equal(v % 17, 0, "colours snap to 16 levels");
});

test("the face turns with the head (the robot's box turns less), and the tail never floats loose", async () => {
  const { faceYaw, tailBase } = await import("../src/mochi/species.ts");
  assert.equal(faceYaw("mochi", 0.6), 0.6, "Mochi unchanged");
  assert.equal(faceYaw("cat", -0.6), -0.6);
  assert.ok(Math.abs(faceYaw("robot", 0.6)) < 0.4, "the screen face stays on the box");
  for (let yaw = -1.2; yaw <= 1.2; yaw += 0.1) {
    const b = tailBase({ rx: 100, ry: 80, yaw });
    assert.ok(b.x <= 62 && b.x >= -35, `yaw ${yaw.toFixed(1)}: tail base ${b.x.toFixed(1)} inside the body`);
  }
  assert.ok(tailBase({ rx: 100, ry: 80, yaw: 0.5 }).x < tailBase({ rx: 100, ry: 80, yaw: -0.5 }).x, "the back swings opposite the face");
});
