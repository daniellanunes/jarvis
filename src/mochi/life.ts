// MascotLife — the mascot's behaviour in the Jarvis notch. The engine
// (engine.ts) knows how to move; this decides *what* to do, every frame, from
// what the Jarvis is doing:
//
//   listening  → leans in, eyes wide, the body pulses with your voice
//   thinking   → looks up and aside, the dots
//   working    → the dots
//   speaking   → a syllable rhythm (a squash per syllable) and small nods
//   approval   → bounces with the "!"
//   done       → a happy hop and sparks       (celebrate())
//   error      → flat eyes and a "no" shake    (fail())
//   an alert   → a glance at the notch's text  (notice())
//
// And when nothing is going on: the eyes follow the mouse, a small gesture
// every 10–25 s (look around, double blink, stretch, hop, wink, yawn), a nod
// to the music, drowsy after 10 minutes and asleep after 30 — woken with a
// start by any activity. Reduced motion keeps only the face and the blinks.

import { Ease } from "../core/anim";
import type { BotStateName } from "../core/layout";
import type { BotEngine, EyeShape } from "./engine";

/** What the user did in Windows that the mascot reacts to (win_events.rs). */
export const WINDOWS_EVENTS = [
  "screenshot", "copy", "usbIn", "usbOut", "chargerIn", "chargerOut",
  "batteryLow", "back", "download", "trash", "dizzy",
] as const;
export type WindowsEvent = (typeof WINDOWS_EVENTS)[number];

export interface LifeSignals {
  listening: boolean;
  /** The microphone, 0 (silence) … 1 (loud speech). */
  voice: number;
  thinking: boolean;
  working: boolean;
  /** The Jarvis's own voice is playing. */
  speaking: boolean;
  /** An action waits for Permitir. */
  approval: boolean;
  music: boolean;
  /** A game or fullscreen app: no gestures, no dancing. */
  quiet: boolean;
  reducedMotion: boolean;
}

export type Mood = "listening" | "speaking" | "thinking" | "working" | "approval" | "failing" | "idle" | "drowsy" | "sleeping";

/** Seconds without any activity before drowsy / asleep. */
export const DROWSY_AFTER = 10 * 60;
export const SLEEP_AFTER = 30 * 60;

export function moodOf(s: LifeSignals, idleSecs: number, failing: boolean): Mood {
  if (s.approval) return "approval";
  if (s.listening) return "listening";
  if (s.speaking) return "speaking";
  if (s.working) return "working";
  if (s.thinking) return "thinking";
  if (failing) return "failing";
  // Music keeps it awake (it is nodding along).
  if (!s.music && idleSecs >= SLEEP_AFTER) return "sleeping";
  if (!s.music && idleSecs >= DROWSY_AFTER) return "drowsy";
  return "idle";
}

/** The engine state that shows a mood (the rest is done on top of it). */
export function stateOf(m: Mood): BotStateName {
  switch (m) {
    case "thinking":
      return "thinking";
    case "working":
      return "working";
    case "approval":
      return "approval";
    case "failing":
      return "error";
    case "sleeping":
      return "sleeping";
    default:
      return "idle";
  }
}

/** A microphone RMS → 0…1 on a log scale (as the meter in Ajustes reads). */
export function voiceLevel(rms: number, threshold: number): number {
  if (!(rms > 0)) return 0;
  const db = (v: number) => Math.log10(Math.max(v, 0.0005));
  // The threshold sits at ~0.15; ten times louder is full.
  const lo = db(threshold) - 0.4;
  const hi = db(threshold) + 1.0;
  return Math.max(0, Math.min(1, (db(rms) - lo) / (hi - lo)));
}

/**
 * Speech-like rhythm, 0…1: ~4–5 syllables a second with uneven stress and
 * short pauses between "words". Deterministic in `t` (seconds).
 */
export function syllable(t: number): number {
  const s = Math.abs(Math.sin(t * Math.PI * 4.6)) * (0.65 + 0.35 * Math.sin(t * 2.3 + 1.1));
  // A short gap every ~1.4 s, like between words.
  const gap = Math.sin(t * Math.PI * 0.72) > 0.93 ? 0.15 : 1;
  return Math.max(0, Math.min(1, s * gap));
}

export type Fidget = "look" | "blink2" | "stretch" | "hop" | "wink" | "yawn";

