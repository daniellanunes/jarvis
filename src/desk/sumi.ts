// Nanquim: an ink painting on paper. Mountains in washes of ink, a red sun,
// mist that drifts between them, cranes crossing and a small boat on the water.

import type { Backdrop } from "./smooth";

export class Sumi implements Backdrop {
  private g: CanvasRenderingContext2D;
  /** Paper, then one picture per depth: the mist moves between them. */
  private layers: HTMLCanvasElement[] = [];
  private mist: HTMLCanvasElement;
  private n: number;
  private ink: string;
  constructor(canvas: HTMLCanvasElement, private w: number, private h: number, seed: number, private light = true) {
    // By night the paper is dark and the brush is loaded with white.
    this.ink = light ? "38 34 36" : "214 206 190";
    canvas.width = w;
    canvas.height = h;
    this.g = canvas.getContext("2d")!;
    this.n = seed * 7717 + 3;
    this.paper();
    this.range(0.44, 0.2, 0.17, 1.1);
    this.range(0.54, 0.22, 0.3, 1.7);
    this.range(0.65, 0.17, 0.5, 2.5);
    this.near();
    // One soft bank of mist, reused at several sizes.
    const [c, g] = this.layer(900, 260);
    this.mist = c;
    for (let i = 0; i < 46; i++) {
      const [x, y, r] = [110 + this.rnd() * 680, 90 + this.rnd() * 80, 40 + this.rnd() * 70];
      const f = g.createRadialGradient(x, y, 0, x, y, r);
      f.addColorStop(0, light ? "rgb(241 234 218 / 0.2)" : "rgb(30 31 38 / 0.24)");
      f.addColorStop(1, light ? "rgb(241 234 218 / 0)" : "rgb(30 31 38 / 0)");
      g.fillStyle = f;
      g.fillRect(x - r, y - r, r * 2, r * 2);
    }
  }
  private rnd() {
    return (this.n = (this.n * 16807 + 11) % 2147483647) / 2147483647;
  }
  private layer(w = this.w, h = this.h): [HTMLCanvasElement, CanvasRenderingContext2D] {
    const c = document.createElement("canvas");
    c.width = w;
    c.height = h;
    return [c, c.getContext("2d")!];
  }

  private paper() {
    const { w, h } = this;
    const [c, g] = this.layer();
    const bg = g.createRadialGradient(w * 0.5, h * 0.4, 0, w * 0.5, h * 0.4, w * 0.75);
    bg.addColorStop(0, this.light ? "#f5efe1" : "#24252c");
    bg.addColorStop(1, this.light ? "#e4d9c2" : "#131318");
    g.fillStyle = bg;
    g.fillRect(0, 0, w, h);
    // Fibres of the paper.
    for (let i = 0; i < (w * h) / 900; i++) {
      const [x, y, a] = [this.rnd() * w, this.rnd() * h, this.rnd() * 6.3];
      g.strokeStyle = `rgb(${this.rnd() > 0.5 === this.light ? "120 96 66" : this.light ? "255 252 244" : "150 146 160"} / ${(0.03 + this.rnd() * 0.08) * (this.light ? 1 : 0.7)})`;
      g.beginPath(), g.moveTo(x, y), g.quadraticCurveTo(x + Math.cos(a) * 5, y + Math.sin(a) * 5, x + Math.cos(a + 0.5) * 12, y + Math.sin(a + 0.5) * 12), g.stroke();
    }
    // The sun: one round stroke of vermilion, a little uneven.
    const [sx, sy, r] = [w * 0.6, h * 0.27, h * 0.105];
    if (!this.light) {
      const halo = g.createRadialGradient(sx, sy, r * 0.8, sx, sy, r * 3);
      halo.addColorStop(0, "rgb(214 84 58 / 0.32)");
      halo.addColorStop(1, "rgb(214 84 58 / 0)");
      g.fillStyle = halo;
      g.fillRect(sx - r * 3, sy - r * 3, r * 6, r * 6);
    }
    const sun = g.createRadialGradient(sx - r * 0.3, sy - r * 0.3, r * 0.1, sx, sy, r);
    sun.addColorStop(0, "#d9503a");
    sun.addColorStop(0.85, "#c93a2b");
    sun.addColorStop(1, "#b32e24");
    g.fillStyle = sun;
    g.beginPath();
    for (let i = 0; i <= 360; i++) {
      const a = (i / 360) * Math.PI * 2;
      const k = r * (1 + 0.007 * Math.sin(a * 5) + 0.0025 * Math.sin(a * 13 + 1));
      g.lineTo(sx + Math.cos(a) * k, sy + Math.sin(a) * k);
    }
    g.fill();
    this.layers.push(c);
  }

