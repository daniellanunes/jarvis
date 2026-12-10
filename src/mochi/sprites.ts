// The characters' bodies, modelled and lit in Blender (tools/mascots3d) and
// rendered at 17 head angles. Each layer has three rows per angle:
//   tint   the layer in white, light only  → multiplied by the user's colour
//   gloss  its highlights only             → added on top
//   detail the bits with their own colours (muzzle, horns…), over it
// The live sheet holds the body, the face at a few looks (it slides with the
// eyes between them) and each moving part (tails wag, wings flap, ears sway),
// drawn turned around its pivot. Lights blink and the slime's bubbles rise
// live. The picker's light sheet has the whole character at rest, smaller.
// The eyes are not in the sheets: the engine draws them live over the body.

import { faceYaw, type Species } from "./species";

type RGB = readonly [number, number, number];
type Pt = readonly [number, number];

/** A block of the sheet: where it starts (y), and where its crop sits in the cell. */
interface Box {
  y: number;
  x0: number;
  y0: number;
  w: number;
  h: number;
}

interface Meta {
  angles: number;
  cell: number;
  body: Box;
  face: Box | null;
  looks: number[];
  groups: { anim: string; pivot: Pt[]; box: Box }[];
  blink: { color: string; r: number; pts: Pt[] }[];
  smallAngles: number;
}

// Vite turns these into the sheets' URLs and the layout; under Node (the tests) there are none.
let URLS: Record<string, string> = {};
let META: Record<string, Meta> = {};
let ACC: Record<string, { angles: number; cell: number; box: Box }> = {};
try {
  URLS = import.meta.glob("./sprites/*.webp", { eager: true, query: "?url", import: "default" }) as Record<string, string>;
  const m = import.meta.glob("./sprites/meta.json", { eager: true, import: "default" }) as Record<string, Record<string, Meta>>;
  META = Object.values(m)[0] ?? {};
  const a = import.meta.glob("./sprites/accessories.json", { eager: true, import: "default" }) as Record<string, typeof ACC>;
  ACC = Object.values(a)[0] ?? {};
} catch {
  URLS = {};
  META = {};
  ACC = {};
}

/** Cell size the character is drawn at, and the span a cell covers (× R). */
export const SPRITE_CELL = 256;
const SMALL_CELL = 128;
const YAW_MIN = -1;
const YAW_MAX = 1;
export const SPRITE_SPAN = 4.4;
/** The body's half width and height (× R), as the engine's eyes use them. */
const RX = 1.14;
const RY = 0.88;

/**
 * How far the eyes (and the face with them) follow the mouse up and down on a
 * 3D body: less where they sit on something that does not move (the frog's
 * domes, the mushroom's cap, the robot's screen).
 */
const LOOK_SCALE: Partial<Record<Species, number>> = { frog: 0.4, mushroom: 0.4, robot: 0.5 };
export function spriteLookScale(sp: Species): number {
  return LOOK_SCALE[sp] ?? 1;
}

const sheets = new Map<string, HTMLImageElement | null>();

/** A sheet once it has loaded (null while loading or without one). */
function sheet(file: string): HTMLImageElement | null {
  if (!sheets.has(file)) {
    const url = URLS[`./sprites/${file}.webp`];
    if (!url || typeof Image === "undefined") {
      sheets.set(file, null);
      return null;
    }
    const img = new Image();
    img.decoding = "async";
    img.src = url;
    sheets.set(file, img);
  }
  const img = sheets.get(file);
  return img && img.complete && img.naturalWidth > 0 ? img : null;
}

/** Whether the character has parts that move or lights that blink (needs frames even at rest). */
export function spriteAnimates(sp: Species): boolean {
  const m = META[sp];
  return sp === "slime" || Boolean(m && (m.groups.length || m.blink.length));
}

export function hasSprite(sp: Species): boolean {
  return Boolean(URLS[`./sprites/${sp}.webp`]);
}

// Composed layers, by sheet, layer, colour and angle (a few hundred at most).
const layers = new Map<string, HTMLCanvasElement>();
const MAX_LAYERS = 420;

