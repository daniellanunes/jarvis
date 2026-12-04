// The Jarvis mascot's characters. Mochi is the round original; the others
// share his engine (states, eyes, emotes, outfits, finishes, dance, seasons)
// and only change the body's outline and add their own parts: ears, tails,
// wings, an antenna, a screen face, a beak.
//
// Everything is drawn around the body's centre, in the engine's body space
// (already tilted and squashed), with R the body's size unit.

export type Species = "mochi" | "cat" | "fox" | "robot" | "ghost" | "slime" | "owl";

export interface SpeciesInfo {
  id: Species;
  name: string;
  /** Picker line. */
  desc: string;
  /** The colour it suits; offered when it is picked on the default white. */
  color: string;
}

export const SPECIES: SpeciesInfo[] = [
  { id: "mochi", name: "Mochi", desc: "O original, redondinho", color: "#f4f4f5" },
  { id: "cat", name: "Gato", desc: "Orelhas, bigodes e cauda", color: "#9ca3af" },
  { id: "fox", name: "Raposa", desc: "Cauda peluda, focinho branco", color: "#fb923c" },
  { id: "robot", name: "Robô", desc: "Antena e olhos de tela", color: "#94a3b8" },
  { id: "ghost", name: "Fantasma", desc: "Fantasminha que flutua e fica translúcido", color: "#f8fafc" },
  { id: "slime", name: "Slime", desc: "Gota gelatinosa", color: "#4ade80" },
  { id: "owl", name: "Coruja", desc: "Olhões, tufos e asas", color: "#a47148" },
];

export function parseSpecies(raw: string | undefined | null): Species {
  return SPECIES.some((s) => s.id === raw) ? (raw as Species) : "mochi";
}

export function speciesInfo(id: Species): SpeciesInfo {
  return SPECIES.find((s) => s.id === id) ?? SPECIES[0];
}

/** What a part is drawn with: the body's colour (0…1 RGB) and live values. */
export interface SpeciesCtx {
  R: number;
  rx: number;
  ry: number;
  /** The face's turn (faceYaw: the robot's face turns less than its head). */
  yaw: number;
  pitch: number;
  /** Seconds, for sways and wobbles. */
  t: number;
  /** Body colour, 0…1. */
  color: readonly [number, number, number];
  /** The state's colour (antenna light), 0…1. */
  stateColor: readonly [number, number, number];
  /** Busy (thinking / working): the antenna blinks, the slime bubbles more. */
  busy: boolean;
  /** Eye centre for side -1 / 1 (the face hangs from it). */
  eyePos: (sd: number) => { x: number; y: number };
  /** How much eye -1 / 1 faces us (cos of its angle around the head). */
  eyeFacing: (sd: number) => number;
  /** Eye size unit (the eye's width). */
  eyeW: number;
}

type RGB = readonly [number, number, number];
const css = (c: RGB, a = 1) => `rgba(${Math.round(c[0] * 255)},${Math.round(c[1] * 255)},${Math.round(c[2] * 255)},${a})`;
const mix = (a: RGB, b: RGB, t: number): RGB => [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t];
const WHITE: RGB = [1, 1, 1];
const BLACK: RGB = [0, 0, 0];
const lum = (c: RGB) => 0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2];
/** A shade of the body for parts in shadow (ears, tail, wings). */
const shade = (c: RGB, k = 0.18) => mix(c, BLACK, k);
/** Ink that reads on the body (dark on light bodies, light on dark ones). */
const inkOn = (c: RGB, a = 0.6) => (lum(c) > 0.45 ? `rgba(26,20,18,${a})` : `rgba(255,255,255,${a})`);

// ── Body outline ──────────────────────────────────────────────────────────────

const sgnPow = (v: number, e: number) => (v >= 0 ? Math.pow(v, e) : -Math.pow(-v, e));

/**
 * The outline point at angle (cos `ca`, sin `sa`) for species other than Mochi
 * and the robot (which the engine draws as a rounded box). y grows downwards.
 */
