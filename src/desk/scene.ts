// The Pixel theme's scene: a lake at the edge of a forest, a cabin, a campfire
// and the mascot beside it. Drawn by code (no picture files) on a small canvas
// that the page scales up, so every pixel is a square. The sky follows the
// clock: dawn, day, dusk and night. What never moves is painted once.

type RGB = number; // 0xRRGGBB
const abgr = (c: RGB) => (0xff000000 | ((c & 0xff) << 16) | (c & 0xff00) | (c >> 16)) >>> 0;
const mix = (a: RGB, b: RGB, t: number): RGB => {
  const f = (s: number) => Math.round(((a >> s) & 255) + (((b >> s) & 255) - ((a >> s) & 255)) * t);
  return (f(16) << 16) | (f(8) << 8) | f(0);
};
const BAYER = [0, 8, 2, 10, 12, 4, 14, 6, 3, 11, 1, 9, 15, 7, 13, 5];

interface Palette {
  sky: RGB[];
  far: RGB;
  mid: RGB;
  snow: RGB;
  pineBack: RGB;
  pine: RGB;
  pineLit: RGB;
  ground: RGB[];
  water: RGB;
  waterMix: number;
  glint: RGB;
  orb: RGB;
  stars: number;
  lights: boolean;
}
export type Daytime = "dawn" | "day" | "dusk" | "night";
const PALETTES: Record<Daytime, Palette> = {
  night: {
    sky: [0x0b1030, 0x101a45, 0x17285a, 0x1f3a6d, 0x2b5480, 0x3d7391],
    far: 0x2a4a72, mid: 0x1b3357, snow: 0x7fa6c4, pineBack: 0x12294a, pine: 0x0c1c30, pineLit: 0x1a3b48,
    ground: [0x1f4a45, 0x173a3c, 0x102a31, 0x0b1d26], water: 0x122a4e, waterMix: 0.42, glint: 0x9fd8e8, orb: 0xf3efd2, stars: 150, lights: true,
  },
  dawn: {
    sky: [0x3a3f78, 0x6b5a94, 0xa8749c, 0xdf958f, 0xf6b98a, 0xfbdca0],
    far: 0x8a719c, mid: 0x5f5686, snow: 0xf3c9b8, pineBack: 0x43466f, pine: 0x27324f, pineLit: 0x4b6a6a,
    ground: [0x5f8a5e, 0x467150, 0x315646, 0x223f3b], water: 0x6a6a9a, waterMix: 0.3, glint: 0xffe6bd, orb: 0xfff0c2, stars: 18, lights: true,
  },
  day: {
    sky: [0x3f8fd2, 0x58a5de, 0x74b9e6, 0x93cdec, 0xb3def0, 0xd3ecf1],
    far: 0x86a9c9, mid: 0x5c86a6, snow: 0xf4fafc, pineBack: 0x3f7a78, pine: 0x24574f, pineLit: 0x4f9464,
    ground: [0x7cba5c, 0x5da052, 0x45834a, 0x336a44], water: 0x3f86b4, waterMix: 0.38, glint: 0xffffff, orb: 0xfff6c9, stars: 0, lights: false,
  },
  dusk: {
    sky: [0x231f55, 0x47306f, 0x7d3f7f, 0xbd5779, 0xec8160, 0xfcb566],
    far: 0x6b4279, mid: 0x452f62, snow: 0xe39a8c, pineBack: 0x33264f, pine: 0x1c1b36, pineLit: 0x4a3c52,
    ground: [0x4a5a4a, 0x384840, 0x283538, 0x1b2630], water: 0x55356f, waterMix: 0.32, glint: 0xffd394, orb: 0xffe0a0, stars: 45, lights: true,
  },
};

/** The same hour, kept bright or dark as the mode asks. */
export function daytimeIn(hour: number, light: boolean): Daytime {
  const d = daytime(hour);
  if (light) return d === "dawn" ? "dawn" : "day";
  return d === "dusk" ? "dusk" : "night";
}
export function daytime(hour: number): Daytime {
  if (hour >= 5 && hour < 8) return "dawn";
  if (hour >= 8 && hour < 17) return "day";
  if (hour >= 17 && hour < 19) return "dusk";
  return "night";
}

