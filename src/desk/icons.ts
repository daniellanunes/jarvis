// Icons in the theme's style. The known ones (Start, folder, bin…) are drawn
// by hand; any other program's own icon is redrawn in few, larger pixels: the
// main colour of each cell, a short palette and a dark outline.

const HAND: Record<string, { colors: Record<string, string>; rows: string[] }> = {
  start: {
    colors: { a: "#7df0c4", b: "#43c79b", c: "#ffd275", d: "#f0a04b" },
    rows: ["................", ".aaaaaa..aaaaaa.", ".aaaaab..aaaaab.", ".aaaaab..aaaaab.", ".aaaaab..aaaaab.", ".aaaaab..aaaaab.", ".abbbbb..abbbbb.", "................", "................", ".aaaaaa..cccccc.", ".aaaaab..cccccd.", ".aaaaab..cccccd.", ".aaaaab..cccccd.", ".aaaaab..cccccd.", ".abbbbb..cddddd.", "................"],
  },
  folder: {
    colors: { a: "#ffe08a", b: "#f7be4b", c: "#cf8a2e", w: "#fff7dc", s: "#58a5de" },
    rows: ["................", "................", ".cccccc.........", ".cbbbbbc........", ".cbbbbbbcccccc..", ".cbwwwwwwwwwbc..", ".cbwwwwwwwwwbc..", ".caaaaaaaaaaaac.", ".caaaaaaaaaaaac.", ".caabbbbbbbbabc.", ".cabbbbbbbbbbbc.", ".cabbbssssbbbbc.", ".cabbbsccsbbbbc.", ".cbbbbbbbbbbbbc.", ".cccccccccccccc.", "................"],
  },
  bin: {
    colors: { a: "#dbe9ee", b: "#9fbac6", c: "#6d8a99", g: "#7df0c4" },
    rows: ["................", "......cccc......", "..cccccccccccc..", "..caaaaaaaabbc..", "..cccccccccccc..", "...caaaaaabbc...", "...cabaabaabc...", "...cabaggaabc...", "...cabgaagabc...", "...cabgaagabc...", "...cabaggaabc...", "...cabaabaabc...", "...cabaabaabc...", "...caaaaaabbc...", "....cccccccc....", "................"],
  },
};
const OUTLINE = [18, 22, 38] as const;

export function handDrawn(name: string): HTMLCanvasElement | null {
  const art = HAND[name];
  if (!art) return null;
  const c = document.createElement("canvas");
  c.width = c.height = 18;
  const g = c.getContext("2d")!;
  art.rows.forEach((row, y) =>
    [...row].forEach((ch, x) => {
      if (ch === ".") return;
      g.fillStyle = art.colors[ch];
      g.fillRect(x + 1, y + 1, 1, 1);
    }),
  );
  return outline(c);
}

/** A 1 px dark line around whatever is drawn. */
function outline(c: HTMLCanvasElement): HTMLCanvasElement {
  const g = c.getContext("2d")!;
  const im = g.getImageData(0, 0, c.width, c.height);
  const src = im.data.slice();
  const solid = (x: number, y: number) => x >= 0 && y >= 0 && x < c.width && y < c.height && src[(y * c.width + x) * 4 + 3] > 0;
  for (let y = 0; y < c.height; y++)
    for (let x = 0; x < c.width; x++)
      if (!solid(x, y) && (solid(x - 1, y) || solid(x + 1, y) || solid(x, y - 1) || solid(x, y + 1))) im.data.set([...OUTLINE, 255], (y * c.width + x) * 4);
  g.putImageData(im, 0, 0);
  return c;
}

