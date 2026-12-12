// Mochi — direct port of NotchBuddy/Sources/App/BotEngine.swift to Canvas 2D.
// Same constants, same tweens, same easings, same particles. The only intentional
// difference is the `happy`/`wink` eye arc, which follows the prototype
// (design/prototype/notch-buddy.html, the visual source of truth) — the Swift
// arc angles produce a different shape.

import { Ease, lerp, type EaseFn } from "../core/anim";
import { Sound } from "../core/sound";
import type { BotEmoteName, BotStateName } from "../core/layout";
import { drawOutfitBehind, drawOutfitFront, makeHead } from "./outfits";
import type { Outfit } from "./wardrobe";
import {
  ROBOT_BOX, bodyAlpha, drawBehind, eyeLift, drawFace, drawOverBody, eyeGlow, eyeScale, faceYaw, floatOffset, outlinePoint, pixelate,
  type Species, type SpeciesCtx,
} from "./species";
import { SPRITE_CELL, SPRITE_SPAN, drawSprite, spriteAnimates, spriteLookScale } from "./sprites";

// ── Types ─────────────────────────────────────────────────────────────────────

export type EyeShape =
  | "pill" | "wide" | "dot" | "line" | "flat" | "happy" | "closed"
  | "spiral" | "heart" | "star" | "tired" | "wink" | "cup";

export type BadgeKind = "dots" | "bang" | "question" | "dot";

export interface Badge {
  kind: BadgeKind;
  color: RGB;
}

export type RGB = readonly [number, number, number]; // components 0…1

export type TweenKey = readonly [target: number, durationMs: number, ease: EaseFn];

interface Tween {
  prop: PropKey;
  keys: TweenKey[];
  index: number;
  from: number;
  startMs: number;
  onComplete?: () => void;
}

type PropKey =
  | "yaw" | "pitch" | "roll" | "tilt" | "open" | "sx" | "sy"
  | "oy" | "ox" | "tint" | "morph" | "hands" | "blush" | "es" | "badgeS"
  | "outfitPresence" | "flash";

interface BotStateCfg {
  color: RGB;
  tint: number;
  eye: EyeShape;
  badge: Badge | null;
  bounces: boolean;
  scans: boolean;
  breathes: boolean;
  zz: boolean;
  sweat: boolean;
  look: readonly [number, number] | null;
  tilt: number;
}

interface Particle {
  type: "heart" | "star" | "spark" | "sweat" | "z" | "snow" | "confetti";
  x: number; y: number; vx: number; vy: number;
  age: number; life: number; rot: number; size: number;
  /** Confetti colour. */
  color?: string;
}

// ── Constants (MochiConst / PISTES.mochi) ─────────────────────────────────────

const EYE_W = 0.25;
const EYE_H = 0.27;
const EYE_SP = 0.37;
const EYE_P = -0.12;
const BASE_TOP: RGB = [0.929, 0.929, 0.937]; // #EDEDEF
const BASE_BOTTOM: RGB = [0.769, 0.773, 0.792]; // #C4C5CA
const INK = "rgb(26,20,18)"; // #1A1412
const MINI_INK = "rgb(16,19,26)"; // #10131A

const C = {
  idle: [0.902, 0.914, 0.933] as RGB,
  working: [0.231, 0.62, 1] as RGB,
  thinking: [0.545, 0.361, 0.965] as RGB,
  searching: [0.388, 0.396, 0.949] as RGB,
  approval: [0.961, 0.647, 0.141] as RGB,
  question: [0.133, 0.827, 0.933] as RGB,
  error: [0.957, 0.314, 0.369] as RGB,
  finished: [0.204, 0.831, 0.6] as RGB,
  ratelimit: [0.984, 0.573, 0.235] as RGB,
  sleeping: [0.58, 0.635, 0.722] as RGB,
  dizzy: [0.957, 0.447, 0.714] as RGB,
};

const base = {
  bounces: false, scans: false, breathes: false, zz: false, sweat: false,
  look: null, tilt: 0,
};

export const BOT_STATES: Record<BotStateName, BotStateCfg> = {
  idle: { ...base, color: C.idle, tint: 0, eye: "pill", badge: null },
  working: { ...base, color: C.working, tint: 0.72, eye: "pill", badge: { kind: "dots", color: C.working } },
  thinking: { ...base, color: C.thinking, tint: 0.72, eye: "pill", badge: { kind: "dots", color: C.thinking }, look: [0.55, 0.55] },
  searching: { ...base, color: C.searching, tint: 0.72, eye: "pill", badge: { kind: "dots", color: C.searching }, scans: true },
  approval: { ...base, color: C.approval, tint: 0.78, eye: "wide", badge: { kind: "bang", color: C.approval }, bounces: true },
  question: { ...base, color: C.question, tint: 0.75, eye: "pill", badge: { kind: "question", color: C.question }, tilt: 0.17 },
  error: { ...base, color: C.error, tint: 0.78, eye: "flat", badge: { kind: "dot", color: C.error } },
  finished: { ...base, color: C.finished, tint: 0.35, eye: "happy", badge: { kind: "dot", color: C.finished } },
  ratelimit: { ...base, color: C.ratelimit, tint: 0.72, eye: "tired", badge: { kind: "dot", color: C.ratelimit }, sweat: true },
  sleeping: { ...base, color: C.sleeping, tint: 0.32, eye: "closed", badge: null, breathes: true, zz: true },
  dizzy: { ...base, color: C.dizzy, tint: 0.7, eye: "spiral", badge: null },
};

/** State → sound, as in BotStateCfg.sound. */
export const STATE_SOUND: Partial<Record<BotStateName, string>> = {
  working: "work", thinking: "think", searching: "search", approval: "approval",
  question: "question", error: "error", finished: "finish", ratelimit: "rate",
  sleeping: "sleep", dizzy: "dizzy",
};

/** Where the 3D body is put together each frame (one mascot draws at a time). */
const SPRITE_LAYER: { c?: HTMLCanvasElement } = {};

/** Shared layers for the accessories' finishing pass (one canvas at a time draws). */
const FINISH: { layer?: HTMLCanvasElement; ink?: HTMLCanvasElement } = {};

/** Tweened properties that move the body (reduced motion skips them). */
const MOTION_PROPS: ReadonlySet<PropKey> = new Set<PropKey>(["yaw", "pitch", "roll", "tilt", "sx", "sy", "oy", "ox", "es", "hands"]);

const EMOTE_EYE: Record<BotEmoteName, EyeShape> = {
  love: "heart", surprised: "dot", proud: "star", wink: "wink",
  yawn: "tired", happy: "happy", annoyed: "line",
};

// ── Small helpers ─────────────────────────────────────────────────────────────

const now = () => performance.now() / 1000;

export function hexToRGB(hex: string): RGB {
  const h = hex.replace("#", "");
  const v = parseInt(h, 16);
  return [((v >> 16) & 255) / 255, ((v >> 8) & 255) / 255, (v & 255) / 255];
}

const rgba = (c: RGB, a = 1) =>
  `rgba(${Math.round(c[0] * 255)},${Math.round(c[1] * 255)},${Math.round(c[2] * 255)},${a})`;

const mix3 = (a: RGB, b: RGB, t: number): RGB => [
  lerp(a[0], b[0], t), lerp(a[1], b[1], t), lerp(a[2], b[2], t),
];

/** The colour pushed away from its own grey by `k` (1 = unchanged). */
const saturate = (c: RGB, k: number): RGB => {
  const l = 0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2];
  return [0, 1, 2].map((i) => Math.max(0, Math.min(1, l + (c[i] - l) * k))) as unknown as RGB;
};

/** Body finishes for a custom colour: flat, two-tone gradient, metal, neon glow. */
export type BodyFinish = "solid" | "gradient" | "metallic" | "neon";
export const BODY_FINISHES: readonly BodyFinish[] = ["solid", "gradient", "metallic", "neon"];

/** The same colour turned `deg` degrees around the hue wheel. */
function hueShift(c: RGB, deg: number): RGB {
  const [r, g, b] = c;
  const max = Math.max(r, g, b);
  const min = Math.min(r, g, b);
  const l = (max + min) / 2;
  const d = max - min;
  if (d < 1e-6) return c;
  const s = d / (1 - Math.abs(2 * l - 1));
  let h = max === r ? ((g - b) / d) % 6 : max === g ? (b - r) / d + 2 : (r - g) / d + 4;
  h = (h * 60 + deg + 360) % 360;
  const C = (1 - Math.abs(2 * l - 1)) * s;
  const X = C * (1 - Math.abs(((h / 60) % 2) - 1));
  const m = l - C / 2;
  const [r1, g1, b1] = h < 60 ? [C, X, 0] : h < 120 ? [X, C, 0] : h < 180 ? [0, C, X] : h < 240 ? [0, X, C] : h < 300 ? [X, 0, C] : [C, 0, X];
  return [r1 + m, g1 + m, b1 + m];
}

const WHITE: RGB = [1, 1, 1];
const BLACK: RGB = [0, 0, 0];

/** Paints `body` in `color` with `finish` (body space, centred). */
/**
 * A vinyl-toy finish over a flat colour: key light from the top left, a
 * soft shadow on the far side, light bounced back at the base, a broad gloss
 * and a small sharp glint, and an edge in a darker shade of the colour itself.
 */
