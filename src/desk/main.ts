// The themed desktop's page (desk.html), one for the scene (?part=desk), one
// per taskbar (?part=bar&i=N) and the Start menu (?part=start, start.ts). Windows' own icons and taskbar are right there,
// nearly transparent, and take every click; this only draws (desk_theme.rs).

import { invoke } from "@tauri-apps/api/core";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import "./desk.css";
import { Bridge, IS_TAURI, onEvent, type WeatherNow } from "../core/bridge";
import { Scene, daytimeIn, type Daytime } from "./scene";
import { BotEngine, hexToRGB } from "../mochi/engine";
import type { Settings } from "../core/state";
import { glassIcon, handDrawn, inkIcon, orb, pixelate, sheetTile, startGlass, startInk, startMark, startArena, arenaTile } from "./icons";
import { Glass, type Pane } from "./glass";
import { Sumi } from "./sumi";
import { Arena } from "./arena";
import { Orbit, Sheet, type Backdrop } from "./smooth";
import { startMenu, type Menu } from "./start";

interface Rect { x: number; y: number; w: number; h: number }
interface DeskState {
  theme: string;
  widgets: boolean;
  icons: boolean;
  monitors: Rect[];
  iconSize: number;
  cellW: number;
  items: { name: string; key: string; x: number; y: number; selected: boolean }[];
  covered: boolean[];
}
interface BarState { theme: string; x: number; y: number; w: number; h: number; buttons: { kind: string; key: string; rect: Rect }[]; stamp: number }

const root = document.getElementById("desk")!;
const query = new URLSearchParams(location.search);
/** Rust speaks in real pixels; the page in CSS ones. */
const css = (n: number) => `${n / (window.devicePixelRatio || 1)}px`;
const place = (el: HTMLElement, r: Rect) => Object.assign(el.style, { left: css(r.x), top: css(r.y), width: css(r.w), height: css(r.h) });
const el = (tag: string, cls = "", text = "") => Object.assign(document.createElement(tag), { className: cls, textContent: text });

const ACCENTS: Record<string, [dark: string, light: string]> = { lime: ["#a3e635", "#5f9a0c"], cyan: ["#22d3ee", "#0891b2"], amber: ["#fbbf24", "#c46a04"], violet: ["#a78bfa", "#7c3aed"], graphite: ["#e8ecf0", "#1b2026"] };
let accent = ACCENTS.lime[0];
/** Light or dark: Ajustes' Modo, or Windows' when it is "Sistema". */
let light = query.get("modo") === "light";
const windowsDark = matchMedia("(prefers-color-scheme: dark)");
async function watchLook(changed: () => void) {
  let settings: Settings | undefined;
  const take = (s?: Settings) => {
    settings = s ?? settings;
    const mode = settings?.jarvisScheme ?? "system";
    const nextLight = IS_TAURI ? (mode === "system" ? !windowsDark.matches : mode === "light") : light;
    const next = (ACCENTS[settings?.jarvisAccent ?? "lime"] ?? ACCENTS.lime)[nextLight ? 1 : 0];
    const same = next === accent && nextLight === light;
    (accent = next), (light = nextLight);
    document.documentElement.style.setProperty("--acc", accent);
    document.documentElement.dataset.scheme = light ? "light" : "dark";
    if (same) return;
    arts.clear();
    changed();
  };
  windowsDark.addEventListener("change", () => take());
  await onEvent<Settings>("settings-changed", take);
  take(IS_TAURI ? (await invoke<{ settings: Settings }>("boot")).settings : undefined);
}

/** An icon in the theme's own treatment. */
function dressed(theme: string, raw: Uint8Array, side: number, cells: number): HTMLCanvasElement | null {
  if (theme === "jarvis") return sheetTile(raw, side, accent, light);
  if (theme === "orbita") return orb(raw, side, light);
  if (theme === "glass") return glassIcon(raw, side, light);
  if (theme === "sumi") return inkIcon(raw, side, light);
  if (theme === "bordo") return arenaTile(raw, side);
  return pixelate(raw, side, cells);
}