/** One layer (the tint, gloss and detail rows of block `box`) at angle `i`, in `color`. */
function layer(file: string, img: HTMLImageElement, box: Box, color: RGB, i: number): HTMLCanvasElement | null {
  const key = `${file}|${box.y}|${color.map((v) => Math.round(v * 255)).join(",")}|${i}`;
  let c = layers.get(key);
  if (c) {
    // Most recently used goes last.
    layers.delete(key);
    layers.set(key, c);
    return c;
  }
  c = document.createElement("canvas");
  const { w, h } = box;
  c.width = w;
  c.height = h;
  const x = c.getContext("2d");
  if (!x) return null;
  const S = Math.max(w, h);
  const cell = (r: number) => [i * w, box.y + r * h, w, h, 0, 0, w, h] as const;
  // Colour × light, alpha from the layer.
  x.drawImage(img, ...cell(0));
  x.globalCompositeOperation = "multiply";
  x.fillStyle = `rgb(${Math.round(color[0] * 255)},${Math.round(color[1] * 255)},${Math.round(color[2] * 255)})`;
  x.fillRect(0, 0, S, S);
  // Highlights (softer on dark colours, where they read as wet plastic), then
  // back to the layer's own outline.
  const lum = 0.3 * color[0] + 0.55 * color[1] + 0.15 * color[2];
  x.globalCompositeOperation = "lighter";
  x.globalAlpha = 0.45 + 0.4 * lum;
  x.drawImage(img, ...cell(1));
  x.globalAlpha = 1;
  x.globalCompositeOperation = "destination-in";
  x.drawImage(img, ...cell(0));
  // The bits in their own colours.
  x.globalCompositeOperation = "source-over";
  x.drawImage(img, ...cell(2));
  layers.set(key, c);
  if (layers.size > MAX_LAYERS) layers.delete(layers.keys().next().value as string);
  return c;
}

/** The two of `n` angles (−1…1) around `yaw` and how far between them (0 = the first). */
export function spriteAngles(yaw: number, n: number): { a: number; b: number; w: number } {
  const f = ((Math.max(YAW_MIN, Math.min(YAW_MAX, yaw)) - YAW_MIN) / (YAW_MAX - YAW_MIN)) * (n - 1);
  const a = Math.max(0, Math.min(n - 1, Math.floor(f)));
  const b = Math.min(n - 1, a + 1);
  return { a, b, w: Math.max(0, Math.min(1, f - a)) };
}

function angleYaw(i: number, n: number): number {
  return YAW_MIN + (i / (n - 1)) * (YAW_MAX - YAW_MIN);
}

export interface SpritePose {
  /** The head's turn (the engine's yaw). */
  yaw: number;
  /** Up (+) or down (−), as the eyes look (already scaled by spriteLookScale). */
  look: number;
  /** The eyes' own height on the body (EYE_P + the character's lift). */
  eyeBase: number;
  /** Seconds, for the parts' motion. */
  t: number;
  /** Busy (listening, thinking…): the parts move livelier. */
  busy: boolean;
  /** Reduced motion: the parts stay still. */
  still: boolean;
  /** The picker's light version: the character at rest, nothing moves. */
  lite: boolean;
}

/** How a moving part is turned now: rotation, horizontal skew, vertical stretch. */
function motion(anim: string, t: number, busy: boolean): [number, number, number] {
  const up = (f: number) => 0.5 + 0.5 * Math.sin(t * f);
  switch (anim) {
    case "wag":
      return [Math.sin(t * (busy ? 6.5 : 2.8)) * (busy ? 0.16 : 0.1), 0, 1];
    case "flapL":
    case "flapR":
      return [(anim === "flapL" ? 1 : -1) * up(busy ? 7 : 2.4) * (busy ? 0.2 : 0.1), 0, 1];
    case "buzzL":
    case "buzzR":
      return [(anim === "buzzL" ? 1 : -1) * up(busy ? 16 : 9) * 0.16, 0, 1];
    case "earL":
      return [Math.sin(t * 1.7) * 0.07 - 0.02, 0, 1];
    case "earR":
      return [Math.sin(t * 1.7 + 0.9) * 0.07 + 0.02, 0, 1];
    case "wave":
      return [0, Math.sin(t * 2.2) * (busy ? 0.12 : 0.07), 1 + Math.sin(t * 3.1) * 0.03];
    default:
      return [0, 0, 1];
  }
}

const scratch: HTMLCanvasElement[] = [];

function scratchCtx(n: number, S: number): CanvasRenderingContext2D | null {
  const c = (scratch[n] ??= document.createElement("canvas"));
  if (c.width !== S) c.width = c.height = S;
  const x = c.getContext("2d");
  x?.clearRect(0, 0, S, S);
  return x;
}