export function shadeBody(x: CanvasRenderingContext2D, body: Path2D, color: RGB, R: number, rx: number, ry: number, outline = true) {
  x.save();
  x.clip(body);
  // Light and shade: one radial ramp from the lit corner to the far side. The
  // shade keeps the colour's saturation (a red toy shades to deep red, not grey).
  const deep = saturate(color, 1.35);
  const g = x.createRadialGradient(-rx * 0.38, -ry * 0.58, R * 0.05, -rx * 0.12, -ry * 0.12, R * 1.6);
  g.addColorStop(0, rgba(mix3(color, WHITE, 0.5), 0.75));
  g.addColorStop(0.42, rgba(color, 0));
  g.addColorStop(0.78, rgba(mix3(deep, BLACK, 0.3), 0.38));
  g.addColorStop(1, rgba(mix3(deep, BLACK, 0.5), 0.62));
  x.fillStyle = g;
  x.fillRect(-rx * 1.6, -ry * 1.7, rx * 3.2, ry * 3.4);
  // Contact shade: the base, where it sits, gets less light.
  const ao = x.createRadialGradient(0, ry * 1.2, 0, 0, ry * 1.2, R * 0.95);
  ao.addColorStop(0, rgba(mix3(deep, BLACK, 0.6), 0.3));
  ao.addColorStop(1, rgba(mix3(deep, BLACK, 0.6), 0));
  x.fillStyle = ao;
  x.fillRect(-rx * 1.6, 0, rx * 3.2, ry * 1.7);
  // Rim light: a soft backlight along the lower right edge.
  const rim = x.createLinearGradient(-rx * 0.1, -ry * 0.1, rx * 0.95, ry * 0.95);
  rim.addColorStop(0, "rgba(255,255,255,0)");
  rim.addColorStop(0.55, "rgba(255,255,255,0)");
  rim.addColorStop(1, "rgba(255,255,255,0.4)");
  x.strokeStyle = rim;
  x.globalAlpha *= 0.45;
  x.lineWidth = R * 0.2;
  x.stroke(body);
  x.globalAlpha /= 0.45;
  x.lineWidth = R * 0.08;
  x.stroke(body);
  // Bounce light: the bottom edge catches a little light from below.
  const b = x.createLinearGradient(0, ry * 0.45, 0, ry * 1.05);
  b.addColorStop(0, "rgba(255,255,255,0)");
  b.addColorStop(1, "rgba(255,255,255,0.13)");
  x.fillStyle = b;
  x.fillRect(-rx * 1.6, ry * 0.45, rx * 3.2, ry * 0.8);
  // Broad gloss.
  const hl = x.createRadialGradient(-rx * 0.36, -ry * 0.56, 0, -rx * 0.36, -ry * 0.56, R * 0.4);
  hl.addColorStop(0, "rgba(255,255,255,0.5)");
  hl.addColorStop(1, "rgba(255,255,255,0)");
  x.fillStyle = hl;
  x.fillRect(-rx * 1.6, -ry * 1.7, rx * 3.2, ry * 3.4);
  // Sharp glint.
  x.fillStyle = "rgba(255,255,255,0.78)";
  x.beginPath();
  x.ellipse(-rx * 0.5, -ry * 0.62, R * 0.085, R * 0.048, -0.55, 0, Math.PI * 2);
  x.fill();
  x.restore();
  if (outline) {
    x.save();
    x.strokeStyle = rgba(mix3(color, BLACK, 0.55), 0.5);
    x.lineWidth = Math.max(0.9, R * 0.032);
    x.stroke(body);
    x.restore();
  }
}

export function paintBodyFinish(x: CanvasRenderingContext2D, body: Path2D, color: RGB, finish: BodyFinish, R: number, rx: number, ry: number, soft = false) {
  if (finish === "gradient") {
    const g = x.createLinearGradient(rx * 0.8, -ry * 0.9, -rx * 0.8, ry * 0.9);
    g.addColorStop(0, rgba(mix3(hueShift(color, 40), WHITE, 0.15)));
    g.addColorStop(1, rgba(mix3(hueShift(color, -25), BLACK, 0.12)));
    x.fillStyle = g;
    x.fill(body);
    return;
  }
  if (finish === "metallic") {
    const g = x.createLinearGradient(0, -ry, 0, ry);
    g.addColorStop(0, rgba(mix3(color, WHITE, 0.6)));
    g.addColorStop(0.32, rgba(color));
    g.addColorStop(0.5, rgba(mix3(color, BLACK, 0.38)));
    g.addColorStop(0.6, rgba(mix3(color, WHITE, 0.35)));
    g.addColorStop(1, rgba(mix3(color, BLACK, 0.5)));
    x.fillStyle = g;
    x.fill(body);
    const hl = x.createRadialGradient(rx * 0.3, -ry * 0.5, 0, rx * 0.3, -ry * 0.5, R * 0.55);
    hl.addColorStop(0, "rgba(255,255,255,0.75)");
    hl.addColorStop(1, "rgba(255,255,255,0)");
    x.fillStyle = hl;
    x.fill(body);
    return;
  }
  if (finish === "neon") {
    x.fillStyle = rgba(mix3(color, BLACK, 0.78));
    x.fill(body);
    x.save();
    x.shadowColor = rgba(color, 0.95);
    x.shadowBlur = R * 0.55;
    x.strokeStyle = rgba(color);
    x.lineWidth = R * 0.09;
    x.stroke(body);
    x.restore();
    x.save();
    x.clip(body);
    x.strokeStyle = rgba(mix3(color, WHITE, 0.6), 0.8);
    x.lineWidth = R * 0.03;
    x.stroke(body);
    x.restore();
    return;
  }
  x.fillStyle = rgba(color, 1);
  x.fill(body);
  if (soft) shadeBody(x, body, color, R, rx, ry);
}

function roundRectPath(x: CanvasRenderingContext2D, X: number, Y: number, W: number, H: number, R: number) {
  const r = Math.max(0, Math.min(R, W / 2, H / 2));
  x.beginPath();
  x.moveTo(X + r, Y);
  x.arcTo(X + W, Y, X + W, Y + H, r);
  x.arcTo(X + W, Y + H, X, Y + H, r);
  x.arcTo(X, Y + H, X, Y, r);
  x.arcTo(X, Y, X + W, Y, r);
  x.closePath();
}

function heartPath(x: CanvasRenderingContext2D, s: number) {
  x.beginPath();
  x.moveTo(0, s * 0.38);
  x.bezierCurveTo(-s * 1.05, -s * 0.15, -s * 0.5, -s * 0.95, 0, -s * 0.38);
  x.bezierCurveTo(s * 0.5, -s * 0.95, s * 1.05, -s * 0.15, 0, s * 0.38);
  x.closePath();
}

function starPath(x: CanvasRenderingContext2D, ro: number, ri: number) {
  x.beginPath();
  for (let i = 0; i < 10; i++) {
    const r = i % 2 ? ri : ro;
    const a = -Math.PI / 2 + (i * Math.PI) / 5;
    x.lineTo(Math.cos(a) * r, Math.sin(a) * r);
  }
  x.closePath();
}

const FONT = `system-ui, "Segoe UI Variable Text", "Segoe UI", sans-serif`;

// ── Dance (BotEngine.applyDance, macOS) ──────────────────────────────────────

/** The dance fades in over 0.3 s and out over 0.5 s. */
export function stepDanceLevel(level: number, dancing: boolean, dt: number): number {
  const target = dancing ? 1 : 0;
  if (level < target) return Math.min(target, level + dt / 0.3);
  if (level > target) return Math.max(target, level - dt / 0.5);
  return level;
}

/**
 * The 112-BPM bounce at `seconds`, for a body of radius R and a dance `level`
 * (0…1): a sideways sway, a hop, a tilt, and a squash on landing.
 */
export function danceTransform(seconds: number, level: number, R: number) {
  const beat = (seconds * 112) / 60;
  const hop = Math.abs(Math.sin(Math.PI * beat));
  const land = Math.pow(1 - hop, 6);
  return {
    dx: 0.08 * R * Math.sin(Math.PI * beat) * level,
    dy: -0.2 * R * hop * level,
    rotate: 0.1 * Math.sin(Math.PI * beat) * level,
    sx: 1 + 0.045 * land * level,
    sy: 1 - 0.06 * land * level,
  };
}

// ── Engine ────────────────────────────────────────────────────────────────────

export class BotEngine {
  isMini = false;
  /** Solid body colour for mini bots / integration pills (null = Mochi gradient). */
  bodyColor: RGB | null = null;
  /** How a custom bodyColor is painted (the Jarvis notch's mascot settings). */
  bodyFinish: BodyFinish = "solid";
  /** Which character (species.ts): Mochi, cat, fox, robot, ghost, slime, owl. */
  species: Species = "mochi";
  /** Drawn as 8-bit pixel art. */
  pixel = false;
  private pixelCanvas: HTMLCanvasElement | null = null;

  // Animated state (BotEngine `s`)
  yaw = 0; pitch = 0; roll = 0; tilt = 0; open = 1;
  sx = 1; sy = 1; oy = 0; ox = 0;
  tint = 0; morph = 0; hands = 0; blush = 0; es = 1; badgeS = 0;
  /** A camera flash over the mascot (a screenshot), 0…1. */
  flash = 0;

  // Outfit (the main Mochi only — minis never wear one). `outfit` is what is
  // drawn; it changes only once the previous one has left.
  outfit: Outfit = "none";
  /** 0 = gone, 1 = fully on. */
  outfitPresence = 0;
  private outfitTarget: Outfit = "none";

  // Spring lag of the soft parts (pompoms, hat tips, scarf end), −1…1.
  physDx = 0;
  physDy = 0;
  private physVx = 0;
  private physVy = 0;
  private prevYaw = 0;
  private prevOy = 0;
  private prevRoll = 0;

  // Targets
  tgYaw = 0; tgPitch = 0; tgTilt = 0; tgSy = 1; tgSx = 1; tgEs = 1;

  /** Extra canvas height above the body so hearts can fly out without clipping. */
  particleOverhang = 0;

  /** Dancing to music; `dancingLevel` follows it, 0→1 in 0.3 s, 1→0 in 0.5 s. */
  isDancing = false;
  dancingLevel = 0;
  /** How big the dance is (1 = the full party; the Jarvis notch nods to the beat). */
  danceAmp = 1;

  // ── Set from outside every frame (MascotLife) ──
  /** Extra stretch, −0.2…0.2: the voice it hears, the syllables it speaks. */
  pulse = 0;
  /** Extra head pitch: leaning in to listen (+ looks down/forward). */
  lean = 0;
  /**
   * Reduced motion: no hops, rolls, squashes, breathing or particles — the
   * face still changes and the eyes still blink.
   */
  still = false;

  // Mouth spring (fraction of R)
  slotH = 0; slotHTarget = 0; slotHVel = 0; isChewing = false;

  col: RGB = C.idle;
  colT: RGB = C.idle;

  state: BotStateName = "idle";
  cfg: BotStateCfg = BOT_STATES.idle;

