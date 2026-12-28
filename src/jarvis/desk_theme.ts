// Ajustes → Área de trabalho: the theme of the whole desktop. The scene, the
// icons and the taskbar are drawn by desk.html (src/desk); the notch follows
// through html[data-desk] (desk_theme.css).

import "./desk_theme.css";
import { Orbit, Sheet } from "../desk/smooth";
import { glassStill } from "../desk/glass";
import { Scene } from "../desk/scene";
import { Sumi } from "../desk/sumi";
import { arenaStill } from "../desk/arena";
import type { Settings } from "../core/state";
import { h } from "../views/dom";

export const DESK_THEMES = [
  { id: "default", name: "Padrão", desc: "O Windows e o Jarvis como são hoje." },
  { id: "jarvis", name: "Folha técnica", desc: "Papel de projeto, linhas finas e um relógio de instrumento, na cor de destaque." },
  { id: "orbita", name: "Órbita", desc: "Um planeta e suas luas; ícones redondos e vidro escuro." },
  { id: "glass", name: "Liquid Glass", desc: "Vidro de verdade sobre seda, no estilo do macOS: a barra e os widgets dobram a luz." },
  { id: "sumi", name: "Nanquim", desc: "Pintura a tinta: montanhas, névoa e um sol vermelho. A barra some no papel." },
  { id: "bordo", name: "Bordô", desc: "Setup gamer: placas hexagonais, LED vermelho e o mascote de visor, em preto e branco." },
  { id: "pixel", name: "Pixel", desc: "Um lago em pixel art que muda com a hora, com o seu mascote na fogueira." },
] as const;

export function deskTheme(s: Settings): string {
  const id = s.jarvisDeskTheme ?? "default";
  return DESK_THEMES.some((t) => t.id === id) ? id : "default";
}

/** What the notch shows behind Liquid Glass: the desktop's own picture. */
let wall = "";
export function dressGlass(id: string, light: boolean): void {
  const want = id === "glass" ? (light ? "light" : "dark") : "";
  if (want === wall) return;
  wall = want;
  const style = document.documentElement.style;
  if (want) style.setProperty("--glass-wall", `url(${glassStill(1280, 720, light).toDataURL("image/jpeg", 0.92)})`);
  else style.removeProperty("--glass-wall");
}

/** A still picture of the theme, painted once per session, accent and mode. */
const thumbs = new Map<string, HTMLCanvasElement>();
function thumb(id: string, accent: string, light: boolean): HTMLElement {
  if (id === "default") return h("div", { class: "desk-win" });
  const key = `${id}|${accent}|${light}`;
  let c = thumbs.get(key);
  if (!c) {
    const [w, hgt] = [480, 270];
    if (id === "glass")
      c = glassStill(w, hgt, light, [{ x: 330, y: 22, w: 126, h: 62, radius: 20 }, { x: 330, y: 94, w: 126, h: 48, radius: 18 }, { x: 118, y: 226, w: 244, h: 32, radius: 16 }]);
    else if (id === "bordo") c = arenaStill(w, hgt, light);
    else {
      c = document.createElement("canvas");
      const scene = id === "pixel" ? new Scene(c, w, hgt, 7) : id === "jarvis" ? new Sheet(c, w, hgt, accent, light) : id === "sumi" ? new Sumi(c, w, hgt, 7, light) : new Orbit(c, w, hgt, 7, light);
      if (scene instanceof Scene) scene.setDaytime(light ? "day" : "night");
      scene.frame(4000);
    }
    if (id === "pixel") c.className = "px";
    thumbs.set(key, c);
  }
  return c;
}

export function renderDeskThemes(s: Settings, accent: string, light: boolean, save: (patch: Partial<Settings>) => Promise<void>): HTMLElement[] {
  const now = deskTheme(s);
  const flag = (key: "jarvisDeskWidgets" | "jarvisDeskIcons" | "jarvisDeskStart", title: string, desc: string) => {
    const on = s[key] !== false;
    return h(
      "div",
      { class: `nw-setting ${on ? "on" : ""}` },
      h(
        "button",
        { class: "nw-setting-head", role: "switch", "aria-checked": String(on), onclick: () => void save({ [key]: !on }) },
        h("div", { class: "nw-setting-text" }, h("div", { class: "nw-setting-title", text: title }), h("div", { class: "nw-setting-desc", text: desc })),
        h("span", { class: "nw-switch" }, h("span", { class: "nw-knob" })),
      ),
    );
  };
  const mode = s.jarvisScheme ?? "system";
  return [
    h(
      "div",
      { class: "desk-mode" },
      h(
        "div",
        { class: "appearance-seg", role: "radiogroup", "aria-label": "Modo" },
        ...([["system", "Sistema"], ["light", "Claro"], ["dark", "Escuro"]] as const).map(([id, label]) =>
          h("button", { class: mode === id ? "on" : "", role: "radio", "aria-checked": String(mode === id), text: label, onclick: () => void save({ jarvisScheme: id }) }),
        ),
      ),
      h("span", { class: "tt-hint", text: mode === "system" ? `Segue o Windows (agora: ${light ? "claro" : "escuro"}). Todo tema tem as duas versões.` : "Todo tema tem a versão clara e a escura." }),
    ),
    h(
      "div",
      { class: "desk-grid" },
      ...DESK_THEMES.map((t) =>
        h(
          "button",
          { class: `bg-option desk-card ${now === t.id ? "on" : ""}`, "data-theme": t.id, style: "text-align:left", onclick: () => void save({ jarvisDeskTheme: t.id }) },
          h("div", { class: "bg-thumb" }, thumb(t.id, accent, light)),
          h("b", { text: t.name }),
          h("small", { text: t.desc }),
        ),
      ),
    ),
    now === "default"
      ? h("div", { class: "tt-hint", text: "Escolha um tema para vestir a área de trabalho, a barra de tarefas e o notch." })
      : h(
          "div",
          { style: "display:flex;flex-direction:column;gap:8px" },
          flag("jarvisDeskIcons", "Ícones e barra de tarefas no tema", "Continuam no mesmo lugar e com os mesmos cliques; só o desenho muda."),
          s.jarvisDeskIcons === false ? "" : flag("jarvisDeskStart", "Menu Iniciar no tema", "O botão Iniciar e a tecla Windows abrem o menu do Jarvis, com os seus fixados. O do Windows fica a um clique."),
          flag("jarvisDeskWidgets", "Widgets na tela", "Relógio, clima, uso do PC, tarefas e música."),
          h("div", { class: "tt-hint", text: "Nada seu é alterado. Escolha Padrão, ou feche o Jarvis, e o Windows volta ao normal." }),
        ),
  ];
}
