// The Microsoft 365 tab: Outlook mail, the calendar, To Do and OneDrive, for
// personal and work/school accounts. Not connected: the connection card. The
// Rust side is microsoft.rs (ms_mail, ms_events, ms_todo…, ms_drive).

import "./microsoft.css";
import { Bridge, type MsDriveItem, type MsEvent, type MsMail, type MsTodo } from "../core/bridge";
import { h } from "../views/dom";
import { byDay, dayLabel, dueLabel, sizeLabel, timeSpan } from "./microsoft_util";
import { kindLabel } from "./microsoft_card";

export interface MicrosoftTabHost {
  rerender(): void;
  toast(text: string): void;
  /** The connection card (Ajustes), shown here while not connected. */
  card(): HTMLElement;
  status(): { connected: boolean; name: string; email: string; kind: string } | null;
}

type Section = "mail" | "calendar" | "todo" | "drive";

const clean = (e: unknown) => String(e).replace(/^Error:\s*/, "");

/** One list's loading state: data, error, in flight. */
interface Slot<T> {
  data: T | null;
  error: string;
  busy: boolean;
}
const slot = <T,>(): Slot<T> => ({ data: null, error: "", busy: false });

export function createMicrosoftTab(host: MicrosoftTabHost) {
  let section: Section = "mail";
  const mail = slot<MsMail[]>();
  const events = slot<MsEvent[]>();
  const todo = slot<MsTodo>();
  const drive = slot<MsDriveItem[]>();
  let mailQuery = "";
  let driveQuery = "";
  let reading: { item: MsMail; text: string | null; error: string } | null = null;
  const leaving = new Set<string>();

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
    if (section === "mail" && mail.data === null && !mail.busy && !mail.error) void load(mail, () => Bridge.msMail(mailQuery));
    if (section === "calendar" && events.data === null && !events.busy && !events.error) void load(events, () => Bridge.msEvents(7));
    if (section === "todo" && todo.data === null && !todo.busy && !todo.error) void load(todo, () => Bridge.msTodo());
    if (section === "drive" && drive.data === null && !drive.busy && !drive.error) void load(drive, () => Bridge.msDrive(driveQuery));
  };

  const state = <T,>(s: Slot<T>, what: string): HTMLElement | null => {
    if (s.error) return h("div", { class: "meet-error", text: s.error });
    if (s.data === null) return h("div", { class: "tt-row-meta", text: `Carregando ${what}…` });
    return null;
  };

  /** Search bar that runs on Enter or the button (no redraw while typing). */
  function searchBar(value: string, placeholder: string, run: (q: string) => void): HTMLElement {
    const input = h("input", { class: "input", placeholder, value, style: "flex:1;height:34px" }) as HTMLInputElement;
    input.addEventListener("keydown", (e) => {
      if (e.key === "Enter") run(input.value.trim());
    });
    return h("div", { class: "tt-searchbar", style: "margin-bottom:10px" }, input, h("button", { class: "btn btn-ghost", text: "Buscar", onclick: () => run(input.value.trim()) }));
  }

  function mailView(): HTMLElement {
    const box = h("div");
    if (reading) {
      const r = reading;
      box.append(
        h(
          "div",
          { class: "row between", style: "align-items:center;gap:8px;margin-bottom:8px" },
          h("button", { class: "link-btn", text: "‹ E-mails", onclick: () => { reading = null; host.rerender(); } }),
          r.item.webLink ? h("button", { class: "btn btn-sm btn-ghost", text: "Abrir no Outlook", onclick: () => void Bridge.jarvisOpenTarget(r.item.webLink) }) : "",
        ),
        h("div", { class: "ms-read-subject", text: r.item.subject }),
        h("div", { class: "meet-row-sub", text: `${r.item.from} · ${r.item.date}` }),
        r.error ? h("div", { class: "meet-error", text: r.error }) : r.text === null ? h("div", { class: "tt-row-meta", style: "margin-top:10px", text: "Abrindo…" }) : h("pre", { class: "ms-read-body", text: r.text }),
      );
      return box;
    }
    box.append(
      searchBar(mailQuery, "Buscar no Outlook (remetente, assunto, palavras)", (q) => {
        mailQuery = q;
        mail.data = null;
        mail.error = "";
        void load(mail, () => Bridge.msMail(q));
      }),
    );
    const st = state(mail, "e-mails");
    if (st) return box.appendChild(st), box;
    if (!mail.data!.length) {
      box.append(h("div", { class: "tt-hint", text: mailQuery ? `Nada com “${mailQuery}”.` : "Caixa de entrada vazia." }));
      return box;
    }
    box.append(
      h(
        "div",
        { class: "ms-list" },
        ...mail.data!.map((m) =>
          h(
            "button",
            {
              class: `ms-row ${m.unread ? "unread" : ""}`,
              "data-mail": m.id,
              onclick: async () => {
                reading = { item: m, text: null, error: "" };
                host.rerender();
                try {
                  const text = await Bridge.msMailRead(m.id);
                  if (reading?.item.id === m.id) reading.text = text;
                  m.unread = false;
                } catch (e) {
                  if (reading?.item.id === m.id) reading.error = clean(e);
                }
                host.rerender();
              },
            },
            h("span", { class: "ms-unread-dot" }),
            h(
              "span",
              { class: "ms-row-main" },
              h("span", { class: "ms-row-top" }, h("span", { class: "ms-row-title", text: m.from || "(sem remetente)" }), h("span", { class: "ms-row-date", text: m.date })),
              h("span", { class: "ms-row-subject", text: m.subject }),
              h("span", { class: "ms-row-preview", text: m.preview }),
            ),
          ),
        ),
      ),
    );
    return box;
  }

  function calendarView(): HTMLElement {
    const box = h("div");
    const st = state(events, "o calendário");
    if (st) return box.appendChild(st), box;
    if (!events.data!.length) {
      box.append(h("div", { class: "tt-hint", text: "Nenhum compromisso nos próximos 7 dias." }));
      return box;
    }
    for (const g of byDay(events.data!)) {
      box.append(
        h(
          "div",
          { class: "ms-day" },
          h("div", { class: "meet-sec-title", text: dayLabel(g.day) }),
          h(
            "div",
            { class: "ms-list" },
            ...g.events.map((e) =>
              h(
                "div",
                { class: "ms-event" },
                h("span", { class: "ms-event-time", text: timeSpan(e) }),
                h("span", { class: "ms-row-main" }, h("span", { class: "ms-row-title", text: e.title }), e.location || e.online ? h("span", { class: "ms-row-preview", text: [e.location, e.online ? "online" : ""].filter(Boolean).join(" · ") }) : ""),
              ),
            ),
          ),
        ),
      );
    }
    return box;
  }

  function todoView(): HTMLElement {
    const box = h("div");
    const title = h("input", { class: "input", placeholder: "Nova tarefa", style: "flex:1;height:34px" }) as HTMLInputElement;
    const due = h("input", { class: "input ms-date", type: "date", title: "Prazo (opcional)" }) as HTMLInputElement;
    const add = async () => {
      const t = title.value.trim();
      if (!t) return;
      title.disabled = true;
      try {
        todo.data = await Bridge.msTodoAdd(t, due.value || null);
        todo.error = "";
        host.toast("Tarefa criada no To Do.");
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
    const st = state(todo, "o To Do");
    if (st) return box.appendChild(st), box;
    const v = todo.data!;
    box.append(h("div", { class: "meet-sec-title", text: v.listName || "Tarefas" }));
    if (!v.tasks.length) {
      box.append(h("div", { class: "tt-hint", text: "Nenhuma tarefa aberta. Tudo em dia!" }));
      return box;
    }
    box.append(
      h(
        "div",
        { class: "ms-list" },
        ...v.tasks.map((t) => {
          const d = dueLabel(t.due);
          return h(
            "div",
            { class: `ms-task ${leaving.has(t.id) ? "done" : ""}`, "data-task": t.id },
            h("button", {
              class: "meet-task-box ms-check",
              title: "Concluir",
              onclick: async () => {
                if (leaving.has(t.id)) return;
                leaving.add(t.id);
                host.rerender();
                try {
                  await Bridge.msTodoDone(v.listId, t.id);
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

  function driveView(): HTMLElement {
    const box = h("div");
    box.append(
      searchBar(driveQuery, "Procurar no OneDrive (vazio = recentes)", (q) => {
        driveQuery = q;
        drive.data = null;
        drive.error = "";
        void load(drive, () => Bridge.msDrive(q));
      }),
    );
    const st = state(drive, "o OneDrive");
    if (st) return box.appendChild(st), box;
    if (!drive.data!.length) {
      box.append(h("div", { class: "tt-hint", text: driveQuery ? `Nada com “${driveQuery}” no OneDrive.` : "Nenhum arquivo recente." }));
      return box;
    }
    box.append(h("div", { class: "meet-sec-title", text: driveQuery ? "Resultados" : "Recentes" }));
    box.append(
      h(
        "div",
        { class: "ms-list" },
        ...drive.data!.map((f) =>
          h(
            "button",
            { class: "ms-row", title: "Abrir no navegador", onclick: () => void Bridge.jarvisOpenTarget(f.url) },
            h("span", { class: `ms-file ${f.folder ? "folder" : ""}`, text: f.folder ? "▤" : "▢" }),
            h("span", { class: "ms-row-main" }, h("span", { class: "ms-row-title", text: f.name }), h("span", { class: "ms-row-preview", text: [f.modified, sizeLabel(f.size)].filter(Boolean).join(" · ") })),
          ),
        ),
      ),
    );
    return box;
  }

  function render(main: HTMLElement) {
    const st = host.status();
    if (!st || !st.connected) {
      main.append(
        h("div", { class: "page-head" }, h("div", { class: "page-title", text: "Microsoft 365" }), h("div", { class: "page-sub", text: "Outlook, calendário, To Do e OneDrive" })),
        h("div", { class: "tt-hint", style: "margin:0 0 10px", text: "Funciona com conta pessoal (Outlook.com, Hotmail) e de trabalho ou escola. Conecte uma vez:" }),
        host.card(),
      );
      return;
    }
    ensure();
    const chip = (id: Section, label: string) =>
      h("button", {
        class: `filter-chip ${section === id ? "on" : ""}`,
        text: label,
        onclick: () => {
          section = id;
          reading = null;
          host.rerender();
        },
      });
    const refresh = () => {
      const s = section === "mail" ? mail : section === "calendar" ? events : section === "todo" ? todo : drive;
      s.data = null;
      s.error = "";
      reading = null;
      ensure();
    };
    const who = [st.name, st.email].filter(Boolean).join(" · ");
    main.append(
      h("div", { class: "page-head" }, h("div", { class: "page-title", text: "Microsoft 365" }), h("div", { class: "page-sub", text: [who, kindLabel(st.kind)].filter(Boolean).join(" — ") })),
      h(
        "div",
        { class: "row between", style: "align-items:center;gap:8px;margin-bottom:10px" },
        h("div", { class: "row", style: "gap:5px;flex-wrap:wrap" }, chip("mail", "E-mail"), chip("calendar", "Calendário"), chip("todo", "To Do"), chip("drive", "OneDrive")),
        h("button", { class: "btn btn-sm btn-ghost", text: "Atualizar", onclick: refresh }),
      ),
      section === "mail" ? mailView() : section === "calendar" ? calendarView() : section === "todo" ? todoView() : driveView(),
    );
  }

  /** Forget what was loaded (after connecting or disconnecting). */
  function reset() {
    for (const s of [mail, events, todo, drive] as Slot<unknown>[]) {
      s.data = null;
      s.error = "";
    }
    reading = null;
  }

  return { render, reset };
}
