// The Trello tab: a board as Trello shows it — lists side by side, cards with
// labels, cover, due date, checklist, comments and members. Cards can be
// dragged between lists, added at the bottom of a list, marked done or
// archived; a click opens the card in Trello. Same long-lived-element pattern
// as the Agenda panel.

import "./trello.css";
import { Bridge, type TrelloBoard, type TrelloBoardCard, type TrelloBoardView, type TrelloList } from "../core/bridge";
import { clear, h } from "../views/dom";
import { dropPos, dueInfo } from "./trello_util";

const I = {
  clock: "M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18z M12 7v5l3 2",
  check: "M5 12l5 5L20 7",
  list: "M9 11l3 3 8-8 M20 12v6a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2h9",
  comment: "M21 15a2 2 0 0 1-2 2H7l-4 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2z",
  clip: "M21.4 11.1l-9.2 9.2a6 6 0 0 1-8.5-8.5l9.2-9.2a4 4 0 0 1 5.7 5.7l-9.2 9.2a2 2 0 0 1-2.8-2.8l8.5-8.5",
  desc: "M4 6h16 M4 12h16 M4 18h10",
  plus: "M12 5v14M5 12h14",
  close: "M18 6L6 18 M6 6l12 12",
  sync: "M23 4v6h-6 M1 20v-6h6 M3.5 9a9 9 0 0 1 14.9-3.4L23 10 M1 14l4.6 4.4A9 9 0 0 0 20.5 15",
  ext: "M14 4h6v6M20 4l-9 9M18 14v6H4V6h6",
  archive: "M3 4h18v4H3z M5 8v12h14V8 M10 12h4",
  board: "M4 4h16v16H4z M9 4v10 M15 4v6",
};

function icon(d: string, size = 14): HTMLElement {
  const s = document.createElement("span");
  s.className = "tr-icon";
  s.innerHTML = `<svg width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="${d}"/></svg>`;
  return s;
}

/** Trello's label palette (2023+): base, _dark and _light shades. */
const LABEL: Record<string, string> = {
  green: "#4bce97", yellow: "#f5cd47", orange: "#fea362", red: "#f87168", purple: "#9f8fef",
  blue: "#579dff", sky: "#6cc3e0", lime: "#94c748", pink: "#e774bb", black: "#8c9bab",
  green_dark: "#1f845a", yellow_dark: "#946f00", orange_dark: "#c25100", red_dark: "#c9372c", purple_dark: "#6e5dc6",
  blue_dark: "#0c66e4", sky_dark: "#227d9b", lime_dark: "#5b7f24", pink_dark: "#ae4787", black_dark: "#626f86",
  green_light: "#baf3db", yellow_light: "#f8e6a0", orange_light: "#fedec8", red_light: "#ffd5d2", purple_light: "#dfd8fd",
  blue_light: "#cce0ff", sky_light: "#c6edfb", lime_light: "#d3f1a7", pink_light: "#fdd0ec", black_light: "#dcdfe4",
};
/** Trello's board background color names → hex (older boards send names). */
const BOARD_BG: Record<string, string> = {
  blue: "#0079bf", orange: "#d29034", green: "#519839", red: "#b04632", purple: "#89609e",
  pink: "#cd5a91", lime: "#4bbf6b", sky: "#00aecc", grey: "#838c91",
};

const labelBg = (c: string) => LABEL[c] ?? "#454f59";
const labelFg = (c: string) => (c.endsWith("_dark") ? "#ffffff" : "#1d2125");

export interface TrelloHost {
  /** Opens Ajustes (where Trello is connected). */
  openSettings?: () => void;
}

const LAST_BOARD = "jarvis.trello.board";
function readLast(): string | null {
  try { return localStorage.getItem(LAST_BOARD); } catch { return null; }
}
function writeLast(id: string) {
  try { localStorage.setItem(LAST_BOARD, id); } catch { /* private storage */ }
}