const arts = new Map<string, Promise<HTMLCanvasElement | null>>();
function art(theme: string, key: string, cells: number): Promise<HTMLCanvasElement | null> {
  const id = `${theme}|${cells}|${key}`;
  let p = arts.get(id);
  if (!p) {
    p = (async () => {
      if (theme === "pixel" && /Windows\.Explorer$/.test(key)) return handDrawn("folder");
      if (theme === "pixel" && /645FF040-5081-101B-9F08-00AA002F954E/i.test(key)) return handDrawn("bin");
      const raw = new Uint8Array(await invoke<ArrayBuffer>("desk_icon_image", { key }));
      return dressed(theme, raw, 48, cells);
    })().catch(() => null);
    arts.set(id, p);
  }
  return p;
}

function backdrop(theme: string, canvas: HTMLCanvasElement, w: number, h: number, i: number, mascot: ((ms: number) => ImageData) | null): Backdrop {
  const seed = 7 + i * 31;
  if (theme === "jarvis") return new Sheet(canvas, w, h, accent, light);
  if (theme === "orbita") return new Orbit(canvas, w, h, seed, light);
  if (theme === "glass") return new Glass(canvas, w, h, light, i * 1.9);
  if (theme === "sumi") return new Sumi(canvas, w, h, seed, light);
  if (theme === "bordo") return new Arena(canvas, w, h, seed, light);
  return new Scene(canvas, w, h, seed, mascot);
}

/** Where the glass pieces of each taskbar are, told by its strip to the scene:
 *  only the scene has the picture that the glass bends. */
interface Dock { bar: string; rects: Rect[] }
const docks = new BroadcastChannel("desk-docks");

/** Only what Rust sends to this very window: a plain listener also hears what
 *  goes to the other taskbar's strip. */
async function onMine<T>(name: string, handler: (payload: T) => void) {
  if (IS_TAURI) await getCurrentWebviewWindow().listen<T>(name, (e) => handler(e.payload));
}

/** Windows' own look returns when this stops (desk_theme.rs), so it is only
 *  said while there is something drawn. */
function sayAlive(drawn: () => boolean) {
  const say = () => void (IS_TAURI && drawn() && invoke("desk_alive"));
  setInterval(say, 1500);
  return say;
}

// ── The scene, its icons and widgets ──────────────────────────────────────────