export function outlinePoint(species: Species, ca: number, sa: number, rx: number, ry: number, R: number, t: number): { x: number; y: number } {
  switch (species) {
    case "cat":
    case "fox": {
      // A touch rounder and wider at the cheeks than Mochi.
      const e = 0.82;
      return { x: rx * 1.02 * sgnPow(ca, e), y: ry * 0.98 * sgnPow(sa, e) };
    }
    case "owl": {
      // An egg: narrower on top, full at the bottom.
      const e = 0.8;
      const top = sa < 0 ? 1 - 0.14 * -sa : 1;
      return { x: rx * 0.94 * top * sgnPow(ca, e), y: ry * 1.06 * sgnPow(sa, e) };
    }
    case "ghost": {
      if (sa <= 0) {
        // Dome.
        return { x: rx * 0.98 * sgnPow(ca, 0.9), y: ry * 1.05 * sgnPow(sa, 0.95) };
      }
      // Straight sides, then a wavy hem that ripples.
      const x = rx * 0.98 * sgnPow(ca, 0.55);
      const hem = ry * 0.86 + R * 0.075 * Math.sin((x / rx) * Math.PI * 2.5 + t * 4);
      return { x, y: Math.min(hem, ry * 1.05) * Math.pow(sa, 0.25) };
    }
    case "slime": {
      // A drop sitting on a flat base, wobbling like jelly.
      const wob = 1 + 0.035 * Math.sin(t * 3.2 + sa * 2.2);
      const squish = 1 + 0.03 * Math.cos(t * 3.2);
      if (sa > 0) {
        return { x: rx * 1.1 * sgnPow(ca, 0.7) * wob, y: ry * 0.82 * Math.pow(sa, 0.32) / squish };
      }
      const narrow = 1 - 0.3 * Math.pow(-sa, 1.6);
      return { x: rx * 1.06 * ca * narrow * wob, y: -ry * 1.08 * Math.pow(-sa, 0.95) * squish };
    }
    default: {
      const e = 2 / 2.7;
      return { x: rx * sgnPow(ca, e), y: ry * sgnPow(sa, e) };
    }
  }
}

/** Robot box size (half width, half height, corner) for the engine's rounded box. */
/** Robot box: half width × rx, half height × ry, corner × R. */
export const ROBOT_BOX = { w: 0.92, h: 1.0, r: 0.3 } as const;

/** Body opacity (the ghost and the slime are see-through). */
export function bodyAlpha(species: Species, busy: boolean): number {
  if (species === "ghost") return busy ? 0.95 : 0.84;
  if (species === "slime") return 0.9;
  return 1;
}

/** Extra up-and-down float (fraction of R), for the ghost. */
export function floatOffset(species: Species, t: number): number {
  return species === "ghost" ? Math.sin(t * 1.7) * 0.07 : 0;
}

/** Eye size multiplier. */
export function eyeScale(species: Species): number {
  if (species === "owl") return 1.18;
  if (species === "robot") return 0.92;
  return 1;
}

/** The robot's eyes glow in a screen colour instead of ink. */
export function eyeGlow(species: Species, ctx: SpeciesCtx): { ink: string; glow: string } | null {
  if (species !== "robot") return null;
  const c = mix(ctx.stateColor, [0.37, 0.92, 0.83], 0.55);
  return { ink: css(mix(c, WHITE, 0.25)), glow: css(c, 0.85) };
}

// ── Geometry shared by the parts ──────────────────────────────────────────────
//
// The body does not turn; the face slides over it as if it were a sphere.
// Every part is placed the same way the engine places the eyes: an angle
// around the head (0 = the middle of the face), turned by the head's yaw, so
// ears, nose, whiskers and tails all turn together.

/** How much the face turns with the head (a box turns its face less than a ball). */
export function faceYaw(species: Species, yaw: number): number {
  if (species === "robot") return yaw * 0.55;
  if (species === "ghost" || species === "slime") return yaw * 0.85;
  return yaw;
}

/** A spot `ang` radians from the middle of the face: its x (×k·rx) and how much it faces us (cos). */
function around(c: SpeciesCtx, ang: number, k = 1): { x: number; facing: number; side: number } {
  const a = ang + c.yaw;
  return { x: Math.sin(a) * c.rx * k, facing: Math.cos(a), side: Math.sin(a) };
}

/** The middle of the face: between the eyes (the nose, the mouth, the screen hang from it). */
function faceMid(c: SpeciesCtx): { x: number; y: number } {
  const l = c.eyePos(-1);
  const r = c.eyePos(1);
  return { x: (l.x + r.x) / 2, y: (l.y + r.y) / 2 };
}

const clamp01 = (v: number) => Math.max(0, Math.min(1, v));