/** BGRA pixels (premultiplied, as Windows gives them) → a `cells`² pixel icon. */
export function pixelate(bgra: Uint8Array, side: number, cells = 22): HTMLCanvasElement | null {
  if (bgra.length < side * side * 4) return null;
  // Many icons do not fill their square: use what is drawn.
  let [x0, y0, x1, y1] = [side, side, -1, -1];
  for (let y = 0; y < side; y++)
    for (let x = 0; x < side; x++)
      if (bgra[(y * side + x) * 4 + 3] > 40) (x0 = Math.min(x0, x)), (x1 = Math.max(x1, x)), (y0 = Math.min(y0, y)), (y1 = Math.max(y1, y));
  if (x1 < 0) return null;
  const span = Math.max(x1 - x0, y1 - y0) + 1;
  const [ox, oy] = [(x0 + x1 + 1 - span) / 2, (y0 + y1 + 1 - span) / 2];
  const c = document.createElement("canvas");
  c.width = c.height = cells + 2;
  const g = c.getContext("2d")!;
  const im = g.createImageData(c.width, c.height);
  const k = span / cells;
  for (let cy = 0; cy < cells; cy++)
    for (let cx = 0; cx < cells; cx++) {
      const bins = new Map<number, number[]>();
      let [alpha, count] = [0, 0];
      for (let y = Math.floor(oy + cy * k); y < Math.max(oy + (cy + 1) * k, Math.floor(oy + cy * k) + 1); y++)
        for (let x = Math.floor(ox + cx * k); x < Math.max(ox + (cx + 1) * k, Math.floor(ox + cx * k) + 1); x++) {
          count++;
          if (x < 0 || y < 0 || x >= side || y >= side) continue;
          const i = (y * side + x) * 4;
          const a = bgra[i + 3];
          alpha += a;
          if (a < 40) continue;
          const [r, gr, b] = [bgra[i + 2], bgra[i + 1], bgra[i]].map((v) => Math.min(255, (v * 255) / a));
          const key = ((r >> 5) << 6) | ((gr >> 5) << 3) | (b >> 5);
          const bin = bins.get(key) ?? [0, 0, 0, 0];
          bin[0] += r, bin[1] += gr, bin[2] += b, bin[3]++;
          bins.set(key, bin);
        }
      if (!count || alpha / count < 120 || !bins.size) continue;
      const best = [...bins.values()].sort((p, q) => q[3] - p[3])[0];
      const rgb = [best[0] / best[3], best[1] / best[3], best[2] / best[3]];
      // A little more colour, then few steps per channel.
      const grey = (rgb[0] + rgb[1] + rgb[2]) / 3;
      const out = rgb.map((v) => Math.max(0, Math.min(255, Math.round((grey + (v - grey) * 1.18) / 28) * 28)));
      im.data.set([...out, 255], ((cy + 1) * c.width + cx + 1) * 4);
    }
  g.putImageData(im, 0, 0);
  return outline(c);
}

/** BGRA premultiplied → a canvas with the icon as Windows has it. */
function plain(bgra: Uint8Array, side: number): HTMLCanvasElement | null {
  if (bgra.length < side * side * 4) return null;
  const c = document.createElement("canvas");
  c.width = c.height = side;
  const g = c.getContext("2d")!;
  const im = g.createImageData(side, side);
  let any = false;
  for (let i = 0; i < side * side * 4; i += 4) {
    const a = bgra[i + 3];
    if (!a) continue;
    any = true;
    for (let k = 0; k < 3; k++) im.data[i + k] = Math.min(255, (bgra[i + 2 - k] * 255) / a);
    im.data[i + 3] = a;
  }
  g.putImageData(im, 0, 0);
  return any ? c : null;
}

