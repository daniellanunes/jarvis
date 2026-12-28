// Liquid Glass: folds of silk lit from above, and real glass over them. The
// refraction, the colour split and the frost are liquid-glass-webgl's (vendor);
// this file has the picture behind and where each piece of glass goes.

import type { Backdrop } from "./smooth";
import { createLiquidGlass, type GlassRect, type LiquidGlass } from "./vendor/liquid-glass-webgl";

/** A piece of glass, in the monitor's real pixels from its top left. */
export interface Pane { x: number; y: number; w: number; h: number; radius: number }

const vec = (hex: string) => `vec3(${[1, 3, 5].map((n) => (parseInt(hex.slice(n, n + 2), 16) / 255).toFixed(3)).join(",")})`;

/** Seven overlapping folds; `x` shifts them, so two monitors differ. */
function silk(light: boolean, x: number): string {
  const c = light
    ? { top: "#eaf5ff", low: "#a9d2ff", deep: ["#7db9f7", "#5a9ff0", "#4a8df0", "#6f8df2", "#a99bf3", "#f0b6cf", "#ffd2b0"], lit: ["#f4fbff", "#dff1ff", "#c9e6ff", "#d6deff", "#ece2ff", "#ffeaf1", "#fff3e2"], shade: "0.16" }
    : { top: "#030817", low: "#0a2350", deep: ["#041636", "#06225a", "#08307c", "#0a2c86", "#1b2280", "#3a1c6c", "#551d55"], lit: ["#1c5fae", "#2181d8", "#35a6f2", "#4f8cf6", "#8074f0", "#cf6fc0", "#ff9c86"], shade: "0.5" };
  return `#version 300 es
precision highp float;
uniform vec2 uRes;
uniform float uTime;
out vec4 outColor;
const vec3 DEEP[7] = vec3[7](${c.deep.map(vec).join(",")});
const vec3 LIT[7] = vec3[7](${c.lit.map(vec).join(",")});
void main() {
  vec2 uv = gl_FragCoord.xy / uRes;
  float px = 1.2 / uRes.y;
  float x = (uv.x - 0.5) * uRes.x / uRes.y + ${x.toFixed(2)};
  vec3 col = mix(${vec(c.low)}, ${vec(c.top)}, smoothstep(0.35, 1.05, uv.y + 0.08 * sin(x * 1.4)));
  for (int i = 0; i < 7; i++) {
    float f = float(i);
    float way = mod(f, 2.0) * 2.0 - 1.0;
    float s = x * (1.05 + 0.11 * f) + f * 2.1 + uTime * 0.045 * way;
    float q = s * 2.17 - uTime * 0.06 + f;
    float y = 0.93 - f * 0.135 + 0.125 * sin(s) + 0.035 * sin(q) + 0.09 * way * x;
    float steep = 0.125 * cos(s) + 0.076 * cos(q);
    // Distance across the fold, not straight down.
    float d = (y - uv.y) / sqrt(1.0 + steep * steep * 3.0);
    float cover = smoothstep(-px, px, d);
    col *= 1.0 - ${c.shade} * vec3(1.0, 0.82, 0.55) * exp(min(d, 0.0) * 15.0) * (1.0 - cover);
    if (cover <= 0.0) continue;
    // The cloth turns towards the light near its edge and again further down.
    float light = 0.5 + 0.5 * sin(s * 1.3 + 0.8 + d * 5.0);
    float turn = exp(-d * 5.2) * (0.42 + 0.58 * light) + 0.3 * light * light * exp(-pow((d - 0.21) * 7.0, 2.0));
    vec3 c = mix(DEEP[i], LIT[i], clamp(turn, 0.0, 1.0));
    c += LIT[i] * 0.05 * sin(d * 95.0 + s * 5.0) * exp(-d * 9.0) * light;
    c += (0.1 * exp(-d * 60.0) + 0.42 * exp(-d * 330.0)) * (0.25 + 0.75 * light);
    col = mix(col, c, cover * 0.93);
  }
  // A grain finer than the eye, against banding.
  col += (fract(sin(dot(gl_FragCoord.xy, vec2(12.9898, 78.233))) * 43758.5453) - 0.5) / 160.0;
  outColor = vec4(clamp(col, 0.0, 1.0), 1.0);
}`;
}

export class Glass implements Backdrop {
  private lg: LiquidGlass;
  /** Asked at every frame: the widgets grow and the taskbar changes. */
  panes: () => Pane[] = () => [];
  constructor(canvas: HTMLCanvasElement, private w: number, private h: number, private light: boolean, shift = 0) {
    canvas.width = w;
    canvas.height = h;
    this.lg = createLiquidGlass(canvas, { background: silk(light, shift) });
    this.lg.rects.length = 0;
    Object.assign(this.lg.params, { fold: 2.6, bend: 3, disp: 1.6, rim: 0, envProj: 0 });
  }
  frame(ms: number) {
    const { lg, w, h } = this;
    lg.rects.length = 0;
    for (const p of this.panes()) {
      if (p.w < 4 || p.h < 4) continue;
      const small = p.h < 60;
      lg.rects.push({
        x: p.x + p.w / 2, y: h - p.y - p.h / 2, w: p.w, h: p.h, radius: p.radius,
        bevel: small ? 13 : 20, dist: small ? 22 : 44, blur: small ? 1.6 : 2.6, tint: this.light ? 0.5 : -0.42,
      } satisfies GlassRect);
    }
    lg.render(ms, w, h);
  }
  dispose() {
    this.lg.dispose();
  }
}

/** One still picture: the card in Ajustes and what the notch shows behind. */
export function glassStill(w: number, h: number, light: boolean, panes: Pane[] = []): HTMLCanvasElement {
  const gl = document.createElement("canvas");
  const out = document.createElement("canvas");
  out.width = w;
  out.height = h;
  const scene = new Glass(gl, w, h, light);
  scene.panes = () => panes;
  scene.frame(4000);
  out.getContext("2d")!.drawImage(gl, 0, 0);
  scene.dispose();
  gl.getContext("webgl2")?.getExtension("WEBGL_lose_context")?.loseContext();
  return out;
}