/** The top of the body's outline at `x` (y, negative = up): where an ear sits. */
function topAt(species: Species, c: SpeciesCtx, xAt: number): number {
  // The top half's x grows from −rx to rx as the angle goes from −π to 0.
  let lo = -Math.PI;
  let hi = 0;
  for (let i = 0; i < 22; i++) {
    const mid = (lo + hi) / 2;
    const p = outlinePoint(species, Math.cos(mid), Math.sin(mid), c.rx, c.ry, c.R, c.t);
    if (p.x < xAt) lo = mid;
    else hi = mid;
  }
  const a = (lo + hi) / 2;
  return outlinePoint(species, Math.cos(a), Math.sin(a), c.rx, c.ry, c.R, c.t).y;
}

/**
 * An ear (or a tuft) standing on the head: a base of width `w` at (bx, by),
 * a soft point at height `h`, leaning `lean` sideways. Two smooth curves —
 * no corner rounding that can fold over itself when the ear narrows.
 */
function earPath(x: CanvasRenderingContext2D, bx: number, by: number, w: number, h: number, lean: number, pointy = 0.16) {
  const tx = bx + lean;
  const ty = by - h;
  const sink = h * 0.18; // the base goes into the head, under the body
  x.beginPath();
  x.moveTo(bx - w / 2, by + sink);
  x.bezierCurveTo(bx - w * 0.5 + lean * 0.15, by - h * 0.42, tx - w * pointy, ty + h * 0.14, tx, ty);
  x.bezierCurveTo(tx + w * pointy, ty + h * 0.14, bx + w * 0.5 + lean * 0.15, by - h * 0.42, bx + w / 2, by + sink);
  x.closePath();
}

/** The ears of the cat and the fox (and the owl's tufts): placed on the head, turning with it. */
function drawEars(x: CanvasRenderingContext2D, species: Species, c: SpeciesCtx, kind: "cat" | "fox" | "owl") {
  const { R } = c;
  const spec = {
    cat: { ang: 0.66, w: 0.6, h: 0.66, lean: 0.2, pointy: 0.16 },
    fox: { ang: 0.6, w: 0.62, h: 0.86, lean: 0.18, pointy: 0.12 },
    owl: { ang: 0.56, w: 0.34, h: 0.5, lean: 0.34, pointy: 0.08 },
  }[kind];
  // The far ear first: the near one overlaps it.
  const order = c.yaw >= 0 ? [-1, 1] : [1, -1];
  // Ears are plates facing forward: they narrow as the head turns.
  const turn = 0.42 + 0.58 * Math.abs(Math.cos(c.yaw));
  for (const sd of order) {
    const p = around(c, sd * spec.ang, 0.9);
    if (p.facing < -0.5) continue; // all the way behind the head
    const back = clamp01(-p.facing * 2); // 0 in front … 1 behind
    const bx = p.x;
    const by = topAt(species, c, bx) + R * (0.12 + back * 0.12);
    const w = R * spec.w * turn;
    const h = R * spec.h * (1 - back * 0.25);
    const lean = p.side * R * spec.lean;
    const base = shade(c.color, kind === "owl" ? 0.2 : 0.06 + back * 0.12);
    // The ear itself, a touch lighter at the front edge.
    const g = x.createLinearGradient(bx - w / 2, by, bx + w / 2, by - h);
    g.addColorStop(0, css(mix(base, WHITE, 0.08)));
    g.addColorStop(1, css(shade(base, 0.08)));
    x.fillStyle = g;
    earPath(x, bx, by, w, h, lean, spec.pointy);
    x.fill();
    if (kind === "owl") {
      // A feather line down the tuft.
      x.strokeStyle = css(shade(c.color, 0.38), 0.5);
      x.lineWidth = R * 0.025;
      x.lineCap = "round";
      x.beginPath();
      x.moveTo(bx + lean * 0.15, by - h * 0.12);
      x.quadraticCurveTo(bx + lean * 0.55, by - h * 0.55, bx + lean * 0.85, by - h * 0.82);
      x.stroke();
      continue;
    }
    // The inside of the ear: only from the front, fading as it turns away.
    const show = clamp01((p.facing - 0.05) / 0.45) * clamp01((Math.abs(Math.cos(c.yaw)) - 0.15) / 0.5);
    if (show > 0.02) {
      x.save();
      x.globalAlpha *= show;
      x.fillStyle = kind === "fox" ? "rgba(255,246,236,0.95)" : "rgba(255,164,182,0.9)";
      earPath(x, bx + lean * 0.06, by - h * 0.04, w * 0.5, h * 0.7, lean * 0.82, spec.pointy);
      x.fill();
      x.restore();
    }
    if (kind === "fox") {
      // Dark tips, following the ear's own shape.
      x.save();
      earPath(x, bx, by, w, h, lean, spec.pointy);
      x.clip();
      const tg = x.createLinearGradient(0, by - h, 0, by - h * 0.62);
      tg.addColorStop(0, "rgba(48,28,20,0.95)");
      tg.addColorStop(1, "rgba(48,28,20,0)");
      x.fillStyle = tg;
      x.fillRect(bx - w, by - h * 1.05, w * 2 + Math.abs(lean) * 2, h * 0.5);
      x.restore();
    }
  }
}