  /** One range: a dark brush line on the ridge, a wash fading downwards. */
  private range(base: number, amp: number, ink: number, rough: number) {
    if (!this.light) ink *= 0.72;
    const { w, h } = this;
    const [c, g] = this.layer();
    const o = [this.rnd() * 9, this.rnd() * 9, this.rnd() * 9, this.rnd() * 9];
    const top = (x: number) => {
      const u = x / w;
      const big = Math.pow(Math.abs(Math.sin(u * 3.1 * rough + o[0])), 1.6);
      const mid = Math.abs(Math.sin(u * 8.3 * rough + o[1]));
      return h * (base - amp * (0.62 * big + 0.26 * mid * big + 0.07 * Math.sin(u * 31 + o[2]) + 0.025 * Math.sin(u * 97 + o[3])));
    };
    for (let x = 0; x < w; x += 2) {
      const y = top(x);
      const depth = h * (0.16 + 0.1 * Math.abs(Math.sin(x * 0.011 + o[1])));
      const f = g.createLinearGradient(0, y, 0, y + depth);
      const v = ink * (0.78 + 0.22 * Math.sin(x * 0.021 + o[2]) * Math.sin(x * 0.0063 + o[0]));
      f.addColorStop(0, `rgb(${this.ink} / ${v})`);
      f.addColorStop(0.3, `rgb(${this.ink} / ${v * 0.55})`);
      f.addColorStop(1, `rgb(${this.ink} / 0)`);
      g.fillStyle = f;
      g.fillRect(x, y, 2, depth);
    }
    // Dry strokes down the slopes, and the ridge itself.
    for (let i = 0; i < w / 9; i++) {
      const x = this.rnd() * w;
      const y = top(x);
      const slope = Math.sign(top(x + 6) - y) || 1;
      const len = h * (0.02 + this.rnd() * 0.07);
      g.strokeStyle = `rgb(${this.ink} / ${ink * (0.12 + this.rnd() * 0.4)})`;
      g.lineWidth = 0.6 + this.rnd() * 2.2;
      g.beginPath(), g.moveTo(x, y + 1), g.quadraticCurveTo(x + slope * len * 0.35, y + len * 0.45, x + slope * len * 0.5, y + len), g.stroke();
    }
    for (let x = 0; x < w; x += 3) {
      g.strokeStyle = `rgb(${this.ink} / ${Math.min(0.95, ink * 1.5)})`;
      g.lineWidth = 0.6 + ink * 4 * (0.45 + 0.55 * Math.abs(Math.sin(x * 0.017 + o[0])));
      g.beginPath(), g.moveTo(x, top(x)), g.lineTo(x + 3.4, top(x + 3.4)), g.stroke();
    }
    this.layers.push(c);
  }

  /** The water's edge, a pine branch reaching in from the right, the seal. */
  private near() {
    const { w, h } = this;
    const [c, g] = this.layer();
    for (let i = 0; i < 46; i++) {
      const [x, y] = [this.rnd() * w, h * (0.73 + Math.pow(this.rnd(), 1.4) * 0.22)];
      const len = w * (0.02 + this.rnd() * 0.09);
      g.strokeStyle = `rgb(${this.ink} / ${0.05 + this.rnd() * 0.13})`;
      g.lineWidth = 0.8 + this.rnd() * 1.6;
      g.beginPath(), g.moveTo(x, y), g.bezierCurveTo(x + len * 0.3, y - 3, x + len * 0.7, y + 3, x + len, y), g.stroke();
    }
    const branch = (x: number, y: number, a: number, len: number, thick: number) => {
      const steps = Math.ceil(len / 7);
      for (let i = 0; i < steps; i++) {
        a += (this.rnd() - 0.5) * 0.34;
        const [nx, ny] = [x + Math.cos(a) * 7, y + Math.sin(a) * 7];
        g.strokeStyle = `rgb(${this.ink} / ${0.75 + this.rnd() * 0.2})`;
        g.lineWidth = Math.max(0.8, thick * (1 - (i / steps) * 0.75) * (0.8 + this.rnd() * 0.4));
        g.lineCap = "round";
        g.beginPath(), g.moveTo(x, y), g.lineTo(nx, ny), g.stroke();
        (x = nx), (y = ny);
        if (thick > 2.4 && this.rnd() < 0.2) branch(x, y, a + (this.rnd() < 0.5 ? -1 : 1) * (0.5 + this.rnd() * 0.5), len * 0.42, thick * 0.5);
        if (thick < 6 && this.rnd() < 0.42) {
          // A fan of needles.
          const up = -Math.PI / 2 + (this.rnd() - 0.5) * 0.5;
          for (let k = -9; k <= 9; k++) {
            const l = 13 + this.rnd() * 10;
            g.strokeStyle = `rgb(${this.ink} / ${0.35 + this.rnd() * 0.4})`;
            g.lineWidth = 0.9;
            g.beginPath(), g.moveTo(x, y), g.lineTo(x + Math.cos(up + k * 0.15) * l, y + Math.sin(up + k * 0.15) * l * 0.8), g.stroke();
          }
        }
      }
    };
    // Low, so the widgets above stay on clean paper.
    branch(w + 10, h * 0.76, Math.PI - 0.04, w * 0.17, 12);
    branch(w + 10, h * 0.86, Math.PI + 0.06, w * 0.09, 7);
    // The artist's seal.
    const s = Math.round(h * 0.036);
    const [x, y] = [Math.round(w * 0.7), Math.round(h * 0.85)];
    g.fillStyle = "#c0392b";
    g.beginPath(), g.roundRect(x, y, s, s, 4), g.fill();
    g.strokeStyle = "#f5efe1";
    g.lineWidth = s * 0.09;
    g.lineCap = g.lineJoin = "round";
    g.beginPath(), g.moveTo(x + s * 0.3, y + s * 0.24), g.lineTo(x + s * 0.72, y + s * 0.24), g.moveTo(x + s * 0.56, y + s * 0.24), g.lineTo(x + s * 0.56, y + s * 0.62), g.quadraticCurveTo(x + s * 0.54, y + s * 0.8, x + s * 0.28, y + s * 0.7), g.stroke();
    this.layers.push(c);
  }

