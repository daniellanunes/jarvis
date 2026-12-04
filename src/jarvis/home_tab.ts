// Casa (Home Assistant): the connection card in Ajustes and the tab with the
// user's devices — favorites first, then by room, then the sensors worth a
// glance. A tap turns a device on/off; locks, alarms and garages are voice
// only (with Permitir). The Rust side is home_assistant.rs.

import "./home.css";
import { Bridge, type HaEntity, type HaStatus } from "../core/bridge";
import { State, type Settings } from "../core/state";
import { h } from "../views/dom";
import { canToggle, groups, isOn, stateText } from "./home_util";

export interface HomeHost {
  rerender(): void;
  saveSettings(s: Settings): Promise<void>;
  toast(text: string): void;
}

const clean = (e: unknown) => String(e).replace(/^Error:\s*/, "");

export function createHomeTab(host: HomeHost) {
  let status: HaStatus | null = null;
  let list: HaEntity[] | null = null;
  let loading = false;
  let error = "";
  let query = "";
  let fetchedAt = 0;
  /** The connect card's last message and what was typed (kept across redraws). */
  let connectMsg = "";
  let typedUrl: string | null = null;
  let typedToken = "";
  const busy = new Set<string>();

  async function refreshStatus() {
    status = (await Bridge.haStatus().catch(() => null)) ?? { connected: false, url: "", name: "", version: "", error: "" };
    host.rerender();
  }

  async function load(force = false) {
    if (loading || (!force && Date.now() - fetchedAt < 5000 && list)) return;
    loading = true;
    try {
      list = (await Bridge.haEntities()) ?? [];
      error = "";
      fetchedAt = Date.now();
    } catch (e) {
      error = clean(e);
    } finally {
      loading = false;
      host.rerender();
    }
  }

  const favorites = () => State.settings.jarvisHaFavorites ?? [];

  async function toggleFavorite(id: string) {
    const f = favorites();
    const next = f.includes(id) ? f.filter((x) => x !== id) : [...f, id];
    await host.saveSettings({ ...State.settings, jarvisHaFavorites: next });
    host.rerender();
  }

  async function tap(e: HaEntity) {
    if (!canToggle(e)) {
      host.toast(e.domain === "lock" || e.domain === "alarm_control_panel" || e.domain === "cover" ? "Por segurança, isso só por voz (com Permitir)." : "Este é só para consulta.");
      return;
    }
    if (busy.has(e.id)) return;
    busy.add(e.id);
    host.rerender();
    try {
      const next = await Bridge.haToggle(e.id);
      if (list) list = list.map((x) => (x.id === next.id ? next : x));
    } catch (err) {
      host.toast(clean(err));
    } finally {
      busy.delete(e.id);
      host.rerender();
    }
  }

  function tile(e: HaEntity): HTMLElement {
    const fav = favorites().includes(e.id);
    const sensor = e.domain === "sensor" || e.domain === "binary_sensor";
    const alert = e.domain === "binary_sensor" && ["smoke", "gas", "moisture", "carbon_monoxide"].includes(e.deviceClass) && e.state === "on";
    return h(
      "div",
      {
        class: `ha-tile ${isOn(e) ? "on" : ""} ${sensor ? "sensor" : ""} ${alert ? "alert" : ""} ${busy.has(e.id) ? "busy" : ""} ${e.state === "unavailable" ? "off-line" : ""}`,
        "data-entity": e.id,
      },
      h(
        "button",
        { class: "ha-tile-main", title: canToggle(e) ? "Ligar/desligar" : e.id, onclick: () => void tap(e) },
        h("span", { class: "ha-dot" }),
        h("span", { class: "ha-tile-text" }, h("span", { class: "ha-name", text: e.name }), h("span", { class: "ha-state", text: stateText(e) })),
      ),
      h("button", { class: `ha-star ${fav ? "on" : ""}`, title: fav ? "Tirar dos favoritos" : "Favoritar", text: fav ? "★" : "☆", onclick: () => void toggleFavorite(e.id) }),
    );
  }

  function grid(): HTMLElement {
    const box = h("div", { class: "ha-groups" });
    const all = list ?? [];
    const gs = groups(all, favorites(), query);
    if (!gs.length) {
      box.append(h("div", { class: "tt-hint", text: query ? `Nada com “${query}”.` : "Nenhum dispositivo no Home Assistant." }));
      return box;
    }
    for (const g of gs) {
      box.append(h("div", { class: "ha-group" }, h("div", { class: "meet-sec-title", text: g.title }), h("div", { class: "ha-grid" }, ...g.items.map(tile))));
    }
    return box;
  }

  function render(main: HTMLElement) {
    if (status === null) void refreshStatus();
    if (!status || !status.connected) {
      // Not connected yet: the connection card right here (as the Trello tab does).
      main.append(
        h("div", { class: "page-head" }, h("div", { class: "page-title", text: "Casa" }), h("div", { class: "page-sub", text: "Casa inteligente com o Home Assistant" })),
        h("div", { class: "tt-hint", style: "margin:0 0 10px", text: "Controle luzes, ar, cortinas, TV e cenas por voz ou aqui, e receba avisos de porta aberta, fumaça, gás e alarme. Precisa de um Home Assistant na sua casa." }),
        settingsCard(),
      );
      return;
    }
    void load();
    const search = h("input", { class: "input tt-search", placeholder: "Procurar dispositivo ou cômodo", value: query, style: "flex:1;height:34px" }) as HTMLInputElement;
    const holder = h("div");
    search.addEventListener("input", () => {
      query = search.value;
      holder.replaceChildren(grid());
    });
    main.append(
      h(
        "div",
        { class: "page-head" },
        h("div", { class: "page-title", text: "Casa" }),
        h("div", { class: "page-sub", text: status?.name ? `${status.name} · Home Assistant` : "Home Assistant" }),
      ),
      h("div", { class: "tt-searchbar", style: "margin-bottom:10px" }, search, h("button", { class: "btn btn-ghost", text: loading ? "Atualizando…" : "Atualizar", onclick: () => void load(true) })),
      error ? h("div", { class: "meet-error", text: error }) : "",
      list === null ? h("div", { class: "tt-row-meta", text: "Carregando dispositivos…" }) : holder,
      h("div", { class: "tt-hint", style: "margin-top:10px", text: "Por voz: “liga a luz da sala”, “deixa o ar do quarto em 23”, “como está a casa?”. Trancas, alarme e portão pedem Permitir." }),
    );
    if (list !== null) holder.append(grid());
  }

  /** The connection card in Ajustes → IA & Voz → Pastas e integrações. */
  function settingsCard(): HTMLElement {
    const card = h("div", { class: "tt-card", style: "margin-bottom:8px" }, h("div", { class: "tt-card-title", text: "Home Assistant (casa inteligente)" }));
    if (status === null) {
      void refreshStatus();
      card.append(h("span", { class: "tt-row-meta", text: "Verificando conexão…" }));
      return card;
    }
    if (status.connected) {
      const alerts = State.settings.jarvisHaAlerts ?? true;
      card.append(
        h(
          "div",
          { class: "row between", style: "align-items:center;gap:8px" },
          h("span", { class: "tt-row-meta", text: status.error ? status.url : `Conectado a ${status.name || "Home Assistant"}${status.version ? ` (${status.version})` : ""}` }),
          h("button", {
            class: "btn btn-ghost",
            text: "Desconectar",
            onclick: async () => {
              await Bridge.haDisconnect().catch(() => {});
              list = null;
              await refreshStatus();
            },
          }),
        ),
        status.error ? h("div", { class: "meet-error", text: status.error }) : "",
        h(
          "div",
          { class: "row", style: "gap:6px;margin-top:8px" },
          h("button", {
            class: `filter-chip ${alerts ? "on" : ""}`,
            text: "Avisos no notch",
            title: "Porta ou janela abrindo, fumaça, gás, vazamento e alarme disparado",
            onclick: () => void host.saveSettings({ ...State.settings, jarvisHaAlerts: !alerts }).then(() => host.rerender()),
          }),
        ),
      );
      return card;
    }
    const url = h("input", { class: "input", placeholder: "Endereço, ex.: http://homeassistant.local:8123", value: typedUrl ?? State.settings.jarvisHaUrl ?? "", style: "flex:1;height:34px" }) as HTMLInputElement;
    const token = h("input", { class: "input", type: "password", placeholder: "Token de acesso de longa duração", value: typedToken, style: "flex:1;height:34px" }) as HTMLInputElement;
    url.addEventListener("input", () => (typedUrl = url.value));
    token.addEventListener("input", () => (typedToken = token.value));
    const msg = h("span", { class: "tt-row-meta", text: connectMsg });
    const connect = async () => {
      connectMsg = "Conectando…";
      msg.textContent = connectMsg;
      try {
        status = await Bridge.haConnect(url.value, token.value);
        list = null;
        connectMsg = "";
        typedToken = "";
        host.toast(`Home Assistant conectado${status.name ? `: ${status.name}` : ""}.`);
      } catch (e) {
        connectMsg = clean(e);
      }
      host.rerender();
    };
    card.append(
      h("div", { class: "tt-searchbar" }, url),
      h("div", { class: "tt-searchbar", style: "margin-top:6px" }, token, h("button", { class: "btn", text: "Conectar", onclick: () => void connect() })),
      msg,
      h("div", {
        class: "tt-hint",
        style: "margin:6px 0 0",
        text: "No Home Assistant: clique no seu perfil (canto inferior esquerdo) → Segurança → Tokens de acesso de longa duração → Criar token. Cole aqui com o endereço que você usa para abrir o Home Assistant (na rede de casa ou o da Nabu Casa).",
      }),
    );
    return card;
  }

  return {
    render,
    settingsCard,
    refreshStatus,
    /** Show the Casa tab in the sidebar? */
    connected: () => !!status?.connected,
  };
}
