// Imported mascots (Ajustes → Mascote → Importar): a Lottie animation per
// state, or one Rive file whose state machine follows the Jarvis's state.
//
// Lottie uses the "light" player (SVG, no expressions: nothing in a file can
// run code). Rive runs from its WebAssembly runtime shipped with the app —
// nothing is fetched from the internet.

import lottie from "lottie-web/build/player/lottie_light";
import { Fit, Layout, Rive, RuntimeLoader, StateMachineInputType } from "@rive-app/canvas";
import riveWasm from "@rive-app/canvas/rive.wasm?url";
import riveFallbackWasm from "@rive-app/canvas/rive_fallback.wasm?url";
import { Bridge, type MascotMeta } from "../core/bridge";

export type MascotState = "idle" | "working" | "thinking";

let riveReady = false;
function setupRive() {
  if (riveReady) return;
  riveReady = true;
  RuntimeLoader.setWasmUrl(riveWasm);
  RuntimeLoader.setWasmFallbackUrl(riveFallbackWasm);
  RuntimeLoader.setWasmThreadsUrl(null);
  RuntimeLoader.setScriptFetch(false);
}

interface Loaded {
  meta: MascotMeta;
  /** Lottie: parsed animation per state. */
  lottie?: Partial<Record<MascotState, unknown>>;
  /** Rive: the .riv bytes. */
  rive?: ArrayBuffer;
}

const cache = new Map<string, Promise<Loaded | null>>();

function b64ToBytes(b64: string): Uint8Array {
  const bin = atob(b64);
  const out = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i++) out[i] = bin.charCodeAt(i);
  return out;
}

/** The mascot's files, read once and kept. */
export function loadMascot(meta: MascotMeta): Promise<Loaded | null> {
  let p = cache.get(meta.id);
  if (!p) {
    p = (async () => {
      try {
        if (meta.kind === "rive") {
          const bytes = b64ToBytes(await Bridge.mascotFile(meta.id, "rive", "rive"));
          return { meta, rive: bytes.buffer.slice(bytes.byteOffset, bytes.byteOffset + bytes.byteLength) as ArrayBuffer };
        }
        const lottieData: Partial<Record<MascotState, unknown>> = {};
        for (const s of meta.states as MascotState[]) {
          const text = new TextDecoder().decode(b64ToBytes(await Bridge.mascotFile(meta.id, "lottie", s)));
          lottieData[s] = JSON.parse(text);
        }
        return { meta, lottie: lottieData };
      } catch {
        return null;
      }
    })();
    cache.set(meta.id, p);
  }
  return p;
}

export function forgetMascot(id: string) {
  cache.delete(id);
}

interface Live {
  el: HTMLElement;
  state: MascotState;
  setState(s: MascotState): void;
  destroy(): void;
}

const live = new Set<Live>();

/**
 * A slot showing the imported mascot, the size of a dressed Mochi of
 * `bodySize`. It follows `tickCustomMascots`'s state until it leaves the page.
 */
export function createCustomMascot(bodySize: number, meta: MascotMeta, state: MascotState): HTMLElement {
  const size = Math.round(bodySize / 0.56);
  const slot = document.createElement("span");
  slot.className = "custom-mascot";
  slot.style.cssText = `width:${bodySize}px;height:${bodySize}px;display:inline-flex;align-items:center;justify-content:center;overflow:visible`;
  const stage = document.createElement("span");
  stage.style.cssText = `width:${size}px;height:${size}px;flex:none;display:block`;
  slot.append(stage);

  const entry: Live = { el: slot, state, setState() {}, destroy() {} };
  live.add(entry);
  // A press is felt, like Mochi's squash.
  slot.addEventListener("pointerdown", () => {
    stage.animate([{ transform: "scale(1)" }, { transform: "scale(1.08, 0.9)" }, { transform: "scale(1)" }], { duration: 260, easing: "ease-out" });
  });

  void loadMascot(meta).then((m) => {
    if (!m || !live.has(entry)) return;
    if (m.lottie) mountLottie(entry, stage, m.lottie);
    else if (m.rive) mountRive(entry, stage, size, m.rive, meta.stateMachine);
  });
  return slot;
}

function mountLottie(entry: Live, stage: HTMLElement, data: Partial<Record<MascotState, unknown>>) {
  let anim: ReturnType<typeof lottie.loadAnimation> | null = null;
  let shown: unknown = null;
  const play = (s: MascotState) => {
    const next = data[s] ?? data.idle;
    if (!next || next === shown) return;
    anim?.destroy();
    shown = next;
    anim = lottie.loadAnimation({
      container: stage,
      renderer: "svg",
      loop: true,
      autoplay: !window.matchMedia?.("(prefers-reduced-motion: reduce)").matches,
      animationData: next,
      rendererSettings: { preserveAspectRatio: "xMidYMid meet" },
    });
  };
  entry.setState = (s) => {
    entry.state = s;
    play(s);
  };
  entry.destroy = () => {
    anim?.destroy();
    anim = null;
  };
  play(entry.state);
}

/** Names a Rive input may use for each state. */
const RIVE_NAMES: Record<MascotState, string[]> = {
  idle: ["idle", "parado"],
  working: ["working", "listening", "talking", "ouvindo", "trabalhando", "falando", "active"],
  thinking: ["thinking", "pensando", "loading"],
};

function mountRive(entry: Live, stage: HTMLElement, size: number, buffer: ArrayBuffer, wanted: string) {
  setupRive();
  const canvas = document.createElement("canvas");
  canvas.style.cssText = `width:${size}px;height:${size}px;display:block`;
  stage.append(canvas);
  const dpr = Math.min(2, window.devicePixelRatio || 1);
  canvas.width = Math.round(size * dpr);
  canvas.height = Math.round(size * dpr);
  let sm = "";
  const r = new Rive({
    canvas,
    buffer: buffer.slice(0),
    autoplay: true,
    layout: new Layout({ fit: Fit.Contain }),
    onLoad: () => {
      r.resizeDrawingSurfaceToCanvas();
      sm = r.stateMachineNames.includes(wanted) ? wanted : r.stateMachineNames[0] ?? "";
      if (sm) r.play(sm);
      apply(entry.state);
    },
  });
  const apply = (s: MascotState) => {
    if (sm) {
      for (const input of r.stateMachineInputs(sm) ?? []) {
        const name = input.name.toLowerCase();
        const mine = RIVE_NAMES[s].includes(name);
        const known = Object.values(RIVE_NAMES).some((l) => l.includes(name));
        if (!known) continue;
        if (input.type === StateMachineInputType.Boolean) input.value = mine;
        else if (input.type === StateMachineInputType.Trigger && mine) input.fire();
      }
      return;
    }
    // No state machine: an animation named after the state, if there is one.
    const anim = r.animationNames.find((a) => RIVE_NAMES[s].includes(a.toLowerCase()));
    if (anim) r.play(anim);
  };
  entry.setState = (s) => {
    if (s === entry.state) return;
    entry.state = s;
    apply(s);
  };
  entry.destroy = () => r.cleanup();
}

/** Every frame: imported mascots follow the state, and leave with their slot. */
export function tickCustomMascots(state: MascotState) {
  for (const m of live) {
    if (!m.el.isConnected) {
      // Give a fresh slot a moment to be attached before giving up on it.
      if (!(m as Live & { seen?: boolean }).seen) {
        (m as Live & { seen?: boolean }).seen = true;
        continue;
      }
      m.destroy();
      live.delete(m);
      continue;
    }
    (m as Live & { seen?: boolean }).seen = true;
    if (m.state !== state) m.setState(state);
  }
}