export function createTrelloPanel(host: TrelloHost = {}) {
  const el = h("div", { class: "tr-root" });
  let visible = false;
  let poll: number | null = null;
  let connected: boolean | null = null;
  let boards: TrelloBoard[] = [];
  let board: TrelloBoardView | null = null;
  let boardId: string | null = readLast();
  let loading = false;
  let error = "";
  /** List whose "add a card" composer is open, and its draft. */
  let composing: string | null = null;
  let draft = "";
  let confirmArchive = "";
  let dragging: { card: TrelloBoardCard; from: string } | null = null;

  async function load(quiet = false) {
    if (loading || dragging || composing) return;
    loading = true;
    if (!quiet) { error = ""; draw(); }
    try {
      if (!boards.length) boards = (await Bridge.trelloBoards()) ?? [];
      if (boardId && !boards.some((b) => b.id === boardId)) boardId = null;
      board = await Bridge.trelloBoard(boardId);
      boardId = board.id;
      error = "";
    } catch (e) {
      error = String(e).replace(/^Error:\s*/, "");
    } finally {
      loading = false;
      draw();
    }
  }

  function pickBoard(id: string) {
    boardId = id;
    writeLast(id);
    board = null;
    composing = null;
    void load();
  }

  // ── Drawing ────────────────────────────────────────────────────────────────

  function draw() {
    if (!visible) return;
    clear(el);
    if (connected === false) {
      el.removeAttribute("style");
      el.append(
        h("div", { class: "tr-empty" },
          icon(I.board, 34),
          h("div", { class: "tr-empty-title", text: "Conecte o Trello" }),
          h("div", { class: "tr-empty-text", text: "Em Ajustes → IA & Voz → Trello: cole a API key, gere o token e conecte. Depois seus quadros aparecem aqui." }),
          h("button", { class: "tr-btn primary", text: "Abrir Ajustes", onclick: () => host.openSettings?.() }),
        ),
      );
      return;
    }
    paintBackground();
    el.append(header(), boardArea());
  }

  function paintBackground() {
    if (!board) { el.removeAttribute("style"); return; }
    const color = BOARD_BG[board.bgColor] ?? (board.bgColor || "#1d2125");
    el.setAttribute(
      "style",
      board.bgImage
        ? `--tr-bg:${color};background-image:linear-gradient(rgba(0,0,0,.28),rgba(0,0,0,.28)),url("${board.bgImage.replace(/"/g, "")}")`
        : `--tr-bg:${color};background:${color}`,
    );
  }

  function header(): HTMLElement {
    const sel = h("select", { class: "tr-select", title: "Trocar de quadro" }) as HTMLSelectElement;
    for (const b of boards) sel.append(h("option", { value: b.id, text: b.name }) as HTMLOptionElement);
    if (boardId) sel.value = boardId;
    sel.addEventListener("change", () => pickBoard(sel.value));
    const cards = board?.lists.reduce((n, l) => n + l.cards.length, 0) ?? 0;
    return h("div", { class: "tr-head" },
      h("div", { class: "tr-head-left" },
        boards.length > 1 ? sel : h("div", { class: "tr-title", text: board?.name || "Trello" }),
        board ? h("span", { class: "tr-count", text: `${board.lists.length} listas · ${cards} cartões` }) : "",
      ),
      h("div", { class: "tr-head-right" },
        h("button", { class: `tr-btn ghost ${loading ? "spin" : ""}`, title: "Atualizar", onclick: () => void load() }, icon(I.sync)),
        board?.url ? h("button", { class: "tr-btn ghost", title: "Abrir no Trello", onclick: () => void Bridge.jarvisOpenTarget(board!.url) }, icon(I.ext), "Abrir no Trello") : "",
      ),
    );
  }

  function boardArea(): HTMLElement {
    const area = h("div", { class: "tr-board" });
    if (error) {
      area.append(h("div", { class: "tr-msg err", text: error }));
      return area;
    }
    if (!board) {
      area.append(...[0, 1, 2].map(() => h("div", { class: "tr-list skeleton" }, h("div", { class: "tr-sk-h" }), h("div", { class: "tr-sk-c" }), h("div", { class: "tr-sk-c short" }))));
      return area;
    }
    if (!board.lists.length) {
      area.append(h("div", { class: "tr-msg", text: "Este quadro não tem listas." }));
      return area;
    }
    for (const l of board.lists) area.append(listEl(l));
    return area;
  }

  function listEl(l: TrelloList): HTMLElement {
    const body = h("div", { class: "tr-cards" });
    for (const c of l.cards) body.append(cardEl(c, l.id));
    wireDrop(body, l);

    const list = h("div", { class: "tr-list" },
      h("div", { class: "tr-list-head" },
        h("div", { class: "tr-list-name", text: l.name }),
        h("span", { class: "tr-list-count", text: String(l.cards.length) }),
      ),
      body,
      composing === l.id ? composer(l) : h("button", { class: "tr-add", onclick: () => openComposer(l.id) }, icon(I.plus), "Adicionar um cartão"),
    );
    return list;
  }

  function cardEl(c: TrelloBoardCard, listId: string): HTMLElement {
    const due = c.due ? dueInfo(c.due, c.dueComplete) : null;
    const badges: (HTMLElement | "")[] = [
      due && due.text
        ? h("button", {
            class: `tr-due ${due.state}`,
            title: c.dueComplete ? "Prazo concluído — clique para desmarcar" : "Clique para marcar o prazo como concluído",
            onclick: (e: Event) => { e.stopPropagation(); void setDone(c, !c.dueComplete); },
          }, icon(c.dueComplete ? I.check : I.clock, 12), due.text)
        : "",
      c.hasDesc ? h("span", { class: "tr-badge", title: "Este cartão tem descrição" }, icon(I.desc, 12)) : "",
      c.comments ? h("span", { class: "tr-badge", title: "Comentários" }, icon(I.comment, 12), String(c.comments)) : "",
      c.attachments ? h("span", { class: "tr-badge", title: "Anexos" }, icon(I.clip, 12), String(c.attachments)) : "",
      c.checkItems
        ? h("span", { class: `tr-badge ${c.checkDone === c.checkItems ? "full" : ""}`, title: "Checklist" }, icon(I.list, 12), `${c.checkDone}/${c.checkItems}`)
        : "",
    ];
    const hasBadges = badges.some(Boolean) || c.members.length;
    const archiving = confirmArchive === c.id;

    const card = h("div", { class: `tr-card ${dragging?.card.id === c.id ? "ghost" : ""}`, draggable: "true", title: "Abrir no Trello" },
      c.cover ? h("div", { class: "tr-cover", style: `background:${labelBg(c.cover)}` }) : "",
      h("div", { class: "tr-card-body" },
        c.labels.length
          ? h("div", { class: "tr-labels" }, ...c.labels.map((lb) =>
              h("span", { class: "tr-label", style: `background:${labelBg(lb.color)};color:${labelFg(lb.color)}`, title: lb.name || lb.color, text: lb.name })))
          : "",
        h("div", { class: "tr-card-name", text: c.name }),
        hasBadges
          ? h("div", { class: "tr-badges" },
              ...badges,
              c.members.length ? h("div", { class: "tr-members" }, ...c.members.slice(0, 4).map((m) => h("span", { class: "tr-avatar", text: m }))) : "",
            )
          : "",
      ),
      h("button", {
        class: `tr-archive ${archiving ? "confirm" : ""}`,
        title: archiving ? "Clique de novo para arquivar" : "Arquivar cartão",
        onclick: (e: Event) => { e.stopPropagation(); void archive(c); },
      }, icon(archiving ? I.check : I.archive, 13), archiving ? "Arquivar?" : ""),
    );
    card.addEventListener("click", () => { if (c.url) void Bridge.jarvisOpenTarget(c.url); });
    card.addEventListener("dragstart", (e) => {
      dragging = { card: c, from: listId };
      e.dataTransfer?.setData("text/plain", c.id);
      if (e.dataTransfer) e.dataTransfer.effectAllowed = "move";
      requestAnimationFrame(() => card.classList.add("ghost"));
    });
    card.addEventListener("dragend", () => {
      dragging = null;
      el.querySelectorAll(".tr-drop").forEach((n) => n.remove());
      card.classList.remove("ghost");
    });
    return card;
  }

  // ── Drag and drop ──────────────────────────────────────────────────────────

  /** Index (among cards other than the dragged one) the pointer is above. */
  function dropIndex(body: HTMLElement, y: number): number {
    const cards = [...body.querySelectorAll<HTMLElement>(".tr-card:not(.ghost)")];
    for (let i = 0; i < cards.length; i++) {
      const r = cards[i].getBoundingClientRect();
      if (y < r.top + r.height / 2) return i;
    }
    return cards.length;
  }

  function wireDrop(body: HTMLElement, l: TrelloList) {
    const marker = () => body.querySelector<HTMLElement>(".tr-drop") ?? h("div", { class: "tr-drop" });
    body.addEventListener("dragover", (e) => {
      if (!dragging) return;
      e.preventDefault();
      if (e.dataTransfer) e.dataTransfer.dropEffect = "move";
      el.querySelectorAll(".tr-drop").forEach((n) => { if (n.parentElement !== body) n.remove(); });
      const m = marker();
      const cards = [...body.querySelectorAll<HTMLElement>(".tr-card:not(.ghost)")];
      const i = dropIndex(body, e.clientY);
      const before = cards[i] ?? null;
      if (m.nextElementSibling !== before || m.parentElement !== body) body.insertBefore(m, before);
    });
    body.addEventListener("dragleave", (e) => {
      if (!body.contains(e.relatedTarget as Node)) body.querySelector(".tr-drop")?.remove();
    });
    body.addEventListener("drop", (e) => {
      e.preventDefault();
      body.querySelector(".tr-drop")?.remove();
      if (!dragging || !board) return;
      const { card } = dragging;
      const others = l.cards.filter((c) => c.id !== card.id);
      const i = Math.min(dropIndex(body, e.clientY), others.length);
      const prev = others[i - 1]?.pos ?? null;
      const next = others[i]?.pos ?? null;
      const pos = dropPos(prev, next);
      // Same place: nothing to do.
      if (dragging.from === l.id && l.cards[i]?.id === card.id) { dragging = null; draw(); return; }
      // Optimistic: move it locally, then tell Trello.
      for (const list of board.lists) list.cards = list.cards.filter((c) => c.id !== card.id);
      card.pos = pos === "bottom" ? (prev ?? 0) + 65536 : Number(pos);
      const target = board.lists.find((x) => x.id === l.id);
      target?.cards.splice(i, 0, card);
      dragging = null;
      draw();
      Bridge.trelloMove(card.id, l.id, pos).catch((err) => {
        error = String(err).replace(/^Error:\s*/, "");
        void load(true);
      });
    });
  }

  // ── Actions ────────────────────────────────────────────────────────────────

  function openComposer(listId: string) {
    composing = listId;
    draft = "";
    draw();
    el.querySelector<HTMLTextAreaElement>(".tr-composer textarea")?.focus();
  }

  function composer(l: TrelloList): HTMLElement {
    const ta = h("textarea", { class: "tr-composer-input", placeholder: "Insira um título para este cartão…", rows: 2 }) as HTMLTextAreaElement;
    ta.value = draft;
    ta.addEventListener("input", () => { draft = ta.value; });
    const add = async () => {
      const name = ta.value.trim();
      if (!name) return;
      ta.disabled = true;
      try {
        await Bridge.trelloAddCard(l.id, name);
        draft = "";
        // Stays open for the next card, like Trello.
        const keep = composing;
        composing = null;
        await load(true);
        composing = keep;
        draw();
        el.querySelector<HTMLTextAreaElement>(".tr-composer textarea")?.focus();
      } catch (e) {
        error = String(e).replace(/^Error:\s*/, "");
        ta.disabled = false;
        draw();
      }
    };
    ta.addEventListener("keydown", (e) => {
      if (e.key === "Enter" && !e.shiftKey) { e.preventDefault(); void add(); }
      // Only the composer closes, not the whole notch.
      if (e.key === "Escape") { e.stopPropagation(); e.preventDefault(); composing = null; draw(); }
    });
    return h("div", { class: "tr-composer" },
      ta,
      h("div", { class: "tr-composer-row" },
        h("button", { class: "tr-btn primary", text: "Adicionar cartão", onclick: () => void add() }),
        h("button", { class: "tr-btn ghost", title: "Cancelar", onclick: () => { composing = null; draw(); } }, icon(I.close)),
      ),
    );
  }

  async function setDone(c: TrelloBoardCard, done: boolean) {
    c.dueComplete = done;
    draw();
    try {
      await Bridge.trelloSetDone(c.id, done);
    } catch (e) {
      c.dueComplete = !done;
      error = String(e).replace(/^Error:\s*/, "");
      draw();
    }
  }

  async function archive(c: TrelloBoardCard) {
    if (confirmArchive !== c.id) {
      confirmArchive = c.id;
      draw();
      window.setTimeout(() => { if (confirmArchive === c.id) { confirmArchive = ""; draw(); } }, 3000);
      return;
    }
    confirmArchive = "";
    if (board) for (const l of board.lists) l.cards = l.cards.filter((x) => x.id !== c.id);
    draw();
    try {
      await Bridge.trelloArchive(c.id);
    } catch (e) {
      error = String(e).replace(/^Error:\s*/, "");
      void load(true);
    }
  }

  return {
    el,
    async show() {
      if (visible) return;
      visible = true;
      draw();
      const st = await Bridge.trelloStatus();
      connected = Boolean(st?.connected);
      if (!connected) { draw(); return; }
      await load(Boolean(board));
      poll = window.setInterval(() => void load(true), 60_000);
    },
    hide() {
      if (!visible) return;
      visible = false;
      composing = null;
      confirmArchive = "";
      if (poll != null) window.clearInterval(poll);
      poll = null;
    },
    /** After connecting/disconnecting in Ajustes. */
    reset() {
      connected = null;
      boards = [];
      board = null;
    },
  };
}
