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
  yaw: number;
  /** Seconds, for sways and wobbles. */
  t: number;
  /** Body colour, 0…1. */
  color: readonly [number, number, number];
  /** The state's colour (antenna light), 0…1. */
  stateColor: readonly [number, number, number];
  /** Busy (thinking / working): the antenna blinks, the slime bubbles more. */
  busy: boolean;
  /** Eye centre for side -1 / 1 (owl's face discs). */
  eyePos: (sd: number) => { x: number; y: number };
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

// ── Parts behind the body (ears, tails, wings, antenna) ───────────────────────

function triangle(x: CanvasRenderingContext2D, a: [number, number], b: [number, number], c: [number, number], round: number) {
  // A triangle with softly rounded corners.
  const pts = [a, b, c];
  x.beginPath();
  for (let i = 0; i < 3; i++) {
    const p = pts[i];
    const n = pts[(i + 1) % 3];
    const mx = (p[0] + n[0]) / 2;
    const my = (p[1] + n[1]) / 2;
    if (i === 0) x.moveTo(mx, my);
    x.arcTo(n[0], n[1], (n[0] + pts[(i + 2) % 3][0]) / 2, (n[1] + pts[(i + 2) % 3][1]) / 2, round);
  }
  x.closePath();
}

export function drawBehind(x: CanvasRenderingContext2D, species: Species, c: SpeciesCtx) {
  const { R, rx, ry, yaw, t } = c;
  const shift = Math.sin(yaw) * rx * 0.45;
  x.save();
  switch (species) {
    case "cat":
    case "fox": {
      const fox = species === "fox";
      // Tail first (lowest), swaying.
      const sway = Math.sin(t * 1.9) * 0.22;
      x.save();
      x.translate(rx * 0.72, ry * 0.55);
      x.rotate(-0.5 + sway);
      if (fox) {
        // Bushy tail with a white tip.
        x.beginPath();
        x.ellipse(R * 0.42, -R * 0.12, R * 0.52, R * 0.24, -0.35, 0, Math.PI * 2);
        x.fillStyle = css(shade(c.color, 0.06));
        x.fill();
        x.beginPath();
        x.ellipse(R * 0.82, -R * 0.27, R * 0.18, R * 0.15, -0.35, 0, Math.PI * 2);
        x.fillStyle = "rgba(255,255,255,0.96)";
        x.fill();
      } else {
        x.lineCap = "round";
        x.lineWidth = R * 0.15;
        x.strokeStyle = css(shade(c.color, 0.12));
        x.beginPath();
        x.moveTo(0, 0);
        x.bezierCurveTo(R * 0.45, R * 0.05, R * 0.55, -R * 0.45, R * 0.3, -R * 0.62);
        x.stroke();
      }
      x.restore();

      // Ears.
      const tall = fox ? 1.42 : 1.26;
      for (const sd of [-1, 1]) {
        const bx = sd * rx * 0.58 + shift;
        const outer: [number, number] = [bx + sd * rx * 0.36, -ry * 0.42];
        const inner: [number, number] = [bx - sd * rx * 0.3, -ry * 0.72];
        const tip: [number, number] = [bx + sd * rx * 0.2, -ry * tall];
        x.fillStyle = css(shade(c.color, 0.08));
        triangle(x, outer, tip, inner, R * 0.08);
        x.fill();
        // Inner ear.
        const k = 0.55;
        const cxm = (outer[0] + tip[0] + inner[0]) / 3;
        const cym = (outer[1] + tip[1] + inner[1]) / 3;
        const s = (p: [number, number]): [number, number] => [cxm + (p[0] - cxm) * k, cym + (p[1] - cym) * k + R * 0.04];
        x.fillStyle = fox ? "rgba(255,255,255,0.9)" : "rgba(255,150,170,0.75)";
        triangle(x, s(outer), s(tip), s(inner), R * 0.05);
        x.fill();
        if (fox) {
          // Dark ear tips.
          x.save();
          triangle(x, outer, tip, inner, R * 0.08);
          x.clip();
          x.fillStyle = "rgba(40,24,18,0.85)";
          x.beginPath();
          x.arc(tip[0], tip[1], R * 0.17, 0, Math.PI * 2);
          x.fill();
          x.restore();
        }
      }
      break;
    }
    case "owl": {
      // Wings at the sides, flapping a little.
      const flap = Math.sin(t * (c.busy ? 9 : 2.2)) * (c.busy ? 0.16 : 0.06);
      for (const sd of [-1, 1]) {
        x.save();
        x.translate(sd * rx * 0.86, ry * 0.12);
        x.rotate(sd * (0.18 + flap));
        x.beginPath();
        x.ellipse(sd * R * 0.12, R * 0.12, R * 0.22, R * 0.5, 0, 0, Math.PI * 2);
        x.fillStyle = css(shade(c.color, 0.22));
        x.fill();
        x.restore();
      }
      // Ear tufts.
      for (const sd of [-1, 1]) {
        const bx = sd * rx * 0.5 + shift;
        triangle(x, [bx - sd * rx * 0.22, -ry * 0.7], [bx + sd * rx * 0.38, -ry * 1.22], [bx + sd * rx * 0.26, -ry * 0.62], R * 0.06);
        x.fillStyle = css(shade(c.color, 0.2));
        x.fill();
      }
      break;
    }
    case "robot": {
      // Antenna with a light that blinks while busy.
      const top = -ry * ROBOT_BOX.h;
      x.strokeStyle = css(shade(c.color, 0.35));
      x.lineWidth = R * 0.06;
      x.lineCap = "round";
      x.beginPath();
      x.moveTo(shift * 0.6, top);
      x.lineTo(shift * 0.6, top - R * 0.36);
      x.stroke();
      const on = c.busy ? 0.55 + 0.45 * Math.sin(t * 10) : 0.85;
      const light = mix(c.stateColor, [1, 0.35, 0.35], c.busy ? 0 : 0.6);
      x.shadowColor = css(light, 0.9);
      x.shadowBlur = R * 0.3 * on;
      x.fillStyle = css(mix(light, WHITE, 0.15), on);
      x.beginPath();
      x.arc(shift * 0.6, top - R * 0.4, R * 0.1, 0, Math.PI * 2);
      x.fill();
      x.shadowBlur = 0;
      // Side bolts.
      for (const sd of [-1, 1]) {
        x.fillStyle = css(shade(c.color, 0.3));
        x.beginPath();
        x.roundRect(sd * rx * ROBOT_BOX.w - (sd > 0 ? 0 : R * 0.14), -R * 0.17, R * 0.14, R * 0.34, R * 0.05);
        x.fill();
      }
      break;
    }
  }
  x.restore();
}

