// Notion: the connection card in Ajustes → IA & Voz → Pastas e integrações
// (also shown in the Notion tab while not connected), and where notes, tasks
// and meeting summaries go. The Rust side is notion.rs.

import { Bridge, type NotionItem, type NotionStatus } from "../core/bridge";
import { State, type Settings } from "../core/state";
import { h } from "../views/dom";
import { parseTarget, targetOf } from "./notion_util";

export interface NotionHost {
  rerender(): void;
  saveSettings(s: Settings): Promise<void>;
  toast(text: string): void;
  /** Connected or disconnected (the tab forgets what it loaded). */
  changed?(): void;
}

const clean = (e: unknown) => String(e).replace(/^Error:\s*/, "");

export function createNotionCard(host: NotionHost) {
  let status: NotionStatus | null = null;
  let busy = false;
  let msg = "";
  /** What was typed in the token field (survives a redraw while typing). */
  let typed = "";
  /** Pages and databases shared with the integration, for the selects. */
  let places: NotionItem[] | null = null;
  let placesError = "";

  async function refresh() {
    status = (await Bridge.notionStatus().catch(() => null)) ?? { connected: false, workspace: "", error: "" };
    host.rerender();
  }

  async function loadPlaces() {
    placesError = "";
    try {
      places = await Bridge.notionSearch("", "");
    } catch (e) {
      places = [];
      placesError = clean(e);
    }
    host.rerender();
  }

  /** A select of pages/databases saved as "page:<id>" (or a bare id for tasks). */
  function picker(label: string, key: "jarvisNotionNotes" | "jarvisNotionTasks" | "jarvisNotionMeetings", opts: { onlyDatabases?: boolean; none: string }): HTMLElement {
    const current = State.settings[key] ?? "";
    const bare = key === "jarvisNotionTasks";
    const list = (places ?? []).filter((p) => !opts.onlyDatabases || p.kind === "data_source");
    const value = (p: NotionItem) => (bare ? p.id : targetOf(p.kind, p.id));
    const sel = h("select", { class: "input", "data-notion": key, style: "flex:1;height:34px;min-width:0" }) as HTMLSelectElement;
    sel.append(h("option", { value: "", text: opts.none }));
    for (const p of list) sel.append(h("option", { value: value(p), text: `${p.icon ? `${p.icon} ` : ""}${p.title}${p.kind === "data_source" ? " (banco)" : ""}` }));
    // Chosen before but not among the recent ones: keep it.
    if (current && !list.some((p) => value(p) === current)) {
      const t = bare ? null : parseTarget(current);
      sel.append(h("option", { value: current, text: `Escolhido antes${t?.kind === "data_source" ? " (banco)" : ""}` }));
    }
    sel.value = current;
    sel.addEventListener("change", () => void host.saveSettings({ ...State.settings, [key]: sel.value }));
    return h("label", { class: "notion-pick" }, h("span", { class: "tt-row-meta", text: label }), sel);
  }

  function connectedView(el: HTMLElement, st: NotionStatus) {
    el.append(
      h(
        "div",
        { class: "row between", style: "align-items:center;gap:8px" },
        h("div", { class: "tt-row-meta", text: st.error ? st.error : `Conectado${st.workspace ? ` · ${st.workspace}` : ""}` }),
        h("button", {
          class: "btn btn-ghost",
          text: "Desconectar",
          onclick: async () => {
            await Bridge.notionDisconnect().catch(() => {});
            places = null;
            host.changed?.();
            await refresh();
          },
        }),
      ),
    );
    if (places === null) {
      void loadPlaces();
      el.append(h("div", { class: "tt-row-meta", style: "margin-top:8px", text: "Carregando suas páginas…" }));
      return;
    }
    el.append(
      h(
        "div",
        { class: "notion-picks" },
        picker("Anotações novas vão para", "jarvisNotionNotes", { none: "— escolha uma página —" }),
        picker("Banco de tarefas", "jarvisNotionTasks", { onlyDatabases: true, none: "— nenhum —" }),
        picker("Resumo das reuniões", "jarvisNotionMeetings", { none: "Não mandar para o Notion" }),
      ),
      placesError ? h("div", { class: "meet-error", text: placesError }) : "",
      h(
        "div",
        { class: "row", style: "gap:8px;align-items:center;margin-top:6px" },
        h("button", { class: "link-btn", text: "Atualizar lista", onclick: () => { places = null; host.rerender(); } }),
        h("span", { class: "tt-hint", style: "margin:0", text: places.length ? "Não achou uma página? Compartilhe com a integração (na página: ••• → Conexões)." : "Nenhuma página compartilhada ainda: na página do Notion, ••• → Conexões → escolha a integração." }),
      ),
      h("div", {
        class: "tt-hint",
        style: "margin:8px 0 0",
        text: "Por voz: “o que tem na minha página de ideias no Notion?”, “anota no Notion: comprar café”, “cria uma página no Notion sobre a viagem”, “minhas tarefas do Notion”, “conclui a tarefa pagar boleto no Notion”.",
      }),
    );
  }

  function card(): HTMLElement {
    const el = h("div", { class: "tt-card notion-card", style: "margin-bottom:8px" }, h("div", { class: "tt-card-title", text: "Notion (páginas, anotações e tarefas)" }));
    if (status === null) {
      void refresh();
      el.append(h("span", { class: "tt-row-meta", text: "Verificando conexão…" }));
      return el;
    }
    if (status.connected) {
      connectedView(el, status);
      return el;
    }
    const tokenIn = h("input", { class: "input", type: "password", placeholder: "Token da integração (ntn_…)", value: typed, style: "flex:1;height:34px", autocomplete: "off" }) as HTMLInputElement;
    tokenIn.addEventListener("input", () => (typed = tokenIn.value));
    const connect = async () => {
      if (busy) return;
      const t = tokenIn.value.trim();
      if (t.length < 20) {
        msg = "Cole o token da integração interna do Notion (começa com “ntn_”).";
        host.rerender();
        return;
      }
      busy = true;
      msg = "Conectando…";
      host.rerender();
      try {
        status = await Bridge.notionConnect(t);
        typed = "";
        msg = "";
        places = null;
        host.changed?.();
        host.toast(`Notion conectado${status.workspace ? `: ${status.workspace}` : ""}.`);
      } catch (e) {
        msg = clean(e);
      } finally {
        busy = false;
        host.rerender();
      }
    };
    tokenIn.addEventListener("keydown", (e) => {
      if (e.key === "Enter") void connect();
    });
    el.append(
      h("div", { class: "tt-searchbar" }, tokenIn, h("button", { class: "btn", text: busy ? "Conectando…" : "Conectar", onclick: () => void connect() })),
      msg ? h("div", { class: busy ? "tt-row-meta" : "meet-error", text: msg }) : "",
      h(
        "ol",
        { class: "tuya-steps" },
        h("li", { text: "Abra notion.so/profile/integrations → Nova integração. Tipo: Interna; escolha o seu espaço de trabalho." }),
        h("li", { text: "Em Capacidades, deixe marcado ler, atualizar e inserir conteúdo. Salve e copie o Token de integração interna (ntn_…)." }),
        h("li", { text: "Cole o token aqui e clique Conectar." }),
        h("li", { text: "No Notion, em cada página ou banco que o Jarvis pode usar: ••• → Conexões → escolha a integração (compartilhar uma página libera as que estão dentro dela)." }),
      ),
    );
    return el;
  }

  return { card, refresh, status: () => status };
}
