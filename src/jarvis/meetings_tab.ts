// The Reuniões tab: record a meeting (microphone + the PC's sound), then see
// each one's summary, decisions, tasks (with their Trello cards) and the
// transcript. Recording and processing live in meetings.rs.

import "./meetings.css";
import { Bridge, type Meeting } from "../core/bridge";
import { State, type Settings } from "../core/state";
import { h } from "../views/dom";
import { clockOf, statusLabel } from "./meetings_util";

export { clockOf } from "./meetings_util";

export interface MeetingsHost {
  rerender(): void;
  saveSettings(s: Settings): Promise<void>;
  toast(text: string): void;
  /** The meeting being recorded, and since when (ms). */
  recording(): { id: string; title: string; startedAt: number } | null;
}

function dateOf(unix: number): string {
  const d = new Date(unix * 1000);
  return d.toLocaleString("pt-BR", { day: "2-digit", month: "2-digit", hour: "2-digit", minute: "2-digit" });
}

export function createMeetingsTab(host: MeetingsHost) {
  let list: Meeting[] | null = null;
  let open: string | null = null;
  let confirmDel = "";
  let title = "";
  let busy = false;
  let showTranscript = false;

  async function refresh() {
    list = (await Bridge.meetingList().catch(() => [])) ?? [];
    host.rerender();
  }

  /** A meeting changed (recording, progress, done): the list follows. */
  function onUpdate(m: Meeting) {
    if (!list) return;
    const i = list.findIndex((x) => x.id === m.id);
    if (i >= 0) list[i] = m;
    else list.unshift(m);
  }

  const toggle = (key: "jarvisMeetingTrello" | "jarvisMeetingObsidian" | "jarvisMeetingKeepAudio", label: string, def: boolean, tip: string) => {
    const on = State.settings[key] ?? def;
    return h("button", {
      class: `outfit-chip ${on ? "on" : ""}`,
      text: label,
      title: tip,
      onclick: async () => {
        await host.saveSettings({ ...State.settings, [key]: !on });
        host.rerender();
      },
    });
  };

  function recorder(): HTMLElement {
    const rec = host.recording();
    if (rec) {
      return h(
        "div",
        { class: "tt-card meet-rec on" },
        h(
          "div",
          { class: "row between", style: "align-items:center;gap:10px" },
          h(
            "div",
            { class: "row", style: "align-items:center;gap:10px;min-width:0" },
            h("span", { class: "rec-dot big" }),
            h(
              "div",
              { style: "min-width:0" },
              h("div", { class: "meet-rec-title", text: rec.title }),
              h("div", { class: "meet-rec-time rec-time", "data-since": String(rec.startedAt), text: clockOf((Date.now() - rec.startedAt) / 1000) }),
            ),
          ),
          h("button", {
            class: "btn",
            text: busy ? "Parando…" : "Parar e resumir",
            onclick: async () => {
              if (busy) return;
              busy = true;
              host.rerender();
              try {
                await Bridge.meetingStop();
                host.toast("Gravação encerrada. Vou transcrever e resumir.");
              } catch (e) {
                host.toast(String(e).replace(/^Error:\s*/, ""));
              } finally {
                busy = false;
                await refresh();
              }
            },
          }),
        ),
        h("div", { class: "tt-hint", style: "margin:8px 0 0", text: "Gravando o seu microfone e o som do PC. Avise os participantes que a reunião está sendo gravada." }),
      );
    }
    const input = h("input", { class: "input", placeholder: "Nome da reunião (opcional)", value: title, style: "flex:1;height:34px" }) as HTMLInputElement;
    input.addEventListener("input", () => (title = input.value));
    const start = async () => {
      if (busy) return;
      busy = true;
      try {
        await Bridge.meetingStart(title.trim() || null);
        title = "";
      } catch (e) {
        host.toast(String(e).replace(/^Error:\s*/, ""));
      } finally {
        busy = false;
        await refresh();
      }
    };
    input.addEventListener("keydown", (e) => {
      if (e.key === "Enter") void start();
    });
    return h(
      "div",
      { class: "tt-card meet-rec" },
      h("div", { class: "tt-searchbar" }, input, h("button", { class: "btn meet-start", onclick: () => void start() }, h("span", { class: "rec-dot" }), "Gravar reunião")),
      h("div", {
        class: "tt-hint",
        style: "margin:8px 0 0",
        text: "Ou diga “Jarvis, grava essa reunião”. Grava seu microfone e o som do PC (Meet, Zoom, Teams…). No fim, ele transcreve, resume, cria as tarefas no Trello e salva a nota no Obsidian.",
      }),
      h(
        "div",
        { class: "row", style: "gap:6px;flex-wrap:wrap;margin-top:8px" },
        toggle("jarvisMeetingTrello", "Tarefas no Trello", true, "Cada tarefa da reunião vira um cartão no quadro padrão do Trello"),
        toggle("jarvisMeetingObsidian", "Nota no Obsidian", true, "Salva a reunião em Reuniões/ no seu vault"),
        toggle("jarvisMeetingKeepAudio", "Guardar o áudio", false, "Mantém a gravação depois de transcrever (por padrão ela é apagada)"),
      ),
    );
  }

  function row(m: Meeting): HTMLElement {
    const working = m.status === "transcribing" || m.status === "summarizing";
    return h(
      "button",
      { class: `meet-row ${m.status}`, onclick: () => { open = m.id; showTranscript = false; host.rerender(); } },
      h(
        "div",
        { style: "min-width:0;flex:1;text-align:left" },
        h("div", { class: "meet-row-title", text: m.title }),
        h("div", { class: "meet-row-sub", text: `${dateOf(m.started)}${m.durationSecs ? ` · ${Math.max(1, Math.round(m.durationSecs / 60))} min` : ""}` }),
      ),
      h("span", { class: `meet-status ${m.status} ${working ? "pulse" : ""}`, text: statusLabel(m) }),
    );
  }

  function detail(m: Meeting): HTMLElement {
    const deleting = confirmDel === m.id;
    const section = (label: string, ...kids: (HTMLElement | string)[]) => h("div", { class: "meet-sec" }, h("div", { class: "meet-sec-title", text: label }), ...kids);
    return h(
      "div",
      { class: "meet-detail" },
      h(
        "div",
        { class: "row between", style: "align-items:center;gap:8px;flex-wrap:wrap" },
        h("button", { class: "link-btn", text: "‹ Reuniões", onclick: () => { open = null; host.rerender(); } }),
        h(
          "div",
          { class: "row", style: "gap:6px" },
          m.note ? h("button", { class: "btn btn-sm", text: "Abrir no Obsidian", onclick: () => void Bridge.meetingOpenNote(m.id).catch((e) => host.toast(String(e))) }) : "",
          m.status === "error" ? h("button", { class: "btn btn-sm", text: "Tentar de novo", onclick: () => void Bridge.meetingRetry(m.id).then(refresh) }) : "",
          h("button", {
            class: `btn btn-sm btn-ghost ${deleting ? "danger" : ""}`,
            text: deleting ? "Apagar mesmo?" : "Apagar",
            onclick: async () => {
              if (!deleting) {
                confirmDel = m.id;
                host.rerender();
                window.setTimeout(() => { if (confirmDel === m.id) { confirmDel = ""; host.rerender(); } }, 3000);
                return;
              }
              confirmDel = "";
              await Bridge.meetingDelete(m.id).catch((e) => host.toast(String(e)));
              open = null;
              await refresh();
            },
          }),
        ),
      ),
      h("div", { class: "page-title", style: "margin-top:4px", text: m.title }),
      h("div", { class: "meet-row-sub", text: `${dateOf(m.started)} · ${Math.max(1, Math.round(m.durationSecs / 60))} min${m.sources ? ` · ${m.sources}` : ""}` }),
      m.status === "error" ? h("div", { class: "meet-error", text: m.error || "Não consegui terminar." }) : "",
      m.status === "transcribing" || m.status === "summarizing" ? h("div", { class: "meet-status pulse", style: "margin-top:8px", text: statusLabel(m) }) : "",
      m.summary ? section("Resumo", h("p", { class: "meet-text", text: m.summary })) : "",
      m.decisions.length ? section("Decisões", h("ul", { class: "meet-list" }, ...m.decisions.map((d) => h("li", { text: d })))) : "",
      m.tasks.length
        ? section(
            "Tarefas",
            h(
              "div",
              { class: "meet-tasks" },
              ...m.tasks.map((t) =>
                h(
                  "div",
                  { class: "meet-task" },
                  h("span", { class: "meet-task-box" }),
                  h(
                    "div",
                    { style: "flex:1;min-width:0" },
                    h("div", { text: t.text }),
                    t.owner || t.due ? h("div", { class: "meet-row-sub", text: [t.owner, t.due ? `até ${t.due.split("-").reverse().join("/")}` : ""].filter(Boolean).join(" · ") }) : "",
                  ),
                  t.cardUrl ? h("button", { class: "btn btn-sm btn-ghost", text: "Trello", title: "Abrir o cartão no Trello", onclick: () => void Bridge.jarvisOpenTarget(t.cardUrl) }) : "",
                ),
              ),
            ),
          )
        : "",
      m.transcript
        ? section(
            "Transcrição",
            h("button", { class: "link-btn", text: showTranscript ? "Esconder" : "Mostrar", onclick: () => { showTranscript = !showTranscript; host.rerender(); } }),
            showTranscript ? h("pre", { class: "meet-transcript", text: m.transcript }) : "",
          )
        : "",
    );
  }

  function render(main: HTMLElement) {
    if (list === null) void refresh();
    const current = open ? list?.find((m) => m.id === open) : null;
    if (current) {
      main.append(detail(current));
      return;
    }
    main.append(
      h("div", { class: "page-head" }, h("div", { class: "page-title", text: "Reuniões" }), h("div", { class: "page-sub", text: "Gravação, transcrição, resumo e tarefas" })),
      recorder(),
    );
    const items = (list ?? []).filter((m) => m.status !== "recording");
    if (list === null) main.append(h("div", { class: "tt-row-meta", text: "Carregando…" }));
    else if (!items.length) main.append(h("div", { class: "tt-hint", text: "Nenhuma reunião gravada ainda." }));
    else main.append(h("div", { class: "meet-rows" }, ...items.map(row)));
  }

  return { render, onUpdate, refresh };
}
