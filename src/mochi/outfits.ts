// Mochi's outfits. The hats, glasses and the rest are modelled in Blender
// (tools/mascots3d, build.py --acc) on Mochi's head, the head every character
// wears them on, and drawn from their sheets (sprites.ts); only the halo is
// still drawn in code here, a glowing ring over the head.
//
// Coordinates are BotEngine's body space: origin at the body centre, y down,
// R = W × 0.3, rx = 1.14 R, ry = 0.88 R. The head is a superellipsoid whose
// horizontal radius at height y (y up, −1…1) is (1 − |y|^2.7)^(1/2.7), so its
// silhouette matches Mochi's body at yaw = pitch = 0.

import { Ease } from "../core/anim";
import type { Outfit, OutfitSelection } from "./wardrobe";
import { SCRIPT_FONTS } from "../core/fonts";
import { SPRITE_CELL, SPRITE_SPAN, drawAccessory, hasAccessory, preloadAccessory } from "./sprites";

const EXP = 2.7;
const VIEW_TILT = -0.3;
const ACC_PITCH = 0.4;
const EYE_W = 0.25;
const EYE_H = 0.27;
const EYE_SP = 0.37;
const EYE_P = -0.12;

type Ctx = CanvasRenderingContext2D;
type Vec3 = readonly [number, number, number];
interface P3 { x: number; y: number; z: number }
interface Pt { x: number; y: number }

/** Head geometry + the spring lag of the soft parts (−1…1, in head units). */
export interface Head {
  R: number;
  rx: number;
  ry: number;
  yaw: number;
  pitch: number;
  physDx: number;
  physDy: number;
}

export function makeHead(R: number, yaw = 0, pitch = 0, physDx = 0, physDy = 0): Head {
  return { R, rx: R * 1.14, ry: R * 0.88, yaw, pitch, physDx, physDy };
}

// ── 3D helpers ────────────────────────────────────────────────────────────────

/** Head-local point (x right, y up, z toward the viewer) → body space, with depth. */
function proj(H: Head, p: Vec3): P3 {
  const [x, y, z] = p;
  const cy = Math.cos(H.yaw);
  const sy = Math.sin(H.yaw);
  const x1 = x * cy + z * sy;
  const z1 = -x * sy + z * cy;
  const pitch = VIEW_TILT + H.pitch * ACC_PITCH;
  const cp = Math.cos(pitch);
  const sp = Math.sin(pitch);
  const y2 = y * cp + z1 * sp;
  const z2 = -y * sp + z1 * cp;
  return { x: x1 * H.rx, y: -y2 * H.ry, z: z2 };
}


/** Mochi's body outline, same superellipse as the engine. */
export function bodyOutline(rx: number, ry: number): Path2D {
  const p = new Path2D();
  const n = 96;
  const e = 2 / EXP;
  for (let i = 0; i <= n; i++) {
    const a = (i / n) * Math.PI * 2;
    const ca = Math.cos(a);
    const sa = Math.sin(a);
    const x = rx * Math.sign(ca) * Math.pow(Math.abs(ca), e);
    const y = ry * Math.sign(sa) * Math.pow(Math.abs(sa), e);
    if (i === 0) p.moveTo(x, y);
    else p.lineTo(x, y);
  }
  p.closePath();
  return p;
}

function lin(ctx: Ctx, x0: number, y0: number, x1: number, y1: number, stops: [number, string][]) {
  const g = ctx.createLinearGradient(x0, y0, x1, y1);
  for (const [o, c] of stops) g.addColorStop(o, c);
  return g;
}

function rad(ctx: Ctx, x: number, y: number, r0: number, r1: number, stops: [number, string][]) {
  const g = ctx.createRadialGradient(x, y, r0, x, y, Math.max(0.001, r1));
  for (const [o, c] of stops) g.addColorStop(o, c);
  return g;
}