  eyeOverride: EyeShape | null = null;
  eyeOverrideUntil = 0;
  permanentEye: EyeShape | null = null;
  permanentEmote: BotEmoteName | null = null;
  miniNextBehavior = 0;

  badge: Badge | null = null;
  private badgeKey = "none";
  private badgeToken = 0;

  private tweens = new Map<PropKey, Tween>();
  private locks = new Set<PropKey>();
  private particles: Particle[] = [];

  lookX = 0;
  /** Drawing the 3D body this frame (else the drawn one). */
  private spriteOn = false;
  /** The picker's light 3D body: the whole character at rest, smaller sheet. */
  spriteLite = false;
  lookY = 0;

  lastTime = now();
  private t0 = now() - Math.random() * 5;
  private nextBlink = now() + 1.5 + Math.random() * 2;
  waveUntil = 0;
  waveStart = 0;
  private greetToken = 0;
  private lastAmbient = 0;
  private slapTimes: number[] = [];
  private miniLookTarget = { x: 0, y: 0 };
  private miniLookNextTime = 0;

  /** Fired when three slaps land inside 1.7 s (→ dizzy + confused view). */
  onDizzy: (() => void) | null = null;

  // ── Public API ──────────────────────────────────────────────────────────────

  setState(next: BotStateName, force = false) {
    if (this.state === next && !force) return;
    const prev = this.state;
    this.state = next;
    this.cfg = BOT_STATES[next];
    this.colT = this.cfg.color;
    if (!this.locks.has("tint")) this.tint = this.cfg.tint;
    if (!this.locks.has("tilt")) this.tgTilt = this.cfg.tilt;
    this.setBadge(this.cfg.badge);

    switch (next) {
      case "finished":
        this.doRoll(950, 1);
        setTimeout(() => this.emit("spark", 5), 500);
        break;
      case "error":
        this.anim("ox", [
          [0.08, 50, Ease.out], [-0.08, 70, Ease.inOut],
          [0.05, 70, Ease.inOut], [0, 90, Ease.out],
        ]);
        break;
      case "approval":
        this.anim("oy", [[-0.2, 150, Ease.out], [0, 300, Ease.back]]);
        break;
      case "dizzy":
        this.doRoll(1300, 2);
        break;
      case "question":
        this.blink();
        break;
      case "ratelimit":
        this.emit("sweat", 1);
        break;
      default:
        if (prev !== "idle" || next !== "idle") this.blink();
    }
  }

  setBadge(b: Badge | null) {
    const key = b ? `${b.kind}-${b.color.join(",")}` : "none";
    if (key === this.badgeKey) return;
    this.badgeKey = key;
    const tok = ++this.badgeToken;
    this.anim("badgeS", [[0, 90, Ease.inOut]]);
    setTimeout(() => {
      if (tok !== this.badgeToken) return;
      this.badge = b;
      if (b) this.anim("badgeS", [[1, 280, Ease.back]]);
    }, 100);
  }

  blink() {
    if (this.locks.has("open")) return;
    this.anim("open", [[0.06, 70, Ease.inOut], [1, 130, Ease.out]]);
  }

  squash() {
    this.physVy += 0.6;
    this.anim("sy", [[0.78, 70, Ease.out], [1.1, 130, Ease.out], [1, 170, Ease.inOut]]);
    this.anim("sx", [[1.16, 70, Ease.out], [0.95, 130, Ease.out], [1, 170, Ease.inOut]]);
  }

  /** Mailbox swallow — opens the slot, chews, then closes. */
  gulp() {
    this.slotHTarget = 0.42;
    setTimeout(() => {
      this.slotHTarget = 0;
      this.isChewing = true;
      setTimeout(() => { this.isChewing = false; }, 800);
    }, 460);
    this.anim("sy", [[0.78, 80, Ease.out], [1.18, 130, Ease.out], [1, 220, Ease.back]]);
    this.anim("sx", [[1.28, 80, Ease.out], [0.92, 130, Ease.out], [1, 220, Ease.back]]);
    this.blink();
  }

  slap() {
    this.interruptGreet();
    if (this.state === "dizzy") return;
    const t = now();
    this.slapTimes = this.slapTimes.filter((s) => t - s < 1.7);
    this.slapTimes.push(t);
    Sound.play("slap");
    this.squash();
    this.physVy -= 1.2;
    this.physVx += Math.random() < 0.5 ? 0.7 : -0.7;
    if (this.slapTimes.length >= 3) {
      this.slapTimes = [];
      this.onDizzy?.();
    } else {
      this.eyeOverride = "line";
      this.eyeOverrideUntil = t + 0.8;
      setTimeout(() => Sound.play("annoyed"), 60);
    }
  }

  doRoll(durationMs: number, turns: number) {
    this.roll = 0;
    this.anim("roll", [[Math.PI * 2 * turns, durationMs, Ease.inOut]], () => { this.roll = 0; });
  }

  /** Peek wave — the "openjarvis". Timings from BotEngine.greet(). */
  greet() {
    const t = now();
    const tok = ++this.greetToken;
    this.waveStart = t + 0.45;
    this.waveUntil = t + 1.55;
    this.physVx += 0.2;

    this.eyeOverride = "happy";
    this.eyeOverrideUntil = t + 2.0;
    this.anim("oy", [[-0.06, 220, Ease.out], [0.0, 220, Ease.back]]);

    setTimeout(() => {
      if (this.greetToken !== tok) return;
      this.anim("hands", [[1, 280, Ease.out]]);
      this.anim("sy", [[0.95, 100, Ease.out], [1.0, 260, Ease.back]]);
      this.anim("sx", [[1.04, 100, Ease.out], [1.0, 260, Ease.back]]);
      Sound.play("greet");
    }, 250);

    setTimeout(() => { if (this.greetToken === tok) this.blink(); }, 550);
    setTimeout(() => { if (this.greetToken === tok) this.blink(); }, 1500);
    setTimeout(() => {
      if (this.greetToken !== tok) return;
      this.waveUntil = 0;
      this.anim("hands", [[0, 200, Ease.inOut]]);
    }, 1550);
    setTimeout(() => {
      if (this.greetToken !== tok) return;
      this.eyeOverride = "happy";
      this.eyeOverrideUntil = now() + 0.3;
    }, 1750);
  }

  /** A wave with one hand, no sound (a pen drive leaving: "tchau"). */
  wave(seconds = 1.2) {
    const t = now();
    const tok = ++this.greetToken;
    this.waveStart = t + 0.25;
    this.waveUntil = t + 0.25 + seconds;
    this.anim("hands", [[1, 240, Ease.out]]);
    setTimeout(() => {
      if (this.greetToken !== tok) return;
      this.waveUntil = 0;
      this.anim("hands", [[0, 200, Ease.inOut]]);
    }, (0.25 + seconds) * 1000);
  }

  interruptGreet() {
    if (this.hands <= 0.01 && now() >= this.waveUntil) return;
    this.greetToken++;
    this.waveUntil = 0;
    this.waveStart = 0;
    this.anim("hands", [[0, 150, Ease.inOut]]);
  }

  setPermanentEmote(emote: BotEmoteName | null) {
    this.permanentEmote = emote;
    if (emote === "wink") {
      this.miniNextBehavior = now() + 0.8 + Math.random() * 1.7;
      return;
    }
    this.permanentEye = emote ? EMOTE_EYE[emote] : null;
    if (this.permanentEye) {
      this.eyeOverride = this.permanentEye;
      this.eyeOverrideUntil = Number.POSITIVE_INFINITY;
    } else if (this.eyeOverrideUntil === Number.POSITIVE_INFINITY) {
      this.eyeOverride = null;
      this.eyeOverrideUntil = 0;
    }
    this.miniNextBehavior = now() + 0.8 + Math.random() * 1.7;
  }

  triggerEmote(emote: BotEmoteName, duration = 1.8) {
    const t = now();
    this.eyeOverride = EMOTE_EYE[emote];
    this.eyeOverrideUntil = t + duration;

    switch (emote) {
      case "love":
        this.anim("blush", [
          [1, 300, Ease.out], [1, (duration - 0.6) * 1000, Ease.lin], [0, 300, Ease.inOut],
        ]);
        this.emit("heart", 4);
        this.anim("oy", [[-0.1, 160, Ease.out], [0, 300, Ease.back]]);
        break;
      case "surprised":
        this.anim("oy", [[-0.3, 140, Ease.out], [0, 380, Ease.back]]);
        this.anim("es", [[1.25, 120, Ease.out], [1, 500, Ease.inOut]]);
        break;
      case "proud":
        this.emit("star", 5);
        this.anim("tilt", [
          [-0.14, 220, Ease.out], [-0.14, (duration - 0.5) * 1000, Ease.lin], [0, 280, Ease.inOut],
        ]);
        this.anim("blush", [
          [0.7, 250, Ease.out], [0.7, (duration - 0.5) * 1000, Ease.lin], [0, 300, Ease.inOut],
        ]);
        break;
      case "wink":
        this.anim("tilt", [
          [0.12, 160, Ease.out], [0.12, (duration - 0.4) * 1000, Ease.lin], [0, 240, Ease.inOut],
        ]);
        break;
      case "yawn":
        this.anim("sy", [[1.12, 500, Ease.inOut], [1, 500, Ease.inOut]]);
        this.anim("sx", [[0.94, 500, Ease.inOut], [1, 500, Ease.inOut]]);
        setTimeout(() => { this.eyeOverride = "closed"; this.emit("z", 2); }, 700);
        break;
      case "happy":
        this.anim("blush", [[0.6, 200, Ease.out], [0, 600, Ease.inOut]]);
        break;
      case "annoyed":
        this.eyeOverride = "line";
        this.eyeOverrideUntil = t + 0.8;
        setTimeout(() => Sound.play("annoyed"), 60);
        break;
    }
  }

