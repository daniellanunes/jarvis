// Dev harness: runs the real Jarvis notch in a plain browser with a mocked
// Tauri bridge and sample data, so the UI can be designed and screenshotted
// without the app. Not part of the app bundle.
//   /dev/notch-preview.html            → compact
//   /dev/notch-preview.html?open=music → expanded on a tab

const params = new URLSearchParams(location.search);
// Several listeners per event, as in Tauri.
const listeners = new Map<string, ((e: { event: string; payload: unknown }) => void)[]>();

const cover = (seed: string, hue: number) =>
  "data:image/svg+xml;utf8," +
  encodeURIComponent(
    `<svg xmlns='http://www.w3.org/2000/svg' width='300' height='300'><defs><linearGradient id='g' x1='0' y1='0' x2='1' y2='1'><stop offset='0' stop-color='hsl(${hue},45%,45%)'/><stop offset='1' stop-color='hsl(${(hue + 40) % 360},50%,18%)'/></linearGradient></defs><rect width='300' height='300' fill='url(#g)'/><text x='24' y='270' font-family='Segoe UI' font-size='26' font-weight='600' fill='rgba(255,255,255,.85)'>${seed}</text></svg>`,
  );

const tracks = [
  { kind: "track", uri: "spotify:track:1", id: "1", name: "Out of Time", subtitle: "The Weeknd · Dawn FM", image: cover("Dawn FM", 200), durationMs: 214000 },
  { kind: "track", uri: "spotify:track:2", id: "2", name: "Sacrifice", subtitle: "The Weeknd · Dawn FM", image: cover("Dawn FM", 200), durationMs: 188000 },
  { kind: "track", uri: "spotify:track:3", id: "3", name: "Oceano", subtitle: "Djavan · Djavan Ao Vivo", image: cover("Djavan", 20), durationMs: 276000 },
  { kind: "track", uri: "spotify:track:4", id: "4", name: "Is There Someone Else?", subtitle: "The Weeknd · Dawn FM", image: cover("Dawn FM", 200), durationMs: 199000 },
];
const playlists = [
  { kind: "playlist", uri: "spotify:playlist:a", id: "a", name: "Foco total", subtitle: "Ana · 48 músicas", image: cover("Foco", 150), durationMs: 0 },
  { kind: "playlist", uri: "spotify:playlist:b", id: "b", name: "Treino", subtitle: "Ana · 62 músicas", image: cover("Treino", 0), durationMs: 0 },
  { kind: "playlist", uri: "spotify:playlist:c", id: "c", name: "MPB de domingo", subtitle: "Ana · 35 músicas", image: cover("MPB", 40), durationMs: 0 },
  { kind: "playlist", uri: "spotify:playlist:d", id: "d", name: "Lo-fi para codar", subtitle: "Spotify · 120 músicas", image: cover("Lo-fi", 260), durationMs: 0 },
  { kind: "playlist", uri: "spotify:playlist:e", id: "e", name: "Descobertas da semana", subtitle: "Spotify · 30 músicas", image: cover("Weekly", 300), durationMs: 0 },
];
let player = {
  playing: true, title: "Out of Time", artist: "The Weeknd", album: "Dawn FM", image: cover("Dawn FM", 200),
  uri: "spotify:track:1", contextUri: "spotify:playlist:a", progressMs: 71000, durationMs: 214000,
  shuffle: false, repeat: "off", volume: 64, device: "MEU-PC",
};

const now = Math.floor(Date.now() / 1000);

// Fictional meetings for the Reuniões tab.
const meetingsDemo = [
  {
    id: "m-1", title: "Planejamento do app Aluga", started: now - 3600 * 3, ended: now - 3600 * 2, durationSecs: 2580, status: "done", progress: "", error: "", pieces: 9,
    summary: "O time revisou o andamento do app Aluga. O login com Google está quase pronto e a API de reservas precisa de mais testes. Ficou decidido lançar a versão beta na próxima sexta para um grupo pequeno de clientes.",
    decisions: ["Lançar a beta na sexta para 20 clientes", "Pagamento com Pix fica para a versão 1.1"],
    tasks: [
      { text: "Terminar a tela de login com Google", owner: "Bia", due: "2026-12-02", cardUrl: "https://trello.com/c/x", quote: "Bia, fecha o login com Google até terça?", from: "Você", skip: false },
      { text: "Escrever os testes da API de reservas", owner: "Carlos", due: "2026-12-03", cardUrl: "", quote: "Eu escrevo os testes da API de reservas até quarta.", from: "Outros", skip: false },
      { text: "Separar a lista de clientes da beta", owner: "Você", due: "", cardUrl: "", quote: "Deixa comigo, eu separo a lista de clientes da beta.", from: "Você", skip: false },
      { text: "Pensar num nome para a versão 1.1", owner: "", due: "", cardUrl: "", quote: "Seria legal pensar num nome pra 1.1.", from: "Outros", skip: true },
    ],
    trelloPending: true, trelloCard: "",
    transcript: "[00:00] Você: Bom dia, pessoal. Vamos começar pelo login.\n\n[00:05] Outros: A tela do Google está quase pronta, falta o tratamento de erro.",
    transcriptRaw: "[00:00] Você: Bom dia, pessoal. Vamos começar pelo logim.\n\n[00:05] Outros: A tela do Gugou está quase pronta, falta o tratamento de erro.",
    note: "Reuniões/2026-11-30 Planejamento do app Aluga.md", sources: "microfone + som do PC",
  },
  { id: "m-2", title: "Reunião de 30/11 16:10", started: now - 1200, ended: now - 300, durationSecs: 900, status: "transcribing", progress: "Transcrevendo 2 de 3…", error: "", pieces: 3, summary: "", decisions: [], tasks: [], transcript: "", note: "", sources: "microfone + som do PC" },
  { id: "m-3", title: "Alinhamento com o cliente", started: now - 86400 * 2, ended: now - 86400 * 2 + 1500, durationSecs: 1500, status: "error", progress: "transcribing", error: "Groq Whisper (429): limite de uso atingido.", pieces: 5, summary: "", decisions: [], tasks: [], transcript: "", note: "", sources: "só o microfone" },
];