async function desk() {
  document.body.className = "desk";
  let scenes: { scene: Backdrop; box: HTMLElement; drawn?: boolean }[] = [];
  let state: DeskState | null = null;
  let layout = "";
  // The user's own mascot, drawn in pixels beside the fire.
  const bot = new BotEngine();
  bot.pixel = true;
  bot.setState("idle", true);
  const small = document.createElement("canvas");
  small.width = small.height = 40;
  const sg = small.getContext("2d", { willReadFrequently: true })!;
  let last = 0;
  const mascot = (ms: number) => {
    bot.update(Math.min(0.2, (ms - last) / 1000));
    last = ms;
    sg.clearRect(0, 0, 40, 40);
    bot.draw(sg, 40, 40);
    return sg.getImageData(0, 0, 40, 40);
  };
  const icons = root.appendChild(el("div"));
  const widgets = makeWidgets();
  // Glass under the taskbar's buttons and the widgets.
  const under = new Map<string, Rect[]>();
  docks.onmessage = (e: MessageEvent<Dock>) => {
    under.set(e.data.bar, e.data.rects);
    scenes.forEach((x) => (x.drawn = false));
  };
  const panesOf = (m: Rect, first: boolean): Pane[] => {
    const out = [...under.values()].flat().filter((r) => r.x >= m.x && r.x < m.x + m.w && r.y >= m.y && r.y < m.y + m.h).map((r) => ({ ...r, x: r.x - m.x, y: r.y - m.y, radius: r.h / 2 }));
    if (!first || !state?.widgets) return out;
    const k = window.devicePixelRatio || 1;
    const box = scenes[0].box.getBoundingClientRect();
    for (const w of widgets.node.children) {
      const r = w.getBoundingClientRect();
      if (r.height) out.push({ x: (r.x - box.x) * k, y: (r.y - box.y) * k, w: r.width * k, h: r.height * k, radius: 28 * k });
    }
    return out;
  };

  async function show(s: DeskState) {
    state = s;
    document.documentElement.dataset.desk = s.theme;
    const key = `${s.theme}|${accent}|${light}|${JSON.stringify(s.monitors)}`;
    if (key !== layout) {
      layout = key;
      scenes.forEach((x) => (x.box.remove(), x.scene.dispose?.()));
      scenes = s.monitors.map((m, i) => {
        const box = el("div", "mon");
        place(box, m);
        const canvas = document.createElement("canvas");
        const k = s.theme === "pixel" ? Math.max(2, Math.round(m.h / 270)) : 1;
        const [w, h] = [Math.ceil(m.w / k), Math.ceil(m.h / k)];
        const scene = backdrop(s.theme, canvas, w, h, i, i ? null : mascot);
        if (scene instanceof Glass) scene.panes = () => panesOf(m, i === 0);
        canvas.style.width = css(w * k);
        canvas.style.height = css(h * k);
        box.append(canvas);
        root.insertBefore(box, icons);
        return { scene, box };
      });
      scenes[0]?.box.append(widgets.node);
    }
    widgets.node.style.display = s.widgets ? "" : "none";
    const side = s.iconSize || 48;
    // Pixel icons: exactly two screen pixels per cell, plus the outline.
    const cells = Math.round(side / 2);
    const shown = s.theme === "pixel" ? 2 * (cells + 2) : side + 4;
    const nodes = await Promise.all(
      s.items.map(async (it) => {
        const n = el("div", `icon ${it.selected ? "selected" : ""}`);
        const cell = Math.max(side + 8, s.cellW - 4);
        // The list gives the cell's corner; Windows draws the picture a little lower.
        place(n, { x: it.x + side / 2 - cell / 2, y: it.y + 4 - Math.round((shown - side) / 2), w: cell, h: side + 38 });
        const pic = await art(s.theme, it.key, cells);
        if (pic) {
          const c = document.createElement("canvas");
          // At its final size: a canvas shrunk by CSS gets rough edges.
          c.width = c.height = s.theme === "pixel" ? pic.width : shown;
          const cg = c.getContext("2d")!;
          cg.imageSmoothingQuality = "high";
          cg.drawImage(pic, 0, 0, c.width, c.height);
          c.style.width = c.style.height = css(shown);
          n.append(c);
        }
        n.append(el("span", "", it.name));
        return n;
      }),
    );
    if (state === s) icons.replaceChildren(...nodes);
  }

  const forced = query.get("hora") as Daytime | null;
  const paintTime = () => scenes.forEach((x) => x.scene instanceof Scene && x.scene.setDaytime(forced ?? daytimeIn(new Date().getHours(), light)));
  // Ten frames a second is plenty for pixel art, twice that for the smooth
  // ones, and none where nobody looks.
  let fails = 0;
  let painted = false;
  sayAlive(() => painted && !fails);
  let beat = 0;
  setInterval(() => {
    if (beat++ % 2 && state?.theme === "pixel") return;
    paintTime();
    scenes.forEach((x, i) => {
      if (state?.covered[i] && x.drawn) return; // but always once
      try {
        x.scene.frame(performance.now());
        x.drawn = painted = true;
      } catch (e) {
        if (!fails++) console.error("[desk] frame", e);
      }
    });
  }, 50);

  await watchLook(() => state && void show(state));
  await onMine<DeskState>("desk-state", (s) => void show(s));
  if (IS_TAURI) void show(await invoke<DeskState>("desk_state"));
  else void show({ theme: query.get("tema") ?? "pixel", widgets: true, icons: true, monitors: [{ x: 0, y: 0, w: innerWidth, h: innerHeight }], iconSize: 48, cellW: 76, items: [], covered: [false] });
  const data = await Bridge.jarvisDataLoad();
  if (data?.mochiColor) bot.bodyColor = hexToRGB(data.mochiColor);
  if (data?.mochiSpecies) bot.species = data.mochiSpecies as typeof bot.species;
}