function roundRect(ctx: Ctx, x: number, y: number, w: number, h: number, r: number) {
  const rr = Math.max(0, Math.min(r, w / 2, h / 2));
  ctx.beginPath();
  ctx.moveTo(x + rr, y);
  ctx.arcTo(x + w, y, x + w, y + h, rr);
  ctx.arcTo(x + w, y + h, x, y + h, rr);
  ctx.arcTo(x, y + h, x, y, rr);
  ctx.arcTo(x, y, x + w, y, rr);
  ctx.closePath();
}


// ── Eyes ──────────────────────────────────────────────────────────────────────

export interface EyeFrame {
  sd: number;
  x: number;
  y: number;
  fx: number;
  fy: number;
  visible: boolean;
  w: number;
  h: number;
}

/** Where the engine draws the eyes — the glasses sit on these. */
export function eyeFrames(H: Head): EyeFrame[] {
  return [-1, 1].map((sd) => {
    const eyeYaw = sd * EYE_SP + H.yaw;
    const eyePitch = EYE_P + H.pitch;
    const cp = Math.cos(eyePitch);
    return {
      sd,
      visible: Math.cos(eyeYaw) * cp > 0.04,
      x: Math.sin(eyeYaw) * cp * H.rx,
      y: -Math.sin(eyePitch) * H.ry,
      fx: Math.max(0.18, Math.cos(eyeYaw)),
      fy: Math.max(0.18, cp),
      w: H.R * EYE_W,
      h: H.R * EYE_H,
    };
  });
}


// ── Halo ──────────────────────────────────────────────────────────────────────

/** A horizontal circle of radius r at height y (not on the head surface). */
function circleRing(H: Head, y: number, r: number, n = 96, lift?: (a: number) => number): P3[] {
  const pts: P3[] = [];
  for (let i = 0; i < n; i++) {
    const a = -Math.PI + (i / n) * 2 * Math.PI;
    pts.push(proj(H, [r * Math.sin(a), y + (lift ? lift(a) : 0), r * Math.cos(a)]));
  }
  return pts;
}

function closedPath(pts: Pt[]): Path2D {
  const p = new Path2D();
  pts.forEach((q, i) => (i ? p.lineTo(q.x, q.y) : p.moveTo(q.x, q.y)));
  p.closePath();
  return p;
}

function halo(ctx: Ctx, H: Head) {
  const pts = circleRing(H, 1.42 + H.physDy * 0.06, 0.6, 72);
  ctx.save();
  ctx.shadowColor = "rgba(253,224,71,0.9)";
  ctx.shadowBlur = H.R * 0.35;
  ctx.strokeStyle = "#FDE047";
  ctx.lineWidth = H.R * 0.1;
  ctx.stroke(closedPath(pts));
  ctx.restore();
  ctx.strokeStyle = "rgba(255,255,255,0.7)";
  ctx.lineWidth = H.R * 0.03;
  ctx.stroke(closedPath(pts));
}

// ── Layers and transitions ────────────────────────────────────────────────────

let scratch: HTMLCanvasElement | null = null;

/**
 * Draws `fn` at `alpha` as one layer, so overlapping parts don't show through
 * each other while an outfit fades (SwiftUI's drawLayer on macOS).
 */
function withLayer(ctx: Ctx, alpha: number, fn: (c: Ctx) => void) {
  if (alpha >= 0.999) {
    ctx.save();
    fn(ctx);
    ctx.restore();
    return;
  }
  const W = ctx.canvas.width;
  const Hh = ctx.canvas.height;
  scratch ??= document.createElement("canvas");
  if (scratch.width < W || scratch.height < Hh) {
    scratch.width = Math.max(scratch.width, W);
    scratch.height = Math.max(scratch.height, Hh);
  }
  const s = scratch.getContext("2d");
  if (!s) return;
  s.setTransform(1, 0, 0, 1, 0, 0);
  s.clearRect(0, 0, W, Hh);
  s.setTransform(ctx.getTransform());
  s.save();
  fn(s);
  s.restore();
  ctx.save();
  ctx.setTransform(1, 0, 0, 1, 0, 0);
  ctx.globalAlpha *= alpha;
  ctx.drawImage(scratch, 0, 0, W, Hh, 0, 0, W, Hh);
  ctx.restore();
}

