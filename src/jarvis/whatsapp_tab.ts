// The WhatsApp tab (WhatsApp Web hidden inside Jarvis, whatsapp.rs), laid out
// like WhatsApp: chats on the left, the open chat on the right.
//
// Its page is built once and kept: what arrives (messages, the list, a call)
// only changes the part it belongs to. Redrawing everything moved the cursor to
// the start of what was being typed, took the focus from the search and threw
// the conversation back to its end, every few seconds.

import { Bridge, type WaCall, type WaChat, type WaMessage, type WaState, type WaThread } from "../core/bridge";
import { Sound } from "../core/sound";
import { h } from "../views/dom";
import { lineIcon } from "./line_icons";
import type { ToolTabsCtx } from "./tool_tabs";

const errText = (e: unknown) => String(e).replace(/^Error:\s*/, "");
const note = (text: string, err = false) => h("div", { class: `tt-note ${err ? "err" : ""}`, text });

/** The day of each message: voice notes and images only tell the time, so they
 *  take the day of the message before them. "" = not known. */
export function messageDays(messages: Pick<WaMessage, "when">[]): string[] {
  let day = "";
  return messages.map((m) => {
    const d = m.when.match(/\d{1,2}\/\d{1,2}\/\d{2,4}/)?.[0];
    if (d) day = d;
    return day;
  });
}

/** "19/12/2026" → "Hoje" / "Ontem" / the date. */
export function dayLabel(day: string, now = new Date()): string {
  const [d, m, y] = day.split("/").map(Number);
  if (!d || !m || !y) return day;
  const at = (t: Date) => new Date(t.getFullYear(), t.getMonth(), t.getDate()).getTime();
  const ago = Math.round((at(now) - at(new Date(y < 100 ? 2000 + y : y, m - 1, d))) / 864e5);
  return ago === 0 ? "Hoje" : ago === 1 ? "Ontem" : day;
}

/** Puts `nodes` in `box`, in order, touching only what is not in place. */
function arrange(box: HTMLElement, nodes: HTMLElement[]) {
  const keep = new Set<Node>(nodes);
  for (const n of [...box.childNodes]) if (!keep.has(n)) n.remove();
  nodes.forEach((n, i) => {
    if (box.childNodes[i] !== n) box.insertBefore(n, box.childNodes[i] ?? null);
  });
}

