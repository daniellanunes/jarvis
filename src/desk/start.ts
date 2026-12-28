// The Start menu of the themed desktop (desk.html?part=start): search, the pins
// and recent files Windows has, every program, the account and power.
// desk_start.rs opens it with the Start button or the Windows key and is the one
// that launches things; this only draws and says which item was chosen.

import { invoke } from "@tauri-apps/api/core";
import "../jarvis/desk_theme.css";
import "./start.css";
import { onEvent } from "../core/bridge";
import type { Settings } from "../core/state";
import { glassStill } from "./glass";
import { search, when, type Entry } from "./start_list";

export interface Menu { pins: Entry[]; recent: Entry[]; apps: Entry[]; user: string }
interface Shown { open: boolean; x: number; y: number; monW: number; monH: number }

interface Shared {
  tauri: boolean;
  art(theme: string, key: string, cells: number): Promise<HTMLCanvasElement | null>;
  watchLook(changed: () => void): Promise<void>;
  isLight(): boolean;
  onMine<T>(name: string, handler: (payload: T) => void): Promise<void>;
  sayAlive(drawn: () => boolean): () => void;
}

const el = <K extends keyof HTMLElementTagNameMap>(tag: K, cls = "", text = "") => Object.assign(document.createElement(tag), { className: cls, textContent: text });

const ICONS = {
  search: '<circle cx="9" cy="9" r="5.5"/><path d="m13.2 13.2 4 4"/>',
  power: '<path d="M10 2.8v6.4"/><path d="M6 5.2a6.4 6.4 0 1 0 8 0"/>',
  windows: '<path d="M3 3h6v6H3zM11 3h6v6h-6zM3 11h6v6H3zM11 11h6v6h-6z"/>',
};
const svg = (name: keyof typeof ICONS) => {
  const s = el("span", "ico");
  s.innerHTML = `<svg viewBox="0 0 20 20" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round">${ICONS[name]}</svg>`;
  return s;
};