/** Everything of the character at angle `i`, into `k` (a SPRITE_CELL square). */
function drawAngle(k: CanvasRenderingContext2D, sp: Species, color: RGB, i: number, p: SpritePose): boolean {
  const S = SPRITE_CELL;
  const meta = META[sp];
  if (!meta) return false;
  if (p.lite) {
    const img = sheet(`${sp}_s`);
    const c = img && layer(`${sp}_s`, img, { y: 0, x0: 0, y0: 0, w: SMALL_CELL, h: SMALL_CELL }, color, i);
    if (!c) return false;
    k.drawImage(c, 0, 0, S, S);
    return true;
  }
  const img = sheet(sp);
  // Cell units → this square (the sheets may be rendered at another size).
  const q = S / meta.cell;
  const put = (c: CanvasImageSource, box: Box) => k.drawImage(c, box.x0 * q, box.y0 * q, box.w * q, box.h * q);
  const body = img && layer(sp, img, meta.body, color, i);
  if (!img || !body) return false;
  if (sp === "ghost") {
    // A soft glow around it, so it reads as a ghost and not a grey stone.
    k.save();
    k.shadowColor = "rgba(235,240,255,0.55)";
    k.shadowBlur = S * 0.05;
    put(body, meta.body);
    k.restore();
  } else {
    put(body, meta.body);
  }

  // The face between the two looks around the eyes', both slid to where the
  // eyes are and blended, so it follows them smoothly (looks are 0.1 apart:
  // close enough that the two copies line up).
  const F = meta.face;
  if (F && meta.looks.length) {
    const L = meta.looks;
    const look = Math.max(L[0], Math.min(L[L.length - 1], p.look));
    let la = 0;
    while (la < L.length - 2 && look > L[la + 1]) la++;
    const lb = Math.min(L.length - 1, la + 1);
    const wl = lb === la ? 0 : Math.max(0, Math.min(1, (look - L[la]) / (L[lb] - L[la])));
    const u = S / SPRITE_SPAN;
    // Slid as a point between the eyes and the mouth moves: up/down from each
    // look rendered, sideways from the angle rendered to the head's own.
    const el = p.eyeBase - 0.3;
    const at = (v: number) => -Math.sin(el + v) * RY * u;
    const side = (y: number) => Math.sin(faceYaw(sp, y)) * Math.cos(el + look) * RX * u;
    const yaw = Math.max(YAW_MIN, Math.min(YAW_MAX, p.yaw));
    const dx = side(yaw) - side(angleYaw(i, meta.angles));
    const f = scratchCtx(2, S);
    if (f) {
      const face = (li: number) =>
        f.drawImage(img, i * F.w, F.y + li * F.h, F.w, F.h, F.x0 * q + dx, F.y0 * q + at(look) - at(L[li]), F.w * q, F.h * q);
      f.globalAlpha = 1 - wl;
      face(la);
      if (wl > 0.01) {
        f.globalCompositeOperation = "lighter";
        f.globalAlpha = wl;
        face(lb);
        f.globalCompositeOperation = "source-over";
      }
      f.globalAlpha = 1;
      k.drawImage(scratch[2], 0, 0);
    }
  }

  // The moving parts, each turned around its pivot.
  for (const g of meta.groups) {
    const c = layer(sp, img, g.box, color, i);
    if (!c) continue;
    const [rot, skew, sy] = p.still ? [0, 0, 1] : motion(g.anim, p.t, p.busy);
    const px = g.pivot[i][0] * S;
    const py = g.pivot[i][1] * S;
    k.save();
    k.translate(px, py);
    k.rotate(rot);
    k.transform(1, 0, skew, sy, 0, 0);
    k.translate(-px, -py);
    put(c, g.box);
    k.restore();
  }

  // Lights that blink (the robot's antenna, the alien's orbs).
  meta.blink.forEach((b, n) => {
    const on = p.still ? 0.6 : Math.pow(0.5 + 0.5 * Math.sin(p.t * (p.busy ? 7 : 3.2) + n * 2.1), 2);
    if (on < 0.03) return;
    const [bx, by] = [b.pts[i][0] * S, b.pts[i][1] * S];
    const r = b.r * (S / SPRITE_SPAN);
    const g = k.createRadialGradient(bx, by, 0, bx, by, r);
    g.addColorStop(0, hexA(b.color, 0.95 * on));
    g.addColorStop(0.35, hexA(b.color, 0.45 * on));
    g.addColorStop(1, hexA(b.color, 0));
    k.globalCompositeOperation = "lighter";
    k.fillStyle = g;
    k.fillRect(bx - r, by - r, r * 2, r * 2);
    k.globalCompositeOperation = "source-over";
  });

  if (sp === "slime") jelly(k, p, S);
  return true;
}