/** The next idle gesture: never the same twice, a yawn only after 3 minutes idle. */
export function pickFidget(rand: number, idleSecs: number, last: Fidget | null): Fidget {
  const pool: Fidget[] = ["look", "look", "blink2", "stretch", "hop", "wink"];
  if (idleSecs > 180) pool.push("yawn", "yawn");
  const options = pool.filter((f) => f !== last);
  return options[Math.min(options.length - 1, Math.floor(rand * options.length))];
}

/** Seconds until the next gesture: 10–25 s. */
export function fidgetGap(rand: number): number {
  return 10 + rand * 15;
}

/** The pointer's offset (px) from the mascot → where it looks (anywhere on the screen; null past `reach`). */
export function lookAt(dx: number, dy: number, reach = Number.POSITIVE_INFINITY): [number, number] | null {
  if (!Number.isFinite(dx) || !Number.isFinite(dy) || Math.hypot(dx, dy) > reach) return null;
  return [Math.tanh(dx / 260), -Math.tanh(dy / 200)];
}

const now = () => performance.now() / 1000;

export class MascotLife {
  private lastActive = now();
  private failUntil = 0;
  private nextFidget = now() + 6;
  private lastFidget: Fidget | null = null;
  private pointer: { look: [number, number]; at: number } | null = null;
  private glance: { look: [number, number]; until: number } | null = null;
  private prevMood: Mood = "idle";
  private voice = 0;
  private lastCopy = -999;
  /** Things to do once on every engine, at the next frame. */
  private queued: ((e: BotEngine) => void)[] = [];

  /** Anything the user did (a click, a key, the mouse over the notch). */
  activity(): void {
    this.lastActive = now();
  }

  /** Something worked: a happy hop and a few sparks. */
  celebrate(): void {
    this.activity();
    this.queued.push((e) => {
      e.triggerEmote("happy", 1.3);
      e.anim("oy", [[-0.24, 140, Ease.out], [0, 340, Ease.back]]);
      e.squash();
      e.emit("spark", 4);
    });
  }

  /** Something failed: the error face and a "no" shake. */
  fail(): void {
    this.activity();
    this.failUntil = now() + 1.4;
  }

  /** An alert in the notch: a quick glance toward the text (to its right). */
  notice(): void {
    this.activity();
    this.glance = { look: [0.85, 0.05], until: now() + 2.2 };
    this.queued.push((e) => e.triggerEmote("surprised", 0.7));
  }

  /** The pointer moved: px from the mascot's centre (null = out of reach). */
  pointerAt(dx: number | null, dy = 0): void {
    if (dx === null) {
      this.pointer = null;
      return;
    }
    const look = lookAt(dx, dy);
    this.pointer = look ? { look, at: now() } : null;
    if (look) this.activity();
  }