// A fictional Microsoft 365 account (the Microsoft 365 tab).
const msMail = [
  { id: "m1", from: "Bia Souza <bia@empresa.com>", subject: "Proposta revisada", date: "03/12 10:12", preview: "Segue a proposta com os valores novos. Consegue olhar até amanhã?", unread: true, webLink: "https://outlook.live.com/" },
  { id: "m2", from: "Microsoft Teams", subject: "Você foi mencionado em Projeto Aluga", date: "03/12 08:40", preview: "Carlos mencionou você: \"@Ana pode aprovar o deploy?\"", unread: false, webLink: "" },
  { id: "m3", from: "Banco", subject: "Sua fatura chegou", date: "02/12 19:05", preview: "A fatura de dezembro já está disponível.", unread: false, webLink: "" },
];
const msTodo = {
  listId: "L1",
  listName: "Tarefas",
  tasks: [
    { id: "t1", title: "Pagar o boleto do condomínio", due: "2026-12-01" },
    { id: "t2", title: "Enviar a proposta para a Bia", due: "2026-12-10" },
    { id: "t3", title: "Comprar presente de Natal", due: "" },
  ],
};
const msDrive = [
  { name: "Custos 2026.xlsx", url: "https://onedrive.live.com/", modified: "01/12/2026", folder: false, size: 48213 },
  { name: "Contratos", url: "https://onedrive.live.com/", modified: "28/11/2026", folder: true, size: 0 },
  { name: "Proposta Aluga.docx", url: "https://onedrive.live.com/", modified: "02/12/2026", folder: false, size: 1288490 },
];

// A fictional house for the Casa tab (Home Assistant).
const ha = (id: string, name: string, area: string, state: string, extra: Record<string, unknown> = {}) => ({
  id, name, area, state, domain: id.split(".")[0], deviceClass: "", unit: "", brightness: null as number | null, targetTemp: null, currentTemp: null, ...extra,
});
const haDemo = [
  ha("light.sala_teto", "Teto", "Sala", "on", { brightness: 70 }),
  ha("light.sala_abajur", "Abajur", "Sala", "off"),
  ha("media_player.tv_sala", "TV", "Sala", "off"),
  ha("cover.cortina_sala", "Cortina", "Sala", "closed"),
  ha("light.quarto", "Luz do quarto", "Quarto", "off"),
  ha("climate.quarto", "Ar do quarto", "Quarto", "cool", { targetTemp: 23, currentTemp: 26.5 }),
  ha("switch.cafeteira", "Cafeteira", "Cozinha", "off"),
  ha("lock.porta", "Fechadura", "Entrada", "locked"),
  ha("cover.garagem", "Portão da garagem", "", "closed", { deviceClass: "garage" }),
  ha("scene.cinema", "Cena cinema", "", "unknown"),
  ha("sensor.temp_sala", "Temperatura da sala", "Sala", "24.6", { deviceClass: "temperature", unit: "°C" }),
  ha("binary_sensor.porta", "Porta da frente", "Entrada", "off", { deviceClass: "door" }),
];

// A fictional Smart Life / Tuya house: a plug, a power strip and a bulb.
const todayIso = () => {
  const d = new Date();
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
};
const aiUsageDemo: Record<string, any> = {
  a1: { day: todayIso(), requestsToday: 248, tokensToday: 1_204_000, lastUsed: Date.now() - 60_000, limits: [], limitsAt: 0, outUntil: params.get("quota") === "out" ? Date.now() + 5 * 3_600_000 : 0, outReason: "Cota do dia do Google acabou" },
  a2: {
    day: todayIso(), requestsToday: 23, tokensToday: 41_234, lastUsed: Date.now() - 120_000, outUntil: 0, outReason: "", limitsAt: Date.now() - 120_000,
    limits: [
      { label: "Pedidos por dia", remaining: 14_377, limit: 14_400, percentUsed: null, resetsAt: Date.now() + 3 * 3_600_000 },
      { label: "Tokens por minuto", remaining: 500, limit: 6_000, percentUsed: null, resetsAt: Date.now() + 3_600_000 },
    ],
  },
};
const notionAgo = (h: number) => new Date(Date.now() - h * 3_600_000).toISOString();
const notionDemo = [
  { id: "pg-ideias", kind: "page", title: "Ideias do Jarvis", url: "https://notion.so/ideias", edited: notionAgo(2), icon: "💡" },
  { id: "pg-viagem", kind: "page", title: "Viagem de fim de ano", url: "https://notion.so/viagem", edited: notionAgo(30), icon: "✈️" },
  { id: "ds-tarefas", kind: "data_source", title: "Tarefas", url: "https://notion.so/tarefas", edited: notionAgo(50), icon: "" },
  { id: "pg-reunioes", kind: "page", title: "Reuniões", url: "https://notion.so/reunioes", edited: notionAgo(200), icon: "" },
];
const notionTasks = [
  { id: "t1", title: "Gravar o vídeo do Reels", done: false, due: "2026-12-09", url: "" },
  { id: "t2", title: "Responder o contador", done: false, due: "", url: "" },
  { id: "t3", title: "Pagar o boleto", done: true, due: "2026-12-01", url: "" },
];

const tuyaDemo = [
  ha("tuya:p1:switch_1", "Tomada do aquecedor", "", "on", { domain: "switch", powerW: 35.2 }),
  ha("tuya:s1:switch_1", "Filtro da mesa 1", "", "on", { domain: "switch" }),
  ha("tuya:s1:switch_2", "Filtro da mesa 2", "", "off", { domain: "switch" }),
  ha("tuya:b1:switch_led", "Lâmpada da varanda", "", "off", { domain: "light" }),
];


let sttLearned = params.has("learned")
  ? [
      { heard: "trelo", meant: "Trello", count: 3, last: 3 },
      { heard: "Ana sousa", meant: "Ana Souza", count: 2, last: 2 },
      { heard: "projeto aluja", meant: "Projeto Aluga", count: 1, last: 1 },
    ]
  : [];