function makeWidgets() {
  const node = el("div", "widgets");
  const clock = el("div", "w");
  const pc = el("div", "w");
  const tasks = el("div", "w");
  const music = el("div", "w");
  node.append(clock, pc, tasks, music);
  let weather: WeatherNow | null = null;
  const drawClock = () => {
    const d = new Date();
    const date = d.toLocaleDateString("pt-BR", { weekday: "short", day: "numeric", month: "short" }).replace(/\./g, "").replace(/ de /g, " ");
    clock.replaceChildren(el("div", "big", d.toLocaleTimeString("pt-BR", { hour: "2-digit", minute: "2-digit" })), el("div", "dim", date));
    if (weather) clock.append(el("div", "one", `${Math.round(weather.temp)}°C ${weather.label}`));
  };
  const drawPc = (m: { cpu: number; ram: number; gpu: number | null } | null) => {
    pc.style.display = m ? "" : "none";
    if (!m) return;
    const line = (name: string, v: number, color: string) => {
      const row = el("div", "row");
      row.append(el("span", "", name), el("span", "dim", `${Math.round(v)}%`));
      const bar = el("div", "meter");
      const fill = bar.appendChild(el("i"));
      fill.style.width = `${Math.max(3, Math.min(100, v))}%`;
      fill.style.setProperty("--c", color);
      return [row, bar];
    };
    pc.replaceChildren(el("h2", "", "PC"), ...line("CPU", m.cpu, "#7df0c4"), ...line("RAM", m.ram, "#ffd275"), ...(m.gpu == null ? [] : line("GPU", m.gpu, "#f08fa0")));
  };
  const drawTasks = async () => {
    const open = ((await Bridge.jarvisDataLoad())?.tasks ?? []).filter((t) => !t.done);
    tasks.style.display = open.length ? "" : "none";
    tasks.replaceChildren(el("h2", "", "Tarefas"), ...open.slice(0, 4).map((t) => el("div", "one task", t.title)));
    if (open.length > 4) tasks.append(el("div", "dim", `e mais ${open.length - 4}`));
  };
  const drawMusic = (m: { title: string; artist: string; playing: boolean } | null) => {
    music.style.display = m?.title ? "" : "none";
    if (m?.title) music.replaceChildren(el("h2", "", m.playing ? "Tocando" : "Pausado"), el("div", "one", m.title), el("div", "one dim", m.artist));
  };
  const getWeather = async () => {
    weather = await Bridge.weatherNow().catch(() => null);
    drawClock();
  };
  drawClock(), drawPc(null), drawMusic(null), void drawTasks();
  setInterval(drawClock, 1000);
  setInterval(() => void drawTasks(), 15000);
  if (IS_TAURI) {
    void getWeather();
    setInterval(() => void getWeather(), 20 * 60000);
    void Bridge.mediaNow().then(drawMusic);
    void onEvent("pc-metrics", drawPc);
    void onEvent("media-now", drawMusic);
  }
  return { node };
}

// ── The taskbar ───────────────────────────────────────────────────────────────