// ── Over the body, under the eyes (clipped to the body) ───────────────────────

export function drawOverBody(x: CanvasRenderingContext2D, body: Path2D, species: Species, c: SpeciesCtx) {
  const { R, rx, ry, yaw, t } = c;
  const shift = Math.sin(yaw) * rx * 0.8;
  x.save();
  x.clip(body);
  switch (species) {
    case "fox": {
      // White cheeks and muzzle.
      x.fillStyle = "rgba(255,255,255,0.94)";
      x.beginPath();
      x.ellipse(shift - rx * 0.3, ry * 0.45, rx * 0.45, ry * 0.5, 0.3, 0, Math.PI * 2);
      x.ellipse(shift + rx * 0.3, ry * 0.45, rx * 0.45, ry * 0.5, -0.3, 0, Math.PI * 2);
      x.fill();
      break;
    }
    case "cat": {
      // A lighter muzzle and forehead stripes.
      x.fillStyle = "rgba(255,255,255,0.35)";
      x.beginPath();
      x.ellipse(shift, ry * 0.42, rx * 0.42, ry * 0.32, 0, 0, Math.PI * 2);
      x.fill();
      x.strokeStyle = css(shade(c.color, 0.22), 0.7);
      x.lineWidth = R * 0.05;
      x.lineCap = "round";
      for (const dx of [-0.16, 0, 0.16]) {
        x.beginPath();
        x.moveTo(shift * 0.7 + rx * dx, -ry * 0.9);
        x.lineTo(shift * 0.7 + rx * dx * 0.8, -ry * 0.62);
        x.stroke();
      }
      break;
    }
    case "owl": {
      // Pale belly with feather marks, and the facial discs around the eyes.
      x.fillStyle = css(mix(c.color, WHITE, 0.55));
      x.beginPath();
      x.ellipse(shift * 0.4, ry * 0.7, rx * 0.58, ry * 0.55, 0, 0, Math.PI * 2);
      x.fill();
      x.strokeStyle = css(shade(c.color, 0.15), 0.55);
      x.lineWidth = R * 0.035;
      x.lineCap = "round";
      for (const [dx, dy] of [[-0.22, 0.48], [0.22, 0.48], [0, 0.66], [-0.3, 0.8], [0.3, 0.8]]) {
        const px = shift * 0.4 + rx * dx;
        const py = ry * dy;
        x.beginPath();
        x.moveTo(px - R * 0.06, py - R * 0.03);
        x.lineTo(px, py + R * 0.02);
        x.lineTo(px + R * 0.06, py - R * 0.03);
        x.stroke();
      }
      x.fillStyle = css(mix(c.color, WHITE, 0.72));
      for (const sd of [-1, 1]) {
        const p = c.eyePos(sd);
        x.beginPath();
        x.arc(p.x, p.y, c.eyeW * 1.25, 0, Math.PI * 2);
        x.fill();
      }
      break;
    }
    case "robot": {
      // The screen the eyes glow on.
      const w = rx * 0.78;
      const top = -ry * 0.6;
      const bottom = ry * 0.42;
      const g = x.createLinearGradient(0, top, 0, bottom);
      g.addColorStop(0, "rgba(10,16,28,0.95)");
      g.addColorStop(1, "rgba(18,26,40,0.95)");
      x.fillStyle = g;
      x.beginPath();
      x.roundRect(shift * 0.55 - w, top, w * 2, bottom - top, R * 0.2);
      x.fill();
      // Scan lines.
      x.fillStyle = "rgba(255,255,255,0.035)";
      for (let y = top + R * 0.04; y < bottom; y += R * 0.08) x.fillRect(shift * 0.55 - w, y, w * 2, R * 0.02);
      // Glass glare.
      x.fillStyle = "rgba(255,255,255,0.08)";
      x.beginPath();
      x.roundRect(shift * 0.55 - w + R * 0.06, top + R * 0.05, w * 0.7, R * 0.08, R * 0.04);
      x.fill();
      break;
    }
    case "slime": {
      // Jelly: a darker core, bubbles rising, a big glossy highlight.
      const core = x.createRadialGradient(0, ry * 0.4, R * 0.1, 0, ry * 0.3, R * 1.2);
      core.addColorStop(0, css(shade(c.color, 0.25), 0.45));
      core.addColorStop(1, css(c.color, 0));
      x.fillStyle = core;
      x.fill(body);
      const n = c.busy ? 6 : 4;
      for (let i = 0; i < n; i++) {
        const phase = (t * (c.busy ? 0.55 : 0.3) + i / n) % 1;
        const bx = Math.sin(i * 2.4 + t * 0.7) * rx * 0.55;
        const by = ry * 0.75 - phase * ry * 1.4;
        x.fillStyle = `rgba(255,255,255,${0.32 * (1 - phase)})`;
        x.beginPath();
        x.arc(bx, by, R * (0.035 + (i % 3) * 0.018), 0, Math.PI * 2);
        x.fill();
      }
      x.fillStyle = "rgba(255,255,255,0.4)";
      x.beginPath();
      x.ellipse(-rx * 0.42, -ry * 0.42, R * 0.2, R * 0.1, -0.7, 0, Math.PI * 2);
      x.fill();
      break;
    }
    case "ghost": {
      // A soft inner glow.
      const g = x.createRadialGradient(0, -ry * 0.2, R * 0.1, 0, 0, R * 1.3);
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
  const { R, rx, ry, yaw } = c;
  const shift = Math.sin(yaw) * rx * 0.8;
  const front = Math.cos(yaw);
  if (front < 0.2) return;
  x.save();
  x.globalAlpha *= Math.min(1, (front - 0.2) * 3);
  switch (species) {
    case "cat": {
      const ny = ry * 0.24;
      x.fillStyle = "rgba(255,130,155,0.95)";
      triangle(x, [shift - R * 0.07, ny - R * 0.04], [shift + R * 0.07, ny - R * 0.04], [shift, ny + R * 0.05], R * 0.03);
      x.fill();
      x.strokeStyle = inkOn(c.color, 0.6);
      x.lineWidth = R * 0.03;
      x.lineCap = "round";
      x.beginPath();
      x.moveTo(shift - R * 0.11, ny + R * 0.1);
      x.quadraticCurveTo(shift - R * 0.05, ny + R * 0.15, shift, ny + R * 0.07);
      x.quadraticCurveTo(shift + R * 0.05, ny + R * 0.15, shift + R * 0.11, ny + R * 0.1);
      x.stroke();
      x.strokeStyle = inkOn(c.color, 0.45);
      x.lineWidth = R * 0.022;
      for (const sd of [-1, 1]) {
        for (const k of [-1, 0, 1]) {
          x.beginPath();
          x.moveTo(shift + sd * rx * 0.36, ny + R * 0.06 + k * R * 0.05);
          x.lineTo(shift + sd * rx * 1.08, ny + k * R * 0.13);
          x.stroke();
        }
      }
      break;
    }
    case "fox": {
      x.fillStyle = "rgba(30,20,18,0.92)";
      x.beginPath();
      x.ellipse(shift, ry * 0.28, R * 0.075, R * 0.055, 0, 0, Math.PI * 2);
      x.fill();
      break;
    }
    case "owl": {
      // Beak between the eyes.
      const p1 = c.eyePos(-1);
      const p2 = c.eyePos(1);
      const bx = (p1.x + p2.x) / 2;
      const by = (p1.y + p2.y) / 2 + R * 0.08;
      x.fillStyle = "rgba(245,166,35,0.98)";
      triangle(x, [bx - R * 0.08, by - R * 0.05], [bx + R * 0.08, by - R * 0.05], [bx, by + R * 0.13], R * 0.03);
      x.fill();
      break;
    }
    case "robot": {
      // An LED mouth.
      const g = eyeGlow("robot", c)!;
      x.shadowColor = g.glow;
      x.shadowBlur = R * 0.12;
      x.fillStyle = g.ink;
      x.beginPath();
      x.roundRect(shift * 0.55 - R * 0.14, ry * 0.2, R * 0.28, R * 0.045, R * 0.02);
      x.fill();
      break;
    }
    case "ghost": {
      x.fillStyle = inkOn(c.color, 0.75);
      x.beginPath();
      x.ellipse(shift, ry * 0.3, R * 0.06, R * 0.08, 0, 0, Math.PI * 2);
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