/** The slime as jelly: light through its lower half, bubbles rising inside it. */
function jelly(k: CanvasRenderingContext2D, p: SpritePose, S: number) {
  const u = S / SPRITE_SPAN;
  const cx = S / 2 + Math.sin(p.yaw * 0.85) * 0.25 * u;
  const cy = S / 2;
  k.save();
  k.globalCompositeOperation = "source-atop";
  const glow = k.createRadialGradient(cx, cy + 0.35 * u, 0, cx, cy + 0.35 * u, 0.9 * u);
  glow.addColorStop(0, "rgba(255,255,255,0.28)");
  glow.addColorStop(1, "rgba(255,255,255,0)");
  k.fillStyle = glow;
  k.fillRect(0, 0, S, S);
  for (let n = 0; n < (p.still ? 0 : 4); n++) {
    const period = 3.4 + n * 0.7;
    const f = ((p.t + n * 1.3) % period) / period;
    const x = cx + (-0.45 + n * 0.3) * u + Math.sin(p.t * 1.6 + n) * 0.05 * u;
    const y = cy + (0.55 - f * 1.1) * u;
    const r = (0.035 + (n % 2) * 0.02) * u;
    const a = Math.sin(f * Math.PI) * 0.55;
    k.fillStyle = `rgba(255,255,255,${a * 0.45})`;
    k.beginPath();
    k.arc(x, y, r, 0, Math.PI * 2);
    k.fill();
    k.fillStyle = `rgba(255,255,255,${a})`;
    k.beginPath();
    k.arc(x - r * 0.35, y - r * 0.35, r * 0.32, 0, Math.PI * 2);
    k.fill();
  }
  k.restore();
}

function hexA(hex: string, a: number): string {
  const h = hex.replace("#", "");
  return `rgba(${parseInt(h.slice(0, 2), 16)},${parseInt(h.slice(2, 4), 16)},${parseInt(h.slice(4, 6), 16)},${a})`;
}

/**
 * The character at its pose into `k` (a SPRITE_CELL square, cleared): the two
 * angles around the head's turn, blended. False until its sheet has loaded.
 */
export function drawSprite(k: CanvasRenderingContext2D, sp: Species, color: RGB, p: SpritePose): boolean {
  if (typeof document === "undefined") return false;
  const S = SPRITE_CELL;
  const meta = META[sp];
  if (!meta) return false;
  const { a, b, w } = spriteAngles(p.yaw, p.lite ? meta.smallAngles : meta.angles);
  const sa = scratchCtx(0, S);
  if (!sa || !drawAngle(sa, sp, color, a, p)) return false;
  const sb = w > 0.01 ? scratchCtx(1, S) : null;
  if (!sb || !drawAngle(sb, sp, color, b, p)) {
    k.drawImage(scratch[0], 0, 0);
    return true;
  }
  // A true crossfade (the two weights add up, also at the edges): drawing one
  // over the other made the outline jump each time an angle took over.
  k.globalAlpha = 1 - w;
  k.drawImage(scratch[0], 0, 0);
  k.globalCompositeOperation = "lighter";
  k.globalAlpha = w;
  k.drawImage(scratch[1], 0, 0);
  k.globalCompositeOperation = "source-over";
  k.globalAlpha = 1;
  return true;
}

// ── Accessories ───────────────────────────────────────────────────────────────
// Hats, glasses… modelled in Blender on Mochi's head (the head every character
// wears them on) and rendered in their own colours at the same angles and
// span as the bodies: drawn over the body, the two angles around the turn blended.

export function hasAccessory(id: string): boolean {
  return Boolean(ACC[id]);
}

/** Starts loading accessory `id`'s sheet; true once it has loaded. */
export function preloadAccessory(id: string): boolean {
  return Boolean(ACC[id]) && sheet(`acc-${id}`) != null;
}

/**
 * Accessory `id` turned to `yaw` into `k` (a `size` square standing for a
 * cell), moved down by `dy` (× R, for glasses that follow the eyes). False
 * until its sheet loads.
 */
export function drawAccessory(k: CanvasRenderingContext2D, id: string, yaw: number, dy = 0, size = SPRITE_CELL): boolean {
  if (typeof document === "undefined") return false;
  const m = ACC[id];
  if (!m) return false;
  const img = sheet(`acc-${id}`);
  if (!img) return false;
  const sc = size / m.cell;
  const { a, b, w } = spriteAngles(yaw, m.angles);
  const { x0, y0, w: bw, h: bh } = m.box;
  const off = (dy * m.cell) / SPRITE_SPAN;
  const one = (i: number) => k.drawImage(img, i * bw, 0, bw, bh, x0 * sc, (y0 + off) * sc, bw * sc, bh * sc);
  const g = k.globalAlpha;
  k.globalAlpha = g * (w > 0.01 ? 1 - w : 1);
  one(a);
  if (w > 0.01) {
    k.globalCompositeOperation = "lighter";
    k.globalAlpha = g * w;
    one(b);
    k.globalCompositeOperation = "source-over";
  }
  k.globalAlpha = g;
  return true;
}