/** Where the tail starts: behind the body, on the side away from where the head turns. */
export function tailBase(c: Pick<SpeciesCtx, "rx" | "ry" | "yaw">): { x: number; y: number; side: number } {
  // The back of the body is opposite the face: it swings the other way.
  // Never past the body's edge (a tail floating loose), never far past the middle.
  const bx = c.rx * Math.max(-0.35, Math.min(0.62, 0.42 - Math.sin(c.yaw) * 0.7));
  return { x: bx, y: c.ry * 0.52, side: 1 };
}

// ── Parts behind the body (ears, tails, wings, antenna) ───────────────────────

export function drawBehind(x: CanvasRenderingContext2D, species: Species, c: SpeciesCtx) {
  const { R, rx, ry, t } = c;
  x.save();
  switch (species) {
    case "cat": {
      // A long tail curling up behind, swaying.
      const b = tailBase(c);
      const sway = Math.sin(t * 1.9) * 0.18;
      x.save();
      x.translate(b.x, b.y);
      x.rotate(sway);
      x.lineCap = "round";
      x.lineJoin = "round";
      x.strokeStyle = css(shade(c.color, 0.1));
      x.lineWidth = R * 0.15;
      x.beginPath();
      x.moveTo(-R * 0.1, R * 0.02);
      x.bezierCurveTo(R * 0.42, R * 0.08, R * 0.6, -R * 0.3, R * 0.44, -R * 0.62);
      x.quadraticCurveTo(R * 0.36, -R * 0.8, R * 0.22, -R * 0.78);
      x.stroke();
      // A darker tip.
      x.strokeStyle = css(shade(c.color, 0.28));
      x.beginPath();
      x.moveTo(R * 0.42, -R * 0.68);
      x.quadraticCurveTo(R * 0.36, -R * 0.8, R * 0.22, -R * 0.78);
      x.stroke();
      x.restore();
      drawEars(x, species, c, "cat");
      break;
    }
    case "fox": {
      // A big bushy tail rising behind, with a white tip.
      const b = tailBase(c);
      const sway = Math.sin(t * 1.7) * 0.14;
      x.save();
      x.translate(b.x, b.y);
      x.rotate(sway);
      const tail = new Path2D();
      tail.moveTo(-R * 0.14, R * 0.04);
      tail.bezierCurveTo(R * 0.1, R * 0.16, R * 0.66, R * 0.06, R * 0.62, -R * 0.42);
      tail.bezierCurveTo(R * 0.6, -R * 0.76, R * 0.3, -R * 0.94, R * 0.1, -R * 0.82);
      tail.bezierCurveTo(R * 0.3, -R * 0.52, R * 0.14, -R * 0.16, -R * 0.14, R * 0.04);
      const tg = x.createLinearGradient(0, R * 0.1, R * 0.5, -R * 0.8);
      tg.addColorStop(0, css(shade(c.color, 0.14)));
      tg.addColorStop(1, css(mix(c.color, WHITE, 0.06)));
      x.fillStyle = tg;
      x.fill(tail);
      x.save();
      x.clip(tail);
      const tip = x.createRadialGradient(R * 0.32, -R * 0.84, 0, R * 0.32, -R * 0.84, R * 0.36);
      tip.addColorStop(0, "rgba(255,250,244,1)");
      tip.addColorStop(0.62, "rgba(255,250,244,1)");
      tip.addColorStop(1, "rgba(255,250,244,0)");
      x.fillStyle = tip;
      x.fillRect(-R, -R * 1.3, R * 2, R * 1.2);
      x.restore();
      x.restore();
      drawEars(x, species, c, "fox");
      break;
    }
    case "owl": {
      // Wings on the body's sides, turning with it and flapping a little.
      const flap = Math.sin(t * (c.busy ? 9 : 2.2)) * (c.busy ? 0.16 : 0.06);
      const order = c.yaw >= 0 ? [-1, 1] : [1, -1];
      for (const sd of order) {
        const p = around(c, sd * 1.42, 0.92);
        if (p.facing < -0.55) continue;
        // Seen edge-on when it faces us, full when it is at the side.
        const wide = 0.55 + 0.45 * Math.abs(p.side);
        x.save();
        x.translate(p.x, ry * 0.14);
        x.rotate(sd * (0.2 + flap));
        const wing = new Path2D();
        wing.ellipse(sd * R * 0.08, R * 0.14, R * 0.22 * wide, R * 0.5, 0, 0, Math.PI * 2);
        x.fillStyle = css(shade(c.color, 0.24));
        x.fill(wing);
        // Feather rows.
        x.save();
        x.clip(wing);
        x.strokeStyle = css(shade(c.color, 0.4), 0.55);
        x.lineWidth = R * 0.025;
        for (const fy of [0.2, 0.38, 0.54]) {
          x.beginPath();
          x.ellipse(sd * R * 0.08, R * fy, R * 0.22 * wide, R * 0.12, 0, Math.PI * 0.15, Math.PI * 0.85);
          x.stroke();
        }
        x.restore();
        x.restore();
      }
      drawEars(x, species, c, "owl");
      break;
    }
    case "robot": {
      // Antenna on top of the box, with a light that blinks while busy.
      const top = -ry * ROBOT_BOX.h;
      const ax = Math.sin(c.yaw) * rx * 0.42;
      x.strokeStyle = css(shade(c.color, 0.38));
      x.lineWidth = R * 0.055;
      x.lineCap = "round";
      x.beginPath();
      x.moveTo(ax, top + R * 0.02);
      x.lineTo(ax, top - R * 0.32);
      x.stroke();
      // The antenna's socket.
      x.fillStyle = css(shade(c.color, 0.28));
      x.beginPath();
      x.ellipse(ax, top + R * 0.01, R * 0.1, R * 0.045, 0, 0, Math.PI * 2);
      x.fill();
      const on = c.busy ? 0.55 + 0.45 * Math.sin(t * 10) : 0.9;
      const light = mix(c.stateColor, [1, 0.35, 0.35], c.busy ? 0 : 0.6);
      x.shadowColor = css(light, 0.9);
      x.shadowBlur = R * 0.3 * on;
      const bulb = x.createRadialGradient(ax - R * 0.03, top - R * 0.42, 0, ax, top - R * 0.38, R * 0.1);
      bulb.addColorStop(0, css(mix(light, WHITE, 0.7), on));
      bulb.addColorStop(1, css(light, on));
      x.fillStyle = bulb;
      x.beginPath();
      x.arc(ax, top - R * 0.38, R * 0.095, 0, Math.PI * 2);
      x.fill();
      x.shadowBlur = 0;
      // Side bolts: the near one wider, the far one thin (seen at an angle).
      for (const sd of [-1, 1]) {
        const near = clamp01(0.5 + sd * Math.sin(c.yaw) * 0.9);
        const bw = R * (0.07 + 0.09 * near);
        const bx = sd > 0 ? rx * ROBOT_BOX.w - R * 0.02 : -rx * ROBOT_BOX.w - bw + R * 0.02;
        const g = x.createLinearGradient(0, -R * 0.18, 0, R * 0.18);
        g.addColorStop(0, css(shade(c.color, 0.18)));
        g.addColorStop(1, css(shade(c.color, 0.42)));
        x.fillStyle = g;
        x.beginPath();
        x.roundRect(bx, -R * 0.18, bw, R * 0.36, R * 0.05);
        x.fill();
      }
      break;
    }
  }
  x.restore();
}

