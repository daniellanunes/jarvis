// Microsoft 365 (Outlook, calendar, To Do, OneDrive): the connection card in
// Ajustes → IA & Voz → Pastas e integrações. Personal and work/school
// accounts alike. The Rust side is microsoft.rs.

import { Bridge, type MsStatus } from "../core/bridge";
import { State, type Settings } from "../core/state";
import { h } from "../views/dom";

export interface MicrosoftHost {
  rerender(): void;
  saveSettings(s: Settings): Promise<void>;
  toast(text: string): void;
  /** Connected or disconnected (the tab forgets what it loaded). */
  changed?(): void;
}

const clean = (e: unknown) => String(e).replace(/^Error:\s*/, "");

/** A client id is a GUID ("00000000-0000-0000-0000-000000000000"). */
export function validClientId(id: string): boolean {
  return /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i.test(id.trim());
}

/** "Conta pessoal" / "Conta de trabalho ou escola". */
export function kindLabel(kind: string): string {
  return kind === "pessoal" ? "Conta pessoal" : kind === "trabalho" ? "Conta de trabalho ou escola" : "";
}

export function createMicrosoftCard(host: MicrosoftHost) {
  let status: MsStatus | null = null;
  let busy = false;
  let msg = "";
  /** What was typed in the ID field (survives a redraw while typing). */
  let typedId: string | null = null;

  async function refresh() {
    status = (await Bridge.msStatus().catch(() => null)) ?? { configured: false, connected: false, name: "", email: "", kind: "" };
    host.rerender();
  }

  function card(): HTMLElement {
    const el = h("div", { class: "tt-card", style: "margin-bottom:8px" }, h("div", { class: "tt-card-title", text: "Microsoft 365 (Outlook, calendário, To Do, OneDrive)" }));
    if (status === null) {
      void refresh();
      el.append(h("span", { class: "tt-row-meta", text: "Verificando conexão…" }));
      return el;
    }
    if (status.connected) {
      el.append(
        h(
          "div",
          { class: "row between", style: "align-items:center;gap:8px" },
          h(
            "div",
            { style: "min-width:0" },
            h("div", { class: "tt-row-meta", text: `Conectado${status.name ? ` como ${status.name}` : ""}${status.email ? ` (${status.email})` : ""}` }),
            status.kind ? h("div", { class: "tt-hint", style: "margin:2px 0 0", text: kindLabel(status.kind) }) : "",
          ),
          h("button", {
            class: "btn btn-ghost",
            text: "Desconectar",
            onclick: async () => {
              await Bridge.msLogout().catch(() => {});
              host.changed?.();
              await refresh();
            },
          }),
        ),
        h("div", {
          class: "tt-hint",
          style: "margin:8px 0 0",
          text: "Por voz: “tenho e-mail novo no Outlook?”, “o que tenho hoje no calendário?”, “cria uma tarefa no To Do: pagar o boleto”, “procura a planilha de custos no OneDrive”. Enviar e-mail sempre pede Permitir.",
        }),
      );
      return el;
    }
    const idIn = h("input", { class: "input", placeholder: "ID do aplicativo (cliente), ex.: 1b9a2c3d-…", value: typedId ?? State.settings.jarvisMsClientId ?? "", style: "flex:1;height:34px" }) as HTMLInputElement;
    idIn.addEventListener("input", () => (typedId = idIn.value));
    const note = h("span", { class: "tt-row-meta", text: msg });
    const connect = async () => {
      if (busy) return;
      const id = idIn.value.trim();
      if (!validClientId(id) && !status?.configured) {
        msg = "Cole o ID do aplicativo (cliente) — um código no formato 00000000-0000-0000-0000-000000000000.";
        host.rerender();
        return;
      }
      busy = true;
      msg = "Abrindo o login da Microsoft no navegador…";
      if (validClientId(id) && id !== (State.settings.jarvisMsClientId ?? "")) await host.saveSettings({ ...State.settings, jarvisMsClientId: id });
      host.rerender();
      try {
        status = await Bridge.msLogin();
        msg = "";
        host.changed?.();
        host.toast(`Microsoft 365 conectado${status.name ? `: ${status.name}` : ""}.`);
      } catch (e) {
        msg = clean(e);
      } finally {
        busy = false;
        host.rerender();
      }
    };
    el.append(
      h("div", { class: "tt-searchbar" }, idIn, h("button", { class: "btn", text: busy ? "Aguardando login…" : "Conectar conta Microsoft", onclick: () => void connect() })),
      note,
      h("div", {
        class: "tt-hint",
        style: "margin:6px 0 0",
        text: "Serve para conta pessoal (Outlook.com, Hotmail) e de trabalho ou escola. Uma vez só: em entra.microsoft.com → Registros de aplicativo → Novo registro; em Tipos de conta escolha “Contas em qualquer diretório organizacional e contas Microsoft pessoais”; em URI de redirecionamento escolha “Cliente público/nativo (móvel e área de trabalho)” com http://localhost. Copie o ID do aplicativo (cliente) e cole aqui. Passo a passo no README.",
      }),
    );
    return el;
  }

  return { card, refresh, status: () => status };
}
