// The seasonal looks (seasons.ts), drawn like the rest of the identity: one
// thin line in the season's accent. A small emblem per season (Início and
// Ajustes), a fine illustrated strip along the top of the open panel, and the
// particles — only on the special day itself. One canvas for the whole app,
// moved into each new panel so the animation never restarts; 30 fps at most,
// and it sleeps while the panel is closed or the window hidden.

import { h } from "../views/dom";
import type { SeasonId } from "./seasons";

// ── Particles ───────────────────────────────────────────────────────────────

interface P {
  x: number;
  y: number;
  vx: number;
  vy: number;
  r: number;
  a: number; // opacity
  rot: number;
  vr: number;
  life: number; // seconds left (fireworks), Infinity otherwise
  color: string;
  kind: number;
  phase: number;
}

const rand = (a: number, b: number) => a + Math.random() * (b - a);
const pick = <T,>(list: readonly T[]) => list[Math.floor(Math.random() * list.length)];

const PALETTE: Record<SeasonId, string[]> = {
  natal: ["#ffffff"],
  anonovo: ["#facc15", "#fde68a", "#ffffff", "#f472b6", "#60a5fa"],
  carnaval: ["#ec4899", "#a855f7", "#facc15", "#22c55e", "#38bdf8", "#f97316"],
  pascoa: ["#f9a8d4", "#a7f3d0", "#fde68a", "#c4b5fd", "#bae6fd"],
  junina: ["#fb923c", "#f97316", "#facc15", "#fde047"],
  halloween: ["#f97316", "#a855f7", "#fb923c"],
  aniversario: ["#f472b6", "#60a5fa", "#facc15", "#34d399", "#a78bfa", "#fb7185"],
};

class Fx {
  canvas: HTMLCanvasElement;
  ctx: CanvasRenderingContext2D | null;
  season: SeasonId | null = null;
  parts: P[] = [];
  w = 0;
  h = 0;
  dpr = 1;
  last = 0;
  raf = 0;
  nextBurst = 0;
  nextSpawn = 0;
  observer: ResizeObserver;

  constructor() {
    this.canvas = h("canvas", { class: "season-canvas" }) as HTMLCanvasElement;
    this.ctx = this.canvas.getContext("2d");
    this.observer = new ResizeObserver(() => this.resize());
    this.observer.observe(this.canvas);
    document.addEventListener("visibilitychange", () => this.wake());
  }

  resize() {
    const r = this.canvas.getBoundingClientRect();
    this.dpr = Math.min(2, window.devicePixelRatio || 1);
    this.w = r.width;
    this.h = r.height;
    this.canvas.width = Math.max(1, Math.round(r.width * this.dpr));
    this.canvas.height = Math.max(1, Math.round(r.height * this.dpr));
  }

  setSeason(s: SeasonId | null) {
    if (s === this.season) return;
    this.season = s;
    this.parts = [];
    this.nextBurst = 0;
    this.wake();
  }

  wake() {
    if (!this.raf && this.season && this.canvas.isConnected && !document.hidden) {
      this.last = performance.now();
      this.raf = requestAnimationFrame((t) => this.frame(t));
    }
  }

  /** How many particles of the season float at once. */
  target(): number {
    const area = (this.w * this.h) / 100_000;
    switch (this.season) {
      case "natal": return Math.round(30 * area);
      case "carnaval": return Math.round(26 * area);
      case "aniversario": return Math.round(18 * area);
      case "pascoa": return Math.round(18 * area);
      case "junina": return Math.round(30 * area);
      case "halloween": return Math.round(16 * area);
      case "anonovo": return Math.round(22 * area);
      default: return 0;
    }
  }