// ── Over the body, under the eyes (clipped to the body) ───────────────────────

export function drawOverBody(x: CanvasRenderingContext2D, body: Path2D, species: Species, c: SpeciesCtx) {
  const { R, rx, ry, t } = c;
  const mid = faceMid(c);
  const front = Math.max(0, Math.cos(c.yaw));
  x.save();
  x.clip(body);
  switch (species) {
    case "fox": {
      // White cheeks and muzzle: one soft mask under the eyes.
      const w = rx * 0.48 * (0.55 + 0.45 * front);
      x.fillStyle = "rgba(255,250,244,0.97)";
      x.beginPath();
      x.ellipse(mid.x - w * 0.58, mid.y + R * 0.46, w, ry * 0.5, 0.28, 0, Math.PI * 2);
      x.ellipse(mid.x + w * 0.58, mid.y + R * 0.46, w, ry * 0.5, -0.28, 0, Math.PI * 2);
      x.fill();
      break;
    }
    case "cat": {
      // A lighter muzzle, and stripes on the forehead that turn with the head.
      x.fillStyle = "rgba(255,255,255,0.3)";
      x.beginPath();
      x.ellipse(mid.x, mid.y + R * 0.36, rx * 0.4 * (0.55 + 0.45 * front), R * 0.27, 0, 0, Math.PI * 2);
      x.fill();
      x.strokeStyle = css(shade(c.color, 0.24), 0.65);
      x.lineCap = "round";
      for (const ang of [-0.16, 0, 0.16]) {
        const p = around(c, ang);
        if (p.facing < 0.15) continue;
        x.lineWidth = R * 0.05 * (0.5 + 0.5 * p.facing);
        x.beginPath();
        x.moveTo(p.x, -ry * 0.92);
        x.lineTo(p.x * 0.9, -ry * 0.64);
        x.stroke();
      }
      break;
    }
    case "owl": {
      // Pale belly with feather marks, and the facial discs around the eyes.
      const bx = mid.x * 0.55;
      x.fillStyle = css(mix(c.color, WHITE, 0.55));
      x.beginPath();
      x.ellipse(bx, ry * 0.72, rx * 0.58 * (0.7 + 0.3 * front), ry * 0.55, 0, 0, Math.PI * 2);
      x.fill();
      x.strokeStyle = css(shade(c.color, 0.15), 0.5);
      x.lineWidth = R * 0.032;
      x.lineCap = "round";
      x.lineJoin = "round";
      for (const [dx, dy] of [[-0.2, 0.5], [0.2, 0.5], [0, 0.66], [-0.3, 0.8], [0.3, 0.8]]) {
        const px = bx + rx * dx * (0.7 + 0.3 * front);
        const py = ry * dy;
        x.beginPath();
        x.moveTo(px - R * 0.055, py - R * 0.028);
        x.lineTo(px, py + R * 0.022);
        x.lineTo(px + R * 0.055, py - R * 0.028);
        x.stroke();
      }
      for (const sd of [-1, 1]) {
        const p = c.eyePos(sd);
        const f = Math.max(0.3, c.eyeFacing(sd));
        const g = x.createRadialGradient(p.x, p.y, c.eyeW * 0.3, p.x, p.y, c.eyeW * 1.3);
        g.addColorStop(0, css(mix(c.color, WHITE, 0.8)));
        g.addColorStop(0.8, css(mix(c.color, WHITE, 0.68)));
        g.addColorStop(1, css(mix(c.color, WHITE, 0.5)));
        x.fillStyle = g;
        x.beginPath();
        x.ellipse(p.x, p.y, c.eyeW * 1.28 * f, c.eyeW * 1.28, 0, 0, Math.PI * 2);
        x.fill();
      }
      break;
    }
    case "robot": {
      // The screen the eyes glow on: centred on the eyes, narrower as it turns.
      const w = rx * 0.74 * (0.62 + 0.38 * front);
      const top = mid.y - R * 0.44;
      const bottom = mid.y + R * 0.52;
      const left = mid.x - w;
      // The bezel, then the glass.
      x.fillStyle = css(shade(c.color, 0.35));
      x.beginPath();
      x.roundRect(left - R * 0.05, top - R * 0.05, w * 2 + R * 0.1, bottom - top + R * 0.1, R * 0.24);
      x.fill();
      const g = x.createLinearGradient(0, top, 0, bottom);
      g.addColorStop(0, "rgba(14,22,36,1)");
      g.addColorStop(1, "rgba(8,12,22,1)");
      x.fillStyle = g;
      x.beginPath();
      x.roundRect(left, top, w * 2, bottom - top, R * 0.2);
      x.fill();
      x.save();
      x.beginPath();
      x.roundRect(left, top, w * 2, bottom - top, R * 0.2);
      x.clip();
      // Scan lines and the glass's glare.
      x.fillStyle = "rgba(255,255,255,0.03)";
      for (let y = top + R * 0.04; y < bottom; y += R * 0.07) x.fillRect(left, y, w * 2, R * 0.018);
      const glare = x.createLinearGradient(left, top, left + w * 0.9, top + (bottom - top) * 0.7);
      glare.addColorStop(0, "rgba(255,255,255,0.12)");
      glare.addColorStop(0.5, "rgba(255,255,255,0.03)");
      glare.addColorStop(0.51, "rgba(255,255,255,0)");
      x.fillStyle = glare;
      x.fillRect(left, top, w * 2, bottom - top);
      x.restore();
      break;
    }
    case "slime": {
      // Jelly: a darker core and bubbles rising (the body's own gloss is enough).
      const core = x.createRadialGradient(0, ry * 0.4, R * 0.1, 0, ry * 0.3, R * 1.2);
      core.addColorStop(0, css(shade(c.color, 0.25), 0.42));
      core.addColorStop(1, css(c.color, 0));
      x.fillStyle = core;
      x.fill(body);
      const n = c.busy ? 6 : 4;
      for (let i = 0; i < n; i++) {
        const phase = (t * (c.busy ? 0.55 : 0.3) + i / n) % 1;
        const bx = Math.sin(i * 2.4 + t * 0.7) * rx * 0.55;
        const by = ry * 0.75 - phase * ry * 1.4;
        const r = R * (0.035 + (i % 3) * 0.018);
        x.strokeStyle = `rgba(255,255,255,${0.45 * (1 - phase)})`;
        x.lineWidth = R * 0.012;
        x.fillStyle = `rgba(255,255,255,${0.16 * (1 - phase)})`;
        x.beginPath();
        x.arc(bx, by, r, 0, Math.PI * 2);
        x.fill();
        x.stroke();
      }
      break;
    }
    case "ghost": {
      // A soft inner glow.
      const g = x.createRadialGradient(mid.x * 0.5, -ry * 0.2, R * 0.1, 0, 0, R * 1.3);
      g.addColorStop(0, "rgba(255,255,255,0.3)");
      g.addColorStop(1, "rgba(255,255,255,0)");
      x.fillStyle = g;
      x.fill(body);
      break;
    }
  }
  x.restore();
}

