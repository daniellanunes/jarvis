// The Reuniões tab: record a meeting (microphone + the PC's sound), then see
// each one's summary, decisions, tasks (with their Trello cards) and the
// transcript. Recording and processing live in meetings.rs.

import "./meetings.css";
import { Bridge, type Meeting, type MeetingTask, type TrelloBoard, type TrelloListRef } from "../core/bridge";
import { State, type Settings } from "../core/state";
import { h } from "../views/dom";
import { clockOf, statusLabel, taskMeta, toSend } from "./meetings_util";

export { clockOf } from "./meetings_util";

export interface MeetingsHost {
  rerender(): void;
  saveSettings(s: Settings): Promise<void>;
  toast(text: string): void;
  /** The meeting being recorded, and since when (ms). */
  recording(): { id: string; title: string; startedAt: number } | null;
  /** An empty page with the mascot (asleep), when the host has one. */
  empty?(text: string): HTMLElement;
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
  let showRaw = false;
  let showSettings = false;
  /** The tasks being reviewed (a copy of the open meeting's), and if edited. */
  let draft: MeetingTask[] | null = null;
  let draftOf = "";
  let dirty = false;
  let sending = false;
  let boards: TrelloBoard[] | null = null;
  let lists: { board: string; items: TrelloListRef[] | null } = { board: "\u0000", items: null };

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
    if (m.id === draftOf && !dirty) draft = null;
  }

  type BoolKey = "jarvisMeetingTrello" | "jarvisMeetingObsidian" | "jarvisMeetingKeepAudio" | "jarvisMeetingFix" | "jarvisMeetingReview";
  const save = async (patch: Partial<Settings>) => {
    await host.saveSettings({ ...State.settings, ...patch });
    host.rerender();
  };
  /** A pair of chips where one is chosen. */
  const choice = <T extends string>(value: T, options: [T, string, string][], onPick: (v: T) => void) =>
    h(
      "div",
      { class: "row", style: "gap:6px;flex-wrap:wrap" },
      ...options.map(([v, label, tip]) => h("button", { class: `outfit-chip ${value === v ? "on" : ""}`, text: label, title: tip, onclick: () => onPick(v) })),
    );

  /** The meeting options: transcription, which tasks, and how they go to Trello. */
  function settingsPanel(): HTMLElement {
    const st = State.settings;
    const group = (label: string, ...kids: (HTMLElement | string)[]) => h("div", { class: "meet-opt" }, h("div", { class: "meet-sec-title", text: label }), ...kids);
    const hint = (text: string) => h("div", { class: "tt-hint", style: "margin:4px 0 0", text });

    const vocab = h("textarea", {
      class: "input meet-vocab",
      rows: 2,
      placeholder: "Ex.: Bia, Rafael, Supabase, Kubernetes, ACME Ltda, sprint, deploy",
    }) as HTMLTextAreaElement;
    vocab.value = st.jarvisMeetingVocab ?? "";
    vocab.addEventListener("change", () => void host.saveSettings({ ...State.settings, jarvisMeetingVocab: vocab.value.trim() }));

    // Trello: board and list.
    const trelloOn = st.jarvisMeetingTrello ?? true;
    const board = st.jarvisMeetingTrelloBoard ?? "";
    const boardSel = h("select", { class: "input meet-select" }) as HTMLSelectElement;
    const listSel = h("select", { class: "input meet-select" }) as HTMLSelectElement;
    if (trelloOn) {
      if (boards === null) {
        boards = [];
        void Bridge.trelloBoards()
          .then((b) => { boards = b ?? []; host.rerender(); })
          .catch(() => { boards = []; });
      }
      boardSel.append(h("option", { value: "", text: "Quadro padrão do Trello" }) as HTMLOptionElement);
      for (const b of boards) boardSel.append(h("option", { value: b.id, text: b.name }) as HTMLOptionElement);
      boardSel.value = board;
      boardSel.addEventListener("change", () => void save({ jarvisMeetingTrelloBoard: boardSel.value, jarvisMeetingTrelloList: "" }));
      if (lists.board !== board) {
        lists = { board, items: null };
        void Bridge.trelloLists(board)
          .then((l) => { if (lists.board === board) { lists.items = l ?? []; host.rerender(); } })
          .catch(() => { if (lists.board === board) lists.items = []; });
      }
      listSel.append(h("option", { value: "", text: "Lista “A fazer” (automático)" }) as HTMLOptionElement);
      for (const l of lists.items ?? []) listSel.append(h("option", { value: l.id, text: l.name }) as HTMLOptionElement);
      listSel.value = st.jarvisMeetingTrelloList ?? "";
      listSel.addEventListener("change", () => void save({ jarvisMeetingTrelloList: listSel.value }));
    }

    return h(
      "div",
      { class: "tt-card meet-opts" },
      group(
        "Transcrição",
        hint("Nomes de pessoas, projetos, clientes e termos que aparecem nas reuniões (separados por vírgula). O Jarvis usa para acertar essas palavras."),
        vocab,
        h("div", { class: "row", style: "gap:6px;flex-wrap:wrap;margin-top:6px" }, toggle("jarvisMeetingFix", "Corrigir palavras com IA", true, "Depois de transcrever, a IA corrige palavras ouvidas errado (sem mudar o que foi dito)")),
      ),
      group(
        "Quais tarefas",
        choice((st.jarvisMeetingTasksFrom ?? "all") as "all" | "mine", [
          ["all", "De todos", "Tarefas ditas por qualquer participante"],
          ["mine", "Só o que eu falei", "Só tarefas que vieram do seu microfone: o que você assumiu, pediu ou definiu"],
        ], (v) => void save({ jarvisMeetingTasksFrom: v })),
        hint("“Você” é o que entra pelo seu microfone; “Outros” é o som da chamada. Com fone de ouvido a separação fica perfeita."),
        h("div", { class: "row", style: "gap:6px;flex-wrap:wrap;margin-top:6px" }, toggle("jarvisMeetingReview", "Revisar antes de mandar ao Trello", true, "As tarefas ficam esperando você conferir na reunião; só vão ao Trello quando você mandar")),
      ),
      group(
        "Trello",
        h("div", { class: "row", style: "gap:6px;flex-wrap:wrap" }, toggle("jarvisMeetingTrello", "Tarefas no Trello", true, "As tarefas da reunião viram cartões no Trello")),
        trelloOn
          ? h(
              "div",
              { class: "meet-trello-opts" },
              h("div", { class: "meet-grid" }, boardSel, listSel),
              choice((st.jarvisMeetingTrelloMode ?? "cards") as "cards" | "checklist", [
                ["cards", "Um cartão por tarefa", "Cada tarefa vira um cartão com etiqueta “Reunião”, responsável, prazo e o trecho da conversa"],
                ["checklist", "Um cartão da reunião", "Um cartão com o resumo e as decisões, e as tarefas numa checklist"],
              ], (v) => void save({ jarvisMeetingTrelloMode: v })),
              hint("Os cartões ganham a etiqueta “Reunião”, a descrição com a reunião, o responsável (se estiver no quadro), o prazo e o trecho em que foi combinado. Tarefa repetida não vira outro cartão."),
            )
          : "",
      ),
      group(
        "Depois",
        h(
          "div",
          { class: "row", style: "gap:6px;flex-wrap:wrap" },
          toggle("jarvisMeetingObsidian", "Nota no Obsidian", true, "Salva a reunião em Reuniões/ no seu vault"),
          toggle("jarvisMeetingKeepAudio", "Guardar o áudio", false, "Mantém a gravação depois de transcrever (por padrão ela é apagada)"),
        ),
      ),
    );
  }

  /** The tasks of a finished meeting: review (keep or leave out, edit) and send to Trello. */
  function tasksSection(m: Meeting): HTMLElement {
    if (draftOf !== m.id || draft === null) {
      draft = m.tasks.map((t) => ({ ...t }));
      draftOf = m.id;
      dirty = false;
    }
    const tasks = draft;
    const editable = m.status === "done";
    const pending = toSend(tasks);
    const rows = tasks.map((t) => {
      const sent = !!t.cardUrl;
      const box = h("button", {
        class: `meet-task-box ${sent ? "sent" : t.skip ? "" : "on"}`,
        title: sent ? "Já está no Trello" : t.skip ? "Fora: não vai ao Trello" : "Vai ao Trello",
        disabled: sent || !editable,
        onclick: () => { t.skip = !t.skip; dirty = true; host.rerender(); },
      });
      const text = sent || !editable
        ? h("div", { class: "meet-task-text", text: t.text })
        : (() => {
            const i = h("input", { class: "meet-task-input", value: t.text, title: "Edite o texto da tarefa" }) as HTMLInputElement;
            i.addEventListener("input", () => { t.text = i.value; dirty = true; });
            return i;
          })();
      const meta = sent || !editable
        ? (taskMeta(t) ? h("div", { class: "meet-row-sub", text: taskMeta(t) }) : "")
        : (() => {
            const owner = h("input", { class: "meet-task-mini", value: t.owner, placeholder: "Responsável" }) as HTMLInputElement;
            owner.addEventListener("input", () => { t.owner = owner.value; dirty = true; });
            const due = h("input", { class: "meet-task-mini", type: "date", value: t.due, title: "Prazo" }) as HTMLInputElement;
            due.addEventListener("change", () => { t.due = due.value; dirty = true; });
            return h("div", { class: "row", style: "gap:6px;margin-top:4px;align-items:center;flex-wrap:wrap" }, owner, due, t.from ? h("span", { class: `meet-from ${t.from === "Você" ? "me" : ""}`, text: t.from }) : "");
          })();
      return h(
        "div",
        { class: `meet-task ${t.skip && !sent ? "skipped" : ""}` },
        box,
        h("div", { style: "flex:1;min-width:0" }, text, meta, t.quote ? h("div", { class: "meet-quote", text: `“${t.quote}”` }) : ""),
        sent ? h("button", { class: "btn btn-sm btn-ghost", text: "Trello", title: "Abrir o cartão no Trello", onclick: () => void Bridge.jarvisOpenTarget(t.cardUrl) }) : "",
      );
    });
    const submit = async (send: boolean) => {
      if (sending) return;
      sending = true;
      host.rerender();
      try {
        const next = await Bridge.meetingSaveTasks(m.id, tasks, send);
        onUpdate(next);
        draft = null;
        dirty = false;
        host.toast(send ? `${pending === 1 ? "1 tarefa enviada" : `${pending} tarefas enviadas`} ao Trello.` : "Tarefas salvas.");
      } catch (e) {
        host.toast(String(e).replace(/^Error:\s*/, ""));
      } finally {
        sending = false;
        host.rerender();
      }
    };
    const actions = editable && (pending > 0 || dirty)
      ? h(
          "div",
          { class: "row", style: "gap:6px;margin-top:8px;flex-wrap:wrap" },
          pending > 0 && (State.settings.jarvisMeetingTrello ?? true)
            ? h("button", { class: "btn btn-sm", text: sending ? "Enviando…" : pending === 1 ? "Mandar 1 ao Trello" : `Mandar ${pending} ao Trello`, onclick: () => void submit(true) })
            : "",
          dirty ? h("button", { class: "btn btn-sm btn-ghost", text: "Salvar alterações", onclick: () => void submit(false) }) : "",
        )
      : "";
    return h(
      "div",
      { class: "meet-sec" },
      h("div", { class: "meet-sec-title", text: "Tarefas" }),
      m.trelloPending && editable
        ? h("div", { class: "tt-hint", style: "margin:0 0 6px", text: "Confira antes de mandar ao Trello: desmarque o que não é tarefa e ajuste o texto, o responsável ou o prazo." })
        : "",
      h("div", { class: "meet-tasks" }, ...rows),
      actions,
    );
  }

  const toggle = (key: BoolKey, label: string, def: boolean, tip: string) => {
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
        { class: "row", style: "gap:6px;flex-wrap:wrap;margin-top:8px;align-items:center" },
        // The panel below has these too: shown here only while it is closed.
        showSettings ? "" : toggle("jarvisMeetingTrello", "Tarefas no Trello", true, "As tarefas da reunião viram cartões no Trello"),
        showSettings
          ? ""
          : choice((State.settings.jarvisMeetingTasksFrom ?? "all") as "all" | "mine", [
              ["all", "Tarefas de todos", "Tarefas ditas por qualquer participante"],
              ["mine", "Só o que eu falei", "Só tarefas que vieram do seu microfone"],
            ], (v) => void save({ jarvisMeetingTasksFrom: v })),
        h("button", { class: "link-btn", style: "margin-left:auto", text: showSettings ? "Fechar opções" : "Mais opções", onclick: () => { showSettings = !showSettings; host.rerender(); } }),
      ),
    );
  }

  function row(m: Meeting): HTMLElement {
    const working = m.status === "transcribing" || m.status === "summarizing";
    return h(
      "button",
      { class: `meet-row ${m.status}`, onclick: () => { open = m.id; showTranscript = false; showRaw = false; draft = null; host.rerender(); } },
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
          m.notionUrl ? h("button", { class: "btn btn-sm", text: "Abrir no Notion", onclick: () => void Bridge.jarvisOpenTarget(m.notionUrl) }) : "",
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
      m.tasks.length ? tasksSection(m) : "",
      m.transcript
        ? section(
            "Transcrição",
            h("button", { class: "link-btn", text: showTranscript ? "Esconder" : "Mostrar", onclick: () => { showTranscript = !showTranscript; host.rerender(); } }),
            showTranscript && m.transcriptRaw
              ? h("button", { class: "link-btn", style: "margin-left:10px", text: showRaw ? "Ver corrigida" : "Ver original (sem correção)", onclick: () => { showRaw = !showRaw; host.rerender(); } })
              : "",
            showTranscript ? h("pre", { class: "meet-transcript", text: showRaw && m.transcriptRaw ? m.transcriptRaw : m.transcript }) : "",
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
      showSettings ? settingsPanel() : "",
    );
    const items = (list ?? []).filter((m) => m.status !== "recording");
    if (list === null) main.append(h("div", { class: "tt-row-meta", text: "Carregando…" }));
    else if (!items.length) main.append(host.empty?.("Nenhuma reunião gravada ainda.") ?? h("div", { class: "tt-hint", text: "Nenhuma reunião gravada ainda." }));
    else main.append(h("div", { class: "meet-rows" }, ...items.map(row)));
  }

  return { render, onUpdate, refresh };
}