/** Glasses and the bow tie sit on the face: they follow the eyes up and down. */
const ON_FACE: ReadonlySet<Outfit> = new Set(["sunglasses", "roundGlasses", "heartGlasses"]);
/** Everything worn on the head drops onto it and settles. */
const NOT_HATS: ReadonlySet<Outfit> = new Set(["sunglasses", "roundGlasses", "heartGlasses", "scarf", "bowtie", "bow"]);

export interface OutfitState {
  /** 0 = gone, 1 = fully on. Animated by the engine. */
  presence: number;
  /** Mochi's mailbox morph: outfits fade away as he turns into a box. */
  morph: number;
  /** Where the face looks (the 3D characters turn it apart from the body). */
  faceYaw?: number;
  /** How far the eyes sit below Mochi's (× R): glasses go with them. */
  eyeDy?: number;
}

function layerAlpha(st: OutfitState): number {
  const morphFade = 1 - Math.min(1, Math.max(0, (st.morph - 0.3) / 0.2));
  return morphFade * Math.min(1, st.presence * 2.5);
}

/** Nothing of the outfits is behind the body any more (the 3D ones hide behind the head on their own). */
export function drawOutfitBehind(_ctx: Ctx, _outfit: Outfit, _H: Head, _st: OutfitState) {}

let accCanvas: HTMLCanvasElement | null = null;

/** A 3D accessory at the head's turn, the size of the 3D bodies' cells. */
function accessory(ctx: Ctx, outfit: Outfit, H: Head, st: OutfitState): boolean {
  if (!hasAccessory(outfit) || typeof document === "undefined") return false;
  accCanvas ??= document.createElement("canvas");
  // Sharp at the size it is shown (the island's Mochi is small, the dev pages large).
  const scale = Math.hypot(ctx.getTransform().a, ctx.getTransform().b);
  const px = Math.min(SPRITE_CELL, Math.max(48, Math.ceil(SPRITE_SPAN * H.R * scale)));
  if (accCanvas.width !== px) accCanvas.width = accCanvas.height = px;
  const k = accCanvas.getContext("2d");
  if (!k) return false;
  k.clearRect(0, 0, px, px);
  const onFace = ON_FACE.has(outfit);
  const yaw = onFace ? st.faceYaw ?? H.yaw : H.yaw;
  if (!drawAccessory(k, outfit, yaw, onFace ? st.eyeDy ?? 0 : 0, px)) return false;
  const half = (SPRITE_SPAN * H.R) / 2;
  ctx.drawImage(accCanvas, -half, -half, half * 2, half * 2);
  return true;
}

/** The outfit, in front of Mochi: drawn after the body and the eyes. */
export function drawOutfitFront(ctx: Ctx, outfit: Outfit, H: Head, st: OutfitState) {
  if (outfit === "none") return;
  const alpha = layerAlpha(st);
  if (alpha <= 0.005) return;
  const p = st.presence;
  const posP = Ease.back(p);

  ctx.save();
  if (!NOT_HATS.has(outfit)) {
    // hats drop onto the head and settle
    const hatScale = 0.85 + 0.15 * posP;
    ctx.translate(0, -(1 - posP) * H.ry);
    ctx.scale(hatScale, hatScale);
  } else if (outfit === "bow") {
    ctx.scale(Math.max(0.001, posP), Math.max(0.001, posP));
  } else {
    ctx.translate(0, (1 - p) * 0.25 * H.ry);
  }
  withLayer(ctx, alpha, (l) => {
    if (outfit === "halo") halo(l, H);
    else accessory(l, outfit, H, st);
  });
  ctx.restore();
}

// ── Wardrobe icons ────────────────────────────────────────────────────────────

const INK = "rgb(26,20,18)";

/** Whether the picture of `selection` is ready (its sheet loaded); starts loading it. */
export function wardrobeIconReady(selection: OutfitSelection, seasonal: Outfit): boolean {
  const o = selection === "auto" ? seasonal : selection;
  return o === "none" || o === "halo" || !hasAccessory(o) || preloadAccessory(o);
}