// ── Face details over the eyes (noses, whiskers, beak, mouths) ────────────────

export function drawFace(x: CanvasRenderingContext2D, species: Species, c: SpeciesCtx) {
  const { R, rx } = c;
  const mid = faceMid(c);
  const front = Math.cos(c.yaw);
  if (front < 0.2) return;
  x.save();
  x.globalAlpha *= Math.min(1, (front - 0.2) * 3);
  // Features are flat on the face: they narrow as it turns.
  const narrow = 0.55 + 0.45 * front;
  switch (species) {
    case "cat": {
      const ny = mid.y + R * 0.2;
      // Nose: a soft rounded triangle.
      x.fillStyle = "rgba(255,138,160,0.98)";
      x.beginPath();
      x.moveTo(mid.x - R * 0.075 * narrow, ny - R * 0.035);
      x.quadraticCurveTo(mid.x, ny - R * 0.06, mid.x + R * 0.075 * narrow, ny - R * 0.035);
      x.quadraticCurveTo(mid.x + R * 0.02, ny + R * 0.05, mid.x, ny + R * 0.055);
      x.quadraticCurveTo(mid.x - R * 0.02, ny + R * 0.05, mid.x - R * 0.075 * narrow, ny - R * 0.035);
      x.fill();
      // Mouth: the little "w".
      x.strokeStyle = inkOn(c.color, 0.6);
      x.lineWidth = R * 0.028;
      x.lineCap = "round";
      x.beginPath();
      x.moveTo(mid.x, ny + R * 0.05);
      x.lineTo(mid.x, ny + R * 0.085);
      x.moveTo(mid.x - R * 0.1 * narrow, ny + R * 0.1);
      x.quadraticCurveTo(mid.x - R * 0.05 * narrow, ny + R * 0.14, mid.x, ny + R * 0.085);
      x.quadraticCurveTo(mid.x + R * 0.05 * narrow, ny + R * 0.14, mid.x + R * 0.1 * narrow, ny + R * 0.1);
      x.stroke();
      // Whiskers: from the muzzle's sides; the far side's get shorter as it turns away.
      x.strokeStyle = inkOn(c.color, 0.42);
      x.lineWidth = R * 0.02;
      for (const sd of [-1, 1]) {
        const p = around(c, sd * 0.85);
        const len = rx * 0.62 * clamp01(p.facing * 1.1 + 0.1);
        if (len < R * 0.08) continue;
        const ax = mid.x + sd * R * 0.2 * narrow;
        for (const k of [-1, 0, 1]) {
          const ay = ny + R * 0.06 + k * R * 0.045;
          x.beginPath();
          x.moveTo(ax, ay);
          x.quadraticCurveTo(ax + sd * len * 0.55, ay + k * R * 0.04 - R * 0.01, ax + sd * len, ay + k * R * 0.1 + R * 0.01);
          x.stroke();
        }
      }
      break;
    }
    case "fox": {
      const ny = mid.y + R * 0.24;
      const nose = x.createRadialGradient(mid.x - R * 0.02, ny - R * 0.02, 0, mid.x, ny, R * 0.08);
      nose.addColorStop(0, "rgba(70,52,46,1)");
      nose.addColorStop(1, "rgba(28,18,16,1)");
      x.fillStyle = nose;
      x.beginPath();
      x.ellipse(mid.x, ny, R * 0.075 * narrow, R * 0.052, 0, 0, Math.PI * 2);
      x.fill();
      x.strokeStyle = "rgba(40,26,22,0.6)";
      x.lineWidth = R * 0.026;
      x.lineCap = "round";
      x.beginPath();
      x.moveTo(mid.x, ny + R * 0.05);
      x.lineTo(mid.x, ny + R * 0.085);
      x.moveTo(mid.x - R * 0.08 * narrow, ny + R * 0.1);
      x.quadraticCurveTo(mid.x - R * 0.04 * narrow, ny + R * 0.13, mid.x, ny + R * 0.085);
      x.quadraticCurveTo(mid.x + R * 0.04 * narrow, ny + R * 0.13, mid.x + R * 0.08 * narrow, ny + R * 0.1);
      x.stroke();
      break;
    }
    case "owl": {
      // A hooked beak between the eyes.
      const bx = mid.x;
      const by = mid.y + R * 0.1;
      const g = x.createLinearGradient(bx, by - R * 0.06, bx, by + R * 0.16);
      g.addColorStop(0, "rgba(252,186,64,1)");
      g.addColorStop(1, "rgba(214,128,22,1)");
      x.fillStyle = g;
      x.beginPath();
      x.moveTo(bx - R * 0.085 * narrow, by - R * 0.05);
      x.quadraticCurveTo(bx, by - R * 0.09, bx + R * 0.085 * narrow, by - R * 0.05);
      x.quadraticCurveTo(bx + R * 0.04 * narrow, by + R * 0.06, bx, by + R * 0.15);
      x.quadraticCurveTo(bx - R * 0.04 * narrow, by + R * 0.06, bx - R * 0.085 * narrow, by - R * 0.05);
      x.fill();
      break;
    }
    case "robot": {
      // An LED mouth, on the screen under the eyes.
      const g = eyeGlow("robot", c)!;
      x.shadowColor = g.glow;
      x.shadowBlur = R * 0.12;
      x.fillStyle = g.ink;
      x.beginPath();
      x.roundRect(mid.x - R * 0.14 * narrow, mid.y + R * 0.3, R * 0.28 * narrow, R * 0.045, R * 0.02);
      x.fill();
      break;
    }
    case "ghost": {
      // A small "o" mouth.
      x.fillStyle = inkOn(c.color, 0.72);
      x.beginPath();
      x.ellipse(mid.x, mid.y + R * 0.24, R * 0.055 * narrow, R * 0.075, 0, 0, Math.PI * 2);
      x.fill();
      break;
    }
  }
  x.restore();
}

// ── Pixel-art ─────────────────────────────────────────────────────────────────

/**
 * Turns a small rendered frame into pixel art in place: hard alpha edges and
 * fewer colour levels, so the upscaled frame reads as 8-bit sprites.
 */
export function pixelate(data: Uint8ClampedArray, levels = 16) {
  const step = 255 / (levels - 1);
  for (let i = 0; i < data.length; i += 4) {
    if (data[i + 3] < 110) {
      data[i + 3] = 0;
      continue;
    }
    for (let j = 0; j < 3; j++) data[i + j] = Math.round(data[i + j] / step) * step;
    data[i + 3] = 255;
  }
}