  /**
   * Something the user did in Windows (win_events.rs): the mascot reacts.
   * With reduced motion only the face changes. A copy reacts once in a while
   * (it happens a lot).
   */
  react(kind: WindowsEvent): void {
    const t = now();
    if (kind === "copy" && t - this.lastCopy < 8) return;
    if (kind === "copy") this.lastCopy = t;
    this.activity();
    const eyes = (e: BotEngine, shape: EyeShape, secs: number) => {
      e.eyeOverride = shape;
      e.eyeOverrideUntil = now() + secs;
    };
    const side = Math.random() < 0.5 ? -1 : 1;
    switch (kind) {
      case "screenshot":
        // "Xis!": a pose with a squint, the flash, star eyes after.
        this.glance = { look: [0, -0.05], until: t + 1.4 };
        this.queued.push((e) => {
          eyes(e, "happy", 0.45);
          setTimeout(() => eyes(e, "star", 1.1), 450);
          if (e.still) return;
          e.anim("tilt", [[0.16 * side, 160, Ease.out], [0.16 * side, 700, Ease.lin], [0, 260, Ease.inOut]]);
          e.anim("flash", [[0, 380, Ease.lin], [1, 40, Ease.out], [0, 520, Ease.out]]);
          setTimeout(() => e.emit("star", 4), 420);
        });
        break;
      case "copy":
        // "Nham": a look at it, then swallows what was copied.
        this.glance = { look: [0.5 * side, 0.3], until: t + 0.9 };
        this.queued.push((e) => {
          e.triggerEmote("surprised", 0.4);
          setTimeout(() => eyes(e, "happy", 0.9), 400);
          if (e.still) return;
          setTimeout(() => {
            e.gulp();
            e.anim("oy", [[-0.12, 120, Ease.out], [0, 280, Ease.back]]);
          }, 380);
          setTimeout(() => e.emit("heart", 1), 900);
        });
        break;
      case "usbIn":
        // Something plugged in: a look down, surprised, a hop.
        this.glance = { look: [0.6 * side, 0.55], until: t + 1.6 };
        this.queued.push((e) => {
          e.triggerEmote("surprised", 0.9);
          if (e.still) return;
          e.squash();
          e.anim("oy", [[-0.16, 140, Ease.out], [0, 320, Ease.back]]);
          setTimeout(() => e.emit("spark", 3), 200);
        });
        break;
      case "usbOut":
        // Unplugged: "tchau".
        this.glance = { look: [0.5 * side, 0.4], until: t + 1.6 };
        this.queued.push((e) => {
          eyes(e, "happy", 1.4);
          if (!e.still) e.wave(1.1);
        });
        break;
      case "chargerIn":
        // Energy: star eyes, a stretch up and sparks.
        this.queued.push((e) => {
          eyes(e, "star", 1.3);
          if (e.still) return;
          e.anim("sy", [[1.16, 220, Ease.out], [1.16, 240, Ease.lin], [1, 360, Ease.back]]);
          e.anim("sx", [[0.9, 220, Ease.out], [0.9, 240, Ease.lin], [1, 360, Ease.back]]);
          e.emit("spark", 7);
        });
        break;
      case "chargerOut":
        this.queued.push((e) => {
          e.triggerEmote("surprised", 0.7);
          if (!e.still) e.anim("oy", [[0.06, 120, Ease.out], [0, 260, Ease.back]]);
        });
        break;
      case "batteryLow":
        // Tired, sweating: plug me in.
        this.queued.push((e) => {
          eyes(e, "tired", 3.2);
          if (e.still) return;
          e.anim("sy", [[0.9, 500, Ease.inOut], [0.9, 1600, Ease.lin], [1, 600, Ease.inOut]]);
          e.emit("sweat", 3);
        });
        break;
      case "back":
        // Back at the PC: a hello.
        this.queued.push((e) => (e.still ? eyes(e, "happy", 1.5) : e.greet()));
        break;
      case "download":
        // Caught it: a hop, a swallow and sparks.
        this.queued.push((e) => {
          e.triggerEmote("happy", 1.3);
          if (e.still) return;
          e.anim("oy", [[-0.24, 140, Ease.out], [0, 340, Ease.back]]);
          setTimeout(() => e.gulp(), 420);
          e.emit("spark", 4);
        });
        break;
      case "trash":
        // The bin emptied: shakes the dust off, all clean.
        this.queued.push((e) => {
          eyes(e, "closed", 0.7);
          setTimeout(() => eyes(e, "happy", 0.9), 700);
          if (e.still) return;
          e.anim("ox", [[-0.08, 80, Ease.inOut], [0.08, 90, Ease.inOut], [-0.07, 90, Ease.inOut], [0.06, 90, Ease.inOut], [0, 110, Ease.out]]);
          e.anim("tilt", [[-0.12, 80, Ease.inOut], [0.12, 90, Ease.inOut], [-0.1, 90, Ease.inOut], [0.08, 90, Ease.inOut], [0, 110, Ease.out]]);
          setTimeout(() => e.emit("star", 3), 500);
        });
        break;
      case "dizzy":
        // Too many windows too fast: spiral eyes and a wobble.
        this.queued.push((e) => {
          eyes(e, "spiral", 2.2);
          if (e.still) return;
          e.anim("tilt", [[0.2, 220, Ease.inOut], [-0.2, 300, Ease.inOut], [0.16, 300, Ease.inOut], [-0.12, 300, Ease.inOut], [0, 300, Ease.inOut]]);
          e.anim("ox", [[0.05, 220, Ease.inOut], [-0.05, 300, Ease.inOut], [0.04, 300, Ease.inOut], [0, 300, Ease.inOut]]);
          setTimeout(() => e.emit("sweat", 2), 600);
        });
        break;
    }
  }

  /** A double click: a somersault. */
  flip(): void {
    this.activity();
    this.queued.push((e) => e.doRoll(760, 1));
  }