/** Folha técnica: one ink on a graphite tile with a hairline, like the panel's line icons. */
export function sheetTile(bgra: Uint8Array, side: number, accent: string, light: boolean): HTMLCanvasElement | null {
  const src = plain(bgra, side);
  if (!src) return null;
  const S = 96;
  const [ink, ig] = [document.createElement("canvas"), 58] as const;
  ink.width = ink.height = ig;
  const k = ink.getContext("2d", { willReadFrequently: true })!;
  k.imageSmoothingQuality = "high";
  k.drawImage(src, 0, 0, ig, ig);
  const im = k.getImageData(0, 0, ig, ig);
  const lum = (i: number) => (0.3 * im.data[i] + 0.59 * im.data[i + 1] + 0.11 * im.data[i + 2]) / 255;
  let [lo, hi] = [1, 0];
  for (let i = 0; i < im.data.length; i += 4) if (im.data[i + 3] > 120) (lo = Math.min(lo, lum(i))), (hi = Math.max(hi, lum(i)));
  const span = Math.max(0.12, hi - lo);
  const flat = hi - lo < 0.12;
  const [r, g2, b] = [1, 3, 5].map((n) => parseInt(accent.slice(n, n + 2), 16));
  for (let i = 0; i < im.data.length; i += 4) {
    if (!im.data[i + 3]) continue;
    const v = flat ? (light ? 0.6 : 0.85) : 0.2 + 0.8 * ((lum(i) - lo) / span);
    // Shadows are graphite, mid tones the accent, highlights nearly white.
    const mix = (c: number) => (v < 0.75 ? 24 + (c - 24) * (v / 0.75) : c + ((light ? 206 : 244) - c) * ((v - 0.75) / 0.25));
    im.data[i] = mix(r), (im.data[i + 1] = mix(g2)), (im.data[i + 2] = mix(b));
  }
  k.putImageData(im, 0, 0);
  const c = document.createElement("canvas");
  c.width = c.height = S;
  const g = c.getContext("2d")!;
  g.fillStyle = light ? "#fffffff2" : "#13161aee";
  g.strokeStyle = light ? "rgb(17 21 26 / 0.4)" : "rgb(233 237 241 / 0.28)";
  g.lineWidth = 2;
  g.beginPath(), g.roundRect(3, 3, S - 6, S - 6, 12), g.fill(), g.stroke();
  g.drawImage(ink, (S - ig) / 2, (S - ig) / 2);
  return c;
}

/** Órbita: the program's own colours inside a small planet with a lit rim. */
export function orb(bgra: Uint8Array, side: number, light: boolean): HTMLCanvasElement | null {
  const src = plain(bgra, side);
  if (!src) return null;
  const S = 96;
  const c = document.createElement("canvas");
  c.width = c.height = S;
  const g = c.getContext("2d")!;
  const tiny = document.createElement("canvas");
  tiny.width = tiny.height = 1;
  const tg = tiny.getContext("2d")!;
  tg.drawImage(src, 0, 0, 1, 1);
  const [r, gr, b] = tg.getImageData(0, 0, 1, 1).data;
  const f = g.createRadialGradient(S * 0.34, S * 0.26, 4, S / 2, S / 2, S / 2);
  f.addColorStop(0, light ? "#ffffff" : `rgb(${60 + r * 0.45} ${64 + gr * 0.45} ${96 + b * 0.45})`);
  f.addColorStop(1, light ? `rgb(${176 + r * 0.2} ${172 + gr * 0.2} ${204 + b * 0.2})` : `rgb(${14 + r * 0.16} ${16 + gr * 0.16} ${40 + b * 0.16})`);
  g.fillStyle = f;
  g.beginPath(), g.arc(S / 2, S / 2, S / 2 - 3, 0, 7), g.fill();
  const rim = g.createLinearGradient(0, 0, S, S);
  rim.addColorStop(0, "#dfe8ffcc");
  rim.addColorStop(0.6, "#9fb4ff22");
  g.strokeStyle = rim;
  g.lineWidth = 2;
  g.stroke();
  g.imageSmoothingQuality = "high";
  g.drawImage(src, 22, 22, 52, 52);
  return c;
}