  emit(type: Particle["type"], count: number) {
    if (this.still) return;
    for (let i = 0; i < count; i++) {
      const isZ = type === "z";
      this.particles.push({
        type,
        x: (Math.random() - 0.5) * 0.9 + (isZ ? 0.55 : 0),
        y: -0.7 - Math.random() * 0.2,
        vx: (Math.random() - 0.5) * 0.35 + (isZ ? 0.18 : 0),
        vy: -(0.45 + Math.random() * 0.35),
        age: -i * 0.14,
        life: 1.3 + Math.random() * 0.5,
        rot: Math.random() * Math.PI * 2,
        size: 0.15 + Math.random() * 0.08,
      });
    }
  }

  /**
   * Seasonal bits around Mochi: snow drifting down past him, or a burst of
   * confetti thrown up from his head (the colours given, else a party mix).
   */
  emitSeason(type: "snow" | "confetti", count: number, colors?: readonly string[]) {
    const mix = colors && colors.length ? colors : ["#f472b6", "#60a5fa", "#facc15", "#34d399", "#a78bfa"];
    for (let i = 0; i < count; i++) {
      if (type === "snow") {
        this.particles.push({
          type,
          x: (Math.random() - 0.5) * 1.8,
          y: -1.15 - Math.random() * 0.3,
          vx: (Math.random() - 0.5) * 0.12,
          vy: 0.32 + Math.random() * 0.22,
          age: -i * 0.12,
          life: 2.4 + Math.random() * 0.8,
          rot: Math.random() * Math.PI * 2,
          size: 0.07 + Math.random() * 0.06,
        });
      } else {
        const ang = -Math.PI / 2 + (Math.random() - 0.5) * 1.9;
        const sp = 0.7 + Math.random() * 0.5;
        this.particles.push({
          type,
          x: (Math.random() - 0.5) * 0.3,
          y: -0.75,
          vx: Math.cos(ang) * sp,
          vy: Math.sin(ang) * sp,
          age: -i * 0.03,
          life: 1.1 + Math.random() * 0.5,
          rot: Math.random() * Math.PI * 2,
          size: 0.09 + Math.random() * 0.05,
          color: mix[i % mix.length],
        });
      }
    }
  }

  animateMorph(target: number, durationMs?: number) {
    const dur = durationMs ?? (target > 0.5 ? 550 : 650);
    this.anim("morph", [[target, dur, Ease.inOut]]);
  }

  resetMorph() {
    this.tweens.delete("morph");
    this.locks.delete("morph");
    this.morph = 0;
  }

  /**
   * Dresses Mochi. Animated: the old outfit leaves (180 ms), the new one drops
   * in (350 ms) and Mochi does a little squash — BotEngine.setOutfit on macOS.
   */
  setOutfit(next: Outfit, animated = true) {
    if (next === this.outfitTarget) return;
    this.outfitTarget = next;
    this.tweens.delete("outfitPresence");
    this.locks.delete("outfitPresence");
    const enter = () => {
      this.outfit = next;
      this.anim("outfitPresence", [[1, 350, Ease.inOut]], () => this.squash());
    };
    if (!animated) {
      this.outfit = next;
      this.outfitPresence = next !== "none" ? 1 : 0;
    } else if (next === "none") {
      this.anim("outfitPresence", [[0, 180, Ease.inOut]], () => { this.outfit = "none"; });
    } else if (this.outfit === "none") {
      this.outfitPresence = 0;
      enter();
    } else {
      this.anim("outfitPresence", [[0, 180, Ease.inOut]], enter);
    }
  }

  /** Wearing something visible, or a 3D body: it then turns as one piece when it rolls. */
  private get rigidRoll(): boolean {
    return !this.isMini && ((this.outfit !== "none" && this.outfitPresence > 0.05) || this.spriteOn);
  }

  /** How far the eyes look up or down over a 3D body (its face slides with them). */
  private clampedLook(): number {
    return Math.max(-0.6, Math.min(0.6, this.pitch * spriteLookScale(this.sp)));
  }

  /** The eyes' look up/down: with the 3D body's face, else the head's pitch (and roll). */
  private eyeLook(): number {
    if (this.spriteOn) return this.spriteLite ? 0 : this.clampedLook();
    return this.pitch + (this.rigidRoll ? 0 : this.roll);
  }

  /** True while anything is still moving — lets the island stop its RAF loop. */
  get busy(): boolean {
    return (
      this.tweens.size > 0 ||
      this.particles.length > 0 ||
      this.cfg.bounces || this.cfg.scans || this.cfg.breathes || this.cfg.zz || this.cfg.sweat ||
      this.isMini ||
      (this.spriteOn && !this.spriteLite && !this.still && spriteAnimates(this.sp)) ||
      this.isDancing || this.dancingLevel > 0.001 ||
      Math.abs(this.tgYaw - this.yaw) > 0.002 ||
      Math.abs(this.tgPitch - this.pitch) > 0.002 ||
      Math.abs(this.tgTilt - this.tilt) > 0.002 ||
      Math.abs(this.tgSy - this.sy) > 0.002 ||
      Math.abs(this.tgSx - this.sx) > 0.002 ||
      Math.abs(this.tgEs - this.es) > 0.002 ||
      this.slotH > 0.001 || Math.abs(this.slotHVel) > 0.001 ||
      Math.abs(this.col[0] - this.colT[0]) > 0.003 ||
      Math.abs(this.col[1] - this.colT[1]) > 0.003 ||
      Math.abs(this.col[2] - this.colT[2]) > 0.003 ||
      (this.outfit !== "none" && (Math.abs(this.physVx) > 0.01 || Math.abs(this.physVy) > 0.01))
    );
  }

  // ── Tweens ──────────────────────────────────────────────────────────────────

  anim(prop: PropKey, keys: TweenKey[], onComplete?: () => void) {
    if (this.still && MOTION_PROPS.has(prop)) {
      // Straight to where it ends (usually back at rest): no movement.
      this[prop] = keys[keys.length - 1][0];
      this.tweens.delete(prop);
      this.locks.delete(prop);
      onComplete?.();
      return;
    }
    this.tweens.set(prop, {
      prop, keys, index: 0, from: this[prop], startMs: performance.now(), onComplete,
    });
    this.locks.add(prop);
  }

  // ── Update ──────────────────────────────────────────────────────────────────

  update(dt: number) {
    const n = now();
    const nowMs = performance.now();

    for (const tw of [...this.tweens.values()]) {
      const k = tw.keys[tw.index];
      const p = Math.min(1, Math.max(0, (nowMs - tw.startMs) / k[1]));
      this[tw.prop] = tw.from + (k[0] - tw.from) * k[2](p);
      if (p >= 1) {
        tw.from = k[0];
        tw.index += 1;
        tw.startMs = nowMs;
        if (tw.index >= tw.keys.length) {
          this.tweens.delete(tw.prop);
          this.locks.delete(tw.prop);
          tw.onComplete?.();
        }
      }
    }

    const t = n - this.t0;
    let ty = this.lookX * 0.62;
    let tp = this.lookY * 0.5;

    if (this.cfg.look) {
      ty = ty * 0.35 + this.cfg.look[0] * 0.55;
      tp = tp * 0.3 + this.cfg.look[1] * 0.5;
    }
    if (this.cfg.scans) {
      ty = Math.sin(t * 2.6) * 0.6;
      tp = -0.06;
    }
    if (this.state === "sleeping") { ty = 0; tp = -0.14; }
    if (this.state === "dizzy") { ty = Math.sin(t * 9) * 0.25; }

    // Mini bots never follow the mouse — they wander.
    if (this.isMini && !this.cfg.look && !this.cfg.scans && this.state !== "sleeping" && this.state !== "dizzy") {
      if (n > this.miniLookNextTime) {
        this.miniLookTarget = {
          x: -0.88 + Math.random() * 1.76,
          y: -0.55 + Math.random() * 1.0,
        };
        this.miniLookNextTime = n + 0.5 + Math.random() * 1.5;
      }
      ty = this.miniLookTarget.x * 0.62;
      tp = this.miniLookTarget.y * 0.5;
    }

    this.tgYaw = ty;
    this.tgPitch = tp + this.lean;
    this.tgTilt = this.cfg.tilt;

    if (n > this.waveStart && n < this.waveUntil) {
      const wt = n - this.waveStart;
      this.tgTilt = -0.06 + Math.sin(2 * Math.PI * 1.2 * wt) * 0.07;
    }

    const bounce = this.cfg.bounces && !this.still ? -Math.abs(Math.sin(t * 5.2)) * 0.07 : 0;
    const kGen = 1 - Math.pow(0.0008, dt);
    if (!this.locks.has("oy")) this.oy += (bounce - this.oy) * kGen;

    if (this.still) {
      this.tgSy = 1;
      this.tgSx = 1;
    } else if (this.cfg.breathes) {
      const amp = this.isMini ? 0.07 : 0.035;
      this.tgSy = 1 + Math.sin(t * 1.8) * amp;
      this.tgSx = 1 - Math.sin(t * 1.8) * amp * 0.57;
    } else if (this.isMini) {
      this.tgSy = 1 + Math.sin(t * 2.2) * 0.04;
      this.tgSx = 1 - Math.sin(t * 2.2) * 0.02;
    } else {
      this.tgSy = 1;
      this.tgSx = 1;
    }

    if (!this.still && this.pulse) {
      this.tgSy += this.pulse;
      this.tgSx -= this.pulse * 0.55;
    }

    if (this.isMini && n > this.miniNextBehavior) this.doMiniBehaviorLoop();

    const kLook = 1 - Math.pow(0.0025, dt);
    if (!this.locks.has("yaw")) this.yaw += (this.tgYaw - this.yaw) * kLook;
    if (!this.locks.has("pitch")) this.pitch += (this.tgPitch - this.pitch) * kLook;
    if (!this.locks.has("tilt")) this.tilt += (this.tgTilt - this.tilt) * kGen;
    if (!this.locks.has("sy")) this.sy += (this.tgSy - this.sy) * kGen;
    if (!this.locks.has("sx")) this.sx += (this.tgSx - this.sx) * kGen;
    if (!this.locks.has("es")) this.es += (this.tgEs - this.es) * kGen;

    this.col = mix3(this.col, this.colT, 1 - Math.pow(0.002, dt));

    if (n > this.nextBlink) {
      if (this.state !== "sleeping" && this.state !== "dizzy") {
        this.blink();
        if (Math.random() < 0.22) setTimeout(() => this.blink(), 230);
      }
      this.nextBlink = n + 2.2 + Math.random() * 3.2;
    }

    if (this.eyeOverride && n > this.eyeOverrideUntil) {
      this.eyeOverride = this.permanentEye;
      if (this.permanentEye) this.eyeOverrideUntil = Number.POSITIVE_INFINITY;
    }

    if (n - this.lastAmbient > 1.3) {
      this.lastAmbient = n;
      if (this.cfg.zz) this.emit("z", 1);
      if (!this.isMini && this.cfg.sweat && Math.random() < 0.5) this.emit("sweat", 1);
    }

    for (const p of this.particles) p.age += dt;
    this.particles = this.particles.filter((p) => p.age < p.life);

    // Mouth slot spring — ω₀ = 2π/0.25, ζ = 0.6
    const omega = (2 * Math.PI) / 0.25;
    const zeta = 0.6;
    const acc = omega * omega * (this.slotHTarget - this.slotH) - 2 * zeta * omega * this.slotHVel;
    this.slotHVel += acc * dt;
    this.slotH = Math.max(0, this.slotH + this.slotHVel * dt);

    this.dancingLevel = stepDanceLevel(this.dancingLevel, this.isDancing && !this.still, dt);

    // Soft-part spring: lags behind head turns, hops and rolls (stiffness 60, damping 9).
    if (dt > 0) {
      const yawVel = (this.yaw - this.prevYaw) / dt;
      const oyVel = (this.oy - this.prevOy) / dt;
      // A finished roll snaps from 2π·turns back to 0: that jump is not motion.
      const dRoll = this.roll - this.prevRoll;
      const rollVel = Math.abs(dRoll) > Math.PI ? 0 : dRoll / dt;
      const centrifugal = this.rigidRoll ? rollVel * 0.18 : 0;
      const tDx = Math.max(-1, Math.min(1, -yawVel * 0.35 - this.tilt * 2 + centrifugal));
      const tDy = Math.max(-1, Math.min(1, oyVel * 0.5));
      this.physVx += (60 * (tDx - this.physDx) - 9 * this.physVx) * dt;
      this.physVy += (60 * (tDy - this.physDy) - 9 * this.physVy) * dt;
      this.physDx += this.physVx * dt;
      this.physDy += this.physVy * dt;
    }
    this.prevYaw = this.yaw;
    this.prevOy = this.oy;
    this.prevRoll = this.roll;

    this.lastTime = n;
  }