  spawn(initial: boolean): P {
    const s = this.season!;
    const W = this.w;
    const H = this.h;
    const color = pick(PALETTE[s]);
    const base: P = { x: rand(0, W), y: initial ? rand(0, H) : -10, vx: 0, vy: 0, r: 2, a: 1, rot: rand(0, 6.28), vr: 0, life: Infinity, color, kind: 0, phase: rand(0, 6.28) };
    switch (s) {
      case "natal": {
        // Near flakes are bigger, faster and brighter: a little depth.
        const z = Math.random();
        return { ...base, r: 0.8 + z * 2.4, vy: 14 + z * 30, vx: rand(-6, 6), a: 0.3 + z * 0.5, kind: z > 0.9 ? 1 : 0, vr: rand(-0.6, 0.6) };
      }
      case "carnaval":
        return { ...base, r: rand(2.5, 4.5), vy: rand(25, 55), vx: rand(-15, 15), vr: rand(-4, 4), a: 0.9, kind: Math.random() < 0.12 ? 1 : 0 };
      case "aniversario":
        // A few balloons at a time; the rest is confetti.
        if (this.count(1) < 5 && Math.random() < 0.3) return { ...base, y: initial ? rand(H * 0.4, H) : H + 30, r: rand(9, 13), vy: -rand(16, 28), vx: rand(-4, 4), a: 0.8, kind: 1 };
        return { ...base, r: rand(2, 4), vy: rand(22, 45), vx: rand(-12, 12), vr: rand(-4, 4), a: 0.9 };
      case "pascoa":
        return { ...base, r: rand(3, 5.5), vy: rand(10, 20), vx: rand(-8, 8), vr: rand(-1, 1), a: 0.55, kind: Math.random() < 0.4 ? 1 : 0 };
      case "junina":
        // Embers rising from the bottom.
        return { ...base, y: initial ? rand(H * 0.3, H) : H + 5, r: rand(0.8, 2.2), vy: -rand(18, 45), vx: rand(-8, 8), a: rand(0.5, 1), life: rand(2.5, 6) };
      case "halloween":
        if (this.count(1) < 4 && Math.random() < 0.4) return { ...base, x: initial ? rand(0, W) : -20, y: rand(10, H * 0.55), r: rand(7, 12), vx: rand(25, 55), vy: rand(-4, 4), a: 0.8, kind: 1, color: "#1c1326" };
        return { ...base, y: initial ? rand(0, H) : H + 5, r: rand(0.8, 2), vy: -rand(8, 20), vx: rand(-5, 5), a: rand(0.4, 0.9), life: rand(3, 7) };
      case "anonovo":
        return { ...base, r: rand(0.8, 1.8), vy: rand(6, 16), vx: rand(-4, 4), a: rand(0.4, 0.9), kind: 2 };
    }
    return base;
  }

  count(kind: number): number {
    let n = 0;
    for (const p of this.parts) if (p.kind === kind) n++;
    return n;
  }

  /** New Year: a rocket bursting into a ring of sparks. */
  burst() {
    const cx = rand(this.w * 0.15, this.w * 0.85);
    const cy = rand(this.h * 0.12, this.h * 0.45);
    const color = pick(PALETTE.anonovo);
    const n = 46;
    const speed = rand(70, 120);
    for (let i = 0; i < n; i++) {
      const ang = (i / n) * Math.PI * 2 + rand(-0.05, 0.05);
      const v = speed * rand(0.75, 1.05);
      this.parts.push({ x: cx, y: cy, vx: Math.cos(ang) * v, vy: Math.sin(ang) * v, r: rand(1.1, 1.9), a: 1, rot: 0, vr: 0, life: rand(1.1, 1.7), color, kind: 3, phase: 0 });
    }
  }

  frame(t: number) {
    this.raf = 0;
    if (!this.season || !this.canvas.isConnected || document.hidden || !this.ctx) return;
    const dt = Math.min(0.05, (t - this.last) / 1000);
    // 30 fps is plenty for drifting things.
    if (t - this.last < 31) {
      this.raf = requestAnimationFrame((tt) => this.frame(tt));
      return;
    }
    this.last = t;
    if (!this.w) this.resize();
    const ctx = this.ctx;
    ctx.setTransform(this.dpr, 0, 0, this.dpr, 0, 0);
    ctx.clearRect(0, 0, this.w, this.h);

    // Keep the season's crowd.
    const want = this.target();
    const floating = this.parts.filter((p) => p.kind !== 3).length;
    if (floating < want) {
      const initial = this.parts.length === 0;
      for (let i = 0; i < (initial ? want : Math.min(2, want - floating)); i++) this.parts.push(this.spawn(initial));
    }
    if (this.season === "anonovo" && t > this.nextBurst) {
      this.burst();
      this.nextBurst = t + rand(1100, 2200);
    }

    const keep: P[] = [];
    for (const p of this.parts) {
      p.phase += dt;
      p.rot += p.vr * dt;
      if (p.kind === 3) {
        p.vy += 60 * dt; // gravity
        p.vx *= 0.985;
        p.vy *= 0.985;
      }
      const sway = this.season === "natal" || this.season === "pascoa" ? Math.sin(p.phase * 1.3) * 10 : 0;
      p.x += (p.vx + sway) * dt;
      p.y += p.vy * dt;
      if (Number.isFinite(p.life)) {
        p.life -= dt;
        if (p.life <= 0) continue;
      }
      if (p.y > this.h + 30 || p.y < -40 || p.x < -40 || p.x > this.w + 40) continue;
      this.draw(ctx, p);
      keep.push(p);
    }
    this.parts = keep;
    this.raf = requestAnimationFrame((tt) => this.frame(tt));
  }

