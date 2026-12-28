// Bordô: a gaming rig. Armour plates in hexagons, red light running in the
// seams, two side panels with an LED edge and, in the middle, the mascot as a
// visor. One shader; nothing is painted by the CPU.

import type { Backdrop } from "./smooth";

const SHADER = `#version 300 es
precision highp float;
uniform vec2 uRes;
uniform float uTime, uSeed, uLight;
out vec4 outColor;

float rnd(vec2 p) { return fract(sin(dot(p, vec2(12.9898, 78.233)) + uSeed) * 43758.5453); }
mat2 turn(float a) { float c = cos(a), s = sin(a); return mat2(c, -s, s, c); }
float hexed(vec2 p) { p = abs(p); return max(dot(p, vec2(0.5, 0.8660254)), p.x); }
float seg(vec2 p, vec2 a, vec2 b) { vec2 d = b - a; return length(p - a - d * clamp(dot(p - a, d) / dot(d, d), 0.0, 1.0)); }
float box(vec2 p, vec2 b) { vec2 d = abs(p) - b; return length(max(d, 0.0)) + min(max(d.x, d.y), 0.0); }

vec3 col;
// Light: added in the dark, painted over white.
void glow(vec3 c, float k) { col = mix(col + c * k, mix(col, c * 0.92, clamp(k, 0.0, 1.0)), uLight); }

void main() {
  float px = 1.0 / uRes.y;
  float wide = uRes.x / uRes.y;
  vec2 p = (gl_FragCoord.xy - 0.5 * uRes) / uRes.y;
  float t = uTime;
  vec3 red = mix(vec3(0.880, 0.035, 0.160), vec3(0.660, 0.020, 0.120), uLight);
  vec3 wine = mix(vec3(0.360, 0.012, 0.070), vec3(0.800, 0.330, 0.410), uLight);
  vec2 mid = vec2(0.0, 0.035);

  // ── The wall: hexagonal plates.
  float n = 9.0;
  vec2 q = (p - mid) * n;
  vec2 r = vec2(1.0, 1.7320508);
  vec2 qa = mod(q + 0.5 * r, r) - 0.5 * r, qb = mod(q, r) - 0.5 * r;
  vec2 v = dot(qa, qa) < dot(qb, qb) ? qa : qb;
  vec2 id = floor((q - v) * 2.0 + 0.5);
  float seam = 0.5 - hexed(v);
  float far = length((q - v) / n);
  float luck = rnd(id);
  // A pulse leaves the visor every few seconds.
  float wave = fract(t * 0.13) * 1.9;
  float pulse = exp(-pow((far - wave) * 8.0, 2.0)) * (1.0 - wave / 1.9);
  float breath = pow(0.5 + 0.5 * sin(t * (0.25 + 0.5 * luck) + luck * 40.0), 6.0) * step(0.66, luck);
  float near = exp(-far * 3.4);
  vec3 plate = mix(vec3(0.030, 0.024, 0.030), vec3(0.845, 0.830, 0.840), uLight);
  plate *= 0.72 + 0.50 * rnd(id + 3.0) * mix(1.0, 0.24, uLight) + mix(0.0, 0.18, uLight);
  // Bevelled, lit from above.
  float bevel = smoothstep(0.10, 0.045, seam);
  float side = dot(normalize(v + 1e-4), vec2(-0.35, 0.94));
  plate += bevel * side * mix(0.045, 0.070, uLight);
  plate += v.y * mix(0.018, 0.030, uLight);
  col = plate;
  float energy = near * 0.55 + pulse * 0.9 + breath * 0.45;
  col = mix(col, wine * (0.55 + 0.45 * (0.5 + v.y)), clamp(breath * 0.55 + pulse * 0.30 + near * 0.20, 0.0, 0.75) * smoothstep(0.03, 0.05, seam));
  col *= mix(mix(0.12, 0.62, uLight), 1.0, smoothstep(0.018, 0.018 + 1.5 * px * n, seam));
  glow(red, energy * (0.95 * smoothstep(0.020, 0.006, seam) + 0.20 * exp(-seam * 15.0)));

  // ── The visor.
  vec2 c = p - mid;
  float d = hexed(c);
  glow(red, 0.34 * exp(-max(d - 0.17, 0.0) * 11.0) * (0.85 + 0.15 * sin(t * 1.3)));
  // Rings that turn against each other.
  for (int i = 0; i < 3; i++) {
    float f = float(i);
    vec2 k = turn((mod(f, 2.0) * 2.0 - 1.0) * t * (0.10 - 0.02 * f) + f * 0.5) * c;
    float at = 0.222 + 0.036 * f;
    float ring = abs(hexed(k) - at);
    float ang = atan(k.y, k.x) / 6.2831853 + 0.5;
    float cut = i == 0 ? step(0.16, fract(ang * 3.0)) : i == 1 ? step(0.62, fract(ang * 6.0)) : step(0.5, fract(ang * 60.0)) * step(0.55, fract(ang * 2.0));
    float w = i == 0 ? 0.0032 : i == 1 ? 0.0060 : 0.0045;
    float on = smoothstep(w + px, w - px, ring) * cut;
    if (i == 1) col = mix(col, mix(vec3(0.94), vec3(0.06, 0.04, 0.05), uLight), on);
    else glow(red, on * 1.1 + 0.22 * exp(-ring * 130.0) * cut);
  }
  // The black shell, its red edge and the two eyes.
  float shell = smoothstep(px, -px, d - 0.168);
  vec2 g = c;
  vec3 face = vec3(0.020, 0.014, 0.018) + 0.060 * smoothstep(0.02, 0.17, g.y) * smoothstep(0.17, 0.10, d);
  face += 0.050 * smoothstep(0.004, 0.0, abs(d - 0.148)) + vec3(0.16, 0.0, 0.03) * smoothstep(0.02, -0.16, g.y);
  col = mix(col, face, shell);
  float rim = abs(d - 0.168);
  col = mix(col, vec3(0.90, 0.06, 0.20), smoothstep(0.0035 + px, 0.0035 - px, rim));
  col += red * 0.30 * exp(-rim * 90.0) * (1.0 - uLight);
  float blink = 1.0 - 0.92 * smoothstep(0.07, 0.0, abs(fract(t / 6.3) - 0.5) * 6.3);
  vec2 look = vec2(0.010 * sin(t * 0.37), 0.004 * sin(t * 0.53));
  vec2 e = vec2(abs(g.x - look.x) - 0.062, g.y - look.y - 0.004);
  e = turn(0.30) * e;
  e.x -= e.y * 0.35;
  float eye = box(e, vec2(0.036, 0.0155 * blink));
  col = mix(col, vec3(1.0, 0.97, 0.97), smoothstep(px, -px, eye));
  col += vec3(1.0, 0.16, 0.30) * 0.55 * exp(-max(eye, 0.0) * 60.0) * shell * step(0.0, eye);

  // ── Side panels: the desktop's icons and widgets rest on them.
  // The edge comes inwards once, on the way down (left) or up (right).
  vec2 s = vec2(abs(p.x) - (wide * 0.5 - 0.36), -p.y * sign(p.x) * -1.0);
  float low = -0.06, high = 0.0, out_ = 0.05;
  float line_ = min(min(length(vec2(s.x - out_, max(high - s.y, 0.0))), length(vec2(s.x + out_, max(s.y - low, 0.0)))), seg(s, vec2(out_, high), vec2(-out_, low)));
  float at_ = mix(-out_, out_, clamp((s.y - low) / (high - low), 0.0, 1.0));
  float over = s.x > at_ ? line_ : -line_;
  col *= 1.0 - mix(0.55, 0.20, uLight) * exp(min(over, 0.0) * 26.0) * step(over, 0.0);
  vec3 metal = mix(vec3(0.026, 0.020, 0.025), vec3(0.900, 0.888, 0.895), uLight);
  // Carbon weave.
  vec2 w2 = floor(gl_FragCoord.xy / max(2.0, floor(uRes.y / 540.0 + 0.5) * 2.0));
  metal *= 1.0 + mix(0.34, 0.035, uLight) * (step(1.0, mod(w2.x + w2.y, 4.0) - 0.5) - 0.5);
  metal += mix(0.020, 0.030, uLight) * (p.y + 0.3);
  col = mix(col, metal, smoothstep(-px, px, over));
  float run = 0.55 + 0.45 * pow(0.5 + 0.5 * sin(p.y * 7.0 * sign(p.x) - t * 1.1), 3.0);
  float led = abs(over - 0.004);
  col = mix(col, mix(red, vec3(1.0, 0.45, 0.55), 0.35 * run * (1.0 - uLight)), smoothstep(0.0026 + px, 0.0026 - px, led));
  glow(red, 0.34 * run * exp(-led * 48.0));
  // A white line that follows it, broken once.
  float white = smoothstep(0.0009 + px, 0.0009, abs(over - 0.022)) * step(0.035, abs(p.y + 0.31));
  col = mix(col, mix(vec3(0.92), vec3(0.08, 0.05, 0.06), uLight), white * 0.75);
  // Slashes, as on a race car; on the right, away from the icons.
  vec2 h = vec2(abs(p.x) - wide * 0.5 + 0.235, p.y + 0.385);
  float bar_ = fract((h.x + h.y * 0.6) * 34.0);
  float in_ = step(0.0, h.x + h.y * 0.6) * step(h.x + h.y * 0.6, 0.147) * step(abs(h.y), 0.011) * step(0.0, p.x);
  col = mix(col, mix(vec3(0.92), vec3(0.08, 0.05, 0.06), uLight), in_ * smoothstep(0.0, 0.08, bar_) * smoothstep(0.55, 0.47, bar_) * 0.85);

  // ── Sparks going up.
  for (int i = 0; i < 3; i++) {
    float f = float(i);
    float z = 7.0 + f * 4.0;
    vec2 u = vec2(p.x + 0.02 * sin(p.y * 6.0 + t * 0.4 + f), p.y - t * (0.030 + 0.012 * f)) * z;
    vec2 cell = floor(u);
    vec2 o = vec2(rnd(cell + f * 9.0), rnd(cell + 41.0 + f)) * 0.7 + 0.15;
    float has = step(0.80, rnd(cell + 77.0 * (f + 1.0)));
    float dot_ = length((fract(u) - o) / z);
    float tw = 0.5 + 0.5 * sin(t * 1.7 + o.x * 40.0);
    glow(mix(red, vec3(1.0, 0.55, 0.60), 0.3 * (1.0 - uLight)), has * tw * (smoothstep(0.0022, 0.0008, dot_) + 0.12 * exp(-dot_ * 260.0)) * smoothstep(0.55, -0.35, p.y));
  }

  col *= 1.0 - mix(0.42, 0.10, uLight) * smoothstep(0.35, 1.05, length(p * vec2(0.8, 1.1)));
  col += (fract(sin(dot(gl_FragCoord.xy, vec2(12.9898, 78.233))) * 43758.5453) - 0.5) / 170.0;
  outColor = vec4(clamp(col, 0.0, 1.0), 1.0);
}`;

