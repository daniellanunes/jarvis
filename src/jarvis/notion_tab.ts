// The Notion tab: recent pages (search by title, read a page here), the tasks
// database, and a quick note. Not connected: the connection card. The Rust
// side is notion.rs (notion_search, notion_read, notion_tasks…).

import "./notion.css";
import { Bridge, type NotionItem, type NotionTaskList } from "../core/bridge";
import { State } from "../core/state";
import { h } from "../views/dom";
import { dueText, editedLabel, mdBlocks, parseTarget, type MdBlock } from "./notion_util";

export interface NotionTabHost {
  rerender(): void;
  toast(text: string): void;
  /** Ajustes → Pastas e integrações (to choose the tasks database or notes page). */
  openSettings(): void;
  card(): HTMLElement;
  status(): { connected: boolean; workspace: string; error: string } | null;
}

type Section = "pages" | "tasks" | "note";

const clean = (e: unknown) => String(e).replace(/^Error:\s*/, "");

interface Slot<T> {
  data: T | null;
  error: string;
  busy: boolean;
}
const slot = <T,>(): Slot<T> => ({ data: null, error: "", busy: false });

export function blockEl(b: MdBlock): HTMLElement {
  switch (b.kind) {
    case "gap":
      return h("div", { class: "nt-gap" });
    case "todo":
      return h("div", { class: `nt-todo ${b.done ? "done" : ""}` }, h("span", { class: "nt-box", text: b.done ? "✓" : "" }), h("span", { text: b.text }));
    case "code":
      return h("pre", { class: "nt-code", text: b.text });
    case "bullet":
    case "number":
      return h("div", { class: `nt-li nt-${b.kind}`, text: b.text });
    default:
      return h("div", { class: `nt-${b.kind}`, text: b.text });
  }
}