  draw(ctx: CanvasRenderingContext2D, p: P) {
    const fade = Number.isFinite(p.life) ? Math.min(1, p.life / 0.6) : 1;
    ctx.globalAlpha = p.a * fade;
    ctx.fillStyle = p.color;
    ctx.strokeStyle = p.color;
    switch (this.season) {
      case "natal":
        if (p.kind === 1) {
          // A six-armed flake.
          ctx.save();
          ctx.translate(p.x, p.y);
          ctx.rotate(p.rot);
          ctx.lineWidth = 0.9;
          ctx.beginPath();
          for (let i = 0; i < 6; i++) {
            ctx.moveTo(0, 0);
            ctx.lineTo(0, -p.r * 2.2);
            ctx.rotate(Math.PI / 3);
          }
          ctx.stroke();
          ctx.restore();
        } else {
          ctx.beginPath();
          ctx.arc(p.x, p.y, p.r, 0, Math.PI * 2);
          ctx.fill();
        }
        break;
      case "carnaval":
      case "aniversario":
        if (p.kind === 1 && this.season === "aniversario") {
          // A balloon on a string.
          ctx.beginPath();
          ctx.ellipse(p.x, p.y, p.r * 0.82, p.r, 0, 0, Math.PI * 2);
          ctx.fill();
          ctx.globalAlpha *= 0.35;
          ctx.fillStyle = "#fff";
          ctx.beginPath();
          ctx.ellipse(p.x - p.r * 0.3, p.y - p.r * 0.35, p.r * 0.18, p.r * 0.28, -0.5, 0, Math.PI * 2);
          ctx.fill();
          ctx.globalAlpha = p.a * 0.6;
          ctx.strokeStyle = "rgba(255,255,255,0.5)";
          ctx.lineWidth = 0.7;
          ctx.beginPath();
          ctx.moveTo(p.x, p.y + p.r);
          ctx.quadraticCurveTo(p.x + Math.sin(p.phase * 2) * 4, p.y + p.r + 10, p.x, p.y + p.r + 20);
          ctx.stroke();
        } else if (p.kind === 1) {
          // A streamer.
          ctx.lineWidth = 1.6;
          ctx.beginPath();
          for (let i = 0; i <= 10; i++) {
            const yy = p.y + i * 3.2;
            const xx = p.x + Math.sin(p.phase * 3 + i * 0.9) * 4;
            if (i === 0) ctx.moveTo(xx, yy);
            else ctx.lineTo(xx, yy);
          }
          ctx.stroke();
        } else {
          // Confetti: a little card turning over.
          ctx.save();
          ctx.translate(p.x, p.y);
          ctx.rotate(p.rot);
          ctx.scale(1, Math.cos(p.phase * 5));
          ctx.fillRect(-p.r, -p.r * 0.6, p.r * 2, p.r * 1.2);
          ctx.restore();
        }
        break;
      case "pascoa":
        if (p.kind === 1) {
          // A little egg.
          ctx.save();
          ctx.translate(p.x, p.y);
          ctx.rotate(Math.sin(p.phase) * 0.4);
          ctx.beginPath();
          ctx.ellipse(0, 0, p.r * 0.8, p.r * 1.05, 0, 0, Math.PI * 2);
          ctx.fill();
          ctx.restore();
        } else {
          // A petal.
          ctx.save();
          ctx.translate(p.x, p.y);
          ctx.rotate(p.rot);
          ctx.beginPath();
          ctx.ellipse(0, 0, p.r, p.r * 0.45, 0, 0, Math.PI * 2);
          ctx.fill();
          ctx.restore();
        }
        break;
      case "halloween":
        if (p.kind === 1) {
          // A bat, flapping.
          const flap = Math.sin(p.phase * 14);
          ctx.save();
          ctx.translate(p.x, p.y + Math.sin(p.phase * 3) * 3);
          ctx.fillStyle = "#0b0712";
          ctx.globalAlpha = 0.85;
          ctx.beginPath();
          ctx.moveTo(0, 0);
          ctx.quadraticCurveTo(-p.r * 0.6, -p.r * (0.2 + 0.6 * flap), -p.r * 1.3, -p.r * 0.1 * flap);
          ctx.quadraticCurveTo(-p.r * 0.7, p.r * 0.1, -p.r * 0.35, p.r * 0.35);
          ctx.quadraticCurveTo(0, p.r * 0.15, p.r * 0.35, p.r * 0.35);
          ctx.quadraticCurveTo(p.r * 0.7, p.r * 0.1, p.r * 1.3, -p.r * 0.1 * flap);
          ctx.quadraticCurveTo(p.r * 0.6, -p.r * (0.2 + 0.6 * flap), 0, 0);
          ctx.fill();
          ctx.restore();
        } else {
          ctx.shadowColor = p.color;
          ctx.shadowBlur = 6;
          ctx.beginPath();
          ctx.arc(p.x, p.y, p.r, 0, Math.PI * 2);
          ctx.fill();
          ctx.shadowBlur = 0;
        }
        break;
      case "junina":
        ctx.shadowColor = p.color;
        ctx.shadowBlur = 8;
        ctx.beginPath();
        ctx.arc(p.x + Math.sin(p.phase * 4) * 2, p.y, p.r, 0, Math.PI * 2);
        ctx.fill();
        ctx.shadowBlur = 0;
        break;
      case "anonovo":
        if (p.kind === 3) {
          ctx.shadowColor = p.color;
          ctx.shadowBlur = 6;
          ctx.beginPath();
          ctx.arc(p.x, p.y, p.r, 0, Math.PI * 2);
          ctx.fill();
          ctx.shadowBlur = 0;
        } else {
          // A gold twinkle.
          const s = p.r * (1.6 + Math.sin(p.phase * 4) * 0.8);
          ctx.globalAlpha = p.a * (0.5 + 0.5 * Math.sin(p.phase * 3));
          ctx.beginPath();
          ctx.moveTo(p.x, p.y - s * 2);
          ctx.lineTo(p.x + s * 0.4, p.y);
          ctx.lineTo(p.x, p.y + s * 2);
          ctx.lineTo(p.x - s * 0.4, p.y);
          ctx.closePath();
          ctx.fill();
        }
        break;
    }
    ctx.globalAlpha = 1;
  }
}