export class Arena implements Backdrop {
  private gl: WebGL2RenderingContext;
  private at: (name: string) => WebGLUniformLocation | null;
  constructor(canvas: HTMLCanvasElement, private w: number, private h: number, seed: number, light: boolean) {
    canvas.width = w;
    canvas.height = h;
    const gl = canvas.getContext("webgl2", { alpha: false, antialias: false });
    if (!gl) throw new Error("sem WebGL2");
    this.gl = gl;
    const program = gl.createProgram()!;
    for (const [kind, src] of [[gl.VERTEX_SHADER, `#version 300 es
void main() { gl_Position = vec4(vec2(gl_VertexID & 1, gl_VertexID >> 1) * 4.0 - 1.0, 0.0, 1.0); }`], [gl.FRAGMENT_SHADER, SHADER]] as const) {
      const s = gl.createShader(kind)!;
      gl.shaderSource(s, src);
      gl.compileShader(s);
      if (!gl.getShaderParameter(s, gl.COMPILE_STATUS) && !gl.isContextLost()) throw new Error(gl.getShaderInfoLog(s) ?? "shader");
      gl.attachShader(program, s);
    }
    gl.linkProgram(program);
    gl.useProgram(program);
    this.at = (name) => gl.getUniformLocation(program, name);
    gl.uniform2f(this.at("uRes"), w, h);
    gl.uniform1f(this.at("uSeed"), (seed * 0.37) % 6);
    gl.uniform1f(this.at("uLight"), light ? 1 : 0);
  }
  frame(ms: number) {
    const { gl } = this;
    if (gl.isContextLost()) throw new Error("contexto WebGL perdido");
    gl.viewport(0, 0, this.w, this.h);
    gl.uniform1f(this.at("uTime"), ms / 1000);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
  }
  dispose() {
    this.gl.getExtension("WEBGL_lose_context")?.loseContext();
  }
}

/** One still picture: the card in Ajustes. */
export function arenaStill(w: number, h: number, light: boolean): HTMLCanvasElement {
  const gl = document.createElement("canvas");
  const out = document.createElement("canvas");
  out.width = w;
  out.height = h;
  const scene = new Arena(gl, w, h, 7, light);
  scene.frame(4000);
  out.getContext("2d")!.drawImage(gl, 0, 0);
  scene.dispose();
  return out;
}
