// Dev harness: every species drawn large by the real engine, at seven head
// angles (and a look up / down), to check the parts follow the head.
//   /dev/species-preview.html                     → all species, their colours
//   ?only=cat,fox  &size=120  &light  &outfit=halo  &eye=wide
//   &pitch=0.3  (looking up) / -0.3 (down)   &pixel (8-bit)
//   &react=screenshot  (or &react=all) the reaction to a Windows action, every 3 s

import { BotEngine, hexToRGB, type EyeShape } from "../src/mochi/engine";
import { SPECIES, type Species } from "../src/mochi/species";
import type { Outfit } from "../src/mochi/wardrobe";
import { MascotLife, WINDOWS_EVENTS, type WindowsEvent } from "../src/mochi/life";

const params = new URLSearchParams(location.search);
const only = params.get("only")?.split(",");
const size = Number(params.get("size") ?? 96);
const yaws = (params.get("yaws") ?? "-1.0,-0.6,-0.3,0,0.3,0.6,1.0").split(",").map(Number);
const pitch = Number(params.get("pitch") ?? 0);
if (params.has("light")) document.body.classList.add("light");

const rows = document.getElementById("rows")!;
const engines: { e: BotEngine; ctx: CanvasRenderingContext2D; yaw: number; W: number }[] = [];
const list = SPECIES.filter((s) => (only ? only.includes(s.id) : s.id !== "mochi"));

for (const sp of list) {
  const row = document.createElement("div");
  row.className = "row";
  const label = document.createElement("div");
  label.className = "name";
  label.textContent = sp.name;
  row.append(label);
  for (const yaw of yaws) {
    const W = Math.round(size / 0.56);
    const c = document.createElement("canvas");
    const dpr = 2;
    c.width = W * dpr;
    c.height = W * dpr;
    c.style.width = `${W}px`;
    c.style.height = `${W}px`;
    row.append(c);
    const e = new BotEngine();
    e.isMini = false;
    e.species = sp.id as Species;
    e.bodyColor = hexToRGB(params.get("color") ?? sp.color);
    e.setOutfit((params.get("outfit") as Outfit) ?? "none", false);
    e.setState((params.get("state") as never) ?? "idle", true);
    e.still = !params.has("react");
    e.pixel = params.has("pixel");
    if (params.get("eye")) {
      e.permanentEye = params.get("eye") as EyeShape;
      e.eyeOverride = e.permanentEye;
      e.eyeOverrideUntil = Number.POSITIVE_INFINITY;
    }
    const ctx = c.getContext("2d")!;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    engines.push({ e, ctx, yaw, W });
  }
  rows.append(row);
}

// Reactions to Windows actions, one after the other.
const life = new MascotLife();
const reactTo = params.get("react");
const kinds: WindowsEvent[] = reactTo === "all" ? [...WINDOWS_EVENTS] : reactTo ? [reactTo as WindowsEvent] : [];
let k = 0;
const label = document.createElement("div");
label.style.cssText = "position:fixed;top:6px;right:10px;color:#ccc;font:14px system-ui";
document.body.append(label);
if (kinds.length) {
  const next = () => {
    const kind = kinds[k++ % kinds.length];
    label.textContent = kind;
    life.react(kind);
  };
  setTimeout(next, 800);
  setInterval(next, 3000);
}
const quiet = { listening: false, voice: 0, thinking: false, working: false, speaking: false, approval: false, music: false, quiet: false, reducedMotion: false };

function frame() {
  if (kinds.length) life.tick(engines.map((x) => x.e), quiet);
  for (const { e, ctx, yaw, W } of engines) {
    e.update(1 / 30);
    // Held still at the angle (update would ease it back to the front).
    if (!kinds.length) e.yaw = yaw;
    e.pitch = pitch;
    if (!kinds.length) e.open = 1;
    ctx.clearRect(0, 0, W, W);
    e.draw(ctx, W, W);
  }
  if (!params.has("static")) requestAnimationFrame(frame);
}
frame();