async function bar() {
  const index = Number(query.get("i") ?? 0);
  const canvas = root.appendChild(document.createElement("canvas"));
  canvas.className = "bar";
  const g = canvas.getContext("2d")!;
  let state: BarState | null = null;
  let img: Uint8Array = new Uint8Array();
  let pics: (HTMLCanvasElement | null)[] = [];
  let hover = -1;
  /** Windows' scale on this monitor. The image and the rects come in real
   *  pixels; everything drawn here is thought in pixels of 100%. */
  const scale = () => window.devicePixelRatio || 1;
  await document.fonts.load('16px "Jarvis Pixel"');

  /** How different from the bar's own ground a pixel is, 0–255. */
  const diff = (x: number, y: number) => {
    const i = (y * state!.w + x) * 4;
    const o = (4 * state!.w + 4) * 4;
    return Math.max(Math.abs(img[i] - img[o]), Math.abs(img[i + 1] - img[o + 1]), Math.abs(img[i + 2] - img[o + 2]));
  };
  const text = (s: string, right: number, y: number) => {
    g.font = look().font;
    g.textAlign = "right";
    g.fillStyle = look().text;
    g.fillText(s, right, y);
  };

  /** The bar itself, in each theme: what follows is for the dark mode, then
   *  what changes in the light one. */
  const UI = '"Segoe UI Variable Text", "Segoe UI", sans-serif';
  const LOOKS = {
    pixel: { font: '16px "Jarvis Pixel"', text: "#fff8e0", hover: "rgb(125 240 196 / 0.24)", open: "#7df0c4", front: "#ffd275", gap: "#121626", icon: 36 },
    jarvis: { font: '12px "Cascadia Mono", Consolas, monospace', text: "#e8ecf0", hover: "rgb(233 237 241 / 0.1)", open: "#808994", front: "", gap: "#121626", icon: 34 },
    orbita: { font: `600 12.5px ${UI}`, text: "#e6ebff", hover: "rgb(190 205 255 / 0.16)", open: "#8f9fe0", front: "#ffcfa3", gap: "#121626", icon: 36 },
    glass: { font: `600 12.5px ${UI}`, text: "#ffffff", hover: "rgb(255 255 255 / 0.18)", open: "rgb(255 255 255 / 0.7)", front: "#ffffff", gap: "", icon: 33 },
    sumi: { font: '600 13px "Sitka Text", Georgia, serif', text: "#e6decb", hover: "rgb(230 222 203 / 0.12)", open: "#9a9284", front: "#e0563f", gap: "#17171c", icon: 38 },
    bordo: { font: '600 14px Bahnschrift, "Segoe UI", sans-serif', text: "#ffffff", hover: "rgb(255 45 85 / 0.2)", open: "#8d3247", front: "#ec1c44", gap: "#0b0709", icon: 35 },
  };
  const LIGHT: { [K in keyof typeof LOOKS]: Partial<(typeof LOOKS)[K]> } = {
    pixel: { text: "#16302f", hover: "rgb(44 138 114 / 0.24)", open: "#2c8a72", front: "#d9622b", gap: "#f4f8e6" },
    jarvis: { text: "#13171c", hover: "rgb(17 21 26 / 0.08)", open: "#7a838d", gap: "#f4f6f8" },
    orbita: { text: "#1f2358", hover: "rgb(74 78 160 / 0.14)", open: "#7d7fc4", front: "#c2573a", gap: "#efeaff" },
    glass: { text: "#0b1433", hover: "rgb(255 255 255 / 0.4)", open: "rgb(11 20 51 / 0.5)", front: "#0b1433" },
    sumi: { text: "#262224", hover: "rgb(38 34 36 / 0.1)", open: "#6b6260", front: "#c0392b", gap: "#f5efe1" },
    bordo: { text: "#16090d", hover: "rgb(168 14 46 / 0.14)", open: "#c08793", front: "#b0122f", gap: "#f4f1f2" },
  };
  const look = () => {
    const id = (state && state.theme in LOOKS ? state.theme : "pixel") as keyof typeof LOOKS;
    return { ...LOOKS[id], ...(light ? LIGHT[id] : {}) };
  };
  /** The two pieces of glass: the buttons, and the tray with the clock. */
  function groups(): Rect[] {
    return [["start", "app"], ["tray", "clock"]].flatMap((kinds) => {
      const of = state!.buttons.filter((b) => kinds.includes(b.kind));
      if (!of.length) return [];
      const k = scale();
      const x = Math.max(2 * k, Math.min(...of.map((b) => b.rect.x)) - 6 * k);
      const right = Math.min(state!.w - 2 * k, Math.max(...of.map((b) => b.rect.x + b.rect.w)) + 6 * k);
      return [{ x, y: 2 * k, w: right - x, h: state!.h - 5 * k }];
    });
  }
  function ground(w: number, h: number) {
    // Nanquim: the paper itself. Liquid Glass: drawn by the scene, which has
    // the picture to bend.
    if (state!.theme === "sumi" || state!.theme === "glass") return;
    if (state!.theme === "jarvis") {
      g.fillStyle = light ? "rgb(248 250 251 / 0.86)" : "rgb(10 12 14 / 0.84)";
      g.fillRect(0, 0, w, h);
      g.fillStyle = light ? "rgb(17 21 26 / 0.3)" : "rgb(233 237 241 / 0.16)";
      g.fillRect(0, 0, w, 1);
      for (let x = 0; x < w; x += 12) g.fillRect(x, 0, 1, x % 120 ? (x % 60 ? 3 : 5) : 8);
    } else if (state!.theme === "bordo") {
      const red = light ? "#b0122f" : "#ec1c44";
      const f = g.createLinearGradient(0, 0, 0, h);
      f.addColorStop(0, light ? "rgb(236 231 233 / 0.95)" : "rgb(20 11 15 / 0.95)"), f.addColorStop(1, light ? "rgb(222 215 218 / 0.97)" : "rgb(7 4 6 / 0.97)");
      g.fillStyle = f;
      g.fillRect(0, 5, w, h);
      // Two docks with cut corners rise from the bar, edged in light.
      const k = scale();
      let at = 0;
      const top = new Path2D();
      top.moveTo(-4, 6);
      for (const r of groups()) {
        const [x, right] = [r.x / k - 8, Math.min(w + 20, (r.x + r.w) / k + 8)];
        top.lineTo(x - 5, 6), top.lineTo(x, 1), top.lineTo(right, 1), top.lineTo(right + 5, 6);
        const dock = new Path2D();
        dock.moveTo(x - 5, 6), dock.lineTo(x, 1), dock.lineTo(right, 1), dock.lineTo(right + 5, 6), dock.lineTo(right + 5, h), dock.lineTo(x - 5, h);
        const d = g.createLinearGradient(0, 0, 0, h);
        d.addColorStop(0, light ? "#ffffff" : "#331019"), d.addColorStop(1, light ? "#eee8ea" : "#12070b");
        g.fillStyle = d;
        g.fill(dock);
        // Slashes on the way to it.
        g.fillStyle = light ? "#16090d" : "#ffffff";
        g.globalAlpha = 0.8;
        for (let i = 0; i < 4; i++) {
          const sx = x - 26 - i * 9;
          if (sx > at) g.beginPath(), g.moveTo(sx, h - 14), g.lineTo(sx + 4, h - 14), g.lineTo(sx + 8, h - 21), g.lineTo(sx + 4, h - 21), g.fill();
        }
        g.globalAlpha = 1;
        at = right + 12;
      }
      top.lineTo(w + 40, 6);
      g.save();
      g.strokeStyle = red;
      g.lineWidth = 1.6;
      if (!light) (g.shadowColor = red), (g.shadowBlur = 7 * k);
      g.stroke(top);
      g.restore();
    } else if (state!.theme === "orbita") {
      const f = g.createLinearGradient(0, 0, 0, h);
      f.addColorStop(0, light ? "rgb(255 255 255 / 0.5)" : "rgb(34 36 82 / 0.62)");
      f.addColorStop(1, light ? "rgb(228 220 255 / 0.72)" : "rgb(12 14 40 / 0.8)");
      g.fillStyle = f;
      g.fillRect(0, 0, w, h);
      const line = g.createLinearGradient(0, 0, w, 0);
      line.addColorStop(0, "#9fb4ff00"), line.addColorStop(0.5, "#c9d6ffb0"), line.addColorStop(1, "#9fb4ff00");
      g.fillStyle = line;
      g.fillRect(0, 0, w, 1);
    } else {
      g.fillStyle = light ? "rgb(244 248 230 / 0.84)" : "rgb(14 20 40 / 0.72)";
      g.fillRect(0, 4, w, h);
      for (let x = 0; x < w; x += 4) {
        // A strip of grass along the top.
        const tall = (x * 7919) % 11 < 3 ? 4 : 0;
        g.fillStyle = (x * 104729) % 7 < 3 ? "#43c79b" : "#2c8a72";
        g.fillRect(x, 4 - tall, 4, 4 + tall);
      }
    }
  }

  function draw() {
    if (!state?.w || img.length < state.w * state.h * 4) return;
    const k = scale();
    if (canvas.width !== state.w || canvas.height !== state.h) {
      canvas.width = state.w;
      canvas.height = state.h;
    }
    place(canvas, { x: 0, y: 0, w: state.w, h: state.h });
    const w = state.w / k, h = state.h / k;
    g.setTransform(k, 0, 0, k, 0, 0);
    g.clearRect(0, 0, w, h);
    const px = state.theme === "pixel";
    g.imageSmoothingEnabled = !px;
    g.imageSmoothingQuality = "high";
    ground(w, h);
    const L = look();
    const start = px ? handDrawn("start")! : state.theme === "glass" ? startGlass(light) : state.theme === "sumi" ? startInk(light) : state.theme === "bordo" ? startArena() : startMark(state.theme, accent, light);
    docks.postMessage({ bar: String(index), rects: state.theme === "glass" ? groups().map((r) => ({ ...r, x: r.x + state!.x, y: r.y + state!.y })) : [] } satisfies Dock);
    state.buttons.forEach((b, n) => {
      const real = b.rect;
      const r = { x: real.x / k, y: real.y / k, w: real.w / k, h: real.h / k };
      const mid = r.x + Math.floor(r.w / 2);
      const over = hover >= real.x && hover < real.x + real.w;
      if (over) {
        g.fillStyle = L.hover;
        if (px) g.fillRect(r.x + 4, 10, r.w - 8, h - 12), g.fillRect(r.x + 2, 12, r.w - 4, h - 16);
        else g.beginPath(), g.roundRect(r.x + 2, 4, r.w - 4, h - 8, state!.theme === "jarvis" ? 6 : 16), g.fill();
      }
      if (b.kind === "start" || b.kind === "app") {
        const pic = b.kind === "start" ? start : pics[n];
        const y = Math.round((h - L.icon) / 2) - (over ? 2 : 0) - (px ? 0 : 1);
        if (pic) g.drawImage(pic, mid - L.icon / 2, y, L.icon, L.icon);
        else glyph(real, false);
        if (b.kind === "start") return;
        // The line under a button says: open (short), in front (long).
        let run = 0;
        for (let yy = Math.round(state!.h - 7 * k); yy < state!.h - k; yy++) {
          let c = 0;
          for (let x = Math.round(real.x + 6 * k); x < real.x + real.w - 6 * k; x++) if (diff(x, yy) > 70) c++;
          run = Math.max(run, c / k);
        }
        if (run > 2) {
          const lw = run > 9 ? 20 : px ? 8 : 5;
          if (px) (g.fillStyle = L.gap), g.fillRect(mid - lw / 2 - 2, h - 6, lw + 4, 6);
          g.fillStyle = run > 9 ? L.front || accent : L.open;
          if (px) g.fillRect(mid - lw / 2, h - 4, lw, 4);
          else g.beginPath(), g.roundRect(mid - lw / 2, h - 4, lw, 3, 2), g.fill();
        }
        // A red count on the corner (unread messages).
        let red = 0;
        // Only above the 24 px icon: a red icon is not a warning.
        for (let y2 = Math.round(3 * k); y2 < ((h - 24) / 2 - 1) * k; y2++)
          for (let x = Math.round((mid + 2) * k); x < real.x + real.w; x++) {
            const i = (y2 * state!.w + x) * 4;
            if (img[i + 2] > 170 && img[i + 1] < 110 && img[i] < 110) red++;
          }
        if (red > 14 * k * k) {
          g.fillStyle = L.gap || "transparent";
          if (px) g.fillRect(mid + 8, 4, 12, 12);
          else g.beginPath(), g.arc(mid + 14, 10, 6.5, 0, 7), g.fill();
          g.fillStyle = state!.theme === "sumi" ? "#c0392b" : "#ff5d5d";
          if (px) g.fillRect(mid + 10, 6, 8, 8);
          else g.beginPath(), g.arc(mid + 14, 10, 4.5, 0, 7), g.fill();
        }
      } else if (b.kind === "clock") {
        const d = new Date();
        text(d.toLocaleTimeString("pt-BR", { hour: "2-digit", minute: "2-digit" }), r.x + r.w - 8, px ? 25 : 21);
        g.globalAlpha = 0.85;
        text(d.toLocaleDateString("pt-BR", { day: "2-digit", month: "2-digit" }), r.x + r.w - 8, px ? 43 : 38);
        g.globalAlpha = 1;
      } else glyph(real, true);
    });
  }

  /** What Windows drew there, without the bar behind it, in coarse pixels. */
  function glyph(r: Rect, tint: boolean) {
    const s = state!;
    const k = tint || s.theme !== "pixel" ? 1 : Math.round(2 * scale());
    g.save();
    g.setTransform(1, 0, 0, 1, 0, 0); // straight from the image: real pixels
    for (let y = Math.max(0, r.y); y < Math.min(s.h, r.y + r.h) - k; y += k)
      for (let x = Math.max(0, r.x); x < Math.min(s.w, r.x + r.w) - k; x += k) {
        if (diff(x, y) < 60) continue;
        const i = (y * s.w + x) * 4;
        const c = [img[i + 2], img[i + 1], img[i]];
        const grey = Math.max(...c) - Math.min(...c) < 30;
        g.fillStyle = tint && grey ? look().text : `rgb(${c.join(" ")})`;
        g.fillRect(x, y, k, k);
      }
    g.restore();
  }

  /** Windows has no icon for some buttons (an open program that is not pinned):
   *  cut it out of the bar itself, once, and dress it like the others. */
  const cuts = new Map<string, HTMLCanvasElement | null>();
  function cut(b: BarState["buttons"][number]): HTMLCanvasElement | null {
    const s = state!;
    const id = `${s.theme}|${accent}|${light}|${scale()}|${b.key}`;
    const had = cuts.get(id);
    if (had || !b.key) return had ?? null;
    const side = Math.round(26 * scale());
    const [x0, y0] = [Math.round(b.rect.x + (b.rect.w - side) / 2), Math.round((s.h - side) / 2)];
    if (x0 < 0 || y0 < 0 || x0 + side > s.w || img.length < s.w * s.h * 4) return null;
    // The ground is what the edges reach: a dark icon keeps its inside.
    const out = new Uint8Array(side * side);
    const todo: number[] = [];
    const reach = (x: number, y: number) => {
      if (x < 0 || y < 0 || x >= side || y >= side || out[y * side + x] || diff(x0 + x, y0 + y) > 34) return;
      out[y * side + x] = 1;
      todo.push(x, y);
    };
    for (let i = 0; i < side; i++) reach(i, 0), reach(i, side - 1), reach(0, i), reach(side - 1, i);
    while (todo.length) {
      const [y, x] = [todo.pop()!, todo.pop()!];
      reach(x + 1, y), reach(x - 1, y), reach(x, y + 1), reach(x, y - 1);
    }
    const raw = new Uint8Array(side * side * 4);
    let solid = 0;
    for (let y = 0; y < side; y++)
      for (let x = 0; x < side; x++) {
        const n = y * side + x;
        if (out[n]) continue;
        solid++;
        const rim = !x || !y || x === side - 1 || y === side - 1 || out[n - 1] || out[n + 1] || out[n - side] || out[n + side];
        const a = rim ? Math.min(1, diff(x0 + x, y0 + y) / 130) : 1;
        const i = ((y0 + y) * s.w + x0 + x) * 4;
        for (let c = 0; c < 3; c++) raw[n * 4 + c] = img[i + c] * a;
        raw[n * 4 + 3] = a * 255;
      }
    // Nearly nothing: the button is still coming in. Try at the next image.
    const pic = solid < side * side * 0.12 ? null : dressed(s.theme, raw, side, 16);
    if (pic) cuts.set(id, pic);
    return pic;
  }

  async function update(s: BarState) {
    if (!s.w) return;
    const [raw, next] = await Promise.all([
      invoke<ArrayBuffer>("desk_bar_image", { index }),
      Promise.all(s.buttons.map((b) => (b.kind === "app" ? art(s.theme, b.key, 16) : null))),
    ]);
    state = s;
    img = new Uint8Array(raw);
    pics = next.map((p, n) => p ?? (s.buttons[n].kind === "app" ? cut(s.buttons[n]) : null));
    draw();
  }
  sayAlive(() => pics.length > 0);
  await watchLook(() => state && void update(state));
  await onMine<BarState>("desk-bar", (s) => void update(s));
  await onMine<number>("desk-hover", (x) => {
    if (x === hover) return;
    hover = x;
    draw();
  });
  if (IS_TAURI) void update(await invoke<BarState>("desk_bar_state", { index }));
  setInterval(draw, 10000);
}

const demo = (window as { __menu?: Menu }).__menu;
void (query.get("part") === "bar" ? bar() : query.get("part") === "start" ? startMenu(root, { tauri: IS_TAURI, art, watchLook, isLight: () => light, onMine, sayAlive }, demo) : desk());