  private doMiniBehaviorLoop() {
    const n = now();
    switch (this.permanentEmote) {
      case "happy":
        if (this.locks.has("oy")) { this.miniNextBehavior = n + 0.4; return; }
        this.anim("oy", [[-0.3, 120, Ease.out], [0.03, 200, Ease.inOut], [0, 160, Ease.back]]);
        this.anim("sy", [[0.82, 80, Ease.out], [1.18, 130, Ease.out], [0.88, 160, Ease.inOut], [1, 200, Ease.back]]);
        this.anim("sx", [[1.15, 80, Ease.out], [0.88, 130, Ease.out], [1.06, 160, Ease.inOut], [1, 200, Ease.back]]);
        this.miniNextBehavior = n + 2.2 + Math.random() * 1.2;
        break;
      case "annoyed":
        if (this.locks.has("yaw")) { this.miniNextBehavior = n + 0.5; return; }
        this.anim("yaw", [
          [-0.65, 50, Ease.out], [0.65, 90, Ease.inOut], [-0.5, 80, Ease.inOut],
          [0.4, 75, Ease.inOut], [-0.2, 70, Ease.inOut], [0, 140, Ease.out],
        ]);
        this.miniNextBehavior = n + 3.0 + Math.random() * 2.5;
        break;
      case "wink":
        this.eyeOverride = "wink";
        this.eyeOverrideUntil = n + 0.55;
        this.anim("tilt", [[0.13, 100, Ease.out], [0.13, 320, Ease.lin], [0, 200, Ease.inOut]]);
        this.miniNextBehavior = n + 2.2 + Math.random() * 2.0;
        break;
      case "love":
        this.emit("heart", 2);
        this.anim("tilt", [[-0.1, 180, Ease.out], [0.1, 340, Ease.inOut], [0, 220, Ease.inOut]]);
        this.miniNextBehavior = n + 2.6 + Math.random() * 1.5;
        break;
      default:
        this.miniNextBehavior = n + 3.0 + Math.random() * 2.0;
    }
  }

  // ── Dancing ─────────────────────────────────────────────────────────────────

  setDancing(dancing: boolean) {
    if (this.isDancing !== dancing) this.isDancing = dancing;
  }

  /**
   * Applies the dance bounce and sway around the bottom of the body. Call it on
   * a saved context, before draw(), with the same size (BotEngine.applyDance).
   */
  applyDance(x: CanvasRenderingContext2D, W: number, H: number) {
    if (this.dancingLevel <= 0.001) return;
    const R = W * 0.3;
    const px = W / 2 + this.ox * R;
    const py = H / 2 + this.particleOverhang / 2 + this.oy * R + R * 0.06 + R * 0.88;
    const d = danceTransform(now(), this.dancingLevel * this.danceAmp, R);
    x.translate(px + d.dx, py + d.dy);
    x.rotate(d.rotate);
    x.scale(d.sx, d.sy);
    x.translate(-px, -py);
  }

  // ── Draw ────────────────────────────────────────────────────────────────────

  /**
   * Draws hands, body, blush, eyes, mouth, badge and particles into a canvas of
   * `w`×`h` CSS pixels (the caller has already applied the DPR transform).
   */
  draw(x: CanvasRenderingContext2D, W: number, H: number) {
    if (this.pixel && !this.isMini && typeof document !== "undefined") {
      this.drawPixelated(x, W, H);
      return;
    }
    this.drawScene(x, W, H);
  }

  /**
   * Pixel art: the scene drawn small (about 40 pixels across), its edges and
   * colours made hard, then scaled up without smoothing.
   */
  private drawPixelated(x: CanvasRenderingContext2D, W: number, H: number) {
    const cells = 40;
    const k = cells / W;
    const w = Math.max(8, Math.round(W * k));
    const hgt = Math.max(8, Math.round(H * k));
    const c = (this.pixelCanvas ??= document.createElement("canvas"));
    if (c.width !== w || c.height !== hgt) {
      c.width = w;
      c.height = hgt;
    }
    const px = c.getContext("2d", { willReadFrequently: true });
    if (!px) return this.drawScene(x, W, H);
    px.setTransform(1, 0, 0, 1, 0, 0);
    px.clearRect(0, 0, w, hgt);
    px.setTransform(k, 0, 0, k, 0, 0);
    this.drawScene(px, W, H);
    const img = px.getImageData(0, 0, w, hgt);
    pixelate(img.data);
    px.putImageData(img, 0, 0);
    x.save();
    x.imageSmoothingEnabled = false;
    x.drawImage(c, 0, 0, w, hgt, 0, 0, W, H);
    x.restore();
  }

  /** The character this engine draws (minis are always Mochi). */
  private get sp(): Species {
    return this.isMini ? "mochi" : this.species;
  }

  private speciesCtx(R: number, rx: number, ry: number): SpeciesCtx {
    const eyeW = R * EYE_W * this.es * eyeScale(this.sp);
    return {
      R, rx, ry,
      yaw: faceYaw(this.sp, this.yaw),
      pitch: this.pitch,
      t: now() - this.t0,
      color: this.bodyColor ?? BASE_TOP,
      stateColor: this.col,
      busy: this.state !== "idle" && this.state !== "sleeping" && this.state !== "finished",
      eyeW,
      eyeFacing: (sd: number) => Math.cos(sd * EYE_SP + faceYaw(this.sp, this.yaw)),
      eyePos: (sd: number) => {
        const eyeYaw = sd * EYE_SP + faceYaw(this.sp, this.yaw);
        let eyePitch = EYE_P + eyeLift(this.sp) + this.eyeLook();
        eyePitch = (((eyePitch + Math.PI) % (Math.PI * 2)) + Math.PI * 2) % (Math.PI * 2) - Math.PI;
        return {
          x: Math.sin(eyeYaw) * Math.cos(eyePitch) * rx,
          y: -Math.sin(eyePitch) * ry + (this.morph > 0 ? ry * 0.14 * this.morph : 0),
        };
      },
    };
  }