export function createWhatsAppTab(ctx: ToolTabsCtx) {
  // Nothing is read until this tab is opened (the user asked for it).
  const wa = {
    state: null as WaState | null,
    chats: null as WaChat[] | null,
    /** The open chat ("" = none) and everything read of each one. */
    open: "",
    threads: new Map<string, WaThread>(),
    /** What is being typed, per chat. */
    drafts: new Map<string, string>(),
    /** Sent from here and not in the chat yet. */
    pending: [] as { id: number; chat: string; text: string }[],
    opening: "",
    older: false,
    loading: false,
    error: "",
    timer: 0 as number,
    /** Reads in progress (the periodic refresh waits for them). */
    busy: 0,
    limit: 30,
    more: false,
    loadingMore: false,
    recording: false,
    /** Voice note playing: its message id. */
    playing: "",
    /** Images fetched: message id → data: URL. */
    images: new Map<string, string>(),
    imageLoading: "",
    imageFailed: new Set<string>(),
    /** WhatsApp's list filter: "all" | "unread" | "favorites" | "groups". */
    filter: "all",
    query: "",
    results: null as WaChat[] | null,
    searching: false,
    ticks: 0,
    /** The list was read fully once (the first open reads the top first). */
    loadedOnce: false,
  };
  let call: WaCall | null = null;
  let seq = 0;
  let sending: Promise<void> = Promise.resolve();

  const onScreen = () => ctx.isOpen("whatsapp");
  const ready = () => wa.state?.state === "ready";
  const isSending = () => wa.pending.length > 0;

  // ── The page, built once ──────────────────────────────────────────────────
  const search = h("input", { class: "wa-search-input", placeholder: "Pesquisar conversa ou contato" }) as HTMLInputElement;
  const searchClear = h("button", { class: "wa-icon-btn", title: "Limpar busca", "aria-label": "Limpar busca", onclick: () => void doSearch("") }, lineIcon("x", 15));
  const filterRow = h("div", { class: "wa-filters" });
  const list = h("div", { class: "wa-chatlist" });
  const callSlot = h("div", {});
  const side = h(
    "aside",
    { class: "wa-side" },
    h(
      "div",
      { class: "wa-side-head" },
      h("span", { class: "wa-brand", text: "WhatsApp" }),
      h(
        "div",
        { style: "display:flex;gap:2px" },
        h("button", { class: "wa-icon-btn", title: "Abrir o WhatsApp completo numa janela", "aria-label": "Abrir o WhatsApp completo numa janela", onclick: () => void callAction("show") }, lineIcon("window", 16)),
        h("button", { class: "wa-icon-btn", title: "Atualizar", "aria-label": "Atualizar", onclick: () => void refreshAll() }, lineIcon("refresh", 16)),
      ),
    ),
    h("div", { class: "wa-search" }, h("span", { class: "wa-search-icon" }, lineIcon("search", 15)), search, searchClear),
    filterRow,
    list,
    callSlot,
  );

  const empty = h(
    "section",
    { class: "wa-pane wa-pane-empty" },
    h("div", { class: "wa-empty-title", text: "WhatsApp no Jarvis" }),
    h("div", { class: "wa-empty-sub", text: "Escolha uma conversa à esquerda. Ele só lê quando você abre ou pede." }),
  );
  const head = h("div", { class: "wa-pane-head" });
  const msgs = h("div", { class: "wa-messages" });
  const errorLine = h("div", { class: "wa-error" });
  const input = h("input", { class: "wa-compose-input", placeholder: "Digite uma mensagem" }) as HTMLInputElement;
  const action = h("button", { class: "wa-round-btn", onclick: () => (input.value.trim() ? send() : void voice("start")) });
  const compose = h("div", { class: "wa-compose" }, input, action);
  const recordingBar = h(
    "div",
    { class: "wa-compose wa-recording" },
    h("span", { class: "wa-rec-dot" }),
    h("span", { style: "flex:1", text: "Gravando áudio… fale no microfone" }),
    h("button", { class: "btn btn-ghost btn-sm", text: "Cancelar", onclick: () => void voice("cancel") }),
    h("button", { class: "wa-round-btn", title: "Enviar áudio", "aria-label": "Enviar áudio", onclick: () => void voice("send") }, lineIcon("send", 18)),
  );
  const chatPane = h("section", { class: "wa-pane" }, head, msgs, errorLine, compose, recordingBar);
  const page = h("div", { class: "wa-app" }, side, empty, chatPane);

  const show = (el: HTMLElement, on: boolean) => {
    el.style.display = on ? "" : "none";
  };

  // ── What survives a redraw of the whole panel ─────────────────────────────
  // The notch redraws its panel for other reasons (a timer, a reply): the page
  // is taken out and put back, which loses the focus and the scrolls.
  let focused: HTMLInputElement | null = null;
  let listTop = 0;
  let msgsTop = 0;
  let atEnd = true;
  for (const el of [search, input]) {
    el.addEventListener("focus", () => (focused = el));
    el.addEventListener("blur", () => {
      window.setTimeout(() => {
        if (el.isConnected && document.activeElement !== el && focused === el) focused = null;
      }, 0);
    });
  }
  const measure = () => {
    msgsTop = msgs.scrollTop;
    atEnd = msgs.scrollHeight - msgs.clientHeight - msgs.scrollTop < 60;
  };
  list.addEventListener("scroll", () => {
    if (!list.isConnected || !list.clientHeight) return;
    listTop = list.scrollTop;
    if (!wa.results && wa.more && !wa.loadingMore && list.scrollHeight - list.clientHeight - listTop < 80) void moreChats();
  });
  msgs.addEventListener("scroll", () => {
    if (!msgs.isConnected || !msgs.clientHeight) return;
    measure();
    if (msgsTop < 80) void loadOlder();
  });
  function putBack() {
    list.scrollTop = listTop;
    msgs.scrollTop = atEnd ? msgs.scrollHeight : msgsTop;
    if (focused && document.activeElement !== focused) {
      const { selectionStart, selectionEnd } = focused;
      focused.focus({ preventScroll: true });
      focused.setSelectionRange(selectionStart, selectionEnd);
    }
  }

  // ── Typing ────────────────────────────────────────────────────────────────
  let actionKind = "";
  function paintAction() {
    const kind = input.value.trim() ? "send" : "mic";
    if (kind === actionKind) return;
    actionKind = kind;
    action.replaceChildren(lineIcon(kind, 18));
    action.title = kind === "send" ? "Enviar" : "Gravar áudio";
    action.setAttribute("aria-label", action.title);
  }
  input.addEventListener("input", () => {
    if (wa.open) wa.drafts.set(wa.open, input.value);
    paintAction();
  });
  input.addEventListener("keydown", (e) => {
    if (e.key === "Enter" && !e.isComposing) send();
  });
  search.addEventListener("keydown", (e) => {
    if (e.key === "Enter" && !e.isComposing) void doSearch(search.value);
    if (e.key === "Escape") void doSearch("");
  });

  // ── Painting, part by part ────────────────────────────────────────────────
  const painted: Record<string, string> = {};
  /** Runs `draw` only when what it shows changed. */
  function part(name: string, sig: unknown, draw: () => void) {
    const s = JSON.stringify(sig) ?? "";
    if (painted[name] === s) return;
    painted[name] = s;
    draw();
  }

  /** Shows what changed. The whole panel only when the page itself is another. */
  function paint() {
    if (!onScreen()) return;
    if (!ready() || !page.isConnected) return ctx.rerender();
    update();
  }

  const FILTERS: [string, string][] = [
    ["all", "Tudo"],
    ["unread", "Não lidas"],
    ["favorites", "Favoritas"],
    ["groups", "Grupos"],
  ];

  function update() {
    part("filters", wa.filter, () =>
      filterRow.replaceChildren(
        ...FILTERS.map(([id, label]) =>
          h("button", {
            class: `wa-filter ${wa.filter === id ? "on" : ""}`,
            text: label,
            onclick: () => {
              wa.filter = id;
              wa.results = null;
              wa.query = "";
              search.value = "";
              wa.limit = 30;
              wa.chats = null;
              listTop = 0;
              void loadChats();
            },
          }),
        ),
      ),
    );
    show(searchClear, Boolean(wa.query));
    const shown = wa.results ?? wa.chats ?? [];
    const waiting = wa.loading && !wa.chats;
    part("list", [shown, wa.open, wa.opening, wa.searching, waiting, wa.more, wa.loadingMore, wa.results != null], () => {
      list.replaceChildren(
        ...(wa.searching
          ? [note("Procurando…")]
          : waiting
            ? [note("Carregando conversas…")]
            : shown.length
              ? shown.map(chatRow)
              : [note(wa.results ? "Nada encontrado." : "Nenhuma conversa aqui.")]),
      );
      if (!wa.results && shown.length && (wa.more || wa.loadingMore)) {
        list.append(h("button", { class: "wa-more", text: wa.loadingMore ? "Carregando…" : "Carregar mais conversas", onclick: () => void moreChats() }));
      }
      list.scrollTop = listTop;
    });
    part("call", call, () => callSlot.replaceChildren(callBar()));

    const t = wa.threads.get(wa.open);
    show(empty, !wa.open);
    show(chatPane, Boolean(wa.open));
    if (!wa.open) return;
    part("head", [wa.open, t?.avatar], () => {
      const name = wa.open;
      head.replaceChildren(
        avatar(name, t?.avatar ?? "", 36),
        h("div", { class: "wa-pane-name", text: name }),
        h("button", { class: "wa-icon-btn", title: "Chamada de vídeo", "aria-label": "Chamada de vídeo", onclick: () => void startCall(name, true) }, lineIcon("video", 18)),
        h("button", { class: "wa-icon-btn", title: "Ligar", "aria-label": "Ligar", onclick: () => void startCall(name, false) }, lineIcon("phone", 17)),
      );
    });
    show(errorLine, Boolean(wa.error));
    errorLine.textContent = wa.error;
    show(compose, !wa.recording);
    show(recordingBar, wa.recording);
    paintAction();
    paintMessages(t);
  }

  // ── Messages ──────────────────────────────────────────────────────────────
  /** The bubbles on screen, kept while their message is the same. */
  let bubbles = new Map<string, { sig: string; el: HTMLElement }>();
  let shownChat = "";

  function paintMessages(t: WaThread | undefined) {
    const messages = t?.messages ?? [];
    const next = new Map<string, { sig: string; el: HTMLElement }>();
    const put = (key: string, sig: string, make: () => HTMLElement) => {
      const old = shownChat === wa.open ? bubbles.get(key) : undefined;
      next.set(key, old && old.sig === sig ? old : { sig, el: make() });
    };
    if (messages.length && !t?.start) {
      put("older", String(wa.older), () => h("button", { class: "wa-older", text: wa.older ? "Carregando…" : "Carregar mensagens anteriores", onclick: () => void loadOlder() }));
    }
    if (messages.length && t?.start && t.phone) {
      put("phone", "", () => h("div", { class: "wa-day wa-system", text: "As mensagens mais antigas estão só no seu celular." }));
    }
    const days = messageDays(messages);
    messages.forEach((m, i) => {
      if (days[i] && days[i] !== days[i - 1]) {
        const label = dayLabel(days[i]);
        put(`day:${days[i]}:${m.id}`, label, () => h("div", { class: "wa-day", text: label }));
      }
      const sig = JSON.stringify([m, wa.images.has(m.id), wa.imageLoading === m.id, wa.playing === m.id]);
      put(m.id, sig, () => bubble(m));
    });
    for (const p of wa.pending) {
      if (p.chat !== wa.open) continue;
      put(`pending:${p.id}`, "", () => h("div", { class: "wa-msg mine pending" }, h("div", { class: "wa-text", text: p.text }), h("div", { class: "wa-when", text: "enviando…" })));
    }
    if (!next.size) {
      const text = wa.opening === wa.open ? "Carregando mensagens…" : "Nenhuma mensagem nesta conversa.";
      put("note", text, () => note(text));
    }

    const changedChat = shownChat !== wa.open;
    const same = !changedChat && next.size === bubbles.size && [...next].every(([k, v]) => bubbles.get(k)?.el === v.el);
    if (same) return;
    // Keep what the user is reading still: the first message on screen stays
    // where it is when older ones come in above it.
    const stay = changedChat || atEnd;
    const top = msgs.getBoundingClientRect().top;
    const anchor = stay ? undefined : [...bubbles].find(([k, v]) => next.get(k)?.el === v.el && k !== "older" && k !== "phone" && !k.startsWith("day:") && v.el.getBoundingClientRect().bottom > top)?.[1].el;
    const was = anchor?.getBoundingClientRect().top ?? 0;
    arrange(
      msgs,
      [...next.values()].map((v) => v.el),
    );
    bubbles = next;
    shownChat = wa.open;
    if (stay) msgs.scrollTop = msgs.scrollHeight;
    else if (anchor) msgs.scrollTop += anchor.getBoundingClientRect().top - was;
    if (msgs.isConnected && msgs.clientHeight) measure();
  }

  /** One message: text, or a control for its media. */
  function bubble(m: WaMessage): HTMLElement {
    if (m.kind === "system") return h("div", { class: "wa-day wa-system", text: m.text });
    const chat = wa.open;
    const media = (icon: Parameters<typeof lineIcon>[0], text: string) => h("div", { class: "wa-media" }, lineIcon(icon, 15), text);
    let body: HTMLElement | string = "";
    if (m.kind === "audio") {
      const playing = wa.playing === m.id;
      const label = playing ? "Pausar" : "Ouvir";
      body = h(
        "div",
        { class: "wa-media" },
        h("button", { class: "wa-play", title: label, "aria-label": label, onclick: () => void play(chat, m.id) }, lineIcon(playing ? "pause" : "play", 15)),
        h("span", { text: `Áudio${m.duration ? ` · ${m.duration}` : ""}` }),
      );
    } else if (m.kind === "image") {
      const src = wa.images.get(m.id);
      if (src) {
        const img = h("img", { class: "wa-img", src, alt: "Imagem" });
        // It grows the page as it loads: stay at the end if that is where we were.
        img.addEventListener("load", () => {
          if (atEnd) msgs.scrollTop = msgs.scrollHeight;
        });
        body = h("div", {}, img, h("button", { class: "link-btn", text: "Baixar", onclick: () => void saveImage(src, chat) }));
      } else {
        body = h(
          "div",
          { class: "wa-media" },
          lineIcon("image", 15),
          "Imagem",
          h("button", {
            class: "link-btn",
            text: wa.imageLoading === m.id ? "carregando…" : "Ver",
            onclick: () => {
              wa.imageFailed.delete(m.id);
              void loadImage(chat, m.id);
            },
          }),
        );
      }
    } else if (m.kind === "video") body = media("film", "Vídeo (abra no celular)");
    else if (m.kind === "document") body = media("paperclip", "Documento");
    else if (m.kind === "call") body = media("phone", m.text || "Ligação");
    else if (m.kind === "sticker") body = h("div", { class: "wa-media", text: "Figurinha" });
    return h(
      "div",
      { class: `wa-msg ${m.mine ? "mine" : ""}` },
      !m.mine && m.from && m.from !== chat ? h("div", { class: "wa-from", text: m.from }) : "",
      body,
      m.text && m.kind !== "call" ? h("div", { class: "wa-text", text: m.text }) : "",
      h("div", { class: "wa-when", text: m.when.match(/\d{1,2}:\d{2}/)?.[0] ?? "" }),
    );
  }

  const AVATAR_COLORS = ["#25d366", "#53bdeb", "#ffbc38", "#ff72a1", "#a78bfa", "#06cf9c", "#fb923c"];
  function avatar(name: string, src: string, size = 42): HTMLElement {
    if (src) return h("img", { class: "wa-avatar", src, alt: "", style: `width:${size}px;height:${size}px` });
    const letter = (name.replace(/[^\p{L}\p{N}]/gu, "")[0] || "?").toUpperCase();
    let n = 0;
    for (const ch of name) n = (n * 31 + ch.charCodeAt(0)) >>> 0;
    return h("div", {
      class: "wa-avatar wa-avatar-letter",
      text: letter,
      style: `width:${size}px;height:${size}px;background:${AVATAR_COLORS[n % AVATAR_COLORS.length]};font-size:${Math.round(size * 0.42)}px`,
    });
  }

  function chatRow(c: WaChat) {
    return h(
      "button",
      { class: `wa-row ${wa.open === c.title ? "open" : ""}`, onclick: () => void openChat(c.title) },
      avatar(c.title, c.avatar),
      h(
        "div",
        { class: "wa-row-body" },
        h(
          "div",
          { class: "wa-row-top" },
          h("span", { class: "wa-row-name", text: c.title }),
          h("span", { class: `wa-row-time ${c.unread ? "unread" : ""}`, text: wa.opening === c.title ? "abrindo…" : c.time }),
        ),
        h("div", { class: "wa-row-bottom" }, h("span", { class: "wa-row-last", text: c.last }), c.unread ? h("span", { class: "wa-badge", text: String(c.unread) }) : ""),
      ),
    );
  }

  // ── Reading ───────────────────────────────────────────────────────────────
  /** While the tab is on screen: QR / loading checks, then what is new. */
  function tick() {
    if (!onScreen()) {
      window.clearInterval(wa.timer);
      wa.timer = 0;
      return;
    }
    if (wa.busy || isSending() || wa.recording) return;
    wa.ticks++;
    if (!ready()) void loadState();
    // The open chat every tick; the list every third one (both columns show).
    else if (wa.open && wa.ticks % 3 !== 0) void readChat(wa.open);
    else if (!wa.results) void loadChats(true);
  }

  async function loadState() {
    wa.busy++;
    try {
      // The list as last read, at once (the real one comes right after).
      if (wa.chats == null) {
        const cached = await Bridge.whatsappChatsCached().catch(() => null);
        if (cached?.chats.length && wa.chats == null) {
          wa.chats = cached.chats;
          wa.more = cached.more;
        }
      }
      wa.state = await Bridge.whatsappState();
      wa.error = "";
    } catch (e) {
      wa.error = errText(e);
    }
    wa.busy--;
    paint();
    if (ready() && !wa.loadedOnce) void loadChats(wa.chats != null);
  }

  async function loadChats(quiet = false) {
    const filter = wa.filter;
    wa.busy++;
    if (!quiet) {
      wa.loading = true;
      paint();
    }
    try {
      // The periodic refresh reads only the top (fast); older chats already
      // loaded stay below it. The first time: the top first, then the rest.
      const first = !wa.loadedOnce && wa.limit > 20;
      const got = await Bridge.whatsappChats(quiet || first ? 20 : wa.limit, filter);
      // Another filter was chosen meanwhile: that one is on its way.
      if (filter === wa.filter) {
        let next = got.chats;
        if (quiet && wa.chats && wa.chats.length > next.length) {
          const top = new Set(next.map((c) => c.title));
          next = [...next, ...wa.chats.filter((c) => !top.has(c.title))];
        } else {
          wa.more = got.more;
        }
        wa.chats = next;
        if (first) {
          wa.loadedOnce = true;
          window.setTimeout(() => void readList(), 50);
        }
      }
    } catch (e) {
      wa.error = errText(e);
    }
    wa.loading = false;
    wa.busy--;
    paint();
  }

  /** The list down to `wa.limit` chats, scrolling WhatsApp's own. */
  async function readList() {
    const filter = wa.filter;
    wa.busy++;
    try {
      const got = await Bridge.whatsappChats(wa.limit, filter);
      if (filter === wa.filter && got.chats.length) {
        wa.chats = got.chats;
        wa.more = got.more;
      }
    } catch {
      /* what is there stays */
    }
    wa.busy--;
    paint();
  }

  async function moreChats() {
    if (wa.loadingMore) return;
    wa.loadingMore = true;
    wa.limit += 40;
    paint();
    await readList();
    wa.loadingMore = false;
    paint();
  }

  async function refreshAll() {
    await loadChats();
    if (wa.open) await readChat(wa.open);
  }

  async function openChat(title: string) {
    const another = wa.open !== title;
    wa.open = title;
    wa.opening = title;
    wa.error = "";
    if (another) {
      input.value = wa.drafts.get(title) ?? "";
      atEnd = true;
      if (!wa.threads.has(title)) {
        const known = (wa.results ?? wa.chats ?? []).find((c) => c.title === title);
        wa.threads.set(title, { title, messages: [], avatar: known?.avatar ?? "", start: false });
      }
    }
    paint();
    input.focus({ preventScroll: true });
    await readChat(title);
    if (wa.opening === title) wa.opening = "";
    paint();
    // Too few to fill the screen: some more right away.
    const t = wa.threads.get(title);
    if (wa.open === title && t && !t.start && t.messages.length && t.messages.length < 30) void loadOlder();
  }

  /** Reads a chat again. What comes is always kept under the chat it was asked
   *  for: a slow answer never lands in the one opened after it. */
  async function readChat(title: string, older = false) {
    wa.busy++;
    try {
      const t = await Bridge.whatsappThread(title, older);
      wa.threads.delete(title);
      wa.threads.set(title, { ...t, title });
      for (const k of wa.threads.keys()) {
        if (wa.threads.size <= 30) break;
        if (k !== wa.open) wa.threads.delete(k);
      }
      wa.chats = wa.chats?.map((c) => (c.title === title && c.unread ? { ...c, unread: 0 } : c)) ?? null;
      if (wa.open === title) wa.error = "";
    } catch (e) {
      if (wa.open === title) wa.error = errText(e);
    }
    wa.busy--;
    paint();
    nextImage();
  }

  async function loadOlder() {
    const title = wa.open;
    const t = wa.threads.get(title);
    if (!t || t.start || wa.older || !t.messages.length || wa.opening === title) return;
    wa.older = true;
    paint();
    await readChat(title, true);
    wa.older = false;
    paint();
  }

  async function doSearch(q: string) {
    wa.query = q.trim();
    if (!wa.query) {
      search.value = "";
      wa.results = null;
      wa.searching = false;
      return paint();
    }
    const asked = wa.query;
    wa.searching = true;
    wa.busy++;
    paint();
    let found: WaChat[] = [];
    try {
      found = await Bridge.whatsappSearch(asked);
    } catch (e) {
      wa.error = errText(e);
    }
    wa.busy--;
    // Cleared or changed meanwhile: not this one's results.
    if (wa.query === asked) {
      wa.results = found;
      wa.searching = false;
      listTop = 0;
    }
    paint();
  }

  // ── Media ─────────────────────────────────────────────────────────────────
  async function play(chat: string, id: string) {
    wa.busy++;
    try {
      wa.playing = (await Bridge.whatsappPlay(chat, id)) === "playing" ? id : "";
      wa.error = "";
    } catch (e) {
      wa.error = errText(e);
    }
    wa.busy--;
    paint();
  }

  /** The images of the newest messages come in by themselves, one at a time;
   *  the older ones when asked. */
  function nextImage() {
    if (wa.imageLoading || !onScreen() || isSending()) return;
    const recent = wa.threads.get(wa.open)?.messages.slice(-30) ?? [];
    const m = recent.reverse().find((x) => x.kind === "image" && !wa.images.has(x.id) && !wa.imageFailed.has(x.id));
    if (m) void loadImage(wa.open, m.id);
  }

  async function loadImage(chat: string, id: string) {
    if (wa.imageLoading) return;
    wa.imageLoading = id;
    wa.busy++;
    paint();
    try {
      wa.images.set(id, await Bridge.whatsappImage(chat, id));
      if (wa.images.size > 80) wa.images.delete(wa.images.keys().next().value as string);
    } catch {
      // Shown as "Imagem · Ver" instead; not retried by itself.
      wa.imageFailed.add(id);
    }
    wa.imageLoading = "";
    wa.busy--;
    paint();
    nextImage();
  }

  async function saveImage(src: string, chat: string) {
    try {
      ctx.toast?.(`Imagem salva em ${await Bridge.whatsappSaveImage(src, chat)}`);
    } catch (e) {
      wa.error = errText(e);
      paint();
    }
  }

  // ── Sending ───────────────────────────────────────────────────────────────
  /** The message goes to the chat at once, as "enviando…", and the box is free
   *  for the next one. They leave one at a time, in order. */
  function send() {
    const chat = wa.open;
    const text = input.value.trim();
    if (!chat || !text) return;
    const item = { id: ++seq, chat, text };
    wa.pending.push(item);
    input.value = "";
    wa.drafts.delete(chat);
    wa.error = "";
    atEnd = true;
    paint();
    input.focus({ preventScroll: true });
    sending = sending.then(async () => {
      let failed = "";
      try {
        await Bridge.whatsappSend(chat, text);
        await readChat(chat);
      } catch (e) {
        failed = errText(e);
      }
      wa.pending = wa.pending.filter((p) => p !== item);
      if (failed) {
        // Back to the box, unless something else is being typed there.
        if (!wa.drafts.get(chat)) {
          wa.drafts.set(chat, text);
          if (wa.open === chat) input.value = text;
        }
        if (wa.open === chat) wa.error = failed;
        else ctx.toast?.(`${chat}: ${failed}`);
      }
      paint();
    });
  }

  async function voice(what: "start" | "send" | "cancel") {
    const chat = wa.open;
    if (!chat) return;
    wa.busy++;
    try {
      await Bridge.whatsappVoice(chat, what);
      wa.recording = what === "start";
      wa.error = "";
      if (what === "send") window.setTimeout(() => void readChat(chat), 1500);
    } catch (e) {
      wa.recording = false;
      wa.error = errText(e);
    }
    wa.busy--;
    paint();
  }

  // ── Calls: WhatsApp's own call, driven from here (its window stays hidden) ──
  void Bridge.onWhatsappCall((c) => {
    const was = call?.state ?? "none";
    call = c.state === "none" ? null : c;
    if (c.state === "incoming" && was !== "incoming") {
      Sound.chime(0.9);
      ctx.toast?.(`📞 ${c.name || "Alguém"} está ligando no WhatsApp — atenda na aba WhatsApp do notch.`);
    }
    paint();
  });

  async function callAction(what: string) {
    try {
      const c = await Bridge.whatsappCallAction(what);
      call = c.state === "none" ? null : c;
    } catch (e) {
      wa.error = errText(e);
    }
    paint();
  }

  async function startCall(chat: string, video: boolean) {
    try {
      ctx.toast?.(await Bridge.whatsappCall(chat, video));
    } catch (e) {
      wa.error = errText(e);
      paint();
    }
  }

  function callBar(): HTMLElement | string {
    const c = call;
    if (!c) return "";
    const btn = (content: string | HTMLElement, what: string, cls = "btn btn-ghost btn-sm", title = typeof content === "string" ? content : "") =>
      h("button", { class: cls, title, "aria-label": title, onclick: () => void callAction(what) }, content);
    return h(
      "div",
      { class: `wa-call ${c.state}` },
      h("span", { class: "wa-call-dot" }),
      h(
        "div",
        { class: "wa-call-who" },
        h("div", { class: "wa-call-name", text: c.name || "Chamada do WhatsApp" }),
        h("div", { class: "wa-call-sub", text: c.state === "incoming" ? "Ligando para você…" : c.time || c.status || "Chamando…" }),
      ),
      c.state === "incoming"
        ? h("div", { class: "wa-call-actions" }, btn("Recusar", "decline", "btn btn-ghost btn-sm"), btn("Atender", "accept", "btn btn-sm wa-accept"))
        : h(
            "div",
            { class: "wa-call-actions" },
            btn(lineIcon(c.micOff ? "micOff" : "mic", 17), "mute", `wa-call-btn ${c.micOff ? "on" : ""}`, c.micOff ? "Ativar microfone" : "Silenciar microfone"),
            btn(lineIcon(c.camOff ? "videoOff" : "video", 17), "camera", `wa-call-btn ${c.camOff ? "" : "on"}`, c.camOff ? "Ligar câmera" : "Desligar câmera"),
            btn(lineIcon("window", 16), "show", "wa-call-btn", "Ver a janela da chamada"),
            btn(lineIcon("phoneOff", 17), "hangup", "wa-call-btn wa-hangup", "Desligar"),
          ),
    );
  }

  // ── The tab ───────────────────────────────────────────────────────────────
  function render(main: HTMLElement) {
    if (!wa.timer) wa.timer = window.setInterval(tick, 4000);
    if (wa.state == null && !wa.busy) void loadState();

    if (!ready()) {
      main.append(callBar());
      if (wa.error) main.append(note(wa.error, true));
      main.append(ctx.sectionHead("WhatsApp"));
      if (wa.state?.state !== "qr") {
        main.append(note("Carregando o WhatsApp…"));
        return;
      }
      main.append(
        h(
          "div",
          { class: "wa-link" },
          wa.state.qr ? h("img", { class: "wa-qr", src: wa.state.qr, alt: "QR code do WhatsApp" }) : h("div", { class: "wa-qr wa-qr-empty", text: "Gerando QR code…" }),
          h(
            "div",
            { class: "wa-link-steps" },
            h("div", { class: "tt-card-title", text: "Conecte seu WhatsApp" }),
            h("ol", {}, h("li", { text: "Abra o WhatsApp no celular." }), h("li", { text: "Toque em ⋮ ou Configurações → Aparelhos conectados." }), h("li", { text: "Toque em Conectar um aparelho e aponte para este código." })),
            h("div", { class: "tt-hint", text: "A sessão fica só neste PC, dentro do Jarvis. Ele só lê ou envia quando você pede." }),
          ),
        ),
      );
      return;
    }

    main.classList.add("main-flush");
    main.append(page);
    update();
    // Once it is on screen (the panel is attached after this returns).
    queueMicrotask(() => {
      if (page.isConnected) putBack();
    });
  }

  return { render };
}