/** The same scenery every time for a given seed. */
function random(seed: number): () => number {
  let s = seed >>> 0;
  return () => {
    s = (s + 0x6d2b79f5) >>> 0;
    let t = Math.imul(s ^ (s >>> 15), 1 | s);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

export class Scene {
  readonly w: number;
  readonly h: number;
  private ctx: CanvasRenderingContext2D;
  private img: ImageData;
  private px: Uint32Array;
  private still: Uint32Array;
  /** Where the sky shows (stars and shooting stars stay behind the hills). */
  private sky: Uint8Array;
  private shore: Int16Array;
  private pal = PALETTES.night;
  private when: Daytime = "night";
  private stars: { x: number; y: number; p: number }[] = [];
  private flies: { x: number; y: number; p: number }[] = [];
  private cabin = { x: 0, y: 0 };
  private fire = { x: 0, y: 0 };
  private water: number;

  constructor(canvas: HTMLCanvasElement, w: number, h: number, private seed: number, private mascot: ((ms: number) => ImageData) | null = null) {
    this.w = canvas.width = w;
    this.h = canvas.height = h;
    this.ctx = canvas.getContext("2d")!;
    this.img = this.ctx.createImageData(w, h);
    this.px = new Uint32Array(this.img.data.buffer);
    this.still = new Uint32Array(w * h);
    this.sky = new Uint8Array(w * h);
    this.shore = new Int16Array(w);
    this.water = Math.round(h * 0.62);
    this.paint("night");
  }

  setDaytime(d: Daytime) {
    if (d !== this.when) this.paint(d);
  }

  // ── Painting on the still layer ─────────────────────────────────────────────
  private put(x: number, y: number, c: RGB) {
    if (x < 0 || y < 0 || x >= this.w || y >= this.h) return;
    const i = (y | 0) * this.w + (x | 0);
    this.still[i] = abgr(c);
    this.sky[i] = 0;
  }
  private box(x: number, y: number, w: number, h: number, c: RGB) {
    for (let j = 0; j < h; j++) for (let i = 0; i < w; i++) this.put(x + i, y + j, c);
  }

  private pine(cx: number, base: number, height: number, c: RGB, lit: RGB, rnd: () => number) {
    this.box(cx - 1, base - 3, Math.max(2, Math.round(height / 22)), 4, mix(c, 0x3a2418, 0.5));
    const tiers = Math.max(3, Math.round(height / 9));
    for (let y = 0; y < height - 3; y++) {
      const t = y / (height - 3);
      const step = (t * tiers) % 1;
      const half = Math.max(0, Math.round((t * 0.62 + step * 0.2) * height * 0.34));
      for (let x = -half; x <= half; x++) {
        const edge = Math.abs(x) === half;
        if (edge && rnd() < 0.35) continue;
        this.put(cx + x, base - height + y, step < 0.22 && x > 0 && !edge ? lit : x < -half * 0.3 ? mix(c, 0x000000, 0.16) : c);
      }
    }
  }

  private paint(d: Daytime) {
    this.when = d;
    const p = (this.pal = PALETTES[d]);
    const { w, h, water } = this;
    const rnd = random(this.seed);
    this.sky.fill(1);

    // Sky: bands, dithered where they meet.
    for (let y = 0; y < h; y++) {
      const t = Math.min(0.999, y / (water - 6)) * (p.sky.length - 1);
      const band = Math.floor(t);
      const f = Math.max(0, Math.min(1, (t - band - 0.3) / 0.7));
      for (let x = 0; x < w; x++) {
        const up = f * 16 > BAYER[(y & 3) * 4 + (x & 3)] + 0.5;
        this.still[y * w + x] = abgr(p.sky[Math.min(p.sky.length - 1, band + (up ? 1 : 0))]);
      }
    }
    // Sun or moon, with a dithered halo.
    const low = d === "dawn" || d === "dusk";
    const [ox, oy, or] = [Math.round(w * (low ? 0.36 : 0.63)), Math.round(h * (low ? 0.4 : 0.2)), low ? 17 : 13];
    for (let y = -or * 3; y <= or * 3; y++)
      for (let x = -or * 3; x <= or * 3; x++) {
        const r = Math.hypot(x, y);
        const [X, Y] = [ox + x, oy + y];
        if (X < 0 || Y < 0 || X >= w || Y >= h) continue;
        const i = Y * w + X;
        if (r <= or) {
          const crater = d === "night" && (Math.hypot(x + 4, y + 3) < 3.2 || Math.hypot(x - 5, y - 4) < 2.3 || Math.hypot(x - 3, y + 7) < 1.6);
          this.still[i] = abgr(crater ? 0xcfcdb4 : p.orb);
          this.sky[i] = 0;
        } else if ((1 - (r - or) / (or * 2)) * 7 > BAYER[(Y & 3) * 4 + (X & 3)]) {
          const c = this.still[i];
          this.still[i] = abgr(mix(((c & 255) << 16) | (c & 0xff00) | ((c >> 16) & 255), p.orb, 0.16));
        }
      }
    // Clouds.
    const cloud = mix(p.sky[3], d === "night" ? 0x6d93b5 : 0xffffff, d === "night" ? 0.22 : 0.62);
    for (let n = 0; n < 6; n++) {
      const [cx, cy, cw] = [rnd() * w, h * (0.1 + rnd() * 0.24), 26 + rnd() * 46];
      for (let y = 0; y < 5; y++) {
        const a = Math.round(cw * (0.35 + 0.65 * (y / 4)) * (0.8 + rnd() * 0.2));
        for (let x = 0; x < a; x++) {
          const [X, Y] = [Math.round(cx - a / 2 + x), Math.round(cy + y)];
          if (X >= 0 && X < w && this.sky[Y * w + X]) this.still[Y * w + X] = abgr(y === 4 ? mix(cloud, p.sky[2], 0.35) : cloud);
        }
      }
    }
    // Two ranges of mountains.
    const ridge = (amp: number, base: number, rough: number, c: RGB, snow: boolean) => {
      const o = [rnd() * 9, rnd() * 9, rnd() * 9];
      const top = (x: number) =>
        base - amp * (0.5 + 0.32 * Math.sin(x * 0.013 * rough + o[0]) + 0.26 * Math.abs(Math.sin(x * 0.031 * rough + o[1])) + 0.09 * Math.abs(Math.sin(x * 0.11 * rough + o[2])));
      for (let x = 0; x < w; x++) {
        const t = Math.round(top(x));
        for (let y = t; y < water; y++) {
          const depth = y - t;
          const line = snow && depth < 7 + 4 * Math.sin(x * 0.9) - Math.max(0, t - (base - amp)) * 0.35;
          // The shaded face leans down and to the left of each peak.
          const at = x + depth * 0.55 + Math.sin(depth * 0.5) * 1.5;
          const shade = top(at + 2) - top(at - 2) < 0 ? 0 : 0.18;
          const haze = Math.max(0, (y - (water - 26)) / 26) * 0.35;
          this.put(x, y, mix(mix(line ? p.snow : c, 0x000000, shade), p.sky[4], haze));
        }
      }
    };
    ridge(h * 0.36, water - 8, 1, p.far, true);
    ridge(h * 0.2, water - 2, 1.7, p.mid, false);
    // The forest on the far shore.
    for (let x = -4; x < w + 6; x += 3 + Math.floor(rnd() * 4)) this.pine(x, water + 1, 14 + Math.floor(rnd() * 15), mix(p.pineBack, p.sky[4], 0.12), mix(p.pineBack, p.pineLit, 0.35), rnd);
    for (let x = 0; x < w; x += 5 + Math.floor(rnd() * 9)) this.pine(x, water + 2, 22 + Math.floor(rnd() * 20), p.pineBack, mix(p.pineBack, p.pineLit, 0.6), rnd);
    for (let x = 0; x < w; x++) for (let y = water; y < h; y++) this.put(x, y, p.water);

    // The near shore: a curve higher on the right, with grass.
    const o = rnd() * 6;
    for (let x = 0; x < w; x++) {
      const t = x / w;
      const y = h * (0.845 - 0.1 * Math.max(0, Math.sin((t - 0.32) * 2.6))) + 3 * Math.sin(x * 0.045 + o) + 1.4 * Math.sin(x * 0.17);
      this.shore[x] = Math.round(y);
      const blade = rnd() < 0.3 ? 1 + Math.floor(rnd() * 3) : 0;
      for (let Y = this.shore[x] - blade; Y < h; Y++) {
        const depth = (Y - this.shore[x]) / (h - this.shore[x]);
        const k = Math.max(0, depth * 3.6 - 0.2);
        const up = (k % 1) * 16 > BAYER[(Y & 3) * 4 + (x & 3)];
        const c = p.ground[Math.min(3, Math.floor(k) + (up ? 1 : 0))];
        this.put(x, Y, Y === this.shore[x] ? mix(c, 0xffffff, 0.12) : c);
      }
    }
    // Stones, tufts and flowers.
    for (let n = 0; n < w / 3; n++) {
      const x = Math.floor(rnd() * w);
      const y = this.shore[x] + 6 + Math.floor(rnd() * (h - this.shore[x] - 22));
      const kind = rnd();
      if (kind < 0.62) {
        const c = mix(p.ground[0], p.ground[1], rnd());
        this.put(x, y, c), this.put(x, y - 1, c), this.put(x + 1, y - 2, c), this.put(x - 1, y - 1, c);
      } else if (kind < 0.76) {
        const s = mix(p.ground[2], 0x9aa7ad, 0.45);
        this.box(x, y, 4, 2, mix(s, 0x000000, 0.25)), this.box(x, y - 1, 3, 1, s);
      } else {
        const f = [0xf2a7c3, 0xf5e08a, 0xb9a6f2, 0xffffff][Math.floor(rnd() * 4)];
        this.put(x, y + 1, p.ground[0]), this.put(x, y, mix(f, p.ground[2], d === "day" ? 0 : 0.35));
      }
    }

    this.paintCabin(Math.round(w * 0.56), p, rnd);
    this.fire = { x: Math.round(w * 0.455), y: this.shore[Math.round(w * 0.455)] + 17 };
    this.box(this.fire.x - 8, this.fire.y + 1, 17, 2, mix(p.ground[2], 0x000000, 0.35));
    for (const dx of [-7, -4, 4, 7]) this.box(this.fire.x + dx - 1, this.fire.y, 3, 2, mix(0x7d868c, p.ground[3], 0.35));
    this.box(this.fire.x - 4, this.fire.y - 1, 9, 2, 0x5a3825);
    this.box(this.fire.x - 2, this.fire.y - 2, 5, 1, 0x75492e);

    // Big trees frame the picture.
    for (const [x, base, height] of [[w * 0.985, 0.95, 128], [w * 0.93, 0.93, 92], [w * 0.875, 0.9, 66], [w * 0.36, 0.89, 58], [w * 0.325, 0.92, 84], [w * 0.01, 0.96, 118], [w * 0.075, 0.94, 80]])
      this.pine(Math.round(x), Math.round(h * base), height, p.pine, p.pineLit, rnd);

    this.stars = Array.from({ length: Math.round((p.stars * w) / 480) }, () => ({ x: Math.floor(rnd() * w), y: Math.floor(rnd() * h * 0.42), p: rnd() * 60 }));
    this.flies = Array.from({ length: p.lights ? 22 : 0 }, () => ({ x: rnd() * w, y: h * (0.74 + rnd() * 0.18), p: rnd() * 100 }));
  }

  private paintCabin(x: number, p: Palette, rnd: () => number) {
    const y = this.shore[x + 26] + 14; // the floor
    this.cabin = { x, y };
    const dim = this.when === "day" ? 0 : this.when === "night" ? 0.42 : 0.22;
    const shade = (c: RGB) => mix(c, p.sky[0], dim);
    const [W, H] = [52, 25];
    for (let j = 0; j < H; j++)
      for (let i = 0; i < W; i++) this.put(x + i, y - H + j, shade(j % 5 === 4 ? 0x4b2d20 : j % 5 === 0 ? 0xa56a42 : (i * 7 + j * 3) % 23 === 0 ? 0x74452c : 0x8a5535));
    this.box(x - 1, y, W + 2, 3, shade(0x6f7478)), this.box(x - 1, y + 2, W + 2, 1, shade(0x474c52));
    // Roof, with a front gable line and lighter shingles.
    for (let j = 0; j < 21; j++) {
      const inset = Math.round((20 - j) * 0.75);
      for (let i = -6 + inset; i < W + 6 - inset; i++) {
        const row = j % 4;
        this.put(x + i, y - H - 20 + j, shade(row === 3 ? 0x5a2a35 : (i + (Math.floor(j / 4) % 2) * 3) % 6 === 0 ? 0x74384a : j < 2 ? 0xb8607a : 0x96495d));
      }
    }
    // Chimney.
    this.box(x + 38, y - H - 25, 7, 16, shade(0x83796f)), this.box(x + 37, y - H - 26, 9, 2, shade(0xa39789));
    for (let n = 0; n < 9; n++) this.put(x + 38 + Math.floor(rnd() * 7), y - H - 23 + Math.floor(rnd() * 13), shade(0x5f5750));
    // Door and windows; the light is lit except in daylight.
    this.box(x + 21, y - 17, 11, 17, shade(0x3b2419)), this.box(x + 22, y - 16, 9, 16, shade(0x6b3f28));
    this.box(x + 26, y - 16, 1, 16, shade(0x4b2c1d)), this.put(x + 29, y - 8, 0xf6cf65);
    for (const wx of [6, 37]) {
      this.box(x + wx - 1, y - 18, 11, 11, shade(0x3b2419));
      this.box(x + wx, y - 17, 9, 9, p.lights ? 0xffd275 : shade(0x9fd0de));
      if (p.lights) this.box(x + wx, y - 11, 9, 3, 0xf5a94a);
      this.box(x + wx + 4, y - 17, 1, 9, shade(0x3b2419)), this.box(x + wx, y - 13, 9, 1, shade(0x3b2419));
    }
    // Light on the grass, and a path to the door.
    for (let j = 3; j < 16; j++)
      for (let i = -1; i < 12; i++) if (BAYER[(j & 3) * 4 + ((i + 1) & 3)] > j * 0.55) this.put(x + 20 + i - Math.round(j * 0.7), y + j, mix(p.ground[1], p.lights ? 0xe7b267 : 0xc9b48a, 0.42));
  }

  // ── One frame ───────────────────────────────────────────────────────────────
  frame(ms: number) {
    const { w, h, px, still, sky, pal: p, water } = this;
    const t = ms / 1000;
    px.set(still);
    const dot = (x: number, y: number, c: RGB) => {
      x |= 0;
      y |= 0;
      if (x >= 0 && y >= 0 && x < w && y < h) px[y * w + x] = abgr(c);
    };
    const inSky = (x: number, y: number) => sky[(y | 0) * w + (x | 0)] === 1;

    for (const s of this.stars) {
      const b = Math.sin(t * 1.3 + s.p);
      if (b < -0.75 || !inSky(s.x, s.y)) continue;
      dot(s.x, s.y, b > 0.8 ? 0xffffff : 0xa9c3e6);
      if (b > 0.93 && s.p > 45) for (const [i, j] of [[1, 0], [-1, 0], [0, 1], [0, -1]]) if (inSky(s.x + i, Math.max(0, s.y + j))) dot(s.x + i, s.y + j, 0x7793c9);
    }
    if (p.stars > 40) {
      const k = (t + this.seed) % 23;
      if (k < 0.8) {
        const [sx, sy] = [w * (0.25 + (Math.floor((t + this.seed) / 23) % 5) * 0.13) + k * 90, 14 + k * 38];
        for (let i = 0; i < 12; i++) if (sx - i > 0 && sx - i < w && inSky(sx - i, sy - i * 0.42)) dot(sx - i, sy - i * 0.42, mix(0xffffff, p.sky[1], i / 12));
      }
    }
    // Chimney smoke.
    for (let i = 0; i < 9; i++) {
      const a = (t * 0.16 + i / 9) % 1;
      const [x, y, r] = [this.cabin.x + 41 + Math.sin(a * 5 + i) * 3 + a * 15, this.cabin.y - 52 - a * 42, 1 + a * 3.4];
      for (let j = -r; j <= r; j++) for (let k = -r; k <= r; k++) if (j * j + k * k <= r * r && BAYER[((y + j) & 3) * 4 + ((x + k) & 3)] > a * 15) dot(x + k, y + j, mix(0xc6d0d8, p.sky[2], 0.35 + a * 0.4));
    }
    // The lake mirrors what is above it, in slices that sway.
    const lake = abgr(p.water);
    for (let y = water + 2; y < h; y++) {
      const d = y - water;
      const from = Math.max(0, water - Math.round(d * 1.25));
      const sway = Math.round(Math.sin(y * 0.9 + t * 1.6) * (0.5 + d * 0.035) + Math.sin(y * 0.37 - t) * 0.6);
      for (let x = 0; x < w; x++) {
        if (still[y * w + x] !== lake) continue; // trees, roof and grass stand in front
        const c = px[from * w + Math.max(0, Math.min(w - 1, x + sway))];
        const rgb = ((c & 255) << 16) | (c & 0xff00) | ((c >> 16) & 255);
        const wave = Math.sin(x * 0.11 + y * 1.9 + t * 0.9) + Math.sin(x * 0.043 - y * 0.7 - t * 0.6);
        px[y * w + x] = abgr(wave > 1.86 ? mix(rgb, p.glint, 0.5) : mix(rgb, p.water, p.waterMix + d * 0.003));
      }
    }
    // Campfire: light on the ground, flames and sparks.
    const { x: fx, y: fy } = this.fire;
    const flick = 0.85 + 0.15 * Math.sin(t * 9) * Math.sin(t * 5.3);
    if (p.lights)
      for (let j = -12; j <= 14; j++)
        for (let i = -34; i <= 34; i++) {
          const [X, Y] = [fx + i, fy + j];
          if (X < 0 || X >= w || Y < this.shore[X]) continue;
          const f = 1 - Math.hypot(i / 34, j / 14);
          if (f * 13 * flick > BAYER[(Y & 3) * 4 + (X & 3)]) {
            const c = px[Y * w + X];
            px[Y * w + X] = abgr(mix(((c & 255) << 16) | (c & 0xff00) | ((c >> 16) & 255), 0xf08a3c, 0.24));
          }
        }
    const n = Math.floor(t * 9);
    for (let i = -4; i <= 4; i++) {
      const wob = Math.abs(Math.sin(i * 2.3 + n * 1.7)) * 4;
      const top = Math.round((5 - Math.abs(i)) * 2.1 + wob - 1);
      for (let j = 0; j < top; j++) dot(fx + i, fy - 2 - j, j > top * 0.72 ? 0xe2502e : j > top * 0.4 || Math.abs(i) > 2 ? 0xf78f35 : j > top * 0.16 ? 0xffcf5a : 0xfff3b8);
    }
    for (let i = 0; i < 5; i++) {
      const a = (t * 0.45 + i / 5) % 1;
      dot(fx + Math.sin(a * 7 + i * 2) * 5, fy - 12 - a * 26, a > 0.6 ? 0xb5482f : 0xffb14a);
    }
    if (this.mascot) this.drawMascot(fx + 8, fy - 30, this.mascot(ms), dot);

    for (const f of this.flies) {
      const b = Math.sin(t * 1.1 + f.p);
      if (b < 0.1) continue;
      const [x, y] = [f.x + Math.sin(t * 0.31 + f.p) * 13, f.y + Math.sin(t * 0.47 + f.p * 2) * 6];
      dot(x, y, b > 0.55 ? 0xf4ff9a : 0x9dbb55);
    }
    this.ctx.putImageData(this.img, 0, 0);
  }

  /** The user's mascot by the fire, its near side lit by the flames. */
  private drawMascot(x: number, y: number, im: ImageData, dot: (x: number, y: number, c: RGB) => void) {
    const dim = this.when === "night" ? 0.24 : this.when === "day" ? 0 : 0.1;
    for (let j = 0; j < im.height; j++) {
      let lit = this.pal.lights ? 3 : 0;
      for (let i = 0; i < im.width; i++) {
        const k = (j * im.width + i) * 4;
        if (im.data[k + 3] < 128) continue;
        const c = mix((im.data[k] << 16) | (im.data[k + 1] << 8) | im.data[k + 2], this.pal.sky[0], dim);
        dot(x + i, y + j, lit-- > 0 ? mix(c, 0xffa24d, 0.42) : c);
      }
    }
  }
}