let fx: Fx | null = null;

/** The season's canvas, inside `panel` (moved there, never rebuilt). */
export function attachSeasonCanvas(panel: HTMLElement, season: SeasonId | null) {
  if (!season) {
    fx?.setSeason(null);
    fx?.canvas.remove();
    return;
  }
  if (typeof ResizeObserver === "undefined" || typeof requestAnimationFrame === "undefined") return;
  fx ??= new Fx();
  if (fx.canvas.parentElement !== panel) panel.append(fx.canvas);
  fx.setSeason(season);
  fx.wake();
}

// ── Line art: emblems and the strip ─────────────────────────────────────────
// Every mark is one stroke of currentColor (the season's accent), 24 units
// high, round caps; nothing filled, nothing in a second colour.

/** A 24×24 emblem per season. */
const EMBLEM: Record<SeasonId, string> = {
  natal: `<path d="M12 2.8 L6.4 10.6 H9 L5 16.6 H19 L15 10.6 H17.6 Z"/><path d="M12 16.6 V21"/><path d="M9.6 13.4 h0.01 M14.2 12.2 h0.01 M12 7.6 h0.01"/>`,
  anonovo: `<path d="M12 3.5 V8 M12 16 V20.5 M3.5 12 H8 M16 12 H20.5 M6 6 L9 9 M15 15 L18 18 M18 6 L15 9 M9 15 L6 18"/><circle cx="12" cy="12" r="1.6"/>`,
  carnaval: `<path d="M3 9.2 C6 6.4 9.2 7.2 12 9 C14.8 7.2 18 6.4 21 9.2 C21 14 18.2 16.2 15 15.2 C13.6 14.7 12.8 13.4 12 12.8 C11.2 13.4 10.4 14.7 9 15.2 C5.8 16.2 3 14 3 9.2 Z"/><ellipse cx="8" cy="11" rx="2" ry="1.3"/><ellipse cx="16" cy="11" rx="2" ry="1.3"/>`,
  pascoa: `<path d="M12 3.2 C8.2 3.2 5.8 9 5.8 13.6 C5.8 17.6 8.6 20.6 12 20.6 C15.4 20.6 18.2 17.6 18.2 13.6 C18.2 9 15.8 3.2 12 3.2 Z"/><path d="M6.4 12 L8.8 14 L11.2 12 L13.6 14 L16 12 L17.8 13.4"/>`,
  junina: `<path d="M12 3 L17.4 9.4 L12 18.4 L6.6 9.4 Z"/><path d="M6.6 9.4 H17.4 M8.9 6.2 H15.1 M8.6 12.8 H15.4"/><path d="M12 18.4 C11 19.8 11.2 21 12 21.6 C12.8 21 13 19.8 12 18.4"/>`,
  halloween: `<path d="M12 7.2 C6.4 7.2 4 10 4 13.8 C4 17.8 7 20.2 12 20.2 C17 20.2 20 17.8 20 13.8 C20 10 17.6 7.2 12 7.2 Z"/><path d="M12 7.2 C9.8 10.2 9.8 17.2 12 20.2 M12 7.2 C14.2 10.2 14.2 17.2 12 20.2"/><path d="M12 7.2 C12 5.2 13 4 14.6 3.6"/>`,
  aniversario: `<path d="M5 20.4 H19 V12.6 H5 Z"/><path d="M5 15.6 C6.2 16.8 7.6 16.8 8.6 15.6 C9.8 16.8 11.2 16.8 12.2 15.6 C13.4 16.8 14.8 16.8 15.8 15.6 C16.8 16.6 18 16.6 19 15.6"/><path d="M12 12.6 V8.6"/><path d="M12 4.4 C10.9 5.9 11.1 7.2 12 7.6 C12.9 7.2 13.1 5.9 12 4.4"/>`,
};

