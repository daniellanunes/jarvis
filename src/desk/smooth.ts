// The two themes that are not pixel art, drawn at full resolution:
//   "jarvis"  Folha técnica: graphite, hairlines and a slow signal, like the panel;
//   "orbita"  a planet, its moons and a deep field of stars.
// What never moves is painted once on a second canvas.

export interface Backdrop {
  frame(ms: number): void;
  /** Frees what the page would not (a WebGL context). */
  dispose?(): void;
}

function layer(w: number, h: number): [HTMLCanvasElement, CanvasRenderingContext2D] {
  const c = document.createElement("canvas");
  c.width = w;
  c.height = h;
  return [c, c.getContext("2d")!];
}
const alpha = (hex: string, a: number) => `${hex}${Math.round(a * 255).toString(16).padStart(2, "0")}`;

export class Sheet implements Backdrop {
  private g: CanvasRenderingContext2D;
  private still: HTMLCanvasElement;
  constructor(canvas: HTMLCanvasElement, private w: number, private h: number, private accent: string, light = false) {
    const ink = light ? "17 21 26" : "233 237 241";
    const soft = light ? 1.5 : 1;
    canvas.width = w;
    canvas.height = h;
    this.g = canvas.getContext("2d")!;
    const [c, g] = layer(w, h);
    this.still = c;
    const bg = g.createRadialGradient(w * 0.5, h * 0.42, 0, w * 0.5, h * 0.42, w * 0.7);
    bg.addColorStop(0, light ? "#ffffff" : "#171b20");
    bg.addColorStop(1, light ? "#dfe5ea" : "#0a0c0e");
    g.fillStyle = bg;
    g.fillRect(0, 0, w, h);
    for (let x = 0; x <= w; x += 24) (g.fillStyle = `rgb(${ink} / ${(x % 120 ? 0.018 : 0.05) * soft})`), g.fillRect(x, 0, 1, h);
    for (let y = 0; y <= h; y += 24) (g.fillStyle = `rgb(${ink} / ${(y % 120 ? 0.018 : 0.05) * soft})`), g.fillRect(0, y, w, 1);
    // Ruler along the top and the left, as on a drawing.
    g.fillStyle = `rgb(${ink} / 0.32)`;
    for (let x = 0; x <= w; x += 12) g.fillRect(x, 0, 1, x % 120 ? (x % 60 ? 4 : 7) : 12);
    for (let y = 0; y <= h; y += 12) g.fillRect(0, y, y % 120 ? (y % 60 ? 4 : 7) : 12, 1);
    // The dial's fixed rings and marks.
    const [cx, cy, r] = this.dial();
    g.strokeStyle = `rgb(${ink} / 0.16)`;
    for (const k of [0.34, 0.62, 1]) g.beginPath(), g.arc(cx, cy, r * k, 0, 7), g.stroke();
    g.setLineDash([3, 7]);
    g.beginPath(), g.arc(cx, cy, r * 0.82, 0, 7), g.stroke();
    g.setLineDash([]);
    for (let i = 0; i < 120; i++) {
      const a = (i / 120) * Math.PI * 2;
      const n = i % 10 ? 6 : 14;
      g.strokeStyle = `rgb(${ink} / ${i % 10 ? 0.2 : 0.45})`;
      g.beginPath(), g.moveTo(cx + Math.cos(a) * r, cy + Math.sin(a) * r), g.lineTo(cx + Math.cos(a) * (r + n), cy + Math.sin(a) * (r + n)), g.stroke();
    }
    g.strokeStyle = `rgb(${ink} / 0.12)`;
    g.beginPath(), g.moveTo(cx - r * 1.35, cy), g.lineTo(cx + r * 1.35, cy), g.moveTo(cx, cy - r * 1.2), g.lineTo(cx, cy + r * 1.2), g.stroke();
  }
  private dial(): [number, number, number] {
    return [Math.round(this.w / 2) + 0.5, Math.round(this.h * 0.47) + 0.5, Math.round(this.h * 0.27)];
  }
  frame(ms: number) {
    const { g, w, h, accent } = this;
    const t = ms / 1000;
    g.drawImage(this.still, 0, 0);
    const [cx, cy, r] = this.dial();
    // Hands of the real time, as arcs.
    const d = new Date();
    const s = d.getSeconds() + d.getMilliseconds() / 1000;
    const arcs: [number, number, number][] = [
      [r, s / 60, 2],
      [r * 0.82, (d.getMinutes() + s / 60) / 60, 3],
      [r * 0.62, ((d.getHours() % 12) + d.getMinutes() / 60) / 12, 5],
    ];
    for (const [rad, f, width] of arcs) {
      const end = -Math.PI / 2 + f * Math.PI * 2;
      g.strokeStyle = alpha(accent, width === 2 ? 0.55 : 0.85);
      g.lineWidth = width;
      g.beginPath(), g.arc(cx, cy, rad, -Math.PI / 2, end), g.stroke();
      g.fillStyle = accent;
      g.beginPath(), g.arc(cx + Math.cos(end) * rad, cy + Math.sin(end) * rad, width + 1.5, 0, 7), g.fill();
    }
    g.lineWidth = 1;
    // A signal crossing the middle of the dial.
    g.strokeStyle = accent;
    g.beginPath();
    for (let x = -r * 0.33; x <= r * 0.33; x += 3) {
      const env = Math.cos((x / (r * 0.33)) * (Math.PI / 2));
      const y = Math.sin(x * 0.09 + t * 2.4) * Math.sin(x * 0.031 - t * 1.1) * r * 0.15 * env;
      if (x === -r * 0.33) g.moveTo(cx + x, cy + y);
      else g.lineTo(cx + x, cy + y);
    }
    g.stroke();
    // Pulses running along the grid.
    for (let i = 0; i < 7; i++) {
      const p = ((t * (0.025 + i * 0.004) + i * 0.37) % 1.2) - 0.1;
      const across = i % 2 === 0;
      const lane = Math.round((((i * 53) % 17) / 17) * ((across ? h : w) / 120)) * 120;
      const at = p * (across ? w : h);
      const grad = across ? g.createLinearGradient(at - 170, 0, at, 0) : g.createLinearGradient(0, at - 170, 0, at);
      grad.addColorStop(0, alpha(accent, 0));
      grad.addColorStop(1, alpha(accent, 0.5));
      g.fillStyle = grad;
      if (across) g.fillRect(at - 170, lane, 170, 1);
      else g.fillRect(lane, at - 170, 1, 170);
      g.fillStyle = accent;
      g.fillRect((across ? at : lane) - 1, (across ? lane : at) - 1, 3, 3);
    }
  }
}