export function createNotionTab(host: NotionTabHost) {
  let section: Section = "pages";
  const pages = slot<NotionItem[]>();
  const tasks = slot<NotionTaskList>();
  let query = "";
  let reading: { item: NotionItem; md: string | null; error: string } | null = null;
  const leaving = new Set<string>();
  let noteTitle = "";
  let noteBody = "";
  let saving = false;

  async function load<T>(s: Slot<T>, fetch: () => Promise<T>) {
    if (s.busy) return;
    s.busy = true;
    host.rerender();
    try {
      s.data = await fetch();
      s.error = "";
    } catch (e) {
      s.error = clean(e);
    } finally {
      s.busy = false;
      host.rerender();
    }
  }

  const ensure = () => {
    if (section === "pages" && pages.data === null && !pages.busy && !pages.error) void load(pages, () => Bridge.notionSearch(query, ""));
    if (section === "tasks" && State.settings.jarvisNotionTasks && tasks.data === null && !tasks.busy && !tasks.error) void load(tasks, () => Bridge.notionTasks());
  };

  const state = <T,>(s: Slot<T>, what: string): HTMLElement | null => {
    if (s.error) return h("div", { class: "meet-error", text: s.error });
    if (s.data === null) return h("div", { class: "tt-row-meta", text: `Carregando ${what}…` });
    return null;
  };

  function readerView(r: NonNullable<typeof reading>): HTMLElement {
    const blocks = r.md === null ? [] : mdBlocks(r.md);
    return h(
      "div",
      { class: "notion-reader" },
      h(
        "div",
        { class: "row between", style: "align-items:center;gap:8px;margin-bottom:8px" },
        h("button", { class: "link-btn", text: "‹ Páginas", onclick: () => { reading = null; host.rerender(); } }),
        r.item.url ? h("button", { class: "btn btn-sm btn-ghost", text: "Abrir no Notion", onclick: () => void Bridge.jarvisOpenTarget(r.item.url) }) : "",
      ),
      h("div", { class: "nt-title", text: `${r.item.icon ? `${r.item.icon} ` : ""}${r.item.title}` }),
      r.error
        ? h("div", { class: "meet-error", text: r.error })
        : r.md === null
          ? h("div", { class: "tt-row-meta", text: "Abrindo…" })
          : blocks.length
            ? h("div", { class: "nt-body" }, ...blocks.map(blockEl))
            : h("div", { class: "tt-hint", text: "Página vazia." }),
    );
  }

  function pagesView(): HTMLElement {
    const box = h("div");
    if (reading) return box.appendChild(readerView(reading)), box;
    const input = h("input", { class: "input", placeholder: "Procurar pelo título (vazio = editadas por último)", value: query, style: "flex:1;height:34px" }) as HTMLInputElement;
    const run = () => {
      query = input.value.trim();
      pages.data = null;
      pages.error = "";
      void load(pages, () => Bridge.notionSearch(query, ""));
    };
    input.addEventListener("keydown", (e) => {
      if (e.key === "Enter") run();
    });
    box.append(h("div", { class: "tt-searchbar", style: "margin-bottom:10px" }, input, h("button", { class: "btn btn-ghost", text: "Buscar", onclick: run })));
    const st = state(pages, "suas páginas");
    if (st) return box.appendChild(st), box;
    if (!pages.data!.length) {
      box.append(h("div", { class: "tt-hint", text: query ? `Nenhuma página com “${query}” no título.` : "Nenhuma página compartilhada com o Jarvis ainda. No Notion: na página, ••• → Conexões → escolha a integração." }));
      return box;
    }
    box.append(h("div", { class: "meet-sec-title", text: query ? "Resultados" : "Editadas por último" }));
    box.append(
      h(
        "div",
        { class: "ms-list" },
        ...pages.data!.map((p) =>
          h(
            "button",
            {
              class: "ms-row",
              "data-notion-page": p.id,
              title: p.kind === "page" ? "Ler aqui" : "Abrir no Notion",
              onclick: async () => {
                if (p.kind !== "page") return void Bridge.jarvisOpenTarget(p.url);
                reading = { item: p, md: null, error: "" };
                host.rerender();
                try {
                  const md = await Bridge.notionRead(p.id);
                  if (reading?.item.id === p.id) reading.md = md;
                } catch (e) {
                  if (reading?.item.id === p.id) reading.error = clean(e);
                }
                host.rerender();
              },
            },
            h("span", { class: "nt-icon", text: p.icon || (p.kind === "page" ? "▤" : "▦") }),
            h(
              "span",
              { class: "ms-row-main" },
              h("span", { class: "ms-row-title", text: p.title }),
              h("span", { class: "ms-row-preview", text: [p.kind === "data_source" ? "Banco de dados" : "", editedLabel(p.edited)].filter(Boolean).join(" · ") }),
            ),
          ),
        ),
      ),
    );
    return box;
  }

  function tasksView(): HTMLElement {
    const box = h("div");
    if (!State.settings.jarvisNotionTasks) {
      box.append(
        h("div", { class: "tt-hint", text: "Escolha qual banco do Notion guarda as suas tarefas (um banco com uma caixa de “feito” ou uma coluna de status)." }),
        h("button", { class: "btn", text: "Escolher em Ajustes", onclick: () => host.openSettings() }),
      );
      return box;
    }
    const title = h("input", { class: "input", placeholder: "Nova tarefa", style: "flex:1;height:34px" }) as HTMLInputElement;
    const due = h("input", { class: "input ms-date", type: "date", title: "Prazo (opcional)" }) as HTMLInputElement;
    const add = async () => {
      const t = title.value.trim();
      if (!t) return;
      title.disabled = true;
      try {
        const task = await Bridge.notionTaskAdd(t, due.value || null);
        if (tasks.data) tasks.data.tasks = [task, ...tasks.data.tasks];
        host.toast("Tarefa criada no Notion.");
      } catch (e) {
        host.toast(clean(e));
      } finally {
        host.rerender();
      }
    };
    title.addEventListener("keydown", (e) => {
      if (e.key === "Enter") void add();
    });
    box.append(h("div", { class: "tt-searchbar", style: "margin-bottom:10px" }, title, due, h("button", { class: "btn", text: "Adicionar", onclick: () => void add() })));
    const st = state(tasks, "as tarefas");
    if (st) return box.appendChild(st), box;
    const v = tasks.data!;
    box.append(h("div", { class: "meet-sec-title", text: v.name || "Tarefas" }));
    if (!v.tasks.length) {
      box.append(h("div", { class: "tt-hint", text: "Nenhuma tarefa aberta. Tudo em dia!" }));
      return box;
    }
    box.append(
      h(
        "div",
        { class: "ms-list" },
        ...v.tasks.map((t) => {
          const d = dueText(t.due);
          return h(
            "div",
            { class: `ms-task ${leaving.has(t.id) ? "done" : ""}`, "data-notion-task": t.id },
            h("button", {
              class: "meet-task-box ms-check",
              title: "Concluir",
              onclick: async () => {
                if (leaving.has(t.id)) return;
                leaving.add(t.id);
                host.rerender();
                try {
                  await Bridge.notionTaskDone(t.id, true);
                  window.setTimeout(() => {
                    v.tasks = v.tasks.filter((x) => x.id !== t.id);
                    leaving.delete(t.id);
                    host.rerender();
                  }, 350);
                } catch (e) {
                  leaving.delete(t.id);
                  host.toast(clean(e));
                  host.rerender();
                }
              },
            }),
            h("span", { class: "ms-row-main" }, h("span", { class: "ms-row-title", text: t.title }), d.text ? h("span", { class: `ms-row-preview ${d.late ? "late" : ""}`, text: d.text }) : ""),
          );
        }),
      ),
    );
    return box;
  }

  function noteView(): HTMLElement {
    const box = h("div");
    if (!parseTarget(State.settings.jarvisNotionNotes)) {
      box.append(
        h("div", { class: "tt-hint", text: "Escolha a página (ou o banco) do Notion onde as anotações novas vão ficar." }),
        h("button", { class: "btn", text: "Escolher em Ajustes", onclick: () => host.openSettings() }),
      );
      return box;
    }
    const title = h("input", { class: "input", placeholder: "Título", value: noteTitle, style: "height:34px" }) as HTMLInputElement;
    const body = h("textarea", { class: "input notion-note-body", placeholder: "Escreva aqui (aceita Markdown: ## título, - lista, - [ ] tarefa)" }) as HTMLTextAreaElement;
    body.value = noteBody;
    title.addEventListener("input", () => (noteTitle = title.value));
    body.addEventListener("input", () => (noteBody = body.value));
    const save = async () => {
      if (saving) return;
      if (!noteTitle.trim()) {
        host.toast("Dê um título para a anotação.");
        return;
      }
      saving = true;
      host.rerender();
      try {
        const page = await Bridge.notionNote(noteTitle.trim(), noteBody);
        noteTitle = "";
        noteBody = "";
        pages.data = null;
        host.toast(`Página “${page.title}” criada no Notion.`);
      } catch (e) {
        host.toast(clean(e));
      } finally {
        saving = false;
        host.rerender();
      }
    };
    box.append(h("div", { class: "notion-note" }, title, body, h("div", { class: "row", style: "justify-content:flex-end" }, h("button", { class: "btn", text: saving ? "Salvando…" : "Salvar no Notion", onclick: () => void save() }))));
    return box;
  }

  function render(main: HTMLElement) {
    const st = host.status();
    if (!st || !st.connected) {
      main.append(
        h("div", { class: "page-head" }, h("div", { class: "page-title", text: "Notion" }), h("div", { class: "page-sub", text: "Páginas, anotações e tarefas" })),
        h("div", { class: "tt-hint", style: "margin:0 0 10px", text: "Conecte o seu Notion uma vez para o Jarvis procurar, ler e anotar nas suas páginas — por aqui ou por voz:" }),
        host.card(),
      );
      return;
    }
    ensure();
    const chip = (id: Section, label: string) =>
      h("button", {
        class: `filter-chip ${section === id ? "on" : ""}`,
        "data-section": id,
        text: label,
        onclick: () => {
          section = id;
          reading = null;
          host.rerender();
        },
      });
    const refresh = () => {
      const s = section === "tasks" ? tasks : pages;
      s.data = null;
      s.error = "";
      reading = null;
      ensure();
      host.rerender();
    };
    main.append(
      h("div", { class: "page-head" }, h("div", { class: "page-title", text: "Notion" }), h("div", { class: "page-sub", text: st.error || st.workspace || "Conectado" })),
      h(
        "div",
        { class: "row between", style: "align-items:center;gap:8px;margin-bottom:10px" },
        h("div", { class: "row", style: "gap:5px;flex-wrap:wrap" }, chip("pages", "Páginas"), chip("tasks", "Tarefas"), chip("note", "Nova anotação")),
        section === "note" ? "" : h("button", { class: "btn btn-sm btn-ghost", text: "Atualizar", onclick: refresh }),
      ),
      section === "pages" ? pagesView() : section === "tasks" ? tasksView() : noteView(),
    );
  }

  /** Forget what was loaded (after connecting, disconnecting or changing Ajustes). */
  function reset() {
    for (const s of [pages, tasks] as Slot<unknown>[]) {
      s.data = null;
      s.error = "";
    }
    reading = null;
  }

  return { render, reset };
}