/** The Start button of the two smooth themes. */
export function startMark(theme: string, accent: string, light: boolean): HTMLCanvasElement {
  const c = document.createElement("canvas");
  c.width = c.height = 96;
  const g = c.getContext("2d")!;
  if (theme === "orbita") {
    const f = g.createRadialGradient(38, 34, 2, 48, 48, 30);
    f.addColorStop(0, "#ffe9cf"), f.addColorStop(0.5, "#e39f7d"), f.addColorStop(1, "#7c447a");
    g.fillStyle = f;
    g.beginPath(), g.arc(48, 48, 24, 0, 7), g.fill();
    g.strokeStyle = light ? "#5b57a8" : "#c9d6ff";
    g.lineWidth = 4;
    g.beginPath(), g.ellipse(48, 48, 43, 13, -0.45, -0.35, Math.PI + 0.35), g.stroke();
    return c;
  }
  g.strokeStyle = light ? "rgb(17 21 26 / 0.4)" : "rgb(233 237 241 / 0.28)";
  g.fillStyle = light ? "#fffffff2" : "#13161aee";
  g.lineWidth = 2;
  g.beginPath(), g.roundRect(3, 3, 90, 90, 12), g.fill(), g.stroke();
  g.lineWidth = 5;
  g.strokeStyle = accent;
  for (const [x, y] of [[26, 26], [52, 26], [26, 52], [52, 52]]) g.strokeRect(x, y, 18, 18);
  return c;
}

function averageOf(src: HTMLCanvasElement): [number, number, number] {
  const d = src.getContext("2d")!.getImageData(0, 0, src.width, src.height).data;
  let [r, g, b, n] = [0, 0, 0, 0.001];
  for (let i = 0; i < d.length; i += 4) {
    if (d[i + 3] < 128) continue;
    // Strong colours count more: a white page with a blue mark is blue.
    const k = 0.05 + (Math.max(d[i], d[i + 1], d[i + 2]) - Math.min(d[i], d[i + 1], d[i + 2])) / 255;
    (r += d[i] * k), (g += d[i + 1] * k), (b += d[i + 2] * k), (n += k);
  }
  return [r / n, g / n, b / n];
}

/** A superellipse: the corner of a Mac icon, with no straight-to-round seam. */
function squircle(S: number, m: number): Path2D {
  const p = new Path2D();
  const r = S / 2 - m;
  for (let i = 0; i <= 160; i++) {
    const a = (i / 160) * Math.PI * 2;
    const [c, s] = [Math.cos(a), Math.sin(a)];
    p.lineTo(S / 2 + Math.sign(c) * Math.pow(Math.abs(c), 0.42) * r, S / 2 + Math.sign(s) * Math.pow(Math.abs(s), 0.42) * r);
  }
  p.closePath();
  return p;
}

/** Cuts a drawing to the shape, in one go (no fringe of what is under it), and
 *  sets it down with a soft shadow. No line around it: at 33 px it only frays. */
function cutOut(art: HTMLCanvasElement, box: Path2D): HTMLCanvasElement {
  const a = art.getContext("2d")!;
  const S = art.width;
  const light = a.createLinearGradient(0, 0, 0, S);
  light.addColorStop(0, "rgb(255 255 255 / 0.12)"), light.addColorStop(0.5, "rgb(255 255 255 / 0)"), light.addColorStop(1, "rgb(0 0 0 / 0.1)");
  a.fillStyle = light;
  a.fillRect(0, 0, S, S);
  a.globalCompositeOperation = "destination-in";
  a.fillStyle = "#000";
  a.fill(box);
  const c = document.createElement("canvas");
  c.width = c.height = S;
  const g = c.getContext("2d")!;
  g.shadowColor = "rgb(4 10 40 / 0.38)";
  g.shadowBlur = 8;
  g.shadowOffsetY = 3;
  g.drawImage(art, 0, 0);
  return c;
}

/** Every icon in the same Mac shape: a picture that already fills its square
 *  is cut to it; a loose mark is set on a plate of its own colour. */
