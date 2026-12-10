// The Jarvis mascot's characters. Mochi is the round original; the others
// share his engine (states, eyes, emotes, outfits, finishes, dance, seasons)
// and only change the body's outline and add their own parts: ears, tails,
// wings, an antenna, a screen face, a beak.
//
// Everything is drawn around the body's centre, in the engine's body space
// (already tilted and squashed), with R the body's size unit.

export type Species =
  | "mochi" | "cat" | "fox" | "robot" | "ghost" | "slime" | "owl"
  | "bunny" | "bear" | "panda" | "penguin" | "frog" | "dragon" | "unicorn"
  | "octopus" | "bee" | "alien" | "chick" | "dog" | "mushroom";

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
  { id: "bunny", name: "Coelho", desc: "Orelhas compridas e rabinho de algodão", color: "#f9d3e2" },
  { id: "bear", name: "Urso", desc: "Orelhas redondas e focinho", color: "#a0714f" },
  { id: "panda", name: "Panda", desc: "Manchas pretas em volta dos olhos", color: "#f5f5f4" },
  { id: "penguin", name: "Pinguim", desc: "Barriga branca, bico e nadadeiras", color: "#334155" },
  { id: "frog", name: "Sapo", desc: "Olhos no alto da cabeça e sorrisão", color: "#65a30d" },
  { id: "dragon", name: "Dragão", desc: "Chifres, asas e cauda de ponta", color: "#7c3aed" },
  { id: "unicorn", name: "Unicórnio", desc: "Chifre dourado e crina colorida", color: "#fbcfe8" },
  { id: "octopus", name: "Polvo", desc: "Tentáculos que ondulam", color: "#f472b6" },
  { id: "bee", name: "Abelha", desc: "Listras, antenas e asinhas que vibram", color: "#facc15" },
  { id: "alien", name: "Alienígena", desc: "Olhões e antenas que brilham", color: "#a3e635" },
  { id: "chick", name: "Pintinho", desc: "Saindo da casca, com topete", color: "#fde047" },
  { id: "dog", name: "Cachorro", desc: "Orelhas caídas e rabo que abana", color: "#d4a373" },
  { id: "mushroom", name: "Cogumelo", desc: "Chapéu de bolinhas", color: "#ef4444" },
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
/** "#rrggbb" → 0…1 RGB. */
const hex = (h: string): RGB => [parseInt(h.slice(1, 3), 16) / 255, parseInt(h.slice(3, 5), 16) / 255, parseInt(h.slice(5, 7), 16) / 255];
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
    case "fox":
    case "bunny":
    case "bear":
    case "dog":
    case "dragon":
    case "unicorn":
    case "bee": {
      // A touch rounder and wider at the cheeks than Mochi.
      const e = 0.82;
      return { x: rx * 1.02 * sgnPow(ca, e), y: ry * 0.98 * sgnPow(sa, e) };
    }
    case "panda": {
      // Chubby: wide and round.
      const e = 0.8;
      return { x: rx * 1.05 * sgnPow(ca, e), y: ry * 0.98 * sgnPow(sa, e) };
    }
    case "chick": {
      const e = 0.84;
      return { x: rx * 0.98 * sgnPow(ca, e), y: ry * 1.0 * sgnPow(sa, e) };
    }
    case "frog": {
      // Wide and low, with a flat seat.
      const e = 0.76;
      return { x: rx * 1.1 * sgnPow(ca, e), y: ry * (sa > 0 ? 0.86 : 0.92) * sgnPow(sa, e) };
    }
    case "alien": {
      // A big head: wide on top, narrowing to the chin.
      const e = 0.8;
      const k = sa < 0 ? 1 + 0.06 * -sa : 1 - 0.2 * sa;
      return { x: rx * 0.98 * k * sgnPow(ca, e), y: ry * 1.04 * sgnPow(sa, e) };
    }
    case "octopus": {
      // A tall dome; the tentacles hang from under it.
      if (sa <= 0) return { x: rx * 0.98 * sgnPow(ca, 0.85), y: ry * 1.1 * sgnPow(sa, 0.9) };
      return { x: rx * 0.9 * sgnPow(ca, 0.7), y: ry * 0.72 * Math.pow(sa, 0.75) };
    }
    case "mushroom": {
      // A face under a cap: the cap's rim sticks out above the eyes.
      const e = 0.8;
      const y = ry * sgnPow(sa, e);
      const rim = -ry * 0.34;
      const cap = 1 / (1 + Math.exp((y - rim) / (ry * 0.035)));
      return { x: rx * (0.88 + 0.3 * cap) * sgnPow(ca, e), y: y * (cap > 0.5 ? 1.04 : 1) };
    }
    case "penguin":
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
  if (species === "ghost") return Math.sin(t * 1.7) * 0.07;
  if (species === "bee") return Math.sin(t * 2.6) * 0.05;
  if (species === "alien") return Math.sin(t * 1.3) * 0.035;
  return 0;
}

/** Eye size multiplier. */
export function eyeScale(species: Species): number {
  if (species === "owl") return 1.18;
  if (species === "alien") return 1.38;
  if (species === "robot" || species === "panda" || species === "chick") return 0.92;
  return 1;
}

/** How far up the head the eyes sit (radians of pitch): the frog's are on top. */
export function eyeLift(species: Species): number {
  if (species === "frog") return 0.74;
  if (species === "mushroom") return -0.06;
  return 0;
}

