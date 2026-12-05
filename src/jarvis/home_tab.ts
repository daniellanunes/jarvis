// Casa: the user's smart home — Home Assistant and/or Smart Life / Tuya.
// With neither connected, the tab asks which one and shows its connect form;
// with one, the devices (favorites first, then by room, then the sensors worth
// a glance), and the other one is added in Ajustes. A tap turns a device
// on/off; locks, alarms and garages are voice only (with Permitir).
// The Rust side is home_assistant.rs (which merges in tuya.rs).

import "./home.css";
import { Bridge, type HaEntity, type HaStatus, type TuyaStatus } from "../core/bridge";
import { State, type Settings } from "../core/state";
import { h } from "../views/dom";
import { canToggle, groups, isOn, stateText } from "./home_util";

export interface HomeHost {
  rerender(): void;
  saveSettings(s: Settings): Promise<void>;
  toast(text: string): void;
}

const clean = (e: unknown) => String(e).replace(/^Error:\s*/, "");

/** Tuya's data centers (tuya.rs REGIONS). */
const TUYA_REGIONS: [string, string][] = [
  ["us", "Américas (oeste) — Brasil e a maior parte das Américas"],
  ["us-e", "Américas (leste)"],
  ["eu", "Europa (central)"],
  ["eu-w", "Europa (oeste)"],
  ["in", "Índia"],
  ["cn", "China"],
];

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
  /** Smart Life / Tuya: its status and its connect form (kept across redraws). */
  let tuya: TuyaStatus | null = null;
  let tuyaMsg = "";
  let tuyaBusy = false;
  let typedTuyaId = "";
  let typedTuyaSecret = "";
  let typedRegion: string | null = null;
  /** The tab with nothing connected: which system is being set up ("" = the choice). */
  let setup: "" | "ha" | "tuya" = "";

  async function refreshStatus() {
    const [ha, tu] = await Promise.all([Bridge.haStatus().catch(() => null), Bridge.tuyaStatus().catch(() => null)]);
    status = ha ?? { connected: false, url: "", name: "", version: "", error: "" };
    tuya = tu ?? { connected: false, region: "us", devices: 0, error: "" };
    host.rerender();
  }

  const haOn = () => !!status?.connected;
  const tuyaOn = () => !!tuya?.connected;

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

  /** Nothing connected: which system the house uses, then its form. */
  function chooser(main: HTMLElement) {
    main.append(h("div", { class: "page-head" }, h("div", { class: "page-title", text: "Casa" }), h("div", { class: "page-sub", text: "Casa inteligente" })));
    if (setup) {
      main.append(
        h("button", { class: "link-btn", style: "margin-bottom:8px", text: "‹ Escolher outro sistema", onclick: () => { setup = ""; host.rerender(); } }),
        setup === "ha" ? settingsCard() : tuyaCard(),
      );
      return;
    }
    const choice = (id: "ha" | "tuya", title: string, desc: string, needs: string) =>
      h(
        "div",
        { class: "tt-card casa-choice", "data-system": id },
        h("div", { class: "casa-choice-title", text: title }),
        h("div", { class: "tt-hint", style: "margin:4px 0 0", text: desc }),
        h("div", { class: "tt-row-meta", style: "margin-top:8px", text: needs }),
        h("button", { class: "btn", style: "margin-top:12px", text: "Configurar", onclick: () => { setup = id; host.rerender(); } }),
      );
    main.append(
      h("div", { class: "tt-hint", style: "margin:0 0 12px", text: "Controle luzes, tomadas, ar, cortinas e cenas por voz ou aqui. Qual sistema a sua casa usa? (Dá para ter os dois: o outro se adiciona depois em Ajustes.)" }),
      h(
        "div",
        { class: "casa-choices" },
        choice("tuya", "Smart Life / Tuya", "Tomadas, lâmpadas, interruptores, cortinas e sensores Wi-Fi que você usa no app Smart Life (ou Tuya Smart).", "Precisa de um projeto grátis na plataforma da Tuya (passo a passo no card)."),
        choice("ha", "Home Assistant", "Tudo o que o seu Home Assistant controla, com cômodos, cenas e avisos de porta, fumaça, gás e alarme.", "Precisa de um Home Assistant rodando na sua casa."),
      ),
    );
  }

  function render(main: HTMLElement) {
    if (status === null || tuya === null) void refreshStatus();
    if (!haOn() && !tuyaOn()) {
      chooser(main);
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
        h("div", {
          class: "page-sub",
          text: [haOn() ? (status?.name ? `${status.name} · Home Assistant` : "Home Assistant") : "", tuyaOn() ? "Smart Life" : ""].filter(Boolean).join(" + "),
        }),
      ),
      h("div", { class: "tt-searchbar", style: "margin-bottom:10px" }, search, h("button", { class: "btn btn-ghost", text: loading ? "Atualizando…" : "Atualizar", onclick: () => void load(true) })),
      error ? h("div", { class: "meet-error", text: error }) : "",
      list === null ? h("div", { class: "tt-row-meta", text: "Carregando dispositivos…" }) : holder,
      h("div", { class: "tt-hint", style: "margin-top:10px", text: "Por voz: “liga a tomada da sala”, “deixa a luz do quarto em 40%”, “como está a casa?”. Trancas, alarme e portão pedem Permitir." }),
      // One connected: where to add the other.
      !haOn() || !tuyaOn()
        ? h("div", { class: "tt-hint", style: "margin-top:4px", text: `Para adicionar ${haOn() ? "o Smart Life / Tuya" : "o Home Assistant"}, vá em Ajustes → IA & Voz → Pastas e integrações.` })
        : "",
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

  /** The Smart Life / Tuya card (Ajustes, and the tab while nothing is connected). */
  function tuyaCard(): HTMLElement {
    const card = h("div", { class: "tt-card tuya-card", style: "margin-bottom:8px" }, h("div", { class: "tt-card-title", text: "Smart Life / Tuya (tomadas e lâmpadas Wi-Fi)" }));
    if (tuya === null) {
      void refreshStatus();
      card.append(h("span", { class: "tt-row-meta", text: "Verificando conexão…" }));
      return card;
    }
    if (tuya.connected) {
      const region = TUYA_REGIONS.find((r) => r[0] === tuya!.region)?.[1].split(" — ")[0] ?? tuya.region;
      card.append(
        h(
          "div",
          { class: "row between", style: "align-items:center;gap:8px" },
          h("span", { class: "tt-row-meta", text: `Conectado · ${tuya.devices === 1 ? "1 aparelho" : `${tuya.devices} aparelhos`} · ${region}` }),
          h("button", {
            class: "btn btn-ghost",
            text: "Desconectar",
            onclick: async () => {
              await Bridge.tuyaDisconnect().catch(() => {});
              list = null;
              await refreshStatus();
            },
          }),
        ),
        tuya.error ? h("div", { class: "meet-error", text: tuya.error }) : "",
      );
      return card;
    }
    const id = h("input", { class: "input", placeholder: "Access ID / Client ID", value: typedTuyaId, style: "flex:1;height:34px" }) as HTMLInputElement;
    const secret = h("input", { class: "input", type: "password", placeholder: "Access Secret / Client Secret", value: typedTuyaSecret, style: "flex:1;height:34px" }) as HTMLInputElement;
    const region = h("select", { class: "input", style: "flex:1;height:34px" }) as HTMLSelectElement;
    for (const [v, label] of TUYA_REGIONS) region.append(h("option", { value: v, text: label }) as HTMLOptionElement);
    region.value = typedRegion ?? State.settings.jarvisTuyaRegion ?? "us";
    id.addEventListener("input", () => (typedTuyaId = id.value));
    secret.addEventListener("input", () => (typedTuyaSecret = secret.value));
    region.addEventListener("change", () => (typedRegion = region.value));
    const connect = async () => {
      if (tuyaBusy) return;
      tuyaBusy = true;
      tuyaMsg = "Conectando…";
      host.rerender();
      try {
        tuya = await Bridge.tuyaConnect(id.value, secret.value, region.value);
        list = null;
        typedTuyaSecret = "";
        tuyaMsg = "";
        setup = "";
        host.toast(`Smart Life conectado: ${tuya.devices === 1 ? "1 aparelho" : `${tuya.devices} aparelhos`}.`);
      } catch (e) {
        tuyaMsg = clean(e);
      } finally {
        tuyaBusy = false;
        host.rerender();
      }
    };
    card.append(
      h("div", { class: "tt-searchbar" }, id),
      h("div", { class: "tt-searchbar", style: "margin-top:6px" }, secret),
      h("div", { class: "tt-searchbar", style: "margin-top:6px" }, region, h("button", { class: "btn", text: tuyaBusy ? "Conectando…" : "Conectar", onclick: () => void connect() })),
      h("span", { class: "tt-row-meta", text: tuyaMsg }),
      h("ol", { class: "tt-hint tuya-steps" },
        h("li", { text: "Em iot.tuya.com, crie uma conta e um projeto na nuvem (Cloud → Development → Create Cloud Project), com o data center da sua conta Smart Life." }),
        h("li", { text: "No projeto, em Devices → Link App Account, ligue a sua conta: leia o QR code com o app Smart Life (Eu → ícone de leitura no canto)." }),
        h("li", { text: "Em Overview, copie o Access ID e o Access Secret e cole aqui. Passo a passo com imagens no README." }),
      ),
    );
    return card;
  }

  return {
    render,
    settingsCard,
    tuyaCard,
    refreshStatus,
    /** Something connected (Home Assistant and/or Smart Life). */
    connected: () => haOn() || tuyaOn(),
  };
}