const sttDemo = () => ({
  learned: sttLearned,
  vocabCount: params.has("learned") ? 86 : 0,
  sources: params.has("learned") ? [["Contatos", 41], ["Spotify", 18], ["Trello", 6], ["Agenda", 9], ["Projetos", 12]] : [],
});
const data = {
  userName: "Ana", assistantName: params.get("assistant") ?? "Jarvis", accentColor: "#84cc16", mochiColor: params.get("color") ? `#${params.get("color")}` : "#f4f4f5", mochiOutfit: params.get("outfit") ?? "none",
  mochiSpecies: params.get("species") ?? "mochi", mochiPixel: params.has("pixel"),
  memories: [
    { id: "mem_root", label: "Ana", category: "user", createdAt: now },
    { id: "hub_projects", label: "Projetos", category: "pref", createdAt: now },
    { id: "proj_jarvis", label: "jarvis", category: "project", notes: "Caminho: D:\\Projetos\\jarvis\nStack: Tauri / Rust, TypeScript", createdAt: now },
    { id: "proj_aluga", label: "aluga", category: "project", notes: "Caminho: D:\\Projetos\\aluga\nStack: React, TypeScript", createdAt: now },
    { id: "proj_nvcash", label: "nvcash-1.0", category: "project", notes: "Caminho: D:\\Projetos\\nvcash-1.0\nStack: Next.js", createdAt: now },
    { id: "proj_notifica", label: "notifica", category: "project", notes: "Caminho: D:\\Projetos\\notifica\nStack: Python", createdAt: now },
    { id: "tech_ts", label: "TypeScript", category: "tech", createdAt: now },
    { id: "mem_1", label: "Prefere respostas curtas", category: "pref", createdAt: now },
  ],
  edges: [
    { from: "mem_root", to: "hub_projects", label: "projetos" },
    { from: "hub_projects", to: "proj_jarvis", label: "projeto" },
    { from: "hub_projects", to: "proj_aluga", label: "projeto" },
    { from: "proj_jarvis", to: "tech_ts", label: "usa" },
  ],
  tasks: [
    { id: "t1", title: "Revisar PR do notifica", done: false, createdAt: now },
    { id: "t2", title: "Configurar app do Spotify", done: false, createdAt: now },
    { id: "t3", title: "Backup do Obsidian", done: true, createdAt: now },
  ],
  reminders: [{ id: "r1", title: "Reunião com cliente", time: "15:30", done: false }],
  habits: [{ id: "h1", name: "Beber água", streak: 4, doneToday: false }],
  routines: [
    { id: "rot_work", name: "Modo Dev", description: "Abre VS Code, Terminal e Spotify", targets: ["vscode", "terminal", "spotify"] },
    { id: "rot_live", name: "Modo Live", description: "obs, esperar:5, obs:cena Câmera, obs:live, say:Boa live!", targets: ["obs", "esperar:5", "obs:cena Câmera", "obs:live", "say:Boa live!"] },
  ],
  contactNicknames: [
    { nick: "Bia", contact: "Beatriz Souza" },
    { nick: "Mãe", contact: "Mãe ❤️" },
  ],
  whatsappWatch: ["Beatriz Souza"],
};

// Calendar: a few events around today, in local time.
const at = (dayOffset: number, h: number, m = 0) => {
  const d = new Date();
  d.setDate(d.getDate() + dayOffset);
  d.setHours(h, m, 0, 0);
  return d.toISOString();
};
const dayOf = (dayOffset: number) => {
  const d = new Date();
  d.setDate(d.getDate() + dayOffset);
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
};
let calEvents = [
  { key: "p|1", title: "Daily do time", start: at(0, 9, 30), end: at(0, 9, 45), allDay: false, location: "", description: "", calendar: "Trabalho", color: "#4285f4", link: "https://calendar.google.com", meet: "https://meet.google.com/abc" },
  { key: "p|2", title: "Reunião com cliente — Aluga", start: at(0, 15, 30), end: at(0, 16, 30), allDay: false, location: "Escritório", description: "", calendar: "Trabalho", color: "#4285f4", link: "https://calendar.google.com", meet: "" },
  { key: "p|3", title: "Academia", start: at(0, 19), end: at(0, 20), allDay: false, location: "", description: "", calendar: "Pessoal", color: "#33b679", link: "x", meet: "" },
  { key: "p|4", title: "Aniversário da Ana", start: dayOf(1), end: dayOf(2), allDay: true, location: "", description: "", calendar: "Pessoal", color: "#e67c73", link: "x", meet: "" },
  { key: "p|5", title: "Deploy do notifica", start: at(1, 14), end: at(1, 15), allDay: false, location: "", description: "", calendar: "Trabalho", color: "#4285f4", link: "x", meet: "" },
  { key: "p|6", title: "Dentista", start: at(3, 10), end: at(3, 11), allDay: false, location: "Clínica Sorriso", description: "", calendar: "Pessoal", color: "#33b679", link: "x", meet: "" },
];