/** The robot's eyes glow in a screen colour instead of ink. */
export function eyeGlow(species: Species, ctx: SpeciesCtx): { ink: string; glow: string } | null {
  // The panda's eyes shine out of its black patches.
  if (species === "panda") return { ink: "rgba(250,250,252,1)", glow: "rgba(255,255,255,0.35)" };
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
type EarKind = "cat" | "fox" | "owl" | "bunny" | "unicorn" | "horn";

function drawEars(x: CanvasRenderingContext2D, species: Species, c: SpeciesCtx, kind: EarKind) {
  const { R } = c;
  const spec = {
    cat: { ang: 0.66, w: 0.6, h: 0.66, lean: 0.2, pointy: 0.16 },
    fox: { ang: 0.6, w: 0.62, h: 0.86, lean: 0.18, pointy: 0.12 },
    owl: { ang: 0.56, w: 0.34, h: 0.5, lean: 0.34, pointy: 0.08 },
    bunny: { ang: 0.36, w: 0.36, h: 0.84, lean: 0.12, pointy: 0.34 },
    unicorn: { ang: 0.72, w: 0.36, h: 0.44, lean: 0.22, pointy: 0.14 },
    horn: { ang: 0.44, w: 0.2, h: 0.46, lean: 0.16, pointy: 0.04 },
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
    // The bunny's ears sway on their own, a little out of step.
    const lean = p.side * R * spec.lean + (kind === "bunny" ? Math.sin(c.t * 1.6 + sd * 1.3) * R * 0.06 : 0);
    if (kind === "horn") {
      // Ivory horns with growth rings.
      const hg = x.createLinearGradient(bx - w / 2, by, bx + w / 2, by - h);
      hg.addColorStop(0, "rgba(236,222,196,1)");
      hg.addColorStop(1, "rgba(255,250,236,1)");
      x.fillStyle = hg;
      earPath(x, bx, by, w, h, lean, spec.pointy);
      x.fill();
      x.save();
      x.clip();
      x.strokeStyle = "rgba(160,132,96,0.45)";
      x.lineWidth = R * 0.02;
      for (const k of [0.25, 0.45, 0.62]) {
        x.beginPath();
        x.moveTo(bx - w, by - h * k + R * 0.03);
        x.lineTo(bx + w, by - h * k - R * 0.03);
        x.stroke();
      }
      x.restore();
      continue;
    }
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
      const inner = kind === "bunny" ? 0.84 : 0.7;
      earPath(x, bx + lean * 0.06, by - h * 0.04, w * 0.5, h * inner, lean * 0.82, spec.pointy);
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

/** Round ears (bear, panda) on the head, turning with it; `inner` is the lighter middle. */
function roundEars(x: CanvasRenderingContext2D, species: Species, c: SpeciesCtx, ang: number, r: number, color: RGB, inner: RGB | null) {
  const { R } = c;
  const order = c.yaw >= 0 ? [-1, 1] : [1, -1];
  const turn = 0.6 + 0.4 * Math.abs(Math.cos(c.yaw));
  for (const sd of order) {
    const p = around(c, sd * ang, 0.88);
    if (p.facing < -0.5) continue;
    const bx = p.x;
    const by = topAt(species, c, bx) + R * 0.1;
    const rr = R * r;
    const g = x.createRadialGradient(bx - rr * 0.3, by - rr * 0.4, rr * 0.1, bx, by, rr * 1.1);
    g.addColorStop(0, css(mix(color, WHITE, 0.12)));
    g.addColorStop(1, css(shade(color, 0.14)));
    x.fillStyle = g;
    x.beginPath();
    x.ellipse(bx, by, rr * turn, rr, 0, 0, Math.PI * 2);
    x.fill();
    const show = clamp01((p.facing + 0.1) / 0.5);
    if (inner && show > 0.02) {
      x.fillStyle = css(inner, 0.9 * show);
      x.beginPath();
      x.ellipse(bx + p.side * rr * 0.08, by + rr * 0.08, rr * 0.55 * turn, rr * 0.55, 0, 0, Math.PI * 2);
      x.fill();
    }
  }
}

/** A wing or flipper on each side of the body, flapping by `flap` radians. */
function sideWings(
  x: CanvasRenderingContext2D, c: SpeciesCtx,
  o: { ang: number; y: number; w: number; h: number; rot: number; flap: number; color: RGB; feathers?: boolean },
) {
  const { R } = c;
  const order = c.yaw >= 0 ? [-1, 1] : [1, -1];
  for (const sd of order) {
    const p = around(c, sd * o.ang, 0.94);
    if (p.facing < -0.55) continue;
    const wide = 0.55 + 0.45 * Math.abs(p.side);
    x.save();
    x.translate(p.x, o.y);
    x.rotate(sd * (o.rot + o.flap));
    const wing = new Path2D();
    wing.ellipse(sd * R * 0.06, R * o.h * 0.3, R * o.w * wide, R * o.h, 0, 0, Math.PI * 2);
    const g = x.createLinearGradient(0, -R * o.h * 0.7, 0, R * o.h * 1.3);
    g.addColorStop(0, css(mix(o.color, WHITE, 0.1)));
    g.addColorStop(1, css(shade(o.color, 0.18)));
    x.fillStyle = g;
    x.fill(wing);
    if (o.feathers) {
      x.save();
      x.clip(wing);
      x.strokeStyle = css(shade(o.color, 0.3), 0.5);
      x.lineWidth = R * 0.022;
      for (const fy of [0.35, 0.6, 0.85]) {
        x.beginPath();
        x.ellipse(sd * R * 0.06, R * o.h * fy, R * o.w * wide, R * o.h * 0.25, 0, Math.PI * 0.15, Math.PI * 0.85);
        x.stroke();
      }
      x.restore();
    }
    x.restore();
  }
}

/** Two antennae on top of the head, with a ball (glowing in `glow`) at each end. */
function antennae(x: CanvasRenderingContext2D, species: Species, c: SpeciesCtx, ang: number, len: number, ball: string, glow: string | null) {
  const { R, t } = c;
  for (const sd of [-1, 1]) {
    const p = around(c, sd * ang, 0.9);
    if (p.facing < -0.4) continue;
    const bx = p.x;
    const by = topAt(species, c, bx) + R * 0.06;
    const wob = Math.sin(t * 2.4 + sd) * R * 0.04;
    const tx = bx + sd * R * 0.22 + p.side * R * 0.1 + wob;
    const ty = by - R * len;
    x.strokeStyle = css(shade(c.color, 0.45));
    x.lineWidth = R * 0.045;
    x.lineCap = "round";
    x.beginPath();
    x.moveTo(bx, by);
    x.quadraticCurveTo(bx + sd * R * 0.02, ty + R * len * 0.35, tx, ty);
    x.stroke();
    if (glow) {
      x.shadowColor = glow;
      x.shadowBlur = R * 0.28;
    }
    x.fillStyle = ball;
    x.beginPath();
    x.arc(tx, ty, R * 0.085, 0, Math.PI * 2);
    x.fill();
    x.shadowBlur = 0;
    x.fillStyle = "rgba(255,255,255,0.7)";
    x.beginPath();
    x.arc(tx - R * 0.03, ty - R * 0.03, R * 0.026, 0, Math.PI * 2);
    x.fill();
  }
}

/** Little feet poking out under the body. */
function feet(x: CanvasRenderingContext2D, c: SpeciesCtx, color: string, y = 0.97) {
  const { R, ry } = c;
  const shift = Math.sin(c.yaw) * R * 0.18;
  x.fillStyle = color;
  for (const sd of [-1, 1]) {
    x.beginPath();
    x.ellipse(sd * R * 0.36 + shift, ry * y, R * 0.2, R * 0.09, sd * 0.15, 0, Math.PI * 2);
    x.fill();
  }
}

/** The octopus's tentacles: tapered, waving, with suckers at the curled tips. */
function tentacles(x: CanvasRenderingContext2D, c: SpeciesCtx) {
  const { R, rx, ry, t } = c;
  const n = 6;
  const speed = c.busy ? 3.4 : 2;
  for (const i of [0, 5, 1, 4, 2, 3]) {
    const u = i / (n - 1) - 0.5; // −0.5 … 0.5
    const bx = u * rx * 1.5 + Math.sin(c.yaw) * rx * 0.2;
    const by = ry * 0.42;
    const pts: { x: number; y: number }[] = [];
    const steps = 12;
    for (let j = 0; j <= steps; j++) {
      const k = j / steps;
      const sway = Math.sin(t * speed + i * 1.3 + k * 3) * R * 0.09 * k;
      const curl = Math.sign(u || 0.1) * k * k * R * 0.22;
      pts.push({ x: bx + u * R * 0.5 * k + sway + curl, y: by + k * R * 0.78 - k * k * R * 0.1 });
    }
    const width = (k: number) => R * 0.14 * (1 - k * 0.78);
    const left: { x: number; y: number }[] = [];
    const right: { x: number; y: number }[] = [];
    for (let j = 0; j <= steps; j++) {
      const a = pts[Math.max(0, j - 1)];
      const b = pts[Math.min(steps, j + 1)];
      const dx = b.x - a.x;
      const dy = b.y - a.y;
      const l = Math.hypot(dx, dy) || 1;
      const w = width(j / steps);
      left.push({ x: pts[j].x - (dy / l) * w, y: pts[j].y + (dx / l) * w });
      right.push({ x: pts[j].x + (dy / l) * w, y: pts[j].y - (dx / l) * w });
    }
    x.beginPath();
    x.moveTo(left[0].x, left[0].y);
    for (const p of left) x.lineTo(p.x, p.y);
    const tip = pts[steps];
    x.arc(tip.x, tip.y, width(1), 0, Math.PI);
    for (const p of right.reverse()) x.lineTo(p.x, p.y);
    x.closePath();
    const g = x.createLinearGradient(0, by, 0, by + R * 0.8);
    g.addColorStop(0, css(shade(c.color, 0.2)));
    g.addColorStop(1, css(shade(c.color, 0.04)));
    x.fillStyle = g;
    x.fill();
    x.fillStyle = css(mix(c.color, WHITE, 0.55), 0.9);
    for (const j of [7, 9, 11]) {
      const p = pts[j];
      x.beginPath();
      x.arc(p.x, p.y, width(j / steps) * 0.38, 0, Math.PI * 2);
      x.fill();
    }
  }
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
    case "bunny": {
      // A cotton tail behind, then the long ears.
      const b = tailBase(c);
      x.fillStyle = "rgba(255,255,255,1)";
      for (const [dx, dy, r] of [[0.22, 0.02, 0.17], [0.34, -0.06, 0.14], [0.3, 0.1, 0.13]]) {
        x.beginPath();
        x.arc(b.x + R * dx, b.y + R * dy, R * r, 0, Math.PI * 2);
        x.fill();
      }
      drawEars(x, species, c, "bunny");
      break;
    }
    case "bear":
      roundEars(x, species, c, 0.62, 0.25, shade(c.color, 0.06), mix(c.color, WHITE, 0.4));
      break;
    case "panda":
      roundEars(x, species, c, 0.6, 0.26, [0.14, 0.14, 0.16], null);
      break;
    case "penguin": {
      feet(x, c, "rgba(251,146,60,1)", 1.1);
      const flap = Math.sin(t * (c.busy ? 8 : 2)) * (c.busy ? 0.22 : 0.06);
      sideWings(x, c, { ang: 1.38, y: ry * 0.05, w: 0.15, h: 0.5, rot: 0.32, flap, color: shade(c.color, 0.1) });
      break;
    }
    case "frog": {
      // The domes the eyes sit in, rising above the head.
      for (const sd of [-1, 1]) {
        if (c.eyeFacing(sd) < -0.2) continue;
        const e = c.eyePos(sd);
        const r = R * 0.36;
        const g = x.createRadialGradient(e.x - r * 0.35, e.y - R * 0.1 - r * 0.45, r * 0.1, e.x, e.y - R * 0.1, r * 1.05);
        g.addColorStop(0, css(mix(c.color, WHITE, 0.25)));
        g.addColorStop(1, css(shade(c.color, 0.12)));
        x.fillStyle = g;
        x.beginPath();
        x.ellipse(e.x, e.y - R * 0.1, r * (0.6 + 0.4 * Math.max(0.2, c.eyeFacing(sd))), r, 0, 0, Math.PI * 2);
        x.fill();
      }
      feet(x, c, css(shade(c.color, 0.15)));
      break;
    }
    case "dragon": {
      // Bat wings, a tail with a spade tip, and horns.
      const flap = Math.sin(t * (c.busy ? 9 : 2.4)) * (c.busy ? 0.3 : 0.08);
      const order = c.yaw >= 0 ? [-1, 1] : [1, -1];
      for (const sd of order) {
        const p = around(c, sd * 1.2, 0.9);
        if (p.facing < -0.6) continue;
        x.save();
        x.translate(p.x, -ry * 0.25);
        x.rotate(sd * (-0.1 + flap));
        const s = 0.6 + 0.4 * Math.abs(p.side);
        const wing = new Path2D();
        wing.moveTo(0, R * 0.1);
        wing.quadraticCurveTo(sd * R * 0.3 * s, -R * 0.55, sd * R * 0.85 * s, -R * 0.5);
        wing.quadraticCurveTo(sd * R * 0.78 * s, -R * 0.22, sd * R * 0.66 * s, -R * 0.08);
        wing.quadraticCurveTo(sd * R * 0.56 * s, -R * 0.14, sd * R * 0.44 * s, 0);
        wing.quadraticCurveTo(sd * R * 0.34 * s, -R * 0.04, sd * R * 0.2 * s, R * 0.16);
        wing.closePath();
        const g = x.createLinearGradient(0, -R * 0.5, 0, R * 0.2);
        g.addColorStop(0, css(shade(c.color, 0.1)));
        g.addColorStop(1, css(shade(c.color, 0.35)));
        x.fillStyle = g;
        x.fill(wing);
        x.strokeStyle = css(shade(c.color, 0.5), 0.6);
        x.lineWidth = R * 0.03;
        x.lineCap = "round";
        x.beginPath();
        for (const [ex, ey] of [[0.85, -0.5], [0.66, -0.08], [0.44, 0]]) {
          x.moveTo(sd * R * 0.04, R * 0.04);
          x.lineTo(sd * R * ex * s, R * ey);
        }
        x.stroke();
        x.restore();
      }
      const b = tailBase(c);
      const sway = Math.sin(t * 1.8) * 0.16;
      x.save();
      x.translate(b.x, b.y);
      x.rotate(sway);
      x.strokeStyle = css(shade(c.color, 0.12));
      x.lineWidth = R * 0.14;
      x.lineCap = "round";
      x.beginPath();
      x.moveTo(-R * 0.1, R * 0.05);
      x.bezierCurveTo(R * 0.4, R * 0.2, R * 0.62, -R * 0.1, R * 0.56, -R * 0.42);
      x.stroke();
      x.fillStyle = css(shade(c.color, 0.32));
      x.beginPath();
      x.moveTo(R * 0.56, -R * 0.68);
      x.quadraticCurveTo(R * 0.76, -R * 0.44, R * 0.56, -R * 0.36);
      x.quadraticCurveTo(R * 0.36, -R * 0.44, R * 0.56, -R * 0.68);
      x.fill();
      x.restore();
      drawEars(x, species, c, "horn");
      break;
    }
    case "unicorn": {
      // A pastel mane along one side of the head, small ears and a golden horn.
      const mane = ["#f9a8d4", "#c4b5fd", "#93c5fd", "#86efac", "#fde68a", "#fdba74"];
      for (let i = 0; i < mane.length; i++) {
        const a = -0.15 + i * 0.3;
        const p = around(c, -a, 0.95);
        if (p.facing < -0.6) continue;
        const mx = p.x;
        const my = topAt(species, c, mx * 0.97) + R * (-0.02 + Math.max(0, a - 0.6) * 0.5);
        const r = R * (0.27 - i * 0.016);
        const g = x.createRadialGradient(mx - r * 0.3, my - r * 0.3, r * 0.1, mx, my, r);
        g.addColorStop(0, css(mix(hex(mane[i]), WHITE, 0.35)));
        g.addColorStop(1, mane[i]);
        x.fillStyle = g;
        x.beginPath();
        x.arc(mx, my, r, 0, Math.PI * 2);
        x.fill();
      }
      drawEars(x, species, c, "unicorn");
      const p = around(c, 0, 0.9);
      if (p.facing > -0.3) {
        const bx = p.x;
        const by = topAt(species, c, bx) + R * 0.14;
        const w = R * 0.24;
        const h = R * 0.8;
        const lean = p.side * R * 0.08;
        const g = x.createLinearGradient(bx - w / 2, by, bx + w / 2, by - h);
        g.addColorStop(0, "rgba(234,179,8,1)");
        g.addColorStop(0.6, "rgba(253,224,71,1)");
        g.addColorStop(1, "rgba(254,249,195,1)");
        x.fillStyle = g;
        earPath(x, bx, by, w, h, lean, 0.03);
        x.fill();
        x.save();
        x.clip();
        x.strokeStyle = "rgba(161,98,7,0.55)";
        x.lineWidth = R * 0.024;
        for (const k of [0.18, 0.36, 0.54, 0.72]) {
          x.beginPath();
          x.moveTo(bx - w, by - h * k + R * 0.06);
          x.lineTo(bx + w, by - h * k - R * 0.04);
          x.stroke();
        }
        x.restore();
      }
      break;
    }
    case "octopus":
      tentacles(x, c);
      break;
    case "bee": {
      // See-through wings buzzing on top, antennae and a little stinger.
      const buzz = Math.sin(t * (c.busy ? 46 : 24)) * 0.18;
      for (const sd of [-1, 1]) {
        const p = around(c, sd * 0.62, 0.62);
        x.save();
        x.translate(p.x, -ry * 0.72);
        x.rotate(sd * (0.75 + buzz));
        const wing = new Path2D();
        wing.ellipse(0, -R * 0.3, R * 0.2, R * 0.36, 0, 0, Math.PI * 2);
        x.fillStyle = "rgba(224,242,254,0.6)";
        x.fill(wing);
        x.strokeStyle = "rgba(255,255,255,0.95)";
        x.lineWidth = R * 0.025;
        x.stroke(wing);
        x.strokeStyle = "rgba(148,163,184,0.5)";
        x.lineWidth = R * 0.015;
        x.beginPath();
        x.moveTo(0, -R * 0.02);
        x.lineTo(0, -R * 0.56);
        x.moveTo(0, -R * 0.24);
        x.lineTo(R * 0.12, -R * 0.4);
        x.stroke();
        x.restore();
      }
      antennae(x, species, c, 0.3, 0.46, "rgba(40,30,16,1)", null);
      const b = tailBase(c);
      x.fillStyle = "rgba(40,30,16,1)";
      x.beginPath();
      x.moveTo(b.x + R * 0.1, b.y - R * 0.08);
      x.lineTo(b.x + R * 0.42, b.y + R * 0.06);
      x.lineTo(b.x + R * 0.1, b.y + R * 0.14);
      x.closePath();
      x.fill();
      break;
    }
    case "alien": {
      const lit = mix(c.stateColor, [0.75, 1, 0.3], 0.5);
      const pulse = c.busy ? 0.6 + 0.4 * Math.sin(t * 9) : 0.85;
      antennae(x, species, c, 0.34, 0.56, css(mix(lit, WHITE, 0.3), pulse), css(lit, 0.9 * pulse));
      break;
    }
    case "chick": {
      // A tuft of three feathers on top, and stubby wings.
      const p = around(c, 0, 0.9);
      const bx = p.x;
      const by = topAt(species, c, bx) + R * 0.1;
      x.fillStyle = css(shade(c.color, 0.06));
      for (const k of [-1, 1, 0]) {
        earPath(x, bx + k * R * 0.05, by, R * 0.14, R * (k === 0 ? 0.34 : 0.26), k * R * 0.16 + p.side * R * 0.05, 0.2);
        x.fill();
      }
      const flap = Math.sin(t * (c.busy ? 10 : 2.6)) * (c.busy ? 0.3 : 0.08);
      sideWings(x, c, { ang: 1.36, y: ry * 0.05, w: 0.16, h: 0.3, rot: 0.55, flap, color: shade(c.color, 0.08), feathers: true });
      break;
    }
    case "dog": {
      // A short tail that wags (faster while it works).
      const b = tailBase(c);
      const wag = Math.sin(t * (c.busy ? 16 : 6)) * 0.4;
      x.save();
      x.translate(b.x + R * 0.05, b.y);
      x.rotate(wag - 0.2);
      x.strokeStyle = css(shade(c.color, 0.1));
      x.lineWidth = R * 0.13;
      x.lineCap = "round";
      x.beginPath();
      x.moveTo(0, 0);
      x.quadraticCurveTo(R * 0.34, -R * 0.04, R * 0.42, -R * 0.4);
      x.stroke();
      x.strokeStyle = css(mix(c.color, WHITE, 0.6));
      x.beginPath();
      x.moveTo(R * 0.41, -R * 0.33);
      x.lineTo(R * 0.42, -R * 0.4);
      x.stroke();
      x.restore();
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
    case "bunny":
    case "bear":
    case "dog": {
      // A lighter muzzle under the eyes.
      const k = species === "bear" ? 0.48 : 0.62;
      x.fillStyle = css(mix(c.color, WHITE, k), species === "bunny" ? 0.6 : 0.95);
      x.beginPath();
      x.ellipse(mid.x, mid.y + R * 0.36, rx * 0.36 * (0.55 + 0.45 * front), R * 0.26, 0, 0, Math.PI * 2);
      x.fill();
      if (species === "dog") {
        // A patch over one eye.
        const e = c.eyePos(1);
        const f = Math.max(0.3, c.eyeFacing(1));
        x.fillStyle = css(shade(c.color, 0.35), 0.85);
        x.beginPath();
        x.ellipse(e.x + R * 0.04, e.y - R * 0.04, c.eyeW * 1.25 * f, c.eyeW * 1.35, 0.3, 0, Math.PI * 2);
        x.fill();
      }
      break;
    }
    case "panda": {
      // Black patches around the eyes, leaning out and down.
      x.fillStyle = "rgba(30,30,34,1)";
      for (const sd of [-1, 1]) {
        const e = c.eyePos(sd);
        const f = Math.max(0.25, c.eyeFacing(sd));
        x.beginPath();
        x.ellipse(e.x + sd * R * 0.03, e.y + R * 0.04, c.eyeW * 1.2 * f, c.eyeW * 1.5, sd * -0.5, 0, Math.PI * 2);
        x.fill();
      }
      break;
    }
    case "penguin": {
      // The white face and belly.
      const w = rx * 0.7 * (0.62 + 0.38 * front);
      const g = x.createLinearGradient(0, -ry * 0.4, 0, ry);
      g.addColorStop(0, "rgba(255,255,255,1)");
      g.addColorStop(1, "rgba(226,232,240,1)");
      x.fillStyle = g;
      x.beginPath();
      x.ellipse(mid.x * 0.75, ry * 0.32, w, ry * 0.82, 0, 0, Math.PI * 2);
      for (const sd of [-1, 1]) {
        const e = c.eyePos(sd);
        x.moveTo(e.x + c.eyeW * 1.1, e.y - R * 0.06);
        x.ellipse(e.x, e.y - R * 0.06, c.eyeW * 1.1, c.eyeW * 1.15, 0, 0, Math.PI * 2);
      }
      x.fill("nonzero");
      break;
    }
    case "frog": {
      // A pale chin and belly, and two nostrils.
      x.fillStyle = css(mix(c.color, WHITE, 0.55), 0.9);
      x.beginPath();
      x.ellipse(mid.x * 0.6, ry * 0.72, rx * 0.62 * (0.7 + 0.3 * front), ry * 0.42, 0, 0, Math.PI * 2);
      x.fill();
      break;
    }
    case "dragon": {
      // Belly plates.
      const bx = mid.x * 0.5;
      const w = rx * 0.42 * (0.7 + 0.3 * front);
      x.fillStyle = "rgba(254,240,190,0.92)";
      x.beginPath();
      x.ellipse(bx, ry * 0.78, w, ry * 0.46, 0, 0, Math.PI * 2);
      x.fill();
      x.strokeStyle = "rgba(180,140,60,0.45)";
      x.lineWidth = R * 0.025;
      for (const y of [0.5, 0.68, 0.86]) {
        x.beginPath();
        x.moveTo(bx - w, ry * y + R * 0.04);
        x.quadraticCurveTo(bx, ry * y + R * 0.1, bx + w, ry * y + R * 0.04);
        x.stroke();
      }
      break;
    }
    case "octopus": {
      // Spots on the head, turning with it.
      x.fillStyle = css(mix(c.color, WHITE, 0.35), 0.75);
      for (const [a, y, r] of [[-0.75, -0.55, 0.09], [-0.45, -0.78, 0.06], [0.6, -0.62, 0.1], [0.95, -0.3, 0.07], [0.2, -0.86, 0.05]]) {
        const p = around(c, a, 0.85);
        if (p.facing < 0.1) continue;
        x.beginPath();
        x.ellipse(p.x, ry * y, R * r * (0.4 + 0.6 * p.facing), R * r, 0, 0, Math.PI * 2);
        x.fill();
      }
      break;
    }
    case "bee": {
      // Two dark stripes around the lower body.
      x.strokeStyle = "rgba(48,34,14,0.92)";
      x.lineWidth = R * 0.2;
      for (const y of [0.4, 0.86]) {
        x.beginPath();
        x.moveTo(-rx * 1.2, ry * y + R * 0.02);
        x.quadraticCurveTo(0, ry * y + R * 0.2, rx * 1.2, ry * y + R * 0.02);
        x.stroke();
      }
      break;
    }
    case "unicorn":
    case "chick": {
      // A soft shine on the cheeks.
      x.fillStyle = "rgba(255,255,255,0.18)";
      x.beginPath();
      x.ellipse(mid.x, mid.y + R * 0.34, rx * 0.4, R * 0.22, 0, 0, Math.PI * 2);
      x.fill();
      break;
    }
    case "mushroom": {
      // A cream face under the cap, a shadow under the rim, white spots on top.
      const rim = -ry * 0.34;
      x.fillStyle = "rgba(255,243,224,1)";
      x.fillRect(-rx * 2, rim, rx * 4, ry * 3);
      const sh = x.createRadialGradient(-rx * 0.4, rim, R * 0.2, 0, ry * 0.2, R * 1.4);
      sh.addColorStop(0, "rgba(255,255,255,0.25)");
      sh.addColorStop(0.6, "rgba(0,0,0,0)");
      sh.addColorStop(1, "rgba(120,80,40,0.35)");
      x.fillStyle = sh;
      x.fillRect(-rx * 2, rim, rx * 4, ry * 3);
      const ug = x.createLinearGradient(0, rim, 0, rim + R * 0.2);
      ug.addColorStop(0, "rgba(120,70,40,0.4)");
      ug.addColorStop(1, "rgba(120,70,40,0)");
      x.fillStyle = ug;
      x.fillRect(-rx * 2, rim, rx * 4, R * 0.2);
      x.fillStyle = "rgba(255,255,255,0.95)";
      for (const [a, y, r] of [[0, -0.8, 0.13], [-0.7, -0.62, 0.11], [0.72, -0.6, 0.12], [-1.2, -0.45, 0.07], [1.25, -0.44, 0.08], [0.36, -0.96, 0.06]]) {
        const p = around(c, a, 1.05);
        if (p.facing < 0.05) continue;
        x.beginPath();
        x.ellipse(p.x, ry * y, R * r * (0.35 + 0.65 * p.facing), R * r * 0.85, 0, 0, Math.PI * 2);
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
  drawFront(x, species, c);
}

/** Over the body but not clipped to it: the dog's floppy ears, the chick's shell. */
function drawFront(x: CanvasRenderingContext2D, species: Species, c: SpeciesCtx) {
  const { R, rx, ry, t } = c;
  if (species === "dog") {
    const order = c.yaw >= 0 ? [-1, 1] : [1, -1];
    for (const sd of order) {
      const p = around(c, sd * 1.02, 0.96);
      if (p.facing < -0.35) continue;
      const swing = Math.sin(t * 2.1 + sd) * 0.06;
      x.save();
      x.translate(p.x, -ry * 0.62);
      x.rotate(sd * (0.18 + swing));
      const ear = new Path2D();
      ear.moveTo(-R * 0.14, 0);
      ear.bezierCurveTo(-R * 0.3, R * 0.3, -R * 0.2, R * 0.72, R * 0.02, R * 0.74);
      ear.bezierCurveTo(R * 0.22, R * 0.72, R * 0.26, R * 0.3, R * 0.14, 0);
      ear.closePath();
      const g = x.createLinearGradient(0, 0, 0, R * 0.75);
      g.addColorStop(0, css(shade(c.color, 0.32)));
      g.addColorStop(1, css(shade(c.color, 0.22)));
      x.fillStyle = g;
      x.shadowColor = "rgba(0,0,0,0.18)";
      x.shadowBlur = R * 0.08;
      x.fill(ear);
      x.restore();
    }
  } else if (species === "chick") {
    // The bottom half of the egg it hatched from, with a zigzag edge.
    const w = rx * 1.06;
    const top = ry * 0.32;
    const shell = new Path2D();
    shell.moveTo(-w, top);
    const teeth = 7;
    for (let i = 0; i <= teeth * 2; i++) {
      const xx = -w + (i / (teeth * 2)) * w * 2;
      shell.lineTo(xx, top + (i % 2 ? -R * 0.12 : R * 0.02));
    }
    shell.bezierCurveTo(w * 1.02, ry * 0.9, w * 0.5, ry * 1.2, 0, ry * 1.18);
    shell.bezierCurveTo(-w * 0.5, ry * 1.2, -w * 1.02, ry * 0.9, -w, top);
    shell.closePath();
    const g = x.createRadialGradient(-w * 0.35, ry * 0.5, R * 0.1, 0, ry * 0.7, R * 1.3);
    g.addColorStop(0, "rgba(255,255,255,1)");
    g.addColorStop(0.7, "rgba(241,236,226,1)");
    g.addColorStop(1, "rgba(206,198,184,1)");
    x.fillStyle = g;
    x.fill(shell);
    x.strokeStyle = "rgba(160,150,136,0.7)";
    x.lineWidth = Math.max(0.8, R * 0.022);
    x.lineJoin = "round";
    x.stroke(shell);
    x.fillStyle = "rgba(190,180,160,0.5)";
    for (const [dx, dy, r] of [[-0.5, 0.7, 0.05], [0.3, 0.85, 0.04], [0.6, 0.6, 0.035]]) {
      x.beginPath();
      x.arc(w * dx, ry * dy, R * r, 0, Math.PI * 2);
      x.fill();
    }
  }
}

// ── Face details over the eyes (noses, whiskers, beak, mouths) ────────────────

/** A cat-like little mouth (the "w") hanging from (mx, my). */
function smallMouth(x: CanvasRenderingContext2D, mx: number, my: number, R: number, narrow: number, ink: string) {
  x.strokeStyle = ink;
  x.lineWidth = R * 0.026;
  x.lineCap = "round";
  x.beginPath();
  x.moveTo(mx, my);
  x.lineTo(mx, my + R * 0.035);
  x.moveTo(mx - R * 0.08 * narrow, my + R * 0.05);
  x.quadraticCurveTo(mx - R * 0.04 * narrow, my + R * 0.08, mx, my + R * 0.035);
  x.quadraticCurveTo(mx + R * 0.04 * narrow, my + R * 0.08, mx + R * 0.08 * narrow, my + R * 0.05);
  x.stroke();
}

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
    case "bunny": {
      const ny = mid.y + R * 0.2;
      x.fillStyle = "rgba(255,138,160,0.98)";
      x.beginPath();
      x.ellipse(mid.x, ny, R * 0.06 * narrow, R * 0.042, 0, 0, Math.PI * 2);
      x.fill();
      smallMouth(x, mid.x, ny + R * 0.04, R, narrow, inkOn(c.color, 0.55));
      // Two buck teeth.
      x.fillStyle = "rgba(255,255,255,1)";
      x.strokeStyle = "rgba(0,0,0,0.18)";
      x.lineWidth = R * 0.012;
      x.beginPath();
      x.roundRect(mid.x - R * 0.05 * narrow, ny + R * 0.095, R * 0.1 * narrow, R * 0.075, R * 0.015);
      x.fill();
      x.stroke();
      x.beginPath();
      x.moveTo(mid.x, ny + R * 0.095);
      x.lineTo(mid.x, ny + R * 0.17);
      x.stroke();
      break;
    }
    case "bear":
    case "panda":
    case "dog": {
      const ny = mid.y + R * (species === "dog" ? 0.24 : 0.22);
      const nw = species === "dog" ? 0.1 : 0.08;
      const nose = x.createRadialGradient(mid.x - R * 0.02, ny - R * 0.025, 0, mid.x, ny, R * nw * 1.1);
      nose.addColorStop(0, "rgba(90,74,70,1)");
      nose.addColorStop(1, "rgba(24,18,18,1)");
      x.fillStyle = nose;
      x.beginPath();
      x.ellipse(mid.x, ny, R * nw * narrow, R * nw * 0.68, 0, 0, Math.PI * 2);
      x.fill();
      x.fillStyle = "rgba(255,255,255,0.6)";
      x.beginPath();
      x.ellipse(mid.x - R * 0.025 * narrow, ny - R * 0.025, R * 0.022, R * 0.012, 0, 0, Math.PI * 2);
      x.fill();
      smallMouth(x, mid.x, ny + R * 0.05, R, narrow, "rgba(40,26,22,0.65)");
      if (species === "dog") {
        // The tongue out.
        x.fillStyle = "rgba(244,114,142,1)";
        x.beginPath();
        x.ellipse(mid.x, ny + R * 0.16, R * 0.055 * narrow, R * 0.07, 0, 0, Math.PI);
        x.fill();
      }
      break;
    }
    case "penguin":
    case "chick": {
      // A small beak, upper and lower halves.
      const by = mid.y + R * (species === "chick" ? 0.16 : 0.15);
      const w = R * (species === "chick" ? 0.1 : 0.12) * narrow;
      x.fillStyle = "rgba(251,146,60,1)";
      x.beginPath();
      x.moveTo(mid.x - w, by);
      x.quadraticCurveTo(mid.x, by - R * 0.07, mid.x + w, by);
      x.lineTo(mid.x, by + R * 0.08);
      x.closePath();
      x.fill();
      x.fillStyle = "rgba(234,88,12,1)";
      x.beginPath();
      x.moveTo(mid.x - w * 0.7, by + R * 0.02);
      x.lineTo(mid.x + w * 0.7, by + R * 0.02);
      x.lineTo(mid.x, by + R * 0.11);
      x.closePath();
      x.fill();
      break;
    }
    case "frog": {
      // A wide smile and two nostrils.
      x.strokeStyle = inkOn(c.color, 0.6);
      x.lineWidth = R * 0.035;
      x.lineCap = "round";
      x.beginPath();
      x.moveTo(mid.x - rx * 0.4 * narrow, mid.y + R * 0.34);
      x.quadraticCurveTo(mid.x, mid.y + R * 0.56, mid.x + rx * 0.4 * narrow, mid.y + R * 0.34);
      x.stroke();
      x.fillStyle = inkOn(c.color, 0.45);
      for (const sd of [-1, 1]) {
        x.beginPath();
        x.ellipse(mid.x + sd * R * 0.07 * narrow, mid.y + R * 0.22, R * 0.02, R * 0.014, 0, 0, Math.PI * 2);
        x.fill();
      }
      break;
    }
    case "dragon": {
      x.fillStyle = inkOn(c.color, 0.5);
      for (const sd of [-1, 1]) {
        x.beginPath();
        x.ellipse(mid.x + sd * R * 0.07 * narrow, mid.y + R * 0.22, R * 0.024, R * 0.016, sd * 0.4, 0, Math.PI * 2);
        x.fill();
      }
      x.strokeStyle = inkOn(c.color, 0.6);
      x.lineWidth = R * 0.03;
      x.lineCap = "round";
      x.beginPath();
      x.moveTo(mid.x - R * 0.13 * narrow, mid.y + R * 0.32);
      x.quadraticCurveTo(mid.x, mid.y + R * 0.4, mid.x + R * 0.13 * narrow, mid.y + R * 0.32);
      x.stroke();
      // A tiny fang.
      x.fillStyle = "rgba(255,255,255,1)";
      x.beginPath();
      x.moveTo(mid.x + R * 0.05 * narrow, mid.y + R * 0.355);
      x.lineTo(mid.x + R * 0.1 * narrow, mid.y + R * 0.35);
      x.lineTo(mid.x + R * 0.075 * narrow, mid.y + R * 0.42);
      x.closePath();
      x.fill();
      break;
    }
    case "octopus":
    case "bee":
    case "unicorn":
    case "mushroom":
    case "alien": {
      x.strokeStyle = species === "mushroom" ? "rgba(90,50,30,0.65)" : inkOn(c.color, 0.6);
      x.lineWidth = R * 0.03;
      x.lineCap = "round";
      const w = R * (species === "alien" ? 0.07 : 0.1) * narrow;
      const my = mid.y + R * (species === "alien" ? 0.36 : 0.3);
      x.beginPath();
      x.moveTo(mid.x - w, my);
      x.quadraticCurveTo(mid.x, my + R * 0.08, mid.x + w, my);
      x.stroke();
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