/** One repeating tile per season for the strip: [width, drawing]. */
const STRIP: Record<SeasonId, [number, string]> = {
  natal: [
    96,
    `<path d="M0 5 Q24 12.5 48 5 Q72 12.5 96 5"/><path d="M24 9 V12.4"/><circle cx="24" cy="15.4" r="3"/><path d="M72 9 V11.2"/><circle cx="72" cy="13.8" r="2.6"/><path d="M48 13.6 L49 16.4 L51.8 17.4 L49 18.4 L48 21.2 L47 18.4 L44.2 17.4 L47 16.4 Z"/>`,
  ],
  anonovo: [
    90,
    `<path d="M20 6.5 V9.5 M20 14.5 V17.5 M14.5 12 H17.5 M22.5 12 H25.5 M16.2 8.2 L18.2 10.2 M21.8 13.8 L23.8 15.8 M23.8 8.2 L21.8 10.2 M18.2 13.8 L16.2 15.8"/><path d="M60 4.5 V7 M60 10 V12.5 M56.5 8.5 H59 M61 8.5 H63.5"/><circle cx="40" cy="17" r="0.9"/><circle cx="79" cy="16" r="0.9"/><circle cx="7" cy="5" r="0.8"/>`,
  ],
  carnaval: [
    110,
    `<path d="M0 15 C10 4 20 4 26 12 C32 20 42 20 46 11 C50 3 60 5 62 12"/><path d="M84 5 L88 10.5 L84 16 L80 10.5 Z"/><circle cx="100" cy="17" r="1"/><circle cx="72" cy="6" r="0.9"/>`,
  ],
  pascoa: [
    84,
    `<path d="M20 5.5 C17.2 5.5 15.4 9.6 15.4 12.8 C15.4 15.6 17.4 17.6 20 17.6 C22.6 17.6 24.6 15.6 24.6 12.8 C24.6 9.6 22.8 5.5 20 5.5 Z"/><path d="M15.8 11.4 L17.6 12.9 L19.4 11.4 L21.2 12.9 L23 11.4 L24.4 12.4"/><path d="M50 19 Q54 12 59 7"/><path d="M53.2 13.6 Q50.2 12.4 49.4 9.6 Q52.6 10.4 53.2 13.6 Z M56.2 10.2 Q58.8 8 61.6 8.6 Q59.6 11 56.2 10.2 Z"/>`,
  ],
  junina: [
    72,
    `<path d="M0 3 Q18 7 36 3 Q54 7 72 3"/><path d="M6 4 L16 5.3 L11 13.6 Z"/><path d="M42 4.2 L52 4.3 L47 12.8 Z"/><path d="M24 5 L32 4.1 L28.4 11.4 Z"/><path d="M60 4.6 L68 3.8 L64.2 11 Z"/>`,
  ],
  halloween: [
    100,
    `<path d="M14 10.5 Q18 6.5 21 9.4 Q22.2 7.4 24 8.4 Q25.8 7.4 27 9.4 Q30 6.5 34 10.5 Q30.4 9.8 28.4 12.6 Q26.4 10.6 24 12.6 Q21.6 10.6 19.6 12.6 Q17.6 9.8 14 10.5 Z"/><path d="M75 4 A7 7 0 1 0 80.4 15 A5.6 5.6 0 1 1 75 4 Z"/><circle cx="52" cy="5" r="0.8"/><circle cx="92" cy="18" r="0.8"/><circle cx="6" cy="18" r="0.8"/>`,
  ],
  aniversario: [
    96,
    `<ellipse cx="20" cy="8.6" rx="4.4" ry="5.4"/><path d="M20 14 L19 15.4 H21 Z"/><path d="M20 15.4 Q18 18.6 21 22"/><path d="M45 5 L48.4 7 M60 15.5 L58.4 18.6 M38 17 L41 16"/><circle cx="70" cy="7" r="1"/><ellipse cx="82" cy="9.4" rx="3.4" ry="4.4"/><path d="M82 13.8 Q80.4 17 82.8 20.4"/>`,
  ],
};