  private drawScene(x: CanvasRenderingContext2D, W: number, H: number) {
    const R = W * 0.3;
    const rx = R * 1.14;
    const ry = R * 0.88;
    const cx = W / 2 + this.ox * R;
    const cy = H / 2 + this.particleOverhang / 2 + this.oy * R + R * 0.06 + floatOffset(this.sp, now() - this.t0) * R;

    // With an outfit on, a roll turns the whole character — hat included — as
    // one piece instead of rolling the eyes over the body (BotCanvasView, macOS).
    x.save();
    if (this.rigidRoll && Math.abs(this.roll) > 0.001) {
      x.translate(cx, cy);
      x.rotate(this.roll);
      x.translate(-cx, -cy);
    }

    this.drawHandsBehind(x, R, rx, ry, cx, cy);

    x.save();
    x.translate(cx, cy);
    if (this.tilt !== 0) x.rotate(this.tilt);
    x.scale(this.sx, this.sy);

    const dressed = !this.isMini && this.outfit !== "none";
    const head = dressed ? makeHead(R, this.yaw, this.pitch, this.physDx, this.physDy) : null;
    const outfitState = {
      presence: this.outfitPresence,
      morph: this.morph,
      faceYaw: faceYaw(this.sp, this.yaw),
      // Glasses sit on the eyes: Mochi's are at EYE_P, a character's may be higher, and they look up and down.
      eyeDy: -(Math.sin(EYE_P + eyeLift(this.sp) + this.eyeLook()) - Math.sin(EYE_P)) * 0.88,
    };
    const sp = this.sp;
    const sctx = sp !== "mochi" ? this.speciesCtx(R, rx, ry) : null;
    // The 3D body (Blender renders) when there is one; else the drawn one.
    const sprite = this.spriteBody();
    if (sctx && !sprite) this.finished(x, R, (c) => drawBehind(c, sp, sctx));
    if (head) this.finished(x, R, (c) => drawOutfitBehind(c, this.outfit, head, outfitState));

    const body = this.bodyPath(rx, ry, R);
    const alpha = sctx ? bodyAlpha(sp, sctx.busy) : 1;
    if (alpha < 1) {
      x.save();
      x.globalAlpha *= alpha;
    }
    if (sprite) {
      const half = (SPRITE_SPAN * R) / 2;
      x.drawImage(sprite, -half, -half, half * 2, half * 2);
    } else {
      this.drawBody(x, body, R, rx, ry);
    }
    if (alpha < 1) x.restore();
    if (sctx && !sprite) drawOverBody(x, body, sp, sctx);

    const blushVal = Math.max(this.blush, this.tint * 0.5) * (1 - this.morph);
    if (blushVal > 0.01) {
      x.save();
      x.clip(body);
      const yOffset = Math.sin(this.yaw) * rx * 0.8;
      x.fillStyle = `rgba(255,120,150,${0.5 * blushVal})`;
      for (const sd of [-1, 1]) {
        x.beginPath();
        x.ellipse(sd * rx * 0.55 + yOffset, ry * 0.2, R * 0.17, R * 0.1, 0, 0, Math.PI * 2);
        x.fill();
      }
      x.restore();
    }

    this.drawEyes(x, body, R, rx, ry, sctx);
    if (this.morph > 0.05) this.drawMouth(x, body, R);
    if (sctx && !sprite) drawFace(x, sp, sctx);

    if (head) this.finished(x, R, (c) => drawOutfitFront(c, this.outfit, head, outfitState), true);

    x.restore();
    x.restore();

    if (this.badge && this.badgeS > 0.01 && this.morph < 0.25) {
      this.drawBadge(x, this.badge, R, cx, cy);
    }
    this.drawParticles(x, R, cx, cy);
    if (this.flash > 0.01 && !this.isMini) {
      // Fades out inside the canvas: no hard square edge around the glow.
      const r = Math.min(R * 2.4, cx, cy, W - cx, H - cy);
      const g = x.createRadialGradient(cx, cy, 0, cx, cy, r);
      g.addColorStop(0, `rgba(255,255,255,${0.9 * this.flash})`);
      g.addColorStop(0.45, `rgba(255,255,255,${0.45 * this.flash})`);
      g.addColorStop(1, "rgba(255,255,255,0)");
      x.fillStyle = g;
      x.fillRect(cx - r, cy - r, r * 2, r * 2);
    }
  }

  /**
   * Draws `paint` (an accessory, ears, a tail) with a finish: volume (light
   * on top, shade at the base), a thin dark edge and, over the body, a small
   * soft shadow. Drawn on a layer the size of the canvas, with the same
   * transform, then put back. Minis and pixel art are drawn as they are.
   */
  private finished(x: CanvasRenderingContext2D, R: number, paint: (c: CanvasRenderingContext2D) => void, castsShadow = false) {
    const W = x.canvas.width;
    const H = x.canvas.height;
    if (this.isMini || this.pixel || W < 60 || typeof document === "undefined") {
      paint(x);
      return;
    }
    const layer = (FINISH.layer ??= document.createElement("canvas"));
    const ink = (FINISH.ink ??= document.createElement("canvas"));
    // Grown to the largest mascot, never shrunk: only the W × H corner is used.
    for (const c of [layer, ink]) {
      if (c.width < W || c.height < H) {
        c.width = Math.max(c.width, W);
        c.height = Math.max(c.height, H);
      }
    }
    const l = layer.getContext("2d");
    const k = ink.getContext("2d");
    if (!l || !k) {
      paint(x);
      return;
    }
    const m = x.getTransform();
    // A clean state each time (the last mascot's styles must not leak in).
    l.reset?.();
    l.setTransform(1, 0, 0, 1, 0, 0);
    l.clearRect(0, 0, W, H);
    l.setTransform(m);
    const real = x;
    const alpha = real.globalAlpha;
    paint(l);
    // Volume: light from above, shade towards the base, only where it painted.
    l.save();
    l.globalCompositeOperation = "source-atop";
    const g = l.createLinearGradient(0, -R * 1.9, 0, R * 1.1);
    g.addColorStop(0, "rgba(255,255,255,0.24)");
    g.addColorStop(0.45, "rgba(255,255,255,0)");
    g.addColorStop(0.7, "rgba(0,0,0,0.06)");
    g.addColorStop(1, "rgba(0,0,0,0.28)");
    l.fillStyle = g;
    l.fillRect(-R * 3, -R * 3, R * 6, R * 6);
    l.restore();
    // The silhouette, for the edge and the shadow.
    k.setTransform(1, 0, 0, 1, 0, 0);
    k.globalCompositeOperation = "source-over";
    k.clearRect(0, 0, W, H);
    k.drawImage(layer, 0, 0, W, H, 0, 0, W, H);
    k.globalCompositeOperation = "source-in";
    k.fillStyle = "rgba(18,14,20,1)";
    k.fillRect(0, 0, W, H);
    k.globalCompositeOperation = "source-over";
    const px = Math.max(1, W / 140);
    real.save();
    real.setTransform(1, 0, 0, 1, 0, 0);
    if (castsShadow) {
      real.globalAlpha = alpha * 0.22;
      real.filter = `blur(${px * 1.2}px)`;
      real.drawImage(ink, 0, 0, W, H, 0, px * 1.3, W, H);
      real.filter = "none";
    }
    real.globalAlpha = alpha * 0.42;
    for (const [dx, dy] of [[-0.7, 0], [0.7, 0], [0, -0.7], [0, 0.7]]) real.drawImage(ink, 0, 0, W, H, dx * px, dy * px, W, H);
    real.globalAlpha = alpha;
    real.drawImage(layer, 0, 0, W, H, 0, 0, W, H);
    real.restore();
  }

  private bodyPath(rx: number, ry: number, R: number): Path2D {
    const n = 72;
    const expN = 2.0 / 2.7;
    const tw = R * 1.0;
    const th = R * 0.94;
    const tr = R * 0.42;
    const p = new Path2D();
    const m = this.morph;
    const sp = this.sp;
    const t = now() - this.t0;
    for (let i = 0; i <= n; i++) {
      const a = (i / n) * Math.PI * 2;
      const ca = Math.cos(a);
      const sa = Math.sin(a);
      let px0: number;
      let py0: number;
      if (sp === "mochi") {
        px0 = rx * (ca >= 0 ? Math.pow(ca, expN) : -Math.pow(-ca, expN));
        py0 = ry * (sa >= 0 ? Math.pow(sa, expN) : -Math.pow(-sa, expN));
      } else if (sp === "robot") {
        const b = rrPoint(ca, sa, rx * ROBOT_BOX.w, ry * ROBOT_BOX.h, R * ROBOT_BOX.r);
        px0 = b.x;
        py0 = b.y;
      } else {
        const o = outlinePoint(sp, ca, sa, rx, ry, R, t);
        px0 = o.x;
        py0 = o.y;
      }
      let px = px0;
      let py = py0;
      if (m >= 0.005) {
        const rr = rrPoint(ca, sa, tw, th, tr);
        px = lerp(px0, rr.x, m);
        py = lerp(py0, rr.y, m);
      }
      if (i === 0) p.moveTo(px, py);
      else p.lineTo(px, py);
    }
    p.closePath();
    return p;
  }

  /**
   * The body as rendered in 3D, at the head's angle (two angles blended), in
   * the body's colour, with the state's glow over it. Null when the drawn body
   * is needed instead: minis, the box it morphs into, the other finishes
   * (gradient, metal, neon), or while the sheet loads.
   */
  private spriteBody(): HTMLCanvasElement | null {
    this.spriteOn = false;
    if (this.isMini || this.morph > 0.02 || this.bodyFinish !== "solid" || typeof document === "undefined") return null;
    const color = this.bodyColor ?? BASE_TOP;
    const L = (SPRITE_LAYER.c ??= document.createElement("canvas"));
    const S = SPRITE_CELL;
    if (L.width !== S) L.width = L.height = S;
    const k = L.getContext("2d");
    if (!k) return null;
    k.globalCompositeOperation = "source-over";
    k.globalAlpha = 1;
    k.clearRect(0, 0, S, S);
    const drawn = drawSprite(k, this.sp, color, {
      yaw: this.yaw,
      look: this.spriteLite ? 0 : this.clampedLook(),
      eyeBase: EYE_P + eyeLift(this.sp),
      t: now() - this.t0,
      busy: this.state !== "idle" && this.state !== "sleeping" && this.state !== "finished",
      still: this.still,
      lite: this.spriteLite,
    });
    if (!drawn) return null;
    this.spriteOn = true;
    const t = this.tint * (1 - this.morph);
    if (t > 0.01) {
      // The state's colour rising from the base, only on the body.
      const u = S / SPRITE_SPAN;
      const g = k.createLinearGradient(0, S / 2 + u * 0.9, 0, S / 2 - u * 0.9);
      // Softer than on the drawn body: it lies over the parts' own colours too.
      g.addColorStop(0, rgba(this.col, 0.42 * t));
      g.addColorStop(1, rgba(this.col, 0));
      k.globalCompositeOperation = "source-atop";
      k.fillStyle = g;
      k.fillRect(0, 0, S, S);
      k.globalCompositeOperation = "source-over";
    }
    return L;
  }