export async function startMenu(root: HTMLElement, s: Shared, demo?: Menu) {
  document.body.className = "startmenu";
  let menu: Menu = { pins: [], recent: [], apps: [], user: "" };
  let theme = new URLSearchParams(location.search).get("tema") ?? "pixel";
  let drawn = false;
  let place: Shown = { open: false, x: 608, y: 248, monW: 1920, monH: 1080 };

  const panel = root.appendChild(el("div", "start"));
  panel.setAttribute("role", "dialog");
  panel.setAttribute("aria-label", "Menu Iniciar");
  const bar = panel.appendChild(el("label", "st-search"));
  const input = el("input");
  Object.assign(input, { type: "text", placeholder: "Pesquisar aplicativos e arquivos recentes", spellcheck: false, autocomplete: "off" });
  input.setAttribute("aria-label", "Pesquisar");
  bar.append(svg("search"), input);
  const body = panel.appendChild(el("div", "st-body"));
  const foot = panel.appendChild(el("div", "st-foot"));

  const ask = (what: string, arg = "") => void (s.tauri ? invoke("desk_start_do", { what, arg }) : console.info("[start]", what));

  /** Pictures only when they come into view: there are hundreds. */
  const seen = new IntersectionObserver((all) => {
    for (const e of all) {
      if (!e.isIntersecting) continue;
      seen.unobserve(e.target);
      const box = e.target as HTMLElement;
      const size = box.classList.contains("big") ? 40 : 28;
      void s.art(theme, box.dataset.key!, theme === "pixel" ? (size === 40 ? 18 : 14) : 16).then((pic) => {
        if (!pic) return void (box.textContent = box.dataset.letter!);
        const k = window.devicePixelRatio || 1;
        const c = el("canvas");
        // Drawn at its final size: a canvas shrunk by CSS gets rough edges.
        c.width = c.height = theme === "pixel" ? pic.width : Math.round(size * k);
        const g = c.getContext("2d")!;
        g.imageSmoothingQuality = "high";
        g.drawImage(pic, 0, 0, c.width, c.height);
        box.replaceChildren(c);
      });
    }
  }, { root: body, rootMargin: "200px" });

  function item(e: Entry, kind: "pin" | "file" | "app"): HTMLButtonElement {
    const b = el("button", `st-item ${kind}`);
    b.title = e.name;
    const pic = el("span", `pic ${kind === "pin" ? "big" : ""}`);
    pic.dataset.key = e.id;
    pic.dataset.letter = e.name.slice(0, 1).toUpperCase();
    seen.observe(pic);
    const text = el("span", "txt");
    text.append(el("span", "name", e.name));
    if (kind === "file") text.append(el("small", "", when(e.at)));
    b.append(pic, text);
    b.onclick = () => ask("open", e.id);
    return b;
  }
  const section = (title: string, cls: string, nodes: HTMLElement[]) => {
    if (!nodes.length) return [];
    const list = el("div", `st-list ${cls}`);
    list.append(...nodes);
    return [el("h2", "", title), list];
  };

  function draw() {
    seen.disconnect();
    const q = input.value;
    if (q.trim()) {
      const found = [...search(menu.apps, q).slice(0, 12).map((e) => item(e, "app")), ...search(menu.recent, q).map((e) => item(e, "file"))];
      const more = el("button", "st-item app find");
      const pic = el("span", "pic");
      pic.append(svg("search"));
      const text = el("span", "txt");
      text.append(el("span", "name", `Procurar “${q.trim()}” nos arquivos do PC`));
      more.append(pic, text);
      more.onclick = () => ask("find", q.trim());
      body.replaceChildren(...section(found.length ? "Resultados" : "Nenhum aplicativo com esse nome", "results", [...found, more]));
      body.querySelector(".st-item")?.classList.add("on");
    } else {
      body.replaceChildren(...section("Fixado", "pins", menu.pins.map((e) => item(e, "pin"))), ...section("Recente", "files", menu.recent.map((e) => item(e, "file"))), ...section("Todos os aplicativos", "apps", menu.apps.map((e) => item(e, "app"))));
      if (!body.children.length) body.append(el("p", "st-wait", "Carregando os seus aplicativos…"));
    }
    drawn = true;
  }

  // Account, Windows' own menu, power.
  const user = foot.appendChild(el("div", "st-user"));
  const photo = user.appendChild(el("span", "st-photo"));
  const name = user.appendChild(el("span", "name"));
  const own = foot.appendChild(el("button", "st-btn", "Menu do Windows"));
  own.prepend(svg("windows"));
  own.onclick = () => ask("windows");
  const power = foot.appendChild(el("button", "st-btn round"));
  power.append(svg("power"));
  power.title = "Energia";
  power.setAttribute("aria-label", "Energia");
  power.setAttribute("aria-expanded", "false");
  const powers = panel.appendChild(el("div", "st-power"));
  powers.hidden = true;
  for (const [id, label] of [["lock", "Bloquear"], ["signout", "Sair da conta"], ["sleep", "Suspender"], ["restart", "Reiniciar"], ["shutdown", "Desligar"]]) {
    const b = powers.appendChild(el("button", "", label));
    b.onclick = () => ask("power", id);
  }
  const showPowers = (on: boolean) => {
    powers.hidden = !on;
    power.setAttribute("aria-expanded", String(on));
    if (on) (powers.firstElementChild as HTMLElement).focus();
  };
  power.onclick = () => showPowers(powers.hidden);

  function dress() {
    const root = document.documentElement;
    root.dataset.desk = theme;
    root.style.removeProperty("--behind");
    if (theme === "glass") {
      // The menu is a pane of the same glass, over the same silk.
      const k = window.devicePixelRatio || 1;
      const [pad, w, h] = [16, innerWidth, innerHeight];
      const still = glassStill(place.monW, place.monH, s.isLight(), [{ x: place.x + pad * k, y: place.y + pad * k, w: (w - 2 * pad) * k, h: (h - 2 * pad) * k, radius: 30 * k }]);
      const cut = el("canvas");
      cut.width = (w - 2 * pad) * k;
      cut.height = (h - 2 * pad) * k;
      cut.getContext("2d")!.drawImage(still, -place.x - pad * k, -place.y - pad * k);
      root.style.setProperty("--behind", `url(${cut.toDataURL("image/jpeg", 0.92)})`);
    }
    draw();
  }

  function reset() {
    input.value = "";
    showPowers(false);
    body.scrollTop = 0;
    draw();
  }

  input.oninput = () => {
    body.scrollTop = 0;
    draw();
  };
  addEventListener("keydown", (e) => {
    if (e.key === "Escape") {
      if (!powers.hidden) showPowers(false), input.focus();
      else if (input.value) reset(), input.focus();
      else ask("close");
      return;
    }
    const items = [...body.querySelectorAll<HTMLElement>(".st-item")];
    if (document.activeElement === input) {
      const at = items.findIndex((x) => x.classList.contains("on"));
      if (e.key === "Enter" && !e.isComposing) items[Math.max(0, at)] && input.value.trim() && items[Math.max(0, at)].click();
      else if (e.key === "ArrowDown" || e.key === "ArrowUp") {
        e.preventDefault();
        if (!input.value.trim()) return items[0]?.focus();
        const next = Math.max(0, Math.min(items.length - 1, at + (e.key === "ArrowDown" ? 1 : -1)));
        items.forEach((x, i) => x.classList.toggle("on", i === next));
        items[next]?.scrollIntoView({ block: "nearest" });
      }
      return;
    }
    if (e.key.startsWith("Arrow") && !powers.hidden) {
      const all = [...powers.children] as HTMLElement[];
      const at = all.indexOf(document.activeElement as HTMLElement);
      e.preventDefault();
      return all[(at + (e.key === "ArrowDown" ? 1 : all.length - 1)) % all.length].focus();
    }
    const here = document.activeElement as HTMLElement;
    if (e.key.startsWith("Arrow") && items.includes(here)) {
      // The nearest one on that side.
      e.preventDefault();
      const a = here.getBoundingClientRect();
      const [dx, dy] = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }[e.key] ?? [0, 0];
      const far = (x: HTMLElement) => {
        const b = x.getBoundingClientRect();
        const [mx, my] = [b.x + b.width / 2 - a.x - a.width / 2, b.y + b.height / 2 - a.y - a.height / 2];
        const along = mx * dx + my * dy;
        return along < 4 ? Infinity : along + 4 * Math.abs(mx * dy + my * dx);
      };
      const best = items.reduce((p, x) => (far(x) < far(p) ? x : p));
      if (far(best) < Infinity) best.focus();
      else if (dy < 0) input.focus();
    } else if (e.key.length === 1 && !e.ctrlKey && !e.altKey && e.key !== " ") input.focus();
  });

  const load = async () => {
    menu = demo ?? (await invoke<Menu>("desk_start_menu"));
    menu.apps.sort((a, b) => a.name.localeCompare(b.name, "pt-BR", { sensitivity: "base" }));
    name.textContent = menu.user;
    if (!photo.style.backgroundImage) photo.textContent = menu.user.slice(0, 1).toUpperCase();
    draw();
  };
  if (s.tauri) {
    theme = (await invoke<{ settings: Settings }>("boot")).settings.jarvisDeskTheme ?? theme;
    await onEvent<Settings>("settings-changed", (n) => {
      if (n.jarvisDeskTheme === theme || !n.jarvisDeskTheme || n.jarvisDeskTheme === "default") return;
      theme = n.jarvisDeskTheme;
      dress();
    });
    void invoke<ArrayBuffer>("desk_start_photo").then((b) => {
      if (!b.byteLength) return;
      photo.textContent = "";
      photo.style.backgroundImage = `url(${URL.createObjectURL(new Blob([b]))})`;
    });
  }
  await s.watchLook(dress);
  await s.onMine<Shown>("desk-start", (p) => {
    if (!p.open) return void (panel.classList.remove("open"), reset());
    const moved = p.x !== place.x || p.y !== place.y || p.monW !== place.monW || p.monH !== place.monH;
    place = p;
    if (moved) dress();
    panel.classList.add("open");
    input.focus();
    requestAnimationFrame(() => input.focus());
  });
  await s.onMine("desk-start-menu", () => void load());
  addEventListener("focus", () => input.focus());
  let size = "";
  addEventListener("resize", () => size !== `${innerWidth}x${innerHeight}` && ((size = `${innerWidth}x${innerHeight}`), dress()));
  await load();
  dress();
  if (!s.tauri) panel.classList.add("open");
  s.sayAlive(() => drawn && menu.apps.length > 0)();
}