export class Orbit implements Backdrop {
  private g: CanvasRenderingContext2D;
  private still: HTMLCanvasElement;
  private planet: HTMLCanvasElement;
  private stars: { x: number; y: number; r: number; p: number }[] = [];
  constructor(canvas: HTMLCanvasElement, private w: number, private h: number, seed: number, private light = false) {
    canvas.width = w;
    canvas.height = h;
    this.g = canvas.getContext("2d")!;
    let n = seed * 7919;
    const rnd = () => ((n = (n * 16807 + 11) % 2147483647) / 2147483647);
    const [c, g] = layer(w, h);
    this.still = c;
    const bg = g.createLinearGradient(0, 0, w * 0.6, h);
    bg.addColorStop(0, light ? "#b9d3ff" : "#070a18");
    bg.addColorStop(0.55, light ? "#ddd6ff" : "#0f1330");
    bg.addColorStop(1, light ? "#ffe1cf" : "#1c1440");
    g.fillStyle = bg;
    g.fillRect(0, 0, w, h);
    // Nebula: many faint clouds along a diagonal.
    g.globalCompositeOperation = light ? "source-over" : "lighter";
    for (let i = 0; i < 90; i++) {
      const k = rnd();
      const [x, y, r] = [w * (k * 1.1 - 0.05), h * (0.95 - k * 0.8 + (rnd() - 0.5) * 0.34), h * (0.08 + rnd() * 0.2)];
      const f = g.createRadialGradient(x, y, 0, x, y, r);
      f.addColorStop(0, light ? ["#ffffff", "#ffd3e2", "#fff1df", "#cfe4ff"][i % 4] + "3a" : ["#4b2f8f", "#255a8f", "#8a3f7c", "#2c3f9a"][i % 4] + "1c");
      f.addColorStop(1, light ? "#ffffff00" : "#00000000");
      g.fillStyle = f;
      g.fillRect(x - r, y - r, r * 2, r * 2);
    }
    g.globalCompositeOperation = "source-over";
    for (let i = 0; i < (w * h) / 2600; i++) {
      const b = rnd();
      g.fillStyle = light ? `rgb(${rnd() > 0.5 ? "255 255 255" : "110 104 190"} / ${0.15 + b * b * 0.55})` : `rgb(${200 + rnd() * 55} ${210 + rnd() * 40} 255 / ${0.12 + b * b * 0.7})`;
      const r = b > 0.96 ? 1.5 : b > 0.7 ? 0.9 : 0.55;
      g.beginPath(), g.arc(rnd() * w, rnd() * h, r, 0, 7), g.fill();
    }
    this.stars = Array.from({ length: 46 }, () => ({ x: rnd() * w, y: rnd() * h, r: 1 + rnd() * 1.1, p: rnd() * 9 }));

    // The planet, with bands bent by its tilt, lit from the upper left.
    const R = Math.round(h * 0.2);
    const [pc, p] = layer(R * 2 + 4, R * 2 + 4);
    this.planet = pc;
    p.translate(R + 2, R + 2);
    p.beginPath(), p.arc(0, 0, R, 0, 7), p.clip();
    p.rotate(-0.38);
    const bands = ["#f3c9a0", "#e39f7d", "#cf7f78", "#f0b48c", "#a85f86", "#d98f86", "#f6d4ae", "#b86a83", "#8a4f84"];
    for (let y = -R; y < R; y++) {
      const v = (y / R) * 6 + Math.sin(y * 0.09) * 0.35 + 9;
      p.fillStyle = bands[Math.floor(v) % bands.length];
      p.globalAlpha = 0.86 + 0.14 * Math.sin(y * 0.7);
      p.fillRect(-R, y, R * 2, 1.5);
    }
    p.globalAlpha = 1;
    p.fillStyle = "#8f4a5c";
    p.beginPath(), p.ellipse(R * 0.25, R * 0.33, R * 0.17, R * 0.075, 0, 0, 7), p.fill();
    p.rotate(0.38);
    const sh = p.createRadialGradient(-R * 0.45, -R * 0.5, R * 0.15, -R * 0.2, -R * 0.2, R * 1.35);
    sh.addColorStop(0, "#fff6e033");
    sh.addColorStop(0.42, "#00000000");
    sh.addColorStop(1, light ? "#5a3f8cb8" : "#070a18f2");
    p.fillStyle = sh;
    p.fillRect(-R, -R, R * 2, R * 2);
  }
  frame(ms: number) {
    const { g, w, h } = this;
    const t = ms / 1000;
    g.drawImage(this.still, 0, 0);
    for (const s of this.stars) {
      g.fillStyle = `rgb(${this.light ? "255 255 255" : "225 235 255"} / ${0.35 + 0.6 * Math.max(0, Math.sin(t * 0.8 + s.p))})`;
      g.beginPath(), g.arc(s.x, s.y, s.r, 0, 7), g.fill();
    }
    const [cx, cy, R] = [w * 0.56, h * 0.47, h * 0.2];
    const glow = g.createRadialGradient(cx, cy, R * 0.9, cx, cy, R * 1.7);
    glow.addColorStop(0, this.light ? "#ffffff9c" : "#e39f7d2e");
    glow.addColorStop(1, this.light ? "#ffffff00" : "#e39f7d00");
    g.fillStyle = glow;
    g.fillRect(cx - R * 2, cy - R * 2, R * 4, R * 4);

    const tilt = -0.38;
    const orbits: [number, number, string, number, number][] = [
      [2.05, 7, "#9fc6ff", 0.05, 0.6],
      [2.75, 11, "#c7b2ff", 0.031, 2.9],
      [3.5, 5, "#ffd9a8", 0.021, 4.6],
    ];
    const ring = (from: number, to: number) => {
      for (const [k, width, color] of [[1.35, 10, this.light ? "#c98a6a70" : "#f3c9a03d"], [1.5, 16, this.light ? "#e39f7d66" : "#e39f7d33"], [1.68, 5, this.light ? "#b8788066" : "#f6d4ae47"]] as [number, number, string][]) {
        g.strokeStyle = color;
        g.lineWidth = width;
        g.beginPath(), g.ellipse(cx, cy, R * k, R * k * 0.24, tilt, from, to), g.stroke();
      }
    };
    const moons = (front: boolean) => {
      for (const [k, r, color, speed, phase] of orbits) {
        g.strokeStyle = this.light ? "rgb(74 78 160 / 0.24)" : "rgb(190 205 255 / 0.13)";
        g.lineWidth = 1;
        g.beginPath(), g.ellipse(cx, cy, R * k, R * k * 0.3, tilt, front ? 0 : Math.PI, front ? Math.PI : Math.PI * 2), g.stroke();
        const a = (t * speed + phase) % (Math.PI * 2);
        if (Math.sin(a) > 0 !== front) continue;
        const [ex, ey] = [Math.cos(a) * R * k, Math.sin(a) * R * k * 0.3];
        const [x, y] = [cx + ex * Math.cos(tilt) - ey * Math.sin(tilt), cy + ex * Math.sin(tilt) + ey * Math.cos(tilt)];
        const m = g.createRadialGradient(x - r * 0.4, y - r * 0.4, 0, x, y, r * 1.1);
        m.addColorStop(0, "#ffffff");
        m.addColorStop(0.45, color);
        m.addColorStop(1, this.light ? "#6f68b0" : "#1a1d40");
        g.fillStyle = m;
        g.beginPath(), g.arc(x, y, r, 0, 7), g.fill();
      }
    };
    moons(false);
    ring(Math.PI, Math.PI * 2);
    g.drawImage(this.planet, cx - R - 2, cy - R - 2);
    ring(0, Math.PI);
    moons(true);
    const k = t % 19;
    if (k < 0.9) {
      const [x, y] = [w * (0.12 + (Math.floor(t / 19) % 4) * 0.2) + k * 420, h * 0.08 + k * 190];
      const tail = g.createLinearGradient(x - 120, y - 54, x, y);
      tail.addColorStop(0, "#ffffff00");
      tail.addColorStop(1, `rgb(255 255 255 / ${0.9 - k})`);
      g.strokeStyle = tail;
      g.lineWidth = 1.6;
      g.beginPath(), g.moveTo(x - 120, y - 54), g.lineTo(x, y), g.stroke();
    }
  }
}