const answers: Record<string, (args: any) => unknown> = {
  list_monitors: () => [
    { key: "at:0,0|DELL U2722D|1920x1080", label: "DELL U2722D — 1920×1080 at 0,0" },
    { key: "at:1920,0|LG 24MK|1920x1080", label: "LG 24MK — 1920×1080 at 1920,0" },
  ],
  // Ajustes → IA local: ?ollama=off (not installed) | empty (no models) | default (one model).
  local_connect: (a: any) => {
    if (a?.provider !== "ollama") return { url: a?.url || "http://localhost:1234", models: [], loopback: true };
    if (params.get("ollama") === "off") throw new Error("O Ollama não respondeu.");
    return { url: a?.url || "http://localhost:11434", models: params.get("ollama") === "empty" ? [] : ["qwen2.5:1.5b"], loopback: true };
  },
  jarvis_ollama_test: () => ({ reply: "Sim, estou funcionando e pronto para ajudar!", secs: 1.4, model: "qwen2.5:1.5b" }),
  jarvis_ollama_pull: async (a: any) => {
    for (const pct of [8, 23, 41, 58, 74, 91, 100]) {
      await new Promise((r) => setTimeout(r, 400));
      (window as any).__emit?.("ollama-pull", { model: a.model, status: "baixando", percent: pct });
    }
  },
  jarvis_local_ai: () => ({ up: params.get("ollama") !== "off", model: "qwen2.5:1.5b", online: true }),
  // A fictional "wallpaper" for the background option (a soft landscape-like gradient).
  appearance_wallpaper: () =>
    "data:image/svg+xml;base64," +
    btoa('<svg xmlns="http://www.w3.org/2000/svg" width="1600" height="900"><defs><linearGradient id="s" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#2b5876"/><stop offset="1" stop-color="#e8a87c"/></linearGradient></defs><rect width="1600" height="900" fill="url(#s)"/><path d="M0 620 L300 480 L520 600 L800 420 L1100 610 L1600 470 L1600 900 L0 900Z" fill="#1d2b3a"/><path d="M0 720 L400 610 L760 720 L1200 600 L1600 700 L1600 900 L0 900Z" fill="#0f1822"/></svg>'),
  appearance_image: () => null,
  appearance_save_image: () => undefined,
  meeting_recording: () => (params.has("rec") ? { id: "r1", title: "Daily do time", elapsedSecs: 754 } : null),
  meeting_list: () => meetingsDemo,
  meeting_start: (a: any) => ({ id: "r2", title: a?.title || "Reunião de agora", started: now, status: "recording" }),
  meeting_stop: () => ({ ...meetingsDemo[0], status: "transcribing" }),
  meeting_retry: () => undefined,
  meeting_delete: () => undefined,
  meeting_open_note: () => "",
  meeting_save_tasks: (a: any) => {
    const m = meetingsDemo.find((x) => x.id === a.id)!;
    m.tasks = a.tasks.map((t: any) => (a.send && !t.skip && !t.cardUrl ? { ...t, cardUrl: "https://trello.com/c/new" } : t));
    if (a.send) (m as any).trelloPending = false;
    return m;
  },
  ms_status: () => (params.get("ms") === "on"
    ? { configured: true, connected: true, name: "Ana Souza", email: "ana@outlook.com", kind: "pessoal" }
    : { configured: false, connected: false, name: "", email: "", kind: "" }),
  ms_login: () => ({ configured: true, connected: true, name: "Ana Souza", email: "ana@empresa.com", kind: "trabalho" }),
  ms_logout: () => undefined,
  ms_mail: (a: any) => msMail.filter((m) => !a?.query || `${m.subject} ${m.from}`.toLowerCase().includes(String(a.query).toLowerCase())),
  ms_mail_read: (a: any) => {
    const m = msMail.find((x) => x.id === a.id)!;
    return `De: ${m.from}\nPara: ana@outlook.com\nAssunto: ${m.subject}\nData: ${m.date}\n\n${m.preview}\n\nAbraço,\nBia`;
  },
  ms_events: () => {
    // Local dates (as the app sends them), not UTC.
    const d = (days: number, hm: string) => {
      const x = new Date();
      x.setDate(x.getDate() + days);
      return `${x.getFullYear()}-${String(x.getMonth() + 1).padStart(2, "0")}-${String(x.getDate()).padStart(2, "0")}T${hm}`;
    };
    return [
      { id: "e1", title: "Daily do time", start: d(0, "09:30"), end: d(0, "09:45"), allDay: false, location: "Microsoft Teams", online: true },
      { id: "e2", title: "Revisão do contrato", start: d(0, "15:00"), end: d(0, "16:00"), allDay: false, location: "Sala 2", online: false },
      { id: "e3", title: "Entrega da proposta", start: d(2, "00:00"), end: d(3, "00:00"), allDay: true, location: "", online: false },
    ];
  },
  ms_todo: () => msTodo,
  ms_todo_add: (a: any) => { msTodo.tasks.push({ id: `t${msTodo.tasks.length + 9}`, title: a.title, due: a.due ?? "" }); return msTodo; },
  ms_todo_done: () => undefined,
  ms_drive: (a: any) => (a?.query ? msDrive.filter((f) => f.name.toLowerCase().includes(String(a.query).toLowerCase())) : msDrive),
  ha_status: () => (params.get("ha") === "setup"
    ? { connected: false, url: "", name: "", version: "", error: "" }
    : { connected: true, url: "http://homeassistant.local:8123", name: "Casa da Ana", version: "2026.11.2", error: "" }),
  ha_connect: (a: any) => {
    if (!String(a?.token ?? "").trim()) throw new Error("Cole o token de acesso de longa duração do Home Assistant.");
    return { connected: true, url: "http://homeassistant.local:8123", name: "Casa da Ana", version: "2026.11.2", error: "" };
  },
  ha_disconnect: () => undefined,
  ha_entities: () => [
    ...(params.get("ha") === "setup" ? [] : haDemo),
    ...(params.get("tuya") === "on" ? tuyaDemo : []),
  ],
  tuya_status: () => (params.get("tuya") === "on"
    ? { connected: true, region: "us", devices: tuyaDemo.length, error: "" }
    : { connected: false, region: "us", devices: 0, error: "" }),
  tuya_connect: (a: any) => {
    if (!String(a?.accessSecret ?? "").trim()) throw new Error("Cole o Access ID e o Access Secret do seu projeto na Tuya (iot.tuya.com → Cloud → seu projeto → Overview).");
    return { connected: true, region: a.region, devices: tuyaDemo.length, error: "" };
  },
  tuya_disconnect: () => undefined,
  // ── Notion (?notion=on) ──
  notion_status: () => (params.get("notion") === "on" ? { connected: true, workspace: "Notion da Ana", error: "" } : { connected: false, workspace: "", error: "" }),
  notion_connect: (a: any) => {
    if (String(a?.token ?? "").trim().length < 20) throw new Error("Cole o token da integração (começa com \"ntn_\" ou \"secret_\").");
    return { connected: true, workspace: "Notion da Ana", error: "" };
  },
  notion_disconnect: () => undefined,
  notion_search: (a: any) => {
    const q = String(a?.query ?? "").toLowerCase();
    const kind = String(a?.kind ?? "");
    return notionDemo.filter((p) => (!q || p.title.toLowerCase().includes(q)) && (!kind || p.kind === kind));
  },
  notion_read: (a: any) => {
    if (a?.id !== "pg-ideias") return "Só um parágrafo.";
    return [
      "# Ideias do Jarvis",
      "",
      "Coisas para a **próxima versão**:",
      "",
      "- Integração com o Notion",
      "- [x] Smart Life",
      "- [ ] Voz local para os vídeos",
      "",
      "> Lançar antes do Natal.",
    ].join("\n");
  },
  notion_tasks: () => ({ name: "Tarefas", url: "https://notion.so/tarefas", tasks: notionTasks.filter((t) => !t.done) }),
  notion_task_add: (a: any) => {
    const t = { id: `t${notionTasks.length + 1}`, title: a.title, done: false, due: a.due ?? "", url: "" };
    notionTasks.unshift(t);
    return t;
  },
  notion_task_done: (a: any) => {
    const t = notionTasks.find((x) => x.id === a.id);
    if (t) t.done = a.done;
  },
  notion_note: (a: any) => ({ id: "pg-new", kind: "page", title: a.title, url: "", edited: new Date().toISOString(), icon: "" }),
  ha_toggle: (a: any) => {
    const e = [...haDemo, ...tuyaDemo].find((x) => x.id === a.entityId)!;
    if (e.domain === "scene") return e;
    e.state = e.domain === "cover" ? (e.state === "open" ? "closed" : "open") : e.state === "on" ? "off" : "on";
    if (e.domain === "light") e.brightness = e.state === "on" ? 80 : null;
    return e;
  },
  trello_lists: () => [{ id: "l1", name: "A fazer" }, { id: "l2", name: "Fazendo" }, { id: "l3", name: "Feito" }],
  trello_status: () => ({ configured: true, connected: params.get("trello") !== "setup", user: "bia.souza" }),
  trello_boards: () => [
    { id: "b1", name: "Projeto Aluga", watched: true },
    { id: "b2", name: "Pessoal", watched: true },
  ],
  trello_board: () => {
    const d = (days: number, hh = 0) => { const x = new Date(); x.setDate(x.getDate() + days); x.setHours(hh, 0, 0, 0); return x.toISOString(); };
    const card = (id: string, name: string, extra: Record<string, unknown> = {}) => ({ id, name, due: "", dueComplete: false, pos: Number(id.slice(1)) * 1000, url: "", labels: [], members: [], hasDesc: false, comments: 0, checkItems: 0, checkDone: 0, attachments: 0, cover: "", ...extra });
    return {
      id: "b1", name: "Projeto Aluga", url: "https://trello.com/b/x", bgColor: "#0079bf", bgImage: "",
      lists: [
        { id: "l1", name: "A fazer", cards: [
          card("c1", "Tela de login com Google", { labels: [{ name: "Front", color: "blue" }, { name: "Urgente", color: "red" }], due: d(0, 18), members: ["BS"], comments: 2 }),
          card("c2", "Revisar contrato do cliente", { labels: [{ name: "", color: "yellow" }], due: d(-1, 10), hasDesc: true }),
          card("c3", "Comprar domínio aluga.com.br"),
        ] },
        { id: "l2", name: "Fazendo", cards: [
          card("c4", "API de reservas", { labels: [{ name: "Back", color: "green_dark" }], checkItems: 5, checkDone: 3, members: ["BS", "CB"], attachments: 1, cover: "purple" }),
          card("c5", "Ajustar cores do tema escuro", { labels: [{ name: "Design", color: "purple" }], due: d(4, 15) }),
        ] },
        { id: "l3", name: "Concluído", cards: [
          card("c6", "Configurar deploy na Vercel", { labels: [{ name: "DevOps", color: "sky" }], due: d(-2, 9), dueComplete: true, checkItems: 3, checkDone: 3 }),
        ] },
      ],
    };
  },
  trello_move: () => undefined,
  trello_add_card: () => undefined,
  trello_set_done: () => undefined,
  trello_archive: () => undefined,
  calendar_status: () => ({ configured: true, connected: params.get("calendar") !== "setup", email: "ana@exemplo.com", project: "206533512741" }),
  calendar_events: ({ from }) => calEvents.filter((e) => (e.allDay ? e.start : dayOf(0)) >= from || true),
  calendar_create: (ev) => {
    const e = { key: `p|${Date.now()}`, title: ev.title, start: ev.allDay ? ev.start : new Date(ev.start).toISOString(), end: ev.allDay ? ev.start : new Date(ev.end).toISOString(), allDay: Boolean(ev.allDay), location: ev.location ?? "", description: "", calendar: "Pessoal", color: "#33b679", link: "x", meet: "" };
    calEvents = [...calEvents, e].sort((a, b) => a.start.localeCompare(b.start));
    return e;
  },
  calendar_delete: ({ key }) => {
    calEvents = calEvents.filter((e) => e.key !== key);
    return null;
  },
  // Neural voices (edge_tts.rs).
  tts_voices: () => [
    { id: "pt-BR-AntonioNeural", label: "Antonio — masculina, Brasil" },
    { id: "pt-BR-FranciscaNeural", label: "Francisca — feminina, Brasil" },
    { id: "pt-BR-ThalitaMultilingualNeural", label: "Thalita — feminina, Brasil" },
  ],
  // Code editors found on the PC.
  list_code_editors: () => [
    { name: "Antigravity IDE", path: "C:\\Users\\voce\\AppData\\Local\\Programs\\Antigravity IDE\\Antigravity IDE.exe" },
    { name: "VS Code", path: "C:\\Users\\voce\\AppData\\Local\\Programs\\Microsoft VS Code\\Code.exe" },
    { name: "Cursor", path: "C:\\Users\\voce\\AppData\\Local\\Programs\\cursor\\Cursor.exe" },
  ],
  code_editor_name: () => "Antigravity IDE",
  // WhatsApp (fictional chats).
  whatsapp_state: () => ({ state: "ready", qr: null }),
  whatsapp_chats: () => ({
    more: true,
    chats: [
      { title: "Ana Souza", last: "Combinado, chego às 8!", time: "14:02", unread: 2, avatar: "" },
      { title: "Família", last: "Mãe: Domingo tem almoço aqui", time: "13:40", unread: 5, avatar: "" },
      { title: "Carlos (trabalho)", last: "Você: Mandei o relatório", time: "11:15", unread: 0, avatar: "" },
      { title: "Mensagens para mim", last: "Você: comprar pão", time: "ontem", unread: 0, avatar: "" },
    ],
  }),
  whatsapp_search: () => [{ title: "Ana Souza", last: "Combinado, chego às 8!", time: "14:02", unread: 0, avatar: "" }],
  whatsapp_thread: async ({ chat, older }) => {
    const W = window as any;
    const all = (W.__waThreads ??= {});
    const t = (all[chat] ??= {
      from: 80,
      messages: [
        ...Array.from({ length: 120 }, (_, i) => ({
          id: `m${i}`,
          kind: "text",
          when: `${String(8 + Math.floor(i / 10)).padStart(2, "0")}:${String((i * 7) % 60).padStart(2, "0")}, ${i < 100 ? "18" : "19"}/12/2026`,
          from: i % 3 ? chat : "Você",
          text: i % 5 ? `Mensagem ${i}` : `Mensagem ${i}: ${"um texto mais comprido ".repeat(4)}`,
          mine: i % 3 === 0,
          duration: "",
        })),
        { id: "s1", kind: "system", when: "", from: "", text: "As mensagens temporárias foram ativadas.", mine: false, duration: "" },
        { id: "a1", kind: "audio", when: "20:00", from: chat, text: "", mine: false, duration: "0:14" },
        { id: "i1", kind: "image", when: "20:01", from: chat, text: "Olha o lugar", mine: false, duration: "" },
        { id: "c1", kind: "call", when: "20:02", from: chat, text: "Ligação de voz · 2 min", mine: false, duration: "" },
        { id: "z1", kind: "text", when: "20:03, 19/12/2026", from: chat, text: "Combinado, chego às 8!", mine: false, duration: "" },
      ],
    });
    if (older) {
      await new Promise((r) => setTimeout(r, 400));
      t.from = Math.max(0, t.from - 30);
    } else if (params.has("walive")) {
      const n = t.messages.length;
      t.messages.push({ id: `n${n}`, kind: "text", when: "20:04, 19/12/2026", from: chat, text: `Chegou agora ${n}`, mine: false, duration: "" });
    }
    return { title: chat, avatar: "", start: t.from === 0, messages: t.messages.slice(t.from) };
  },
  whatsapp_play: () => "playing",
  whatsapp_image: () =>
    "data:image/svg+xml;base64," +
    btoa('<svg xmlns="http://www.w3.org/2000/svg" width="320" height="200"><defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#f59e0b"/><stop offset="1" stop-color="#be185d"/></linearGradient></defs><rect width="320" height="200" fill="url(#g)"/><text x="160" y="110" font-size="22" text-anchor="middle" fill="white" font-family="sans-serif">Restaurante</text></svg>'),
  whatsapp_save_image: () => "C:\Users\voce\Downloads\WhatsApp (Jarvis)\Ana Souza.jpg",
  whatsapp_voice: ({ action }) => (action === "start" ? "recording" : "sent"),
  whatsapp_send: async ({ chat, text }) => {
    await new Promise((r) => setTimeout(r, 1200));
    if (text === "falha") throw "Não consegui enviar.";
    const t = (window as any).__waThreads?.[chat];
    t?.messages.push({ id: `e${t.messages.length}`, kind: "text", when: "20:05, 19/12/2026", from: "Você", text, mine: true, duration: "" });
    return "Mensagem enviada.";
  },
  gmail_list: () => [
    { id: "m1", threadId: "t1", from: "Ana Souza <ana@exemplo.com>", subject: "Proposta do projeto — versão final", date: new Date().toUTCString(), snippet: "Oi! Segue a versão final da proposta com os ajustes que conversamos…", unread: true },
    { id: "m2", threadId: "t2", from: "GitHub <noreply@github.com>", subject: "[jarvis] CI falhou no main", date: new Date(Date.now() - 864e5).toUTCString(), snippet: "Run failed: build (windows-latest)", unread: false },
    { id: "m3", threadId: "t3", from: "Banco <avisos@banco.com>", subject: "Sua fatura chegou", date: new Date(Date.now() - 2 * 864e5).toUTCString(), snippet: "Valor e vencimento da fatura de novembro.", unread: false },
  ],
  gmail_read: ({ id }) => ({ id, threadId: "t1", from: "Ana Souza <ana@exemplo.com>", to: "voce@exemplo.com", subject: "Proposta do projeto — versão final", date: new Date().toUTCString(), snippet: "", unread: false, messageId: "<x@y>", body: "Oi!\n\nSegue a versão final da proposta com os ajustes que conversamos.\n\nAbraços,\nAna" }),
  audio_state: () => ({ outputs: [
    { id: "1", name: "Fones de ouvido (3- Fuxi-H4 )", default: false },
    { id: "2", name: "Alto-falantes (Realtek High Definition Audio)", default: true },
    { id: "3", name: "1 - LG FULL HD (AMD High Definition Audio Device)", default: false },
  ], volume: 85, muted: false, micMuted: false, micName: "Microfone (3- Fuxi-H4 )" }),
  audio_set_output: () => null,
  audio_set_mic_mute: () => null,
  net_speed_test: () => 312.4,
  files_warm: () => null,
  files_search: () => [
    { path: "C:\\Users\\voce\\Documents\\Contratos\\Contrato março 2026.pdf", name: "Contrato março 2026.pdf", dir: "C:\\Users\\voce\\Documents\\Contratos", isDir: false, size: 482133, modified: Date.now() / 1000 - 86400 * 20 },
    { path: "C:\\Users\\voce\\Downloads\\contrato-assinado.pdf", name: "contrato-assinado.pdf", dir: "C:\\Users\\voce\\Downloads", isDir: false, size: 1203411, modified: Date.now() / 1000 - 86400 * 3 },
    { path: "C:\\Users\\voce\\Documents\\Contratos", name: "Contratos", dir: "C:\\Users\\voce\\Documents", isDir: true, size: 0, modified: Date.now() / 1000 - 86400 },
  ],
  files_open: ({ reveal }) => (reveal ? "Mostrando na pasta" : "Abrindo"),
  notes_search: () => [
    { path: "projetos/jarvis.md", title: "jarvis", snippet: "Notch: clima, uso do PC e medidor de FPS", modified: Date.now() / 1000 - 3600 },
    { path: "ferramentas/rea.md", title: "rea", snippet: "REA = Reverse Engineer Anything", modified: Date.now() / 1000 - 86400 * 2 },
  ],
  notes_read: () => "# jarvis\n\n- Notch com clima, PC e FPS\n- Gmail só quando pedir",
  notes_write: ({ title }) => `Jarvis/${title}.md`,
  secret_present: () => true,
  jarvis_briefing: () => "Bom dia! Agora faz 31 graus, parcialmente nublado, com máxima de 31. Você tem 2 compromissos hoje: o primeiro é Daily às 09:30.",
  media_now: () => null,
  stt_info: () => sttDemo(),
  stt_forget: (a: any) => {
    sttLearned = a?.heard ? sttLearned.filter((l) => l.heard !== a.heard) : [];
    return sttDemo();
  },
  stt_refresh_vocab: () => sttDemo(),
  stt_observe: (a: any) => ({ command: a?.text ?? "", learned: [] }),
  wakeword_status: () => ({ active: params.has("enrolled"), enrolled: params.has("enrolled"), samples: 0, samplesWanted: 6, error: "", name: data.assistantName, outdated: params.has("enrolled") && params.has("assistant") }),
  wakeword_restart: () => null,
  weather_now: (a: any) => ({ place: a?.city ? `${a.city}, Pernambuco` : "Recife, Pernambuco", temp: 30.9, feels: 35.5, max: 31.3, min: 25.8, rainChance: 40, code: 2, isDay: true, kind: params.get("wkind") ?? "partly", label: "Parcialmente nublado" }),
  boot: () => ({ settings: { jarvisSpotifyClientId: "x", jarvisScheme: params.get("scheme") ?? "dark", jarvisAccent: params.get("accent") ?? "lime", jarvisBackground: params.get("bg") ?? "none", jarvisNotchShape: params.get("shape") ?? "notch", jarvisNotchEdge: params.get("edge") ?? "top", jarvisSeason: params.get("season") ?? "off", jarvisDeskTheme: params.get("desk") ?? "default", ...(params.get("notion") === "on" && !params.has("notion-blank") ? { jarvisNotionNotes: "page:pg-ideias", jarvisNotionTasks: "ds-tarefas", jarvisNotionMeetings: "page:pg-reunioes" } : {}), ...(params.has("widgets") ? { jarvisNotchWeather: true, jarvisWeatherCity: "Recife", jarvisNotchPc: true, jarvisNotchFps: true, jarvisNotchNet: true, jarvisGameMode: params.has("game") } : {}) }, screen: { x: 0, y: 0, width: 1920, height: 1080, scale: 1 }, version: "dev", hookPath: "", cursorPoll: true }),
  jarvis_data_load: () => data,
  jarvis_brain_status: () => ({
    groqConfigured: true, geminiConfigured: true, openaiConfigured: false, claudeConfigured: true, ollamaUrl: "", brainMode: "auto",
    claudeCliInstalled: true, claudeCliLoggedIn: true, geminiCliInstalled: false, geminiCliLoggedIn: false,
    claudeOauthConfigured: true, geminiOauthConfigured: true, availableProviders: ["auto", "gemini", "groq", "claude"],
    availableAgents: [], accounts: [
      { id: "a1", provider: "gemini", label: "Conta pessoal", authMethod: "oauth", email: "ana@exemplo.com", active: true, createdAt: now },
      { id: "a3", provider: "gemini", label: "Gemini API Key", authMethod: "api_key", active: false, createdAt: now },
      { id: "a2", provider: "groq", label: "Groq", authMethod: "api_key", active: true, createdAt: now },
    ],
  }),
  jarvis_list_accounts: () => [],
  // ── Usage and limits per AI account ──
  jarvis_ai_usage: () => aiUsageDemo,
  jarvis_ai_usage_check: (a: any) => {
    const u = aiUsageDemo[a.accountId] ?? { day: todayIso(), requestsToday: 0, tokensToday: 0, lastUsed: 0, limits: [], limitsAt: 0, outUntil: 0, outReason: "" };
    u.requestsToday += 1;
    u.tokensToday += 9;
    u.lastUsed = Date.now();
    aiUsageDemo[a.accountId] = u;
    return u;
  },
  jarvis_claude_cli_status: () => ({ installed: params.get("claude") === "on", loggedIn: params.get("claude") === "on", email: "ana@exemplo.com", plan: "pro" }),
  jarvis_cli_login: () => "Terminal aberto para login no claude.",
  // ?agy=on: Antigravity signed in, with the plan's windows.
  jarvis_agy_status: () =>
    params.get("agy") === "on"
      ? {
          installed: true,
          loggedIn: true,
          email: "ana@exemplo.com",
          plan: "",
          windows: [
            { name: "Gemini · semana", left: 85, resetsAt: "2026-12-21T01:53:04Z" },
            { name: "Gemini · 5 h", left: 98, resetsAt: "2026-12-18T08:07:32Z" },
            { name: "Claude e GPT · semana", left: 100, resetsAt: null },
          ],
          error: null,
        }
      : { installed: false, loggedIn: false, email: "", plan: "", windows: [], error: null },
  jarvis_claude_usage: () => ({
    installed: true,
    loggedIn: params.get("claude") === "on",
    email: "ana@exemplo.com",
    plan: "pro",
    windows: [
      { name: "Sessão (5 h)", left: 91, resetsAt: "2026-12-18T06:00:00Z" },
      { name: "Semana", left: 12, resetsAt: "2026-12-22T10:00:00Z" },
    ],
    error: null,
  }),
  jarvis_now_playing: () => ({ title: player.title, artist: player.artist, album: player.album, playing: player.playing, coverUrl: player.image }),
  jarvis_pc_stats: () => ({ cpuPercent: 23, memUsedGb: 11.2, memTotalGb: 32, memPercent: 35, diskFreeGb: 412, diskTotalGb: 1000, diskPercent: 59 }),
  jarvis_get_clipboard: () => "",
  spotify_api_status: () => ({ clientIdSet: params.get("spotify") !== "setup", connected: params.get("spotify") !== "setup" && params.get("spotify") !== "login", redirectUri: "http://127.0.0.1:43821/callback" }),
  spotify_player_state: () => player,
  spotify_my_playlists: () => playlists,
  spotify_collection_tracks: () => tracks,
  spotify_search: () => [...tracks.slice(0, 3), playlists[3], playlists[1]],
  spotify_recent: () => [...tracks, ...tracks.map((t) => ({ ...t, uri: t.uri + "r" }))],
  spotify_liked_count: () => 412,
  spotify_play_list: ({ uris, offset }) => answers.spotify_play_uri({ uri: uris[offset] }),
  spotify_devices: () => [{ id: "d1", name: "MEU-PC", kind: "Computer", active: true, volume: 64 }, { id: "d2", name: "iPhone", kind: "Smartphone", active: false, volume: 80 }],
  spotify_play_uri: ({ uri }) => {
    const t = tracks.find((x) => x.uri === uri);
    if (t) player = { ...player, title: t.name, artist: t.subtitle.split(" · ")[0], uri, progressMs: 0, durationMs: t.durationMs, playing: true };
    return null;
  },
  spotify_api_control: ({ action, value }) => {
    if (action === "pause") player = { ...player, playing: false };
    if (action === "play") player = { ...player, playing: true };
    if (action === "shuffle") player = { ...player, shuffle: value > 0 };
    if (action === "volume") player = { ...player, volume: value };
    if (action === "seek") player = { ...player, progressMs: value };
    return null;
  },
  jarvis_ask: async ({ prompt }) => {
    await new Promise((r) => setTimeout(r, 900));
    // ?longreply: an answer of several lines, for the notch's answer card.
    if (params.has("longreply"))
      return {
        text: "Sua agenda de hoje:\n• 09:30 Reunião de planejamento com o time\n• 13:00 Almoço com a Carol\n• 15:30 Revisar a proposta do cliente\n• 19:00 Academia\nQuer que eu te lembre de alguma delas?",
        providerUsed: "Gemini (Conta)",
        actions: [],
        pendingActions: [],
      };
    return { text: `Pronto: ${prompt}.`, providerUsed: "Atalho", actions: [], pendingActions: [] };
  },
};