  private drawBody(x: CanvasRenderingContext2D, body: Path2D, R: number, rx: number, ry: number) {
    if (this.bodyColor) {
      // Mini bots: flat solid fill — no gradient, no reflection, no highlight.
      // The notch's Mochi may ask for a finish instead (gradient, metal, neon).
      paintBodyFinish(x, body, this.bodyColor, this.isMini ? "solid" : this.bodyFinish, R, rx, ry, !this.isMini);
      return;
    } else {
      const g = x.createLinearGradient(rx * 0.7, -ry * 0.85, -rx * 0.8, ry * 0.9);
      g.addColorStop(0, rgba(BASE_TOP));
      g.addColorStop(1, rgba(BASE_BOTTOM));
      x.fillStyle = g;
      x.fill(body);
    }
    x.save();

    const effectiveTint = this.tint * (1 - this.morph);
    if (effectiveTint > 0.01) {
      const tg = x.createLinearGradient(0, ry, 0, -ry);
      tg.addColorStop(0, rgba(this.col, 0.72 * effectiveTint));
      tg.addColorStop(1, rgba(this.col, 0));
      x.fillStyle = tg;
      x.fill(body);
    }

    const sh = x.createRadialGradient(0, 0, R * 0.15, 0, 0, R * 1.25);
    sh.addColorStop(0, "rgba(0,0,0,0)");
    sh.addColorStop(0.6, "rgba(0,0,0,0)");
    sh.addColorStop(1, "rgba(0,0,0,0.2)");
    x.fillStyle = sh;
    x.fill(body);

    const hl = x.createRadialGradient(rx * 0.34, -ry * 0.46, 0, rx * 0.34, -ry * 0.46, R * 0.42);
    hl.addColorStop(0, "rgba(255,255,255,0.55)");
    hl.addColorStop(1, "rgba(255,255,255,0)");
    x.fillStyle = hl;
    x.fill(body);
    x.restore();
  }

  private drawEyes(x: CanvasRenderingContext2D, body: Path2D, R: number, rx: number, ry: number, sctx: SpeciesCtx | null = null) {
    let shape: EyeShape = this.eyeOverride ?? this.cfg.eye;
    // Dancing: happy eyes in the calm states.
    if (this.isDancing && this.dancingLevel > 0.15 && !this.isMini && (this.state === "idle" || this.state === "finished")) {
      shape = "happy";
    }
    if (this.morph > 0.5) {
      if (this.isChewing) shape = "happy";
      else if (this.slotHTarget > 0.05 || this.slotH > 0.1) shape = "cup";
    }

    x.save();
    x.clip(body);
    // A neon body is nearly black: its eyes glow in the neon colour instead.
    const neon = !this.isMini && this.bodyColor && this.bodyFinish === "neon";
    const glow = sctx ? eyeGlow(this.sp, sctx) : null;
    const ink = glow ? glow.ink : neon ? rgba(mix3(this.bodyColor as RGB, WHITE, 0.35)) : this.isMini ? MINI_INK : INK;
    x.fillStyle = ink;
    x.strokeStyle = ink;
    if (glow) {
      x.shadowColor = glow.glow;
      x.shadowBlur = R * 0.18;
    }

    this.glossyEyes = !this.isMini && !glow && !neon && !this.pixel && this.morph < 0.3;
    for (const sd of [-1, 1]) {
      const eyeYaw = sd * EYE_SP + faceYaw(this.sp, this.yaw);
      // Rolling with an outfit on, the whole body turns: the eyes must not roll again.
      let eyePitch = EYE_P + eyeLift(this.sp) + this.eyeLook();
      eyePitch = (((eyePitch + Math.PI) % (Math.PI * 2)) + Math.PI * 2) % (Math.PI * 2) - Math.PI;
      const cp = Math.cos(eyePitch);
      if (Math.cos(eyeYaw) * cp <= 0.04) continue;

      const ex = Math.sin(eyeYaw) * cp * rx;
      const ey = -Math.sin(eyePitch) * ry + (this.morph > 0 ? ry * 0.14 * this.morph : 0);
      const fx = lerp(Math.max(0.18, Math.cos(eyeYaw)), 1, this.morph * 0.7);
      const fy = lerp(Math.max(0.18, cp), 1, this.morph * 0.7);
      const eyeMult = this.isMini ? 1.9 : eyeScale(this.sp);
      const ew = R * EYE_W * this.es * eyeMult;
      const eh = R * EYE_H * this.es * eyeMult;

      x.save();
      x.translate(ex, ey);
      x.scale(fx, fy);
      this.drawEyeShape(x, shape, ew, eh, sd, ink);
      x.restore();
    }
    x.restore();
  }

  /** Dark, open eyes on the big mascot get a glint of light (not minis, not glowing eyes). */
  private glossyEyes = false;

  /**
   * Fills the eye path just traced. A glossy eye is a dark lens with depth:
   * light gathering at the bottom (the iris catching the room) and a darker top.
   */
  private fillEye(x: CanvasRenderingContext2D, w: number, h: number) {
    if (!this.glossyEyes) {
      x.fill();
      return;
    }
    const g = x.createRadialGradient(0, h * 0.32, 0, 0, h * 0.2, Math.max(w, h) * 0.62);
    g.addColorStop(0, "rgb(92,74,96)");
    g.addColorStop(0.55, "rgb(44,34,44)");
    g.addColorStop(1, INK);
    x.save();
    x.fillStyle = g;
    x.fill();
    x.restore();
  }

  /** Two glints in an eye of `w` × `h`: a big one up and to the left, a small one below. */
  private catchlights(x: CanvasRenderingContext2D, w: number, h: number) {
    x.save();
    x.shadowBlur = 0;
    x.fillStyle = "rgba(255,255,255,0.92)";
    x.beginPath();
    x.ellipse(-w * 0.16, -h * 0.2, w * 0.17, Math.min(h * 0.14, w * 0.2), 0, 0, Math.PI * 2);
    x.fill();
    x.fillStyle = "rgba(255,255,255,0.55)";
    x.beginPath();
    x.arc(w * 0.13, h * 0.16, w * 0.075, 0, Math.PI * 2);
    x.fill();
    x.restore();
  }

  private drawEyeShape(
    x: CanvasRenderingContext2D, shape: EyeShape,
    w: number, h: number, sd: number, ink: string,
  ) {
    const t = now();
    switch (shape) {
      case "wide":
        this.drawEyeShape(x, "pill", w * 1.16, h * 1.12, sd, ink);
        break;
      case "pill": {
        const hh = Math.max(h * this.open, w * 0.3);
        roundRectPath(x, -w / 2, -hh / 2, w, hh, Math.min(w / 2, hh / 2));
        this.fillEye(x, w, hh);
        if (this.glossyEyes && hh > w * 0.7) this.catchlights(x, w, hh);
        break;
      }
      case "dot":
        x.beginPath();
        x.arc(0, 0, w * 0.45, 0, Math.PI * 2);
        this.fillEye(x, w * 0.9, w * 0.9);
        if (this.glossyEyes) this.catchlights(x, w * 0.9, w * 0.9);
        break;
      case "line":
        x.rotate(-sd * 0.2);
        roundRectPath(x, -w * 0.78, -w * 0.21, w * 1.56, w * 0.42, w * 0.21);
        x.fill();
        break;
      case "flat":
        roundRectPath(x, -w * 0.72, -w * 0.2, w * 1.44, w * 0.4, w * 0.2);
        x.fill();
        break;
      case "happy":
        x.lineWidth = w * 0.5;
        x.lineCap = "round";
        x.beginPath();
        x.arc(0, h * 0.18, w * 0.82, Math.PI * 1.12, Math.PI * 1.88);
        x.stroke();
        break;
      case "closed":
        x.lineWidth = w * 0.36;
        x.lineCap = "round";
        x.beginPath();
        x.arc(0, -h * 0.08, w * 0.78, Math.PI * 0.15, Math.PI * 0.85);
        x.stroke();
        break;
      case "spiral": {
        x.lineWidth = w * 0.22;
        x.lineCap = "round";
        x.beginPath();
        for (let a = 0; a < 4.4 * Math.PI; a += 0.2) {
          const r = w * 0.06 + a * w * 0.058;
          const aa = a + t * 9 * sd;
          const px = Math.cos(aa) * r;
          const py = Math.sin(aa) * r;
          if (a === 0) x.moveTo(px, py);
          else x.lineTo(px, py);
        }
        x.stroke();
        break;
      }
      case "heart":
        x.fillStyle = "#FF4D6D";
        heartPath(x, w * 1.2);
        x.fill();
        x.fillStyle = ink;
        break;
      case "star":
        x.fillStyle = "#F7B32B";
        x.rotate(t * 1.5 * sd);
        starPath(x, w * 1.05, w * 0.46);
        x.fill();
        x.fillStyle = ink;
        break;
      case "tired":
        roundRectPath(x, -w / 2, -h * 0.02, w, h * 0.38, w / 2);
        x.fill();
        roundRectPath(x, -w * 0.62, -h * 0.1, w * 1.24, w * 0.22, w * 0.11);
        x.fill();
        break;
      case "wink":
        if (sd < 0) {
          const hh = Math.max(h * this.open, w * 0.3);
          roundRectPath(x, -w / 2, -hh / 2, w, hh, Math.min(w / 2, hh / 2));
          x.fill();
        } else {
          x.lineWidth = w * 0.5;
          x.lineCap = "round";
          x.beginPath();
          x.arc(0, h * 0.18, w * 0.82, Math.PI * 1.12, Math.PI * 1.88);
          x.stroke();
        }
        break;
      case "cup": {
        // Flat top, rounded bottom corners (U shape) — used while the box is open
        const hh = Math.max(h * this.open, w * 0.3);
        const cr = Math.min(w / 2, hh / 2);
        x.beginPath();
        x.moveTo(-w / 2, -hh / 2);
        x.lineTo(w / 2, -hh / 2);
        x.lineTo(w / 2, hh / 2 - cr);
        x.quadraticCurveTo(w / 2, hh / 2, w / 2 - cr, hh / 2);
        x.lineTo(-w / 2 + cr, hh / 2);
        x.quadraticCurveTo(-w / 2, hh / 2, -w / 2, hh / 2 - cr);
        x.closePath();
        x.fill();
        break;
      }
    }
  }