export function glassIcon(bgra: Uint8Array, side: number, light: boolean): HTMLCanvasElement | null {
  const src = plain(bgra, side);
  if (!src) return null;
  const S = 128;
  const c = document.createElement("canvas");
  c.width = c.height = S;
  const g = c.getContext("2d")!;
  g.imageSmoothingQuality = "high";
  const box = squircle(S, 6);
  const d = src.getContext("2d")!.getImageData(0, 0, side, side).data;
  let [x0, y0, x1, y1, solid] = [side, side, 0, 0, 0];
  for (let y = 0; y < side; y++)
    for (let x = 0; x < side; x++) {
      if (d[(y * side + x) * 4 + 3] < 200) continue;
      solid++;
      (x0 = Math.min(x0, x)), (x1 = Math.max(x1, x)), (y0 = Math.min(y0, y)), (y1 = Math.max(y1, y));
    }
  const [bw, bh] = [x1 - x0 + 1, y1 - y0 + 1];
  const square = solid > 0 && solid / (bw * bh) > 0.9 && bw / bh > 0.9 && bw / bh < 1.1;
  const [r, gr, b] = averageOf(src);
  const plate = g.createLinearGradient(0, 0, 0, S);
  const mix = (to: number, k: number) => `rgb(${[r, gr, b].map((v) => Math.round(v + (to - v) * k)).join(" ")})`;
  plate.addColorStop(0, light ? mix(255, 0.94) : mix(44, 0.8)), plate.addColorStop(1, light ? mix(255, 0.74) : mix(16, 0.8));
  g.fillStyle = plate;
  g.fillRect(0, 0, S, S);
  // A little larger than the shape: its own round corners fall outside.
  if (square) g.drawImage(src, x0, y0, bw, bh, 1, 1, S - 2, S - 2);
  else {
    const k = 80 / Math.max(bw, bh, 1);
    g.drawImage(src, x0, y0, bw, bh, (S - bw * k) / 2, (S - bh * k) / 2, bw * k, bh * k);
  }
  return cutOut(c, box);
}

/** Nanquim: the icon painted in ink. Light parts are the paper showing. */
export function inkIcon(bgra: Uint8Array, side: number, light: boolean): HTMLCanvasElement | null {
  const [ink3, ink1] = light ? [[38, 34, 36], "38 34 36"] : [[226, 218, 202], "214 206 190"];
  const src = plain(bgra, side);
  if (!src) return null;
  const S = 96;
  const c = document.createElement("canvas");
  c.width = c.height = S;
  const g = c.getContext("2d", { willReadFrequently: true })!;
  g.imageSmoothingQuality = "high";
  g.drawImage(src, 14, 14, 68, 68);
  const im = g.getImageData(0, 0, S, S);
  const d = im.data;
  const lum = (i: number) => (0.3 * d[i] + 0.59 * d[i + 1] + 0.11 * d[i + 2]) / 255;
  let [lo, hi, edge, n] = [1, 0, 0, 0];
  for (let i = 0; i < d.length; i += 4)
    if (d[i + 3] > 128) {
      (lo = Math.min(lo, lum(i))), (hi = Math.max(hi, lum(i)));
      (edge += lum(i)), n++;
    }
  const span = Math.max(0.15, hi - lo);
  // Dark marks stay dark; a wholly dark or white icon keeps its contrast.
  const mean = n ? edge / n : 0.5;
  const out = g.createImageData(S, S);
  for (let i = 0; i < d.length; i += 4) {
    if (d[i + 3] < 8) continue;
    const v = hi - lo < 0.15 ? 0.15 : (lum(i) - lo) / span;
    const vivid = (Math.max(d[i], d[i + 1], d[i + 2]) - Math.min(d[i], d[i + 1], d[i + 2])) / 255;
    const red = vivid > 0.45 && d[i] > d[i + 1] * 1.8 && d[i] > d[i + 2] * 1.6;
    const x = (i / 4) % S;
    const y = Math.floor(i / 4 / S);
    // Bristles: the wash is not perfectly even.
    const grain = 0.94 + 0.06 * Math.sin(x * 0.9 + Math.sin(y * 0.35) * 2.2);
    const a = Math.min(1, (mean > 0.8 ? 0.16 : 0.1) + Math.pow(1 - v, 0.85) * 0.92) * grain;
    out.data.set(red ? [196, 56, 42, Math.max(a, 0.82) * d[i + 3]] : [...ink3, a * d[i + 3]], i);
  }
  const ink = document.createElement("canvas");
  ink.width = ink.height = S;
  ink.getContext("2d")!.putImageData(out, 0, 0);
  g.clearRect(0, 0, S, S);
  // The round of paper it is painted on, closed by a single open brush stroke.
  g.fillStyle = light ? "rgb(250 245 233 / 0.92)" : "rgb(27 27 33 / 0.94)";
  g.beginPath(), g.arc(S / 2, S / 2, 43, 0, 7), g.fill();
  const seed = bgra[side * side * 2 + 1] / 40;
  for (let k = 0; k < 60; k++) {
    const a0 = seed + (k / 60) * Math.PI * 1.86;
    g.strokeStyle = `rgb(${ink1} / ${0.9 - (k / 60) * 0.55})`;
    g.lineWidth = 5.2 * (1 - (k / 60) * 0.72);
    g.lineCap = "round";
    g.beginPath(), g.arc(S / 2, S / 2, 43.5 - Math.sin(k * 0.1) * 0.8, a0, a0 + 0.12), g.stroke();
  }
  g.save();
  g.translate(S / 2, S / 2), g.scale(0.84, 0.84), g.translate(-S / 2, -S / 2);
  g.drawImage(ink, 0, 0);
  g.restore();
  return c;
}