const svgOpen = (vb: string, size: string) =>
  `<svg viewBox="${vb}" ${size} fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">`;

/** The season's emblem, in line (Início and Ajustes; never emoji). */
export function seasonIcon(season: SeasonId, size = 34): HTMLElement {
  const el = h("span", { class: `season-icon art-${season}`, "aria-hidden": "true" });
  el.style.width = `${size}px`;
  el.style.height = `${size}px`;
  el.innerHTML = `${svgOpen("0 0 24 24", `width="${size}" height="${size}"`)}${EMBLEM[season]}</svg>`;
  return el;
}

/** The fine illustrated strip along the top of the panel (or a preview). */
export function seasonStrip(season: SeasonId): HTMLElement {
  const [w, art] = STRIP[season];
  const el = h("div", { class: `season-strip strip-${season}`, "aria-hidden": "true" });
  const id = `strip-${season}-${Math.random().toString(36).slice(2, 7)}`;
  el.innerHTML = `<svg width="100%" height="24" fill="none" aria-hidden="true"><defs><pattern id="${id}" width="${w}" height="24" patternUnits="userSpaceOnUse"><g stroke="currentColor" stroke-width="1.1" stroke-linecap="round" stroke-linejoin="round" vector-effect="non-scaling-stroke">${art}</g></pattern></defs><rect width="100%" height="24" fill="url(#${id})"/></svg>`;
  return el;
}

// ── The season card on Início ───────────────────────────────────────────────

/** "Faltam 29 dias para o Natal", "Faltam 3h 12min para 2027"… */
export function seasonCountdown(season: SeasonId, now: Date): string {
  const y = now.getFullYear();
  const days = (target: Date) => Math.ceil((target.getTime() - now.getTime()) / 86_400_000);
  /** This year's date, or next year's once it has gone by (a season chosen by hand). */
  const upcoming = (m: number, d: number) => {
    const t = new Date(y, m, d);
    return days(t) < -1 ? new Date(y + 1, m, d) : t;
  };
  switch (season) {
    case "natal": {
      const d = days(upcoming(11, 25));
      if (d > 1) return `Faltam ${d} dias para o Natal`;
      if (d === 1) return "Hoje é véspera de Natal";
      return d === 0 ? "Hoje é Natal" : "Boas festas!";
    }
    case "anonovo": {
      if (now.getMonth() === 0 && now.getDate() <= 2) return `Feliz ${y}!`;
      const next = new Date(y + 1, 0, 1);
      const ms = next.getTime() - now.getTime();
      if (ms < 86_400_000) {
        const hh = Math.floor(ms / 3_600_000);
        const mm = Math.floor((ms % 3_600_000) / 60_000);
        return `Faltam ${hh}h ${String(mm).padStart(2, "0")}min para ${next.getFullYear()}`;
      }
      return `Faltam ${days(next)} dias para ${next.getFullYear()}`;
    }
    case "carnaval": return "É Carnaval!";
    case "pascoa": return "Semana de Páscoa";
    case "junina": {
      const d = days(upcoming(5, 24));
      return d > 0 ? `Arraiá! Faltam ${d} dias para o São João` : d === 0 ? "Hoje é São João!" : "Arraiá do Jarvis";
    }
    case "halloween": {
      const d = days(upcoming(9, 31));
      return d > 0 ? `Faltam ${d} dias para o Halloween` : "Hoje é Halloween!";
    }
    case "aniversario": return "Hoje é o seu dia!";
  }
}