(window as any).__TAURI_INTERNALS__ = {
  metadata: { currentWindow: { label: "island" }, currentWebview: { windowLabel: "island", label: "island" } },
  transformCallback: (cb: unknown) => cb,
  invoke: async (cmd: string, args: any) => {
    if (cmd === "plugin:event|listen") {
      listeners.set(args.event, [...(listeners.get(args.event) ?? []), args.handler]);
      return listeners.size;
    }
    if (cmd.startsWith("plugin:")) return null;
    const fn = answers[cmd];
    return fn ? fn(args ?? {}) : null;
  },
};
if (params.has("widgets")) {
  let t = 0;
  setInterval(() => {
    t++;
    (window as any).__emit?.("pc-metrics", {
      cpu: 19 + (t % 5) * 4, ram: 65, ramUsedGb: 10.4, ramTotalGb: 15.9, gpu: 78 + (t % 3) * 6,
      disk: 83, diskFreeGb: 154, diskTotalGb: 931,
      cpuName: "AMD Ryzen 5 5600 6-Core Processor", gpuName: "AMD Radeon RX 6650 XT",
      fps: params.get("widgets") === "fps" ? 141 + (t % 4) : null, fpsApp: "eldenring", fpsAvailable: true,
      pingMs: params.get("net") === "off" ? null : 19 + (t % 3), online: params.get("net") !== "off", netOn: true, cpuTemp: null, gpuTemp: null, sensors: false,
    });
  }, 1000);
}
(window as any).__emit = (event: string, payload: unknown) => listeners.get(event)?.forEach((fn) => fn({ event, payload }));