  /** Mailbox slot: dark pill cut into the box face, with rim and lip highlights. */
  private drawMouth(x: CanvasRenderingContext2D, body: Path2D, R: number) {
    const m = this.morph;
    const hW = R * 1.8 * m;
    const hH = this.slotH * R * m;
    const hX = -hW / 2;
    const boxTop = -R * (0.88 + 0.06 * m);
    const hY = boxTop + R * 0.08 * m;

    x.save();
    x.clip(body);

    x.strokeStyle = `rgba(255,255,255,${0.55 * m})`;
    x.lineWidth = 1;
    x.lineCap = "round";
    x.beginPath();
    x.moveTo(-R * 0.9 * m, boxTop + 1);
    x.lineTo(R * 0.9 * m, boxTop + 1);
    x.stroke();

    if (hH > 0.8) {
      const hR = Math.min(hW / 2, hH / 2);
      const g = x.createLinearGradient(0, hY, 0, hY + hH);
      g.addColorStop(0, "rgb(7,8,10)");
      g.addColorStop(1, "rgb(16,19,26)");
      roundRectPath(x, hX, hY, hW, hH, hR);
      x.fillStyle = g;
      x.fill();
      if (hH > 4) {
        const lipR = Math.min(hR, (hW - 2) / 2);
        x.strokeStyle = `rgba(255,255,255,${0.28 * m})`;
        x.beginPath();
        x.moveTo(hX + lipR, hY + hH - 0.5);
        x.lineTo(hX + hW - lipR, hY + hH - 0.5);
        x.stroke();
      }
    }
    x.restore();
  }

  /** Hands sit behind the body — drawn before it, in world coordinates. */
  private drawHandsBehind(
    x: CanvasRenderingContext2D,
    R: number, rx: number, ry: number, cx: number, cy: number,
  ) {
    if (this.hands <= 0.01 || this.isMini) return;
    if (R <= 14) return; // meaningless at compact/peek sizes

    const n = now();
    const bodyH = 2 * ry;
    const hew = 0.3 * ry * this.hands;
    const heh = 0.26 * ry * this.hands;
    const hwB = rx * this.sx;
    const hhB = ry * this.sy;
    const isWaving = n >= this.waveStart && this.waveStart > 0 && n < this.waveUntil;

    for (const sd of [-1, 1]) {
      let localX: number;
      let localY: number;
      let handRot = 0;

      if (sd > 0 && isWaving) {
        const wt = n - this.waveStart;
        const rise = Math.min(1, wt / 0.18);
        const riseEased = 1 - Math.pow(1 - rise, 3);
        const restX = hwB * 1.08;
        const restY = hhB * 0.7;
        const oscX = Math.cos(13 * wt) * 0.06 * bodyH;
        const oscY = -Math.sin(13 * wt) * 0.14 * bodyH;
        const waveX = hwB * 1.1 + oscX;
        const waveY = -hhB * 0.15 + oscY;
        localX = restX + (waveX - restX) * riseEased;
        localY = restY + (waveY - restY) * riseEased;
        handRot = (-0.5 + Math.sin(13 * wt) * 0.35) * riseEased;
      } else if (sd < 0 && isWaving) {
        const wt = n - this.waveStart;
        localX = -hwB * 1.08;
        localY = hhB * 0.7 + Math.sin(6 * wt) * 0.04 * bodyH;
      } else {
        localX = sd * hwB * 1.08;
        localY = hhB * 0.7;
      }

      const cosT = Math.cos(this.tilt);
      const sinT = Math.sin(this.tilt);
      const worldX = cx + cosT * localX - sinT * localY;
      const worldY = cy + sinT * localX + cosT * localY;

      x.save();
      x.translate(worldX, worldY);
      if (handRot !== 0) x.rotate(handRot);
      const g = x.createLinearGradient(hew * 0.7, -heh * 0.85, -hew * 0.8, heh * 0.9);
      if (this.bodyColor) {
        g.addColorStop(0, rgba(mix3(this.bodyColor, [1, 1, 1], 0.35)));
        g.addColorStop(1, rgba(this.bodyColor));
      } else {
        g.addColorStop(0, rgba(BASE_TOP));
        g.addColorStop(1, rgba(BASE_BOTTOM));
      }
      x.beginPath();
      x.ellipse(0, 0, hew, heh, 0, 0, Math.PI * 2);
      x.fillStyle = g;
      x.fill();
      x.strokeStyle = "rgba(0,0,0,0.08)";
      x.lineWidth = 1;
      x.stroke();
      x.restore();
    }
  }

  private drawBadge(x: CanvasRenderingContext2D, badge: Badge, R: number, cx: number, cy: number) {
    const bs = this.badgeS * (this.isMini ? 1.25 : 1);
    const bx = cx - R * 0.72 * this.sx;
    const by = cy - R * 0.72 * this.sy;
    const t = now();

    x.save();
    x.translate(bx, by);
    x.scale(bs, bs);
    const col = rgba(badge.color);

    if (badge.kind === "dots") {
      if (this.isMini) {
        const phase = (t * 2.4) % 1;
        const dotR = R * 0.22 * (1 + 0.25 * Math.sin(phase * Math.PI * 2));
        x.fillStyle = "#000";
        x.beginPath();
        x.arc(0, 0, R * 0.2, 0, Math.PI * 2);
        x.fill();
        x.fillStyle = col;
        x.beginPath();
        x.arc(0, 0, dotR, 0, Math.PI * 2);
        x.fill();
      } else {
        const pw = R * 0.72;
        const ph = R * 0.36;
        roundRectPath(x, -pw / 2, -ph / 2, pw, ph, ph / 2);
        x.fillStyle = col;
        x.fill();
        for (let i = 0; i < 3; i++) {
          const phase = (((t * 2.4 - i * 0.22) % 1) + 1) % 1;
          const dotR = R * 0.055 * (1 + 0.4 * Math.max(0, Math.sin(phase * Math.PI * 2)));
          x.fillStyle = "#fff";
          x.beginPath();
          x.arc((i - 1) * R * 0.18, 0, dotR, 0, Math.PI * 2);
          x.fill();
        }
      }
    } else if (badge.kind === "bang" || badge.kind === "question") {
      x.fillStyle = "#000";
      x.beginPath();
      x.arc(0, 0, R * 0.3, 0, Math.PI * 2);
      x.fill();
      x.fillStyle = col;
      x.beginPath();
      x.arc(0, 0, R * 0.23, 0, Math.PI * 2);
      x.fill();
      if (!this.isMini) {
        x.fillStyle = "#fff";
        x.font = `900 ${R * 0.32}px ${FONT}`;
        x.textAlign = "center";
        x.textBaseline = "middle";
        x.fillText(badge.kind === "bang" ? "!" : "?", 0, R * 0.02);
      }
    } else {
      x.fillStyle = "#000";
      x.beginPath();
      x.arc(0, 0, R * 0.2, 0, Math.PI * 2);
      x.fill();
      x.fillStyle = col;
      x.beginPath();
      x.arc(0, 0, R * 0.135, 0, Math.PI * 2);
      x.fill();
    }
    x.restore();
  }

  private drawParticles(x: CanvasRenderingContext2D, R: number, cx: number, cy: number) {
    for (const p of this.particles) {
      if (p.age <= 0) continue;
      const k = p.age / p.life;
      const a = k < 0.2 ? k / 0.2 : 1 - (k - 0.2) / 0.8;
      const px = cx + (p.x + p.vx * p.age) * R * 1.3;
      const py = cy + (p.y + p.vy * p.age) * R * 1.3;
      const sz = R * p.size * (1 + k * 0.4);

      x.save();
      x.translate(px, py);
      x.globalAlpha = Math.min(1, Math.max(0, a));
      switch (p.type) {
        case "heart":
          x.rotate(Math.sin(p.age * 6) * 0.3);
          x.fillStyle = "#FF4D6D";
          heartPath(x, sz);
          x.fill();
          break;
        case "star":
          x.rotate(p.rot + p.age * 2);
          x.fillStyle = "#F7B32B";
          starPath(x, sz, sz * 0.45);
          x.fill();
          break;
        case "spark":
          x.rotate(p.rot);
          x.fillStyle = "#fff";
          starPath(x, sz * 0.8, sz * 0.18);
          x.fill();
          break;
        case "sweat":
          x.fillStyle = "#7CC7FF";
          x.beginPath();
          x.moveTo(0, -sz);
          x.quadraticCurveTo(sz * 0.8, sz * 0.2, 0, sz * 0.6);
          x.quadraticCurveTo(-sz * 0.8, sz * 0.2, 0, -sz);
          x.fill();
          break;
        case "snow":
          x.fillStyle = "#ffffff";
          x.shadowColor = "rgba(255,255,255,0.8)";
          x.shadowBlur = sz;
          x.beginPath();
          x.arc(Math.sin(p.age * 2 + p.rot) * sz, 0, sz * 0.55, 0, Math.PI * 2);
          x.fill();
          break;
        case "confetti":
          x.rotate(p.rot + p.age * 5);
          x.scale(1, Math.cos(p.age * 9 + p.rot));
          x.fillStyle = p.color ?? "#facc15";
          x.fillRect(-sz * 0.6, -sz * 0.35, sz * 1.2, sz * 0.7);
          break;
        case "z":
          x.fillStyle = "rgb(209,219,235)";
          x.font = `700 ${sz * 1.9}px ${FONT}`;
          x.textAlign = "center";
          x.textBaseline = "middle";
          x.fillText("z", 0, 0);
          break;
      }
      x.restore();
    }
  }
}

/** Ray → rounded-rect boundary intersection, for the mailbox morph. */
function rrPoint(ca: number, sa: number, W: number, H: number, cr: number): { x: number; y: number } {
  const eps = 1e-6;
  const kx = ca >= 0 ? 1 : -1;
  const ky = sa >= 0 ? 1 : -1;
  const cx = kx * (W - cr);
  const cy = ky * (H - cr);

  const dot = ca * cx + sa * cy;
  const disc = dot * dot - (cx * cx + cy * cy - cr * cr);
  if (disc >= 0) {
    const t = dot + Math.sqrt(disc);
    if (t > eps) {
      const px = ca * t;
      const py = sa * t;
      if (Math.abs(px) >= W - cr - eps && Math.abs(py) >= H - cr - eps) return { x: px, y: py };
    }
  }
  if (Math.abs(sa) > eps) {
    const t = (ky * H) / sa;
    if (t > eps) {
      const px = ca * t;
      if (Math.abs(px) <= W - cr + eps) return { x: px, y: ky * H };
    }
  }
  if (Math.abs(ca) > eps) {
    const t = (kx * W) / ca;
    if (t > eps) {
      const py = sa * t;
      if (Math.abs(py) <= H - cr + eps) return { x: kx * W, y: py };
    }
  }
  return { x: kx * W, y: ky * H };
}