  frame(ms: number) {
    const { g, w, h, layers, mist } = this;
    const t = ms / 1000;
    g.drawImage(layers[0], 0, 0);
    this.cranes(t);
    for (let i = 1; i < layers.length; i++) {
      g.drawImage(layers[i], 0, 0);
      if (i === 4) break;
      for (let k = 0; k < 3; k++) {
        const [mw, mh] = [w * (0.5 + k * 0.13), h * (0.13 + i * 0.02)];
        const span = w + mw;
        const x = ((((t * (5 + i * 2.4 + k * 1.7) * (i % 2 ? 1 : -1) + k * 0.41 * span + i * 330) % span) + span) % span) - mw;
        g.globalAlpha = 0.62 + 0.25 * Math.sin(t * 0.13 + k * 2 + i);
        g.drawImage(mist, x, h * (0.4 + i * 0.1) + k * 13, mw, mh);
      }
      g.globalAlpha = 1;
      if (i === 3) this.boat(t);
    }
  }

  private cranes(t: number) {
    const { g, w, h } = this;
    const lap = (t * 0.012) % 1.3;
    for (let i = 0; i < 5; i++) {
      const [x, y] = [w * (1.1 - lap) + Math.abs(i - 1) * 42 + i * 9, h * (0.2 + 0.03 * Math.sin(t * 0.2 + i)) + (i - 1) * 21];
      const s = 15 - i * 1.3;
      const flap = Math.sin(t * 2.6 + i * 0.9) * 0.55;
      g.strokeStyle = `rgb(${this.ink} / 0.82)`;
      g.lineCap = "round";
      g.lineWidth = 2.1;
      for (const side of [-1, 1]) g.beginPath(), g.moveTo(x, y), g.quadraticCurveTo(x + side * s * 0.6, y - s * (0.45 + flap * 0.5), x + side * s * 1.25, y - s * flap * 0.8), g.stroke();
      g.lineWidth = 1.4;
      g.beginPath(), g.moveTo(x - s * 0.95, y + 1), g.lineTo(x + s * 0.8, y + 2), g.stroke();
      g.fillStyle = "#c93a2b";
      g.beginPath(), g.arc(x - s * 0.95, y + 0.5, 1.5, 0, 7), g.fill();
    }
  }

  private boat(t: number) {
    const { g, w, h } = this;
    const x = w * (0.26 + 0.1 * Math.sin(t * 0.02));
    const y = h * 0.79 + Math.sin(t * 0.9) * 1.6;
    g.save();
    g.translate(x, y);
    g.rotate(Math.sin(t * 0.7) * 0.02);
    g.scale(h / 1080, h / 1080);
    g.fillStyle = `rgb(${this.ink} / 0.88)`;
    g.beginPath(), g.moveTo(-58, -9), g.quadraticCurveTo(-30, 6, 0, 6), g.quadraticCurveTo(34, 6, 64, -13), g.quadraticCurveTo(34, 17, 0, 17), g.quadraticCurveTo(-36, 17, -58, -9), g.fill();
    // The boatman, his hat and pole.
    g.beginPath(), g.moveTo(26, 6), g.quadraticCurveTo(27, -20, 34, -23), g.quadraticCurveTo(43, -18, 43, 5), g.fill();
    g.beginPath(), g.moveTo(20, -24), g.lineTo(35, -36), g.lineTo(50, -24), g.closePath(), g.fill();
    g.strokeStyle = `rgb(${this.ink} / 0.7)`;
    g.lineWidth = 1.8;
    g.beginPath(), g.moveTo(24, -52), g.lineTo(58, 34), g.stroke();
    // A paper lantern on the bow: the only other red.
    g.fillStyle = `rgb(201 58 43 / ${0.86 + 0.14 * Math.sin(t * 3)})`;
    g.beginPath(), g.ellipse(-52, -17, 5, 6.5, 0, 0, 7), g.fill();
    g.globalAlpha = 0.12;
    g.fillStyle = `rgb(${this.ink})`;
    g.beginPath(), g.ellipse(0, 27, 60, 5, 0, 0, 7), g.fill();
    g.restore();
  }
}