  private fidget(e: BotEngine, f: Fidget, side: number) {
    switch (f) {
      case "look":
        // Handled as a glance (all engines look the same way).
        break;
      case "blink2":
        e.blink();
        setTimeout(() => e.blink(), 240);
        break;
      case "stretch":
        e.eyeOverride = "closed";
        e.eyeOverrideUntil = now() + 0.9;
        e.anim("sy", [[1.14, 420, Ease.inOut], [1.14, 280, Ease.lin], [1, 420, Ease.back]]);
        e.anim("sx", [[0.91, 420, Ease.inOut], [0.91, 280, Ease.lin], [1, 420, Ease.back]]);
        break;
      case "hop":
        e.squash();
        e.anim("oy", [[-0.2, 150, Ease.out], [0, 330, Ease.back]]);
        break;
      case "wink":
        e.triggerEmote("wink", 0.9);
        e.anim("tilt", [[0.1 * side, 160, Ease.out], [0.1 * side, 420, Ease.lin], [0, 240, Ease.inOut]]);
        break;
      case "yawn":
        e.triggerEmote("yawn", 1.6);
        break;
    }
  }

  /**
   * One frame: sets every engine (pulse, lean, gaze, dance, gestures) and
   * returns the engine state to show.
   */
  tick(engines: BotEngine[], s: LifeSignals, rand: () => number = Math.random): BotStateName {
    const t = now();
    if (s.listening || s.thinking || s.working || s.speaking || s.approval) this.lastActive = t;
    const idle = t - this.lastActive;
    const mood = moodOf(s, idle, t < this.failUntil);
    const still = s.reducedMotion;

    // Waking up: with a start.
    if ((this.prevMood === "sleeping" || this.prevMood === "drowsy") && mood !== "sleeping" && mood !== "drowsy") {
      this.queued.push((e) => e.triggerEmote("surprised", 0.9));
    }
    if (mood === "drowsy" && this.prevMood !== "drowsy" && this.prevMood !== "sleeping") {
      this.queued.push((e) => e.triggerEmote("yawn", 1.8));
    }
    if (mood === "failing" && this.prevMood !== "failing") {
      // The error state shakes once by itself; a short "no" with the head too.
      this.queued.push((e) => e.anim("yaw", [[-0.45, 70, Ease.out], [0.45, 110, Ease.inOut], [-0.25, 100, Ease.inOut], [0, 140, Ease.out]]));
    }

    // Idle gestures.
    let fidget: Fidget | null = null;
    if (mood !== "idle" || s.quiet || still) {
      this.nextFidget = Math.max(this.nextFidget, t + 4);
    } else if (t >= this.nextFidget) {
      fidget = pickFidget(rand(), idle, this.lastFidget);
      this.lastFidget = fidget;
      this.nextFidget = t + fidgetGap(rand());
      if (fidget === "look") {
        const side = rand() < 0.5 ? -1 : 1;
        this.glance = { look: [0.8 * side, -0.1 + rand() * 0.4], until: t + 1.3 };
      }
    }
    const side = rand() < 0.5 ? -1 : 1;

    // The voice it hears: quick up, slow down.
    this.voice = s.listening ? Math.max(s.voice, this.voice * 0.86) : this.voice * 0.8;
    const pulse = s.listening ? this.voice * 0.11 : mood === "speaking" ? syllable(t) * 0.075 : 0;
    const lean = s.listening ? 0.12 : mood === "speaking" ? Math.sin(t * 3.4) * 0.05 : mood === "drowsy" ? 0.1 : 0;

    // Where it looks: a glance (alert, gesture) > the pointer > listening ahead.
    if (this.glance && t > this.glance.until) this.glance = null;
    // A mouse left still for long: the eyes drift back to the front.
    if (this.pointer && t - this.pointer.at > 30) this.pointer = null;
    let look: [number, number] = [0, 0];
    if (mood === "sleeping") look = [0, 0];
    else if (this.glance) look = this.glance.look;
    else if (this.pointer) look = this.pointer.look;
    else if (s.listening) look = [0, -0.25];

    const dance = s.music && mood === "idle" && !s.quiet;
    const queued = this.queued;
    this.queued = [];
    for (const e of engines) {
      e.still = still;
      e.pulse = still ? 0 : pulse;
      e.lean = still ? 0 : lean;
      e.lookX = look[0];
      e.lookY = look[1];
      e.danceAmp = 0.35;
      e.setDancing(dance);
      // Faces held while the mood lasts (refreshed every frame).
      if (mood === "listening") {
        e.eyeOverride = "wide";
        e.eyeOverrideUntil = t + 0.15;
      } else if (mood === "drowsy") {
        e.eyeOverride = "tired";
        e.eyeOverrideUntil = t + 0.15;
      }
      for (const q of queued) q(e);
      if (fidget) this.fidget(e, fidget, side);
    }
    this.prevMood = mood;
    return stateOf(mood);
  }

  /** The mood right now (for the panel's text and tests). */
  get mood(): Mood {
    return this.prevMood;
  }
}