const { startJarvisNotch } = await import("../src/jarvis/notch_app");
await startJarvisNotch(document.getElementById("root")!);

// Ajustes → IA local: press "Testar resposta" (?ollamatest) or a download (?ollamapull=<model>).
if (params.has("ollamatest") || params.has("ollamapull")) {
  setTimeout(() => {
    const want = params.has("ollamatest") ? "Testar resposta" : params.get("ollamapull") ?? "";
    const btn = [...document.querySelectorAll<HTMLElement>("button")].find((b) => b.textContent?.includes(want) || b.title?.includes(want));
    btn?.click();
  }, 2200);
}

const open = params.get("open");
if (open) {
  // Expand the notch on the requested tab, as a click on the pill would. It
  // waits for each element (a cold Vite load can take seconds), not a fixed time.
  const when = (sel: string, then: (el: HTMLElement) => void, tries = 200) => {
    const el = document.querySelector(sel) as HTMLElement | null;
    if (el) then(el);
    else if (tries > 0) setTimeout(() => when(sel, then, tries - 1), 50);
  };
  when(".notch-pill", (pill) => {
    pill.click();
    when(`.nav-item[data-tab="${open}"]`, (tab) => tab.click());
  });
}

// ── Helpers for README screenshots ────────────────────────────────────────────
const click = (sel: string) => (document.querySelector(sel) as HTMLElement | null)?.click();
// The liquid glass's light, as if the mouse were there ("glint=520,230").
const glint = params.get("glint");
if (glint) {
  const [gx, gy] = glint.split(",");
  window.setTimeout(() => {
    document.documentElement.style.setProperty("--mx", `${gx}px`);
    document.documentElement.style.setProperty("--my", `${gy}px`);
  }, 800);
}
const sub = params.get("sub");
if (sub) {
  // A settings / organize sub-tab by its button label ("Notch", "Rotinas"…).
  setTimeout(() => {
    const b = [...document.querySelectorAll<HTMLElement>("button")].find((x) => x.textContent?.trim() === sub);
    b?.click();
  }, 700);
}
const callSim = params.get("call");
if (callSim) {
  // A WhatsApp call, as whatsapp.rs reports it.
  setTimeout(
    () => (window as any).__emit?.("whatsapp-call", { state: callSim, name: "Ana Souza", time: callSim === "active" ? "0:42" : "", status: "", micOff: false, camOff: true }),
    1500,
  );
}
const wachat = params.get("wachat");
if (wachat) {
  // Opens a WhatsApp chat by its name (the WhatsApp tab must be open).
  setTimeout(() => {
    const row = [...document.querySelectorAll<HTMLElement>(".wa-row, .tt-row")].find((r) => r.textContent?.includes(wachat));
    row?.click();
  }, 1200);
}
const fq = params.get("fq");
if (fq) {
  setTimeout(() => {
    const input = document.querySelector<HTMLInputElement>(".tt-search");
    if (!input) return;
    input.value = fq;
    input.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter" }));
  }, 900);
}
const scroll = params.get("scroll");
if (scroll) {
  setTimeout(() => {
    const main = document.querySelector<HTMLElement>(".main");
    if (!main) return;
    if (scroll === "end") main.scrollTop = main.scrollHeight;
    else {
      const el = [...main.querySelectorAll<HTMLElement>("*")].find((x) => x.textContent?.trim() === scroll);
      if (el) main.scrollTop = el.offsetTop - 16;
    }
  }, 1400);
}
// The status bar: "?status=thinking" / "executing" (what the brain reports).
const statusSim = params.get("status");
if (statusSim) {
  setTimeout(
    () =>
      (window as any).__emit?.("jarvis-status", {
        phase: statusSim,
        title: statusSim === "executing" ? "Abrindo o Spotify" : "Jarvis está analisando o resultado…",
        detail: statusSim === "executing" ? "Tocando Dawn FM" : "Agente: Orquestrador",
      }),
    600,
  );
}
if (params.has("alert")) {
  setTimeout(() => (window as any).__emit("jarvis-alert", { title: "Reunião com cliente", body: "em 10 minutos · 15:30" }), 1200);
}
if (params.has("mediaapp")) {
  setTimeout(() => (window as any).__emit("media-now", { title: "Lo-fi beats to relax", artist: "", playing: true, app: "YouTube" }), 600);
}
void click;
if (params.has("shot")) {
  // Screenshots: a plain dark page around the notch, in light or dark mode.
  const st = document.createElement("style");
  st.textContent = "html,body{background:#09090b !important}";
  document.head.append(st);
}