/** A little Mochi wearing `outfit`, centred in a `size`×`size` icon. */
function iconMochi(ctx: Ctx, size: number, outfit: Outfit) {
  const R = 8;
  const H = makeHead(R);
  const cx = size / 2;
  const cy = size / 2 + R * 0.62;
  const st: OutfitState = { presence: 1, morph: 0 };
  ctx.save();
  ctx.translate(cx, cy);
  const body = bodyOutline(H.rx, H.ry);
  ctx.fillStyle = lin(ctx, H.rx * 0.7, -H.ry * 0.85, -H.rx * 0.8, H.ry * 0.9, [[0, "rgb(237,237,239)"], [1, "rgb(196,197,202)"]]);
  ctx.fill(body);
  ctx.fillStyle = rad(ctx, 0, 0, R * 0.15, R * 1.25, [[0, "rgba(0,0,0,0)"], [0.6, "rgba(0,0,0,0)"], [1, "rgba(0,0,0,0.2)"]]);
  ctx.fill(body);
  ctx.fillStyle = rad(ctx, H.rx * 0.34, -H.ry * 0.46, 0, R * 0.42, [[0, "rgba(255,255,255,0.55)"], [1, "rgba(255,255,255,0)"]]);
  ctx.fill(body);
  ctx.save();
  ctx.clip(body);
  ctx.fillStyle = INK;
  for (const e of eyeFrames(H)) {
    if (!e.visible) continue;
    ctx.save();
    ctx.translate(e.x, e.y);
    ctx.scale(e.fx, e.fy);
    const hh = Math.max(e.h, e.w * 0.3);
    roundRect(ctx, -e.w / 2, -hh / 2, e.w, hh, Math.min(e.w / 2, hh / 2));
    ctx.fill();
    ctx.restore();
  }
  ctx.restore();
  drawOutfitFront(ctx, outfit, H, st);
  ctx.restore();
}

/**
 * One wardrobe button's picture — drawOutfitIcon on macOS. "auto" shows the
 * season's outfit with an AUTO tag, "none" a crossed-out circle.
 */
export function drawWardrobeIcon(ctx: Ctx, size: number, selection: OutfitSelection, seasonal: Outfit, autoLabel: string) {
  ctx.clearRect(0, 0, size, size);
  if (selection === "none") {
    const r = 6.5;
    ctx.save();
    ctx.translate(size / 2, size / 2);
    ctx.strokeStyle = "#454850";
    ctx.lineWidth = 1.4;
    ctx.lineCap = "round";
    ctx.beginPath();
    ctx.arc(0, 0, r * 0.82, 0, Math.PI * 2);
    ctx.moveTo(-r * 0.56, r * 0.56);
    ctx.lineTo(r * 0.56, -r * 0.56);
    ctx.stroke();
    ctx.restore();
    return;
  }
  iconMochi(ctx, size, selection === "auto" ? seasonal : selection);
  if (selection !== "auto") return;
  const R = 10;
  const by = size / 2 + R * 0.62 + R * 0.88 * 0.72;
  const bw = 14;
  const bh = 6.5;
  ctx.save();
  ctx.translate(size / 2, by);
  roundRect(ctx, -bw / 2, -bh / 2, bw, bh, bh / 2);
  ctx.fillStyle = "rgba(0,0,0,0.6)";
  ctx.fill();
  ctx.fillStyle = "#FFFFFF";
  // A longer translation of "AUTO" gets a smaller font rather than overflowing the badge.
  let fontPx = 4.2;
  ctx.font = `600 ${fontPx}px system-ui, "Segoe UI", ${SCRIPT_FONTS}, sans-serif`;
  while (ctx.measureText(autoLabel).width > bw - 2 && fontPx > 2.6) {
    fontPx -= 0.2;
    ctx.font = `600 ${fontPx}px system-ui, "Segoe UI", ${SCRIPT_FONTS}, sans-serif`;
  }
  ctx.textAlign = "center";
  ctx.textBaseline = "middle";
  ctx.fillText(autoLabel, 0, 0.2);
  ctx.restore();
}