export function startGlass(light: boolean): HTMLCanvasElement {
  const S = 128;
  const c = document.createElement("canvas");
  c.width = c.height = S;
  const g = c.getContext("2d")!;
  const box = squircle(S, 6);
  const f = g.createLinearGradient(0, 0, 0, S);
  f.addColorStop(0, light ? "#5fb4ff" : "#3f8cff"), f.addColorStop(1, light ? "#0a63e0" : "#0b3fb4");
  g.fillStyle = f;
  g.fillRect(0, 0, S, S);
  g.fillStyle = "#fff";
  for (const [x, y] of [[37, 37], [67, 37], [37, 67], [67, 67]]) g.beginPath(), g.roundRect(x, y, 24, 24, 7), g.fill();
  return cutOut(c, box);
}

export function startInk(light: boolean): HTMLCanvasElement {
  const c = document.createElement("canvas");
  c.width = c.height = 96;
  const g = c.getContext("2d")!;
  // An ensō: one turn of a loaded brush around a red point.
  g.lineCap = "round";
  for (let k = 0; k < 90; k++) {
    const a = -1.2 + (k / 90) * Math.PI * 1.82;
    g.strokeStyle = `rgb(${light ? "38 34 36" : "226 218 202"} / ${0.95 - (k / 90) * 0.4})`;
    g.lineWidth = 12 * (1 - (k / 90) * 0.62);
    g.beginPath(), g.arc(48, 48, 33, a, a + 0.09), g.stroke();
  }
  g.fillStyle = "#c93a2b";
  g.beginPath(), g.arc(48, 48, 10, 0, 7), g.fill();
  return c;
}

