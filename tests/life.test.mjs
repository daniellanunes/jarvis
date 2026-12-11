// The mascot's behaviour (src/mochi/life.ts): moods, voice, rhythm, gestures.

import { test } from "node:test";
import assert from "node:assert/strict";
import { DROWSY_AFTER, MascotLife, SLEEP_AFTER, WINDOWS_EVENTS, fidgetGap, lookAt, moodOf, pickFidget, stateOf, syllable, voiceLevel } from "../src/mochi/life.ts";

const quiet = { listening: false, voice: 0, thinking: false, working: false, speaking: false, approval: false, music: false, quiet: false, reducedMotion: false };

test("what the Jarvis does decides the mood", () => {
  assert.equal(moodOf(quiet, 0, false), "idle");
  assert.equal(moodOf({ ...quiet, listening: true, thinking: true }, 0, false), "listening");
  assert.equal(moodOf({ ...quiet, approval: true, listening: true }, 0, false), "approval", "Permitir comes first");
  assert.equal(moodOf({ ...quiet, speaking: true }, 0, false), "speaking");
  assert.equal(moodOf({ ...quiet, working: true, thinking: true }, 0, false), "working");
  assert.equal(moodOf(quiet, 0, true), "failing");
  assert.equal(moodOf(quiet, DROWSY_AFTER + 1, false), "drowsy");
  assert.equal(moodOf(quiet, SLEEP_AFTER + 1, false), "sleeping");
  assert.equal(moodOf({ ...quiet, music: true }, SLEEP_AFTER + 1, false), "idle", "music keeps it awake");
  assert.equal(stateOf("failing"), "error");
  assert.equal(stateOf("listening"), "idle", "listening is done on top of idle");
  assert.equal(stateOf("sleeping"), "sleeping");
});

test("the voice and the speech rhythm stay within 0…1", () => {
  assert.equal(voiceLevel(0, 0.02), 0);
  assert.ok(voiceLevel(0.02, 0.02) > 0.2 && voiceLevel(0.02, 0.02) < 0.4, "the threshold sits low");
  assert.equal(voiceLevel(1, 0.02), 1);
  assert.ok(voiceLevel(0.05, 0.02) > voiceLevel(0.03, 0.02));
  let lo = 1, hi = 0;
  for (let t = 0; t < 5; t += 0.01) {
    const v = syllable(t);
    lo = Math.min(lo, v);
    hi = Math.max(hi, v);
  }
  assert.ok(lo >= 0 && hi <= 1 && hi > 0.8 && lo < 0.1, `${lo} ${hi}`);
});

test("idle gestures vary and the yawn waits", () => {
  for (let r = 0; r < 1; r += 0.05) {
    assert.notEqual(pickFidget(r, 10, "hop"), "hop", "never twice in a row");
    assert.notEqual(pickFidget(r, 10, null), "yawn", "no yawn in the first minutes");
  }
  assert.ok([0, 0.5, 0.99].some((r) => pickFidget(r, 600, "look") === "yawn"));
  assert.equal(fidgetGap(0), 10);
  assert.equal(fidgetGap(1), 25);
});

test("the eyes follow the pointer anywhere on the screen", () => {
  const [x, y] = lookAt(200, -100);
  assert.ok(x > 0.5 && y > 0.4, "right and above");
  const far = lookAt(1800, 900);
  assert.ok(far[0] > 0.99 && far[1] < -0.99, "far right and below: looks all the way there");
  assert.equal(lookAt(10, 0, 5), null, "a reach can still be set");
});

test("the director drives every engine and returns the state", () => {
  const fake = () => {
    const calls = [];
    return {
      calls, still: false, pulse: 0, lean: 0, lookX: 0, lookY: 0, danceAmp: 1, dancing: false,
      eyeOverride: null, eyeOverrideUntil: 0,
      setDancing(d) { this.dancing = d; },
      triggerEmote(e) { calls.push(`emote:${e}`); },
      anim(p) { calls.push(`anim:${p}`); },
      squash() { calls.push("squash"); },
      emit(p) { calls.push(`emit:${p}`); },
      blink() { calls.push("blink"); },
      doRoll() { calls.push("roll"); },
    };
  };
  const a = fake(), b = fake();
  const life = new MascotLife();
  assert.equal(life.tick([a, b], { ...quiet, listening: true, voice: 1 }), "idle");
  assert.equal(a.eyeOverride, "wide");
  assert.ok(a.pulse > 0.08 && a.lean > 0, "leans in and pulses with the voice");
  assert.equal(b.pulse, a.pulse, "every mascot the same");

  life.celebrate();
  life.tick([a], quiet);
  assert.ok(a.calls.includes("emote:happy") && a.calls.includes("emit:spark"));

  life.fail();
  assert.equal(life.tick([a], quiet), "error");

  // Still showing the error: no dancing yet.
  life.tick([a], { ...quiet, music: true });
  assert.equal(a.dancing, false);

  const calm = new MascotLife();
  calm.pointerAt(150, 0);
  calm.tick([a], { ...quiet, music: true });
  assert.ok(a.lookX > 0.4, "looks at the pointer");
  assert.equal(a.dancing, true, "nods to the music");
  assert.equal(a.danceAmp, 0.35, "discreetly");

  life.flip();
  life.tick([a], { ...quiet, reducedMotion: true });
  assert.equal(a.still, true);
  assert.equal(a.pulse, 0);
  assert.ok(a.calls.includes("roll"), "the engine itself skips the motion when still");
});

test("every Windows action gets a reaction; reduced motion keeps only the face", () => {
  const fake = (still) => {
    const calls = [];
    return {
      calls, still, pulse: 0, lean: 0, lookX: 0, lookY: 0, danceAmp: 1,
      eyeOverride: null, eyeOverrideUntil: 0,
      setDancing() {},
      triggerEmote(e) { calls.push(`emote:${e}`); },
      anim(p) { calls.push(`anim:${p}`); },
      squash() { calls.push("squash"); },
      emit(p) { calls.push(`emit:${p}`); },
      blink() {}, doRoll() {}, gulp() { calls.push("gulp"); },
      wave() { calls.push("wave"); }, greet() { calls.push("greet"); },
    };
  };
  for (const kind of WINDOWS_EVENTS) {
    const e = fake(false);
    const life = new MascotLife();
    life.react(kind);
    life.tick([e], quiet);
    assert.ok(e.calls.length > 0 || e.eyeOverride, `${kind} does something`);

    const s = fake(true);
    const calm = new MascotLife();
    calm.react(kind);
    calm.tick([s], { ...quiet, reducedMotion: true });
    assert.ok(!s.calls.some((c) => c.startsWith("anim:") || c === "squash" || c === "wave"), `${kind}: no motion when still`);
  }
  // A copy happens a lot: once in a while is enough.
  const e = fake(false);
  const life = new MascotLife();
  life.react("copy");
  life.tick([e], quiet);
  const n = e.calls.length;
  life.react("copy");
  life.tick([e], quiet);
  assert.equal(e.calls.length, n);
});