/** The Bordô key: black, two corners cut, lit in red along the bottom. */
function keycap(S: number, hot: boolean): [HTMLCanvasElement, Path2D] {
  const c = document.createElement("canvas");
  c.width = c.height = S;
  const g = c.getContext("2d", { willReadFrequently: true })!;
  const shape = (m: number, cut: number) => {
    const p = new Path2D();
    p.moveTo(m + cut, m), p.lineTo(S - m, m), p.lineTo(S - m, S - m - cut), p.lineTo(S - m - cut, S - m), p.lineTo(m, S - m), p.lineTo(m, m + cut);
    p.closePath();
    return p;
  };
  const f = g.createLinearGradient(0, 0, S * 0.35, S);
  f.addColorStop(0, hot ? "#ff3d63" : "#3a2129"), f.addColorStop(0.5, hot ? "#cf1239" : "#1a0d12"), f.addColorStop(1, hot ? "#7d0a24" : "#0c0609");
  g.fillStyle = f;
  g.fillRect(0, 0, S, S);
  if (!hot) {
    const lit = g.createRadialGradient(S / 2, S * 1.05, 4, S / 2, S * 1.05, S * 0.75);
    lit.addColorStop(0, "rgb(255 45 85 / 0.62)"), lit.addColorStop(1, "rgb(255 45 85 / 0)");
    g.fillStyle = lit;
    g.fillRect(0, 0, S, S);
  }
  const line = g.createLinearGradient(0, 0, 0, S);
  line.addColorStop(0, hot ? "rgb(255 255 255 / 0.85)" : "rgb(255 255 255 / 0.4)"), line.addColorStop(0.5, hot ? "rgb(255 255 255 / 0.2)" : "rgb(255 45 85 / 0.55)"), line.addColorStop(1, hot ? "#ffffff" : "#ff2d55");
  g.strokeStyle = line;
  g.lineWidth = 5;
  g.stroke(shape(8, 25));
  return [c, shape(6, 26)];
}

/** Bordô: the icon through a gradient of black, red and white, on a lit key. */
export function arenaTile(bgra: Uint8Array, side: number): HTMLCanvasElement | null {
  const src = plain(bgra, side);
  if (!src) return null;
  const [S, P] = [128, 84];
  const photo = document.createElement("canvas");
  photo.width = photo.height = P;
  const k = photo.getContext("2d", { willReadFrequently: true })!;
  k.imageSmoothingQuality = "high";
  k.drawImage(src, 0, 0, P, P);
  const im = k.getImageData(0, 0, P, P);
  const d = im.data;
  const lum = (i: number) => (0.36 * d[i] + 0.52 * d[i + 1] + 0.12 * d[i + 2]) / 255;
  let [lo, hi] = [1, 0];
  for (let i = 0; i < d.length; i += 4) if (d[i + 3] > 160) (lo = Math.min(lo, lum(i))), (hi = Math.max(hi, lum(i)));
  // One flat colour is a silhouette: white, so it stands out.
  const flat = hi - lo < 0.14;
  const stops = [[138, 14, 44], [232, 40, 80], [255, 255, 255]];
  for (let i = 0; i < d.length; i += 4) {
    if (!d[i + 3]) continue;
    let v = flat ? 1 : Math.min(1, Math.max(0, (lum(i) - lo) / (hi - lo)));
    v = v * v * (3 - 2 * v) * 2;
    const [a, b] = v < 1 ? [stops[0], stops[1]] : [stops[1], stops[2]];
    for (let n = 0; n < 3; n++) d[i + n] = a[n] + (b[n] - a[n]) * (v < 1 ? v : v - 1);
  }
  k.putImageData(im, 0, 0);
  const [c, box] = keycap(S, false);
  c.getContext("2d")!.drawImage(photo, (S - P) / 2, (S - P) / 2);
  return cutOut(c, box);
}

/** Its Start button: the four panes leaning forward. */
export function startArena(): HTMLCanvasElement {
  const [c, box] = keycap(128, true);
  const g = c.getContext("2d")!;
  g.fillStyle = "#fff";
  for (const [x, y] of [[40, 38], [70, 38], [33, 67], [63, 67]]) g.beginPath(), g.moveTo(x + 6, y), g.lineTo(x + 30, y), g.lineTo(x + 24, y + 24), g.lineTo(x, y + 24), g.fill();
  return cutOut(c, box);
}
