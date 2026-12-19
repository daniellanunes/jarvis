// Thin wrapper over the Tauri commands/events. Every call is a no-op when the
// page is opened in a plain browser, so the island can be iterated on with
// `npm run dev` alone.

import { invoke } from "@tauri-apps/api/core";
import { emitTo, listen } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import type { Settings } from "./state";
import type { RecapHistory, RecapPrefs } from "../recap/summary";
import type { SpotifyState } from "./spotify";

export const IS_TAURI =
  typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T | null> {
  if (!IS_TAURI) return null;
  try {
    return await invoke<T>(cmd, args);
  } catch (err) {
    console.error(`[openjarvis] ${cmd} failed`, err);
    return null;
  }
}

export interface BootInfo {
  settings: Settings;
  /** Logical screen rect of the monitor the island lives on. */
  screen: { x: number; y: number; width: number; height: number; scale: number };
  version: string;
  hookPath: string;
  /** False where the OS has no global cursor (Wayland): see Island.followPageCursor. */
  cursorPoll: boolean;
}

export const Bridge = {
  boot: () => call<BootInfo>("boot"),
  /** The system's languages as the webview sees them, for Rust's own texts (i18n.rs). */
  setSystemLanguages: (languages: string[]) => call<void>("set_system_languages", { languages }),

  saveSettings: (settings: Settings) => call<void>("save_settings", { settings }),

  /** Shrink the window down to the invisible wake strip (hidden) or back to full. */
  setCollapsed: (collapsed: boolean) => call<void>("set_collapsed", { collapsed }),

  /**
   * Pushes the island shape in window coordinates. Rust flips click-through from
   * its own cursor poll, so the flag is never a frame behind a click.
   */
  setIslandRect: (x: number, y: number, width: number, height: number) =>
    call<void>("set_island_rect", { x, y, width, height }),

  /** Give the window keyboard focus (chat field) and take it away again. */
  focusWindow: (focused: boolean) => call<void>("focus_window", { focused }),

  reposition: () => call<void>("reposition"),

  /** Displays the island can be pinned to: `key` is what `settings.screen` stores. */
  listMonitors: () => call<{ key: string; label: string }[]>("list_monitors"),

  openUrl: (url: string) => call<void>("open_url", { url }),

  /** Which of these sounds have a file of the user's own in the sounds folder. */
  customSounds: (names: readonly string[]) => call<string[]>("custom_sounds", { names }),
  /** The user's file for one sound, as raw bytes. */
  customSound: (name: string) => call<ArrayBuffer>("custom_sound", { name }),
  revealSoundsFolder: () => call<void>("reveal_sounds_folder"),
  /** Tells the island to read the sounds folder again ("sounds-changed"). */
  reloadSounds: () => call<void>("reload_sounds"),

  /** "Open terminal" → opens the folder in VS Code when `code` is on PATH. */
  openInVSCode: (path: string | null) => call<boolean>("open_in_vscode", { path }),
  /** A project in the code editor (Antigravity, else VS Code). */
  openProject: (path: string) => callOrThrow<string>("open_project", { path }),
  codeEditorName: () => call<string>("code_editor_name"),
  listCodeEditors: () => call<{ name: string; path: string }[]>("list_code_editors"),

  /**
   * "Open terminal": the window the session runs in when Rust found it
   * (Windows; Linux on X11 and KDE Plasma), else the folder in VS Code.
   */
  openSession: (sessionId: string | null, path: string | null) =>
    call<boolean>("open_session", { sessionId, path }),

  /** The Claude desktop app, for the Claude Desktop pill (Windows only). */
  openClaudeDesktop: () => call<boolean>("open_claude_desktop"),

  /** The diff card's ↗: an existing file, in VS Code; never launched by its type. */
  openFileInVSCode: (path: string) => call<boolean>("open_file_in_vscode", { path }),

  quit: () => call<void>("quit_app"),

  openSettingsWindow: () => call<void>("open_settings_window"),

  /** Writes to %LOCALAPPDATA%\OpenJarvis\openjarvis.log, next to the Rust lines. */
  log: (message: string) => call<void>("log_line", { message }),

  // ── Claude Code hooks ─────────────────────────────────────────────────────
  hooksStatus: () => call<HookStatus>("hooks_status"),
  /** Pill ID → whether that agent's hooks reach OpenJarvis (read-only, Mac #183). */
  agentHooksStatus: () => call<Record<string, boolean>>("agent_hooks_status"),
  /** Diff to show before anything is written. `install: false` previews removal. */
  hooksPreview: (install: boolean) => callOrThrow<HookPreview>("hooks_preview", { install }),
  /**
   * Writes ~/.claude/settings.json — only ever after an explicit click, and only
   * when the file still matches the preview the user looked at.
   */
  hooksApply: (install: boolean, fingerprint: string) =>
    callOrThrow<string>("hooks_apply", { install, fingerprint }),

  // ── Other agents (Gemini CLI, Codex, Cursor…) ─────────────────────────────
  agentHooksList: () => call<AgentHookStatus[]>("agent_hooks_list"),
  /** Diff to show before anything is written. `install: false` previews removal. */
  agentHooksPreview: (agent: string, install: boolean) =>
    callOrThrow<AgentHookPlan>("agent_hooks_preview", { agent, install }),
  /**
   * Writes the agent's config — only ever after an explicit click, and only when
   * it still matches the preview the user looked at. Returns the backups taken.
   */
  agentHooksApply: (agent: string, install: boolean, fingerprint: string) =>
    callOrThrow<string>("agent_hooks_apply", { agent, install, fingerprint }),
  // ── Plan usage: the status line relay, installed apart from the hooks ──────
  /** Diff of the status line change. `install: false` previews taking the relay out. */
  statusLinePreview: (install: boolean) => callOrThrow<HookPreview>("status_line_preview", { install }),
  /** Same rules as hooksApply: an explicit click, and only for the diff that was shown. */
  statusLineApply: (install: boolean, fingerprint: string) =>
    callOrThrow<string>("status_line_apply", { install, fingerprint }),
  /**
   * Asks the Codex CLI (`codex app-server`) for its plan limits, as Codex's
   * /status does. The raw `account/rateLimits/read` result, or null when Codex
   * is missing, not signed in or slow (15 s).
   */
  codexPlanUsage: () => call<unknown>("codex_plan_usage"),

  approvalDecision: (requestId: string, decision: "allow" | "deny") =>
    call<void>("approval_decision", { requestId, decision }),
  /** "The card is up" — until this lands the relay only waits a moment. */
  approvalAck: (requestId: string) => call<void>("approval_ack", { requestId }),
  /** Answers a question Claude Code asked: question text → chosen label. */
  approvalAnswer: (requestId: string, answers: Record<string, string | string[]>) =>
    call<void>("approval_answer", { requestId, answers }),

  /** "Nobody can act on this" — Claude Code asks in the terminal right away. */
  approvalDecline: (requestId: string) => call<void>("approval_decline", { requestId }),

  // ── Chat, files, secrets ──────────────────────────────────────────────────
  /** One chat turn. The API key and any file bytes never leave Rust. */
  chatSend: (query: string, context: ChatContext | null) =>
    callOrThrow<{ text: string }>("chat_send", { query, context }),
  chatReset: () => call<void>("chat_reset"),
  /**
   * The models a provider offers, for the picker in the chat view. Rust asks
   * the provider only when it has a key (or a server address).
   */
  chatModels: (provider: string) => callOrThrow<ModelInfo[]>("chat_models", { provider }),
  /** Settings → Local models → Connect: does the server answer, and with which models? */
  /** The custom server's key, bound to the address it is entered for. */
  localSetKey: (url: string, key: string) => call<void>("local_set_key", { url, key }),

  localConnect: (provider: "ollama" | "lmstudio" | "custom", url: string) =>
    callOrThrow<LocalServer>("local_connect", { provider, url }),
  /** Copies a dropped file into the inbox. */
  ingestFile: (path: string) => callOrThrow<DroppedFile>("ingest_file", { path }),
  /** Only ever tells you whether a key exists — never its value. */
  secretPresent: (key: string) => call<boolean>("secret_present", { key }),
  secretSet: (key: string, value: string) => callOrThrow<void>("secret_set", { key, value }),
  secretClear: (key: string) => callOrThrow<void>("secret_clear", { key }),

  // ── Integrations ──────────────────────────────────────────────────────────
  refreshIntegration: (id: string) => call<void>("refresh_integration", { id }),
  /** Opens the configured n8n instance in the browser. */
  openN8n: () => call<void>("open_n8n"),

  /** Tray → Pause. Stops the integration pollers, not just the island. */
  setPaused: (paused: boolean) => call<void>("set_paused", { paused }),

  // ── Global shortcuts ──────────────────────────────────────────────────────
  /** How each global shortcut went when Rust last registered them. */
  shortcutsStatus: () => call<ShortcutsReport>("shortcuts_status"),
  /** Lets go of every global shortcut while Settings records a new one. */
  shortcutsSuspend: (suspended: boolean) => call<void>("shortcuts_suspend", { suspended }),

  // ── Weekly recap ──────────────────────────────────────────────────────────
  /** Turns and decisions from `since` (Unix seconds) on, plus the recap prefs. */
  recapHistory: (since: number) => call<RecapHistory>("recap_history", { since: Math.floor(since) }),
  recapPrefs: () => call<RecapPrefs>("recap_prefs"),
  recapSetEnabled: (enabled: boolean) => call<void>("recap_set_enabled", { enabled }),
  recapSetHideProjects: (hide: boolean) => call<void>("recap_set_hide_projects", { hide }),
  /** `week` is the Monday (YYYY-MM-DD) the recap opened on its own for. */
  recapMarkShown: (week: string) => call<void>("recap_mark_shown", { week }),
  recapClear: () => call<void>("recap_clear"),
  /** Writes the PNG (a data URL) into Pictures or Downloads; returns its path. */
  recapSavePng: (data: string, week: string) => callOrThrow<string>("recap_save_png", { data, week }),
  /** Opens the folder of the image saved last. */
  recapRevealSaved: () => call<void>("recap_reveal_saved"),

  // ── Mochi on the desktop (src-tauri/src/desktop.rs) ───────────────────────
  desktopInfo: () => call<DesktopInfo>("desktop_mochi_info"),
  /** Dragged out of the island: (x, y) is the pointer in island-window coordinates. */
  desktopPickUp: (x: number, y: number) => call<boolean>("desktop_mochi_pick_up", { x, y }),
  /** Linux: the pointer moved during that drag (Windows carries him from Rust). */
  desktopCarry: (x: number, y: number) => call<void>("desktop_mochi_carry", { x, y }),
  desktopCarryEnd: (x: number, y: number) => call<void>("desktop_mochi_carry_end", { x, y }),
  /** A drag started on the desktop Mochi; resolves to his top-left corner. */
  desktopDragBegin: () => call<[number, number] | null>("desktop_mochi_drag_begin"),
  /** X11: top-left corner, physical pixels. */
  desktopDragMove: (x: number, y: number) => call<void>("desktop_mochi_drag_move", { x, y }),
  desktopDragEnd: (x: number, y: number) => call<void>("desktop_mochi_drag_end", { x, y }),
  /** From the island to his spot. False: no spot on any connected display.
   *  `anywhere`: the first-visit corner then, rather than staying home. */
  desktopFlyOut: (anywhere = false) => call<boolean>("desktop_mochi_fly_out", { anywhere }),
  /** To the island, then hidden. `forget`: he lives in the island again. */
  desktopFlyHome: (forget: boolean) => call<boolean>("desktop_mochi_fly_home", { forget }),
  /** Asleep, the cursor poll stops. */
  desktopSetAsleep: (asleep: boolean) => call<void>("desktop_mochi_set_asleep", { asleep }),

  // ── Spotify (src-tauri/src/spotify.rs, Linux) ─────────────────────────────
  /** Reads the player again (the card came on screen) and reports it. */
  spotifyRefresh: () => call<SpotifyState | null>("spotify_refresh"),
  /** True when Spotify took it. `value`: seconds for seek, 0/1 for shuffle and repeat, 0…100 for volume. */
  spotifyControl: (action: SpotifyAction, value?: number) =>
    call<boolean>("spotify_control", { action, value: value ?? null }),
  /** Brings Spotify forward or starts it; without it, its download page. */
  spotifyOpen: () => call<boolean>("spotify_open"),
  /** Whether there is a Spotify to launch (Settings). */
  spotifyInstalled: () => call<boolean>("spotify_installed"),

  // ── Jarvis Brain & PC Control ─────────────────────────────────────────────
  openDashboardWindow: () => call<void>("open_dashboard_window"),
  jarvisBrainStatus: () => call<JarvisBrainStatus>("jarvis_brain_status"),
  jarvisAsk: (
    prompt: string,
    history: { role: string; content: string }[],
    modeOverride?: string,
    imageBase64?: string,
    agent?: string,
  ) =>
    callOrThrow<JarvisReply>("jarvis_ask", {
      prompt,
      history,
      modeOverride: modeOverride ?? null,
      imageBase64: imageBase64 ?? null,
      agent: agent ?? null,
    }),
  jarvisExecuteConfirmedAction: (actionId: string, approved: boolean) =>
    callOrThrow<ActionExecutionResult>("jarvis_execute_confirmed_action", { actionId, approved }),
  jarvisListPendingActions: () =>
    call<PendingAction[]>("jarvis_list_pending_actions"),
  jarvisCliLogin: (provider: "claude" | "gemini" | "agy") =>
    callOrThrow<string>("jarvis_cli_login", { provider }),
  jarvisClaudeCliStatus: () => call<ClaudeCliStatus>("jarvis_claude_cli_status"),
  /** Antigravity (Gemini on the Google plan): installed, account, and, with usage, what is left. */
  jarvisAgyStatus: (usage = false) => call<CliPlanStatus>("jarvis_agy_status", { usage }),
  /** Claude Code: account, plan and what is left of the 5-hour and weekly windows. */
  jarvisClaudeUsage: () => call<CliPlanStatus>("jarvis_claude_usage"),
  /** Usage and limits of every AI account, by account id. */
  jarvisAiUsage: () => call<Record<string, AiUsage>>("jarvis_ai_usage"),
  /** A tiny request with this account to read its limits now. */
  jarvisAiUsageCheck: (accountId: string) => callOrThrow<AiUsage>("jarvis_ai_usage_check", { accountId }),
  jarvisSaveAccountToken: (provider: "claude" | "gemini", token: string) =>
    callOrThrow<void>("jarvis_save_account_token", { provider, token }),
  jarvisListAccounts: (provider?: string) =>
    call<AiAccount[]>("jarvis_list_accounts", { provider: provider ?? null }),
  jarvisLoginAccount: (provider: AiProviderId, label?: string) =>
    callOrThrow<AiAccount>("jarvis_login_account", { provider, label: label ?? null }),
  jarvisSwitchAccount: (accountId: string) =>
    callOrThrow<AiAccount[]>("jarvis_switch_account", { accountId }),
  jarvisRemoveAccount: (accountId: string) =>
    callOrThrow<AiAccount[]>("jarvis_remove_account", { accountId }),
  jarvisAddAccountManual: (provider: AiProviderId, token: string, label?: string, authMethod?: string) =>
    callOrThrow<AiAccount>("jarvis_add_account_manual", {
      provider,
      label: label ?? null,
      token,
      authMethod: authMethod ?? null,
    }),
  jarvisSendToOpenbot: (command: string, project?: string, agent?: string) =>
    callOrThrow<string>("jarvis_send_to_openbot", {
      command,
      project: project ?? null,
      agent: agent ?? null,
    }),
  jarvisTranscribe: (audioBase64: string, mimeType: string) =>
    callOrThrow<string>("jarvis_transcribe", { audioBase64, mimeType }),
  jarvisTts: (text: string) => callOrThrow<string>("jarvis_tts", { text }),
  /** The neural voices offered in Ajustes (edge_tts.rs). */
  ttsVoices: () => call<{ id: string; label: string }[]>("tts_voices"),
  jarvisOpenTarget: (target: string) => callOrThrow<string>("jarvis_open_target", { target }),
  jarvisMediaControl: (action: string) => callOrThrow<string>("jarvis_media_control", { action }),
  jarvisCaptureScreen: () => callOrThrow<string>("jarvis_capture_screen"),
  jarvisGetClipboard: () => call<string>("jarvis_get_clipboard"),
  jarvisPcStats: () => call<PcStats>("jarvis_pc_stats"),
  jarvisNowPlaying: () => call<NowPlaying>("jarvis_now_playing"),
  jarvisDataLoad: () => call<JarvisData>("jarvis_data_load"),
  jarvisDataSave: (data: JarvisData) => call<void>("jarvis_data_save", { data }),
  jarvisScanProjects: () => call<JarvisData>("jarvis_scan_projects"),

  // ── Spotify Web API (Premium) — the in-Jarvis Spotify panel ────────────────
  spotifyApiStatus: () => call<SpotifyApiStatus>("spotify_api_status"),
  spotifyLogin: () => callOrThrow<string>("spotify_login"),
  spotifyLogout: () => call<void>("spotify_logout"),
  spotifySearch: (query: string, kinds?: string) => callOrThrow<SpotifyItem[]>("spotify_search", { query, kinds }),
  spotifyMyPlaylists: () => callOrThrow<SpotifyItem[]>("spotify_my_playlists"),
  spotifyCollectionTracks: (uri: string) => callOrThrow<SpotifyItem[]>("spotify_collection_tracks", { uri }),
  spotifyDevices: () => callOrThrow<SpotifyDevice[]>("spotify_devices"),
  spotifyPlayUri: (uri: string, context?: string) => callOrThrow<void>("spotify_play_uri", { uri, context }),
  spotifyPlayerState: () => callOrThrow<SpotifyPlayer | null>("spotify_player_state"),
  spotifyApiControl: (action: string, value?: number, uri?: string) =>
    callOrThrow<void>("spotify_api_control", { action, value, uri }),
  spotifyRecent: () => callOrThrow<SpotifyItem[]>("spotify_recent"),
  spotifyLikedCount: () => callOrThrow<number>("spotify_liked_count"),
  spotifyPlayList: (uris: string[], offset: number) => callOrThrow<void>("spotify_play_list", { uris, offset }),

  // ── Google Calendar — the Agenda tab ──────────────────────────────────────
  calendarStatus: () => call<CalendarStatus>("calendar_status"),
  calendarLogin: () => callOrThrow<string>("calendar_login"),
  calendarLogout: () => call<void>("calendar_logout"),
  /** `from` is a local date (YYYY-MM-DD). */
  calendarEvents: (from: string, days: number) => callOrThrow<CalEvent[]>("calendar_events", { from, days }),
  /** `start`/`end` are local wall clock (YYYY-MM-DDTHH:MM, or YYYY-MM-DD when all day). */
  calendarCreate: (ev: { title: string; start: string; end?: string; allDay?: boolean; location?: string; description?: string; remind?: number | null }) =>
    callOrThrow<CalEvent>("calendar_create", ev),
  calendarUpdate: (key: string, changes: { title?: string; start?: string; end?: string }) =>
    callOrThrow<string>("calendar_update", { key, ...changes }),
  calendarDelete: (key: string) => callOrThrow<void>("calendar_delete", { key }),
  // ── Trello — the Trello tab ───────────────────────────────────────────────
  trelloStatus: () => call<TrelloStatus>("trello_status"),
  /** Opens Trello's token page built from the API key (and stores the key). */
  trelloAuthorize: (key: string) => callOrThrow<string>("trello_authorize", { key }),
  trelloConnect: (key: string | null, token: string) => callOrThrow<TrelloStatus>("trello_connect", { key, token }),
  trelloDisconnect: () => callOrThrow<void>("trello_disconnect"),
  trelloBoards: () => callOrThrow<TrelloBoard[]>("trello_boards"),
  trelloLists: (boardId: string) => callOrThrow<TrelloListRef[]>("trello_lists", { boardId }),
  // ── Home Assistant ───────────────────────────────────────────────────────
  haStatus: () => call<HaStatus>("ha_status"),
  haConnect: (url: string, token: string) => callOrThrow<HaStatus>("ha_connect", { url, token }),
  haDisconnect: () => callOrThrow<void>("ha_disconnect"),
  haEntities: () => callOrThrow<HaEntity[]>("ha_entities"),
  haToggle: (entityId: string) => callOrThrow<HaEntity>("ha_toggle", { entityId }),
  // ── Smart Life / Tuya ─────────────────────────────────────────────────────
  tuyaStatus: () => call<TuyaStatus>("tuya_status"),
  tuyaConnect: (accessId: string, accessSecret: string, region: string) => callOrThrow<TuyaStatus>("tuya_connect", { accessId, accessSecret, region }),
  tuyaDisconnect: () => callOrThrow<void>("tuya_disconnect"),
  // ── Notion ───────────────────────────────────────────────────────────────
  notionStatus: () => call<NotionStatus>("notion_status"),
  notionConnect: (token: string) => callOrThrow<NotionStatus>("notion_connect", { token }),
  notionDisconnect: () => callOrThrow<void>("notion_disconnect"),
  /** By title; empty = most recently edited. `kind`: "page" | "data_source" | "" (both). */
  notionSearch: (query: string, kind: "page" | "data_source" | "" = "") => callOrThrow<NotionItem[]>("notion_search", { query, kind }),
  /** A page's content in Markdown. */
  notionRead: (id: string) => callOrThrow<string>("notion_read", { id }),
  notionTasks: () => callOrThrow<NotionTaskList>("notion_tasks"),
  notionTaskAdd: (title: string, due: string | null) => callOrThrow<NotionTask>("notion_task_add", { title, due }),
  notionTaskDone: (id: string, done: boolean) => callOrThrow<void>("notion_task_done", { id, done }),
  /** A new page where Ajustes said notes go. */
  notionNote: (title: string, markdown: string) => callOrThrow<NotionItem>("notion_note", { title, markdown }),
  // ── Microsoft 365 ────────────────────────────────────────────────────────
  msStatus: () => call<MsStatus>("ms_status"),
  msLogin: () => callOrThrow<MsStatus>("ms_login"),
  msLogout: () => callOrThrow<void>("ms_logout"),
  msMail: (query: string) => callOrThrow<MsMail[]>("ms_mail", { query }),
  msMailRead: (id: string) => callOrThrow<string>("ms_mail_read", { id }),
  msEvents: (days: number) => callOrThrow<MsEvent[]>("ms_events", { days }),
  msTodo: () => callOrThrow<MsTodo>("ms_todo"),
  msTodoAdd: (title: string, due: string | null) => callOrThrow<MsTodo>("ms_todo_add", { title, due }),
  msTodoDone: (listId: string, taskId: string) => callOrThrow<void>("ms_todo_done", { listId, taskId }),
  msDrive: (query: string) => callOrThrow<MsDriveItem[]>("ms_drive", { query }),
  trelloPending: () => callOrThrow<TrelloCard[]>("trello_pending"),
  /** A whole board with lists and cards (null = the default board). */
  trelloBoard: (boardId: string | null) => callOrThrow<TrelloBoardView>("trello_board", { boardId }),
  /** `pos`: "top" | "bottom" | a Trello position number as text. */
  trelloMove: (cardId: string, listId: string, pos: string) => callOrThrow<void>("trello_move", { cardId, listId, pos }),
  trelloAddCard: (listId: string, name: string) => callOrThrow<void>("trello_add_card", { listId, name }),
  trelloSetDone: (cardId: string, done: boolean) => callOrThrow<void>("trello_set_done", { cardId, done }),
  trelloArchive: (cardId: string) => callOrThrow<void>("trello_archive", { cardId }),
  // ── Meetings ─────────────────────────────────────────────────────────────
  meetingStart: (title: string | null) => callOrThrow<Meeting>("meeting_start", { title }),
  meetingStop: () => callOrThrow<Meeting>("meeting_stop"),
  meetingRecording: () => call<MeetingRecording | null>("meeting_recording"),
  meetingList: () => callOrThrow<Meeting[]>("meeting_list"),
  meetingRetry: (id: string) => callOrThrow<void>("meeting_retry", { id }),
  meetingDelete: (id: string) => callOrThrow<void>("meeting_delete", { id }),
  meetingOpenNote: (id: string) => callOrThrow<string>("meeting_open_note", { id }),
  /** Saves the reviewed tasks; with `send`, the ones not left out go to Trello. */
  meetingSaveTasks: (id: string, tasks: MeetingTask[], send: boolean) => callOrThrow<Meeting>("meeting_save_tasks", { id, tasks, send }),
  // ── WhatsApp: reading with voice notes ───────────────────────────────────
  /** The reading just prepared with voice notes in it (null when there is none). */
  whatsappTakeReadPlan: () => call<WaReadPlan | null>("whatsapp_take_read_plan"),
  /** Plays a voice note and resolves when it is over. */
  whatsappPlayWait: (chat: string, id: string, secs: number) => callOrThrow<void>("whatsapp_play_wait", { chat, id, secs }),
  // ── Notch widgets ─────────────────────────────────────────────────────────
  /** Weather for the configured city, or for `city` when testing one. */
  weatherNow: (city?: string) => callOrThrow<WeatherNow>("weather_now", { city: city ?? null }),
  onPcMetrics: (fn: (m: PcMetrics) => void) => onEvent<PcMetrics>("pc-metrics", fn),
  netSpeedTest: () => callOrThrow<number>("net_speed_test"),
  // ── Local wake word (the user's enrolled "Jarvis") ─────────────────────────
  wakewordStatus: () => call<WakeStatus>("wakeword_status"),
  // ── Words the transcription learned (stt_learn.rs) ──────────────────────────
  /** Every command before it runs: a correction teaches, and may rewrite it. */
  sttObserve: (text: string, voice: boolean) => call<{ command: string; learned: SttLearned[] }>("stt_observe", { text, voice }),
  sttInfo: () => call<SttInfo>("stt_info"),
  /** One learned pair (by what was heard), or all of them. */
  sttForget: (heard?: string) => call<SttInfo>("stt_forget", { heard: heard ?? null }),
  sttRefreshVocab: () => call<SttInfo>("stt_refresh_vocab"),
  // ── WhatsApp inside Jarvis (whatsapp.rs) ─────────────────────────────────
  whatsappState: () => callOrThrow<WaState>("whatsapp_state"),
  /** The first `limit` chats (WhatsApp's list is scrolled to reach them). */
  whatsappChats: (limit?: number, filter?: string) => callOrThrow<{ chats: WaChat[]; more: boolean }>("whatsapp_chats", { limit, filter }),
  /** The chat list as last read (instant); null before the first read. */
  whatsappChatsCached: () => call<{ chats: WaChat[]; more: boolean } | null>("whatsapp_chats_cached"),
  /** Chats and contacts matching a search (WhatsApp's own). */
  whatsappSearch: (query: string) => callOrThrow<WaChat[]>("whatsapp_search", { query }),
  /** Plays / pauses a voice note on the PC's speakers: "playing" | "paused". */
  whatsappPlay: (chat: string, id: string) => callOrThrow<string>("whatsapp_play", { chat, id }),
  /** An image of the chat as a data: URL. */
  whatsappImage: (chat: string, id: string) => callOrThrow<string>("whatsapp_image", { chat, id }),
  /** Saves it in Downloads\WhatsApp (Jarvis); returns the path. */
  whatsappSaveImage: (dataUrl: string, name: string) => callOrThrow<string>("whatsapp_save_image", { dataUrl, name }),
  /** Voice note with WhatsApp's recorder: "start" | "send" | "cancel". */
  whatsappVoice: (chat: string, action: "start" | "send" | "cancel") => callOrThrow<string>("whatsapp_voice", { chat, action }),
  /** A chat's last `count` messages (more than 30 loads older ones). */
  /** Everything read of a chat so far, its newest messages checked now; `older`: with about 30 more from before. */
  whatsappThread: (chat: string, older = false) => callOrThrow<WaThread>("whatsapp_thread", { chat, older }),
  /** Calls the chat from WhatsApp Web; its window comes up for the call. */
  whatsappCall: (chat: string, video: boolean) => callOrThrow<string>("whatsapp_call", { chat, video }),
  whatsappSend: (chat: string, text: string) => callOrThrow<string>("whatsapp_send", { chat, text }),
  wakewordRecordSample: (index: number) => callOrThrow<number>("wakeword_record_sample", { index }),
  wakewordBuild: () => callOrThrow<WakeStatus>("wakeword_build"),
  wakewordReset: () => call<WakeStatus>("wakeword_reset"),
  wakewordListenNow: () => callOrThrow<void>("wakeword_listen_now"),
  wakewordRestart: () => call<void>("wakeword_restart"),
  onVoiceLocalState: (fn: (state: "listening" | "transcribing" | "idle") => void) => onEvent<"listening" | "transcribing" | "idle">("voice-local-state", fn),
  onVoiceLocal: (fn: (v: { text: string; error: string }) => void) => onEvent<{ text: string; error: string }>("voice-local", fn),
  // ── In-app updates (GitHub Releases, signature-checked) ──────────────────
  updateCheck: () => callOrThrow<UpdateInfo>("update_check"),
  updateInstall: () => callOrThrow<void>("update_install"),
  onUpdateAvailable: (fn: (u: UpdateInfo) => void) => onEvent<UpdateInfo>("update-available", fn),
  /** A WhatsApp call started, rings in, ticks or ended (whatsapp.rs). */
  onWhatsappCall: (fn: (c: WaCall) => void) => onEvent<WaCall>("whatsapp-call", fn),
  /** Presses a call button: "hangup" | "mute" | "camera" | "accept" | "decline" | "show". */
  whatsappCallAction: (action: string) => callOrThrow<WaCall>("whatsapp_call_action", { action }),
  onUpdateProgress: (fn: (p: { downloaded: number; total: number; phase: "downloading" | "installing" }) => void) =>
    onEvent<{ downloaded: number; total: number; phase: "downloading" | "installing" }>("update-progress", fn),
  /** A line in the app log (voice diagnostics). */
  jarvisLog: (line: string) => call<void>("jarvis_log", { line }),
  /** Deletes openjarvis.log. */
  jarvisLogClear: () => callOrThrow<void>("jarvis_log_clear"),
  // ── Appearance: the panel's background picture ───────────────────────────
  appearanceSaveImage: (base64: string) => callOrThrow<void>("appearance_save_image", { base64 }),
  appearanceImage: () => call<string | null>("appearance_image"),
  appearanceWallpaper: () => callOrThrow<string>("appearance_wallpaper"),
  /** The local AI (Ollama): running, its model, and whether the internet answers. */
  jarvisLocalAi: () => call<{ up: boolean; model: string; online: boolean }>("jarvis_local_ai"),
  /** Ajustes → IA local: a short question to the model, with how long it took. */
  jarvisOllamaTest: (url: string, model: string) => callOrThrow<{ reply: string; secs: number; model: string }>("jarvis_ollama_test", { url, model }),
  /** Downloads a model through Ollama; progress comes as "ollama-pull" events. */
  jarvisOllamaPull: (url: string, model: string) => callOrThrow<void>("jarvis_ollama_pull", { url, model }),
  setVolume: (percent: number) => call<string>("jarvis_set_volume", { percent }),
  // ── Gmail: only when the user opens the E-mail tab or asks ───────────────
  gmailList: (query: string) => callOrThrow<MailItem[]>("gmail_list", { query }),
  gmailRead: (id: string) => callOrThrow<MailFull>("gmail_read", { id }),
  // ── Audio, media of any app, selection ───────────────────────────────────
  audioState: () => callOrThrow<AudioState>("audio_state"),
  audioSetOutput: (id: string) => callOrThrow<void>("audio_set_output", { id }),
  audioSetMicMute: (mute: boolean) => callOrThrow<void>("audio_set_mic_mute", { mute }),
  audioSetMute: (mute: boolean) => callOrThrow<void>("audio_set_mute", { mute }),
  mediaNow: () => call<MediaNow | null>("media_now"),
  mediaControl: (action: string) => callOrThrow<string>("media_control", { action }),
  /** The notch player's buttons, on the session of the track shown. */
  playerControl: (action: string, title?: string) => callOrThrow<string>("player_control", { action, title: title ?? null }),
  /** Ajustes: whether OBS answers on its WebSocket server. */
  obsTest: () => callOrThrow<string>("obs_test"),
  /** Opens the Jarvis browser on a sign-in page, for the user to log in once. */
  browserLoginOpen: (url?: string) => callOrThrow<string>("browser_login_open", { url: url ?? null }),
  /** Ajustes → Sobre: the configuration backup (a file in Documentos). */
  configExport: () => callOrThrow<string>("jarvis_config_export"),
  configImport: (text: string) => callOrThrow<{ message: string; settings: Record<string, unknown> }>("jarvis_config_import", { text }),
  selectedText: () => call<string | null>("jarvis_selected_text"),
  copyText: (text: string) => call<void>("jarvis_copy_text", { text }),
  // ── Files, notes, routines, briefing ─────────────────────────────
  filesSearch: (query: string) => callOrThrow<FileHit[]>("files_search", { query }),
  filesOpen: (path: string, reveal: boolean) => callOrThrow<string>("files_open", { path, reveal }),
  filesWarm: () => call<void>("files_warm"),
  notesSearch: (query: string) => callOrThrow<NoteHit[]>("notes_search", { query }),
  notesRead: (path: string) => callOrThrow<string>("notes_read", { path }),
  notesWrite: (title: string, text: string, folder?: string) => callOrThrow<string>("notes_write", { title, text, folder: folder ?? null }),
  notesOpen: (path: string) => callOrThrow<string>("notes_open", { path }),
  runRoutine: (name: string) => callOrThrow<string>("jarvis_run_routine", { name }),
  briefing: () => call<string>("jarvis_briefing"),
};

export interface WeatherNow {
  place: string;
  temp: number;
  feels: number;
  max: number;
  min: number;
  rainChance: number;
  code: number;
  isDay: boolean;
  kind: "clear" | "partly" | "cloudy" | "fog" | "drizzle" | "rain" | "snow" | "storm";
  label: string;
}

export interface WaState {
  /** "ready" | "qr" | "loading" */
  state: string;
  /** The QR code to scan (data: URL), while not linked. */
  qr: string | null;
}

export interface WaChat {
  title: string;
  last: string;
  time: string;
  unread: number;
  /** Photo URL ("" when none). */
  avatar: string;
}

export interface WaCall {
  state: "none" | "incoming" | "active";
  name: string;
  time: string;
  status: string;
  micOff: boolean;
  camOff: boolean;
}

export interface WaMessage {
  /** WhatsApp's own id of the message: the same on every reading. */
  id: string;
  kind: "text" | "audio" | "image" | "video" | "document" | "sticker" | "call" | "system";
  when: string;
  from: string;
  text: string;
  mine: boolean;
  /** Voice notes: "0:12". */
  duration: string;
}

export interface WaThread {
  title: string;
  messages: WaMessage[];
  avatar: string;
  /** Nothing older is left to load. */
  start: boolean;
  /** … because the rest is only on the phone. */
  phone?: boolean;
}

export interface UpdateInfo {
  current: string;
  /** null when already on the latest version. */
  version: string | null;
  notes: string;
  date: string;
}

export interface SttLearned {
  heard: string;
  meant: string;
  count: number;
  last: number;
}

export interface SttInfo {
  learned: SttLearned[];
  vocabCount: number;
  /** [source, terms] — "Contatos", "Spotify", "Trello", "Agenda", "Projetos". */
  sources: [string, number][];
}

export interface WakeStatus {
  active: boolean;
  enrolled: boolean;
  samples: number;
  samplesWanted: number;
  error: string;
  /** What the user calls the assistant (Ajustes → Personalizar). */
  name?: string;
  /** The voice model was recorded saying another name. */
  outdated?: boolean;
}

export interface MailItem {
  id: string;
  threadId: string;
  from: string;
  subject: string;
  date: string;
  snippet: string;
  unread: boolean;
}
export interface MailFull extends MailItem {
  to: string;
  body: string;
  messageId: string;
}
export interface AudioDevice {
  id: string;
  name: string;
  default: boolean;
}
export interface AudioState {
  outputs: AudioDevice[];
  volume: number;
  muted: boolean;
  micMuted: boolean | null;
  micName: string;
}
export interface MediaNow {
  title: string;
  artist: string;
  playing: boolean;
  app: string;
}
export interface FileHit {
  path: string;
  name: string;
  dir: string;
  isDir: boolean;
  size: number;
  modified: number;
}
export interface NoteHit {
  path: string;
  title: string;
  snippet: string;
  modified: number;
}

/** `pc-metrics` event, once a second while a PC widget is on. */
export interface PcMetrics {
  cpu: number;
  ram: number;
  ramUsedGb: number;
  ramTotalGb: number;
  gpu: number | null;
  disk: number;
  diskFreeGb: number;
  diskTotalGb: number;
  cpuName: string;
  gpuName: string;
  fps: number | null;
  fpsApp: string;
  fpsAvailable: boolean;
  pingMs: number | null;
  online: boolean;
  netOn: boolean;
  cpuTemp: number | null;
  gpuTemp: number | null;
  sensors: boolean;
  /** The notch is on the other monitor because a game is fullscreen. */
  movedForGame: boolean;
  /** A program in true full screen in front (with jarvisSuspend on). */
  fullscreen?: string | null;
}

export interface CalendarStatus {
  configured: boolean;
  connected: boolean;
  email: string;
  /** Google Cloud project number of the OAuth client in use. */
  project: string;
}

export interface CalEvent {
  /** "calendarId|eventId". */
  key: string;
  title: string;
  /** RFC 3339 for timed events, YYYY-MM-DD for all-day ones. */
  start: string;
  end: string;
  allDay: boolean;
  location: string;
  description: string;
  calendar: string;
  color: string;
  link: string;
  meet: string;
  /** Popup reminders, minutes before the start. */
  reminders?: number[];
}

export interface TrelloStatus {
  /** An API key is stored (needed before generating the token). */
  configured: boolean;
  connected: boolean;
  /** @username when connected. */
  user: string;
}

export interface MsMail {
  id: string;
  from: string;
  subject: string;
  /** "dd/mm HH:MM". */
  date: string;
  preview: string;
  unread: boolean;
  webLink: string;
}

export interface MsEvent {
  id: string;
  title: string;
  /** Local "AAAA-MM-DDTHH:MM". */
  start: string;
  end: string;
  allDay: boolean;
  location: string;
  online: boolean;
}

export interface MsTodo {
  listId: string;
  listName: string;
  tasks: { id: string; title: string; due: string }[];
}

export interface MsDriveItem {
  name: string;
  url: string;
  modified: string;
  folder: boolean;
  size: number;
}

export interface MsStatus {
  /** A client id is set (Ajustes or MICROSOFT_CLIENT_ID). */
  configured: boolean;
  connected: boolean;
  name: string;
  email: string;
  /** "pessoal" | "trabalho" | "". */
  kind: string;
}

export interface HaStatus {
  connected: boolean;
  url: string;
  /** The Home Assistant's name ("Casa"), when reached. */
  name: string;
  version: string;
  /** Why it could not be reached ("" = fine). */
  error: string;
}

export interface HaEntity {
  /** "light.sala_teto". */
  id: string;
  name: string;
  domain: string;
  state: string;
  area: string;
  deviceClass: string;
  unit: string;
  brightness: number | null;
  targetTemp: number | null;
  currentTemp: number | null;
  /** What a smart plug draws now, in watts (Smart Life / Tuya). */
  powerW: number | null;
}

export interface NotionStatus {
  connected: boolean;
  /** The workspace's name ("Notion de Ana"). */
  workspace: string;
  error: string;
}

export interface NotionItem {
  id: string;
  /** "page" | "data_source" (a database). */
  kind: string;
  title: string;
  url: string;
  /** Last edit, RFC 3339. */
  edited: string;
  /** The page's emoji, if any. */
  icon: string;
}

export interface NotionTask {
  id: string;
  title: string;
  done: boolean;
  /** "AAAA-MM-DD" or "". */
  due: string;
  url: string;
}

export interface NotionTaskList {
  name: string;
  url: string;
  tasks: NotionTask[];
}

export interface TuyaStatus {
  connected: boolean;
  /** The cloud project's data center ("us", "eu"…). */
  region: string;
  /** How many devices it sees. */
  devices: number;
  error: string;
}

export interface TrelloListRef {
  id: string;
  name: string;
}

export interface TrelloBoard {
  id: string;
  name: string;
  watched: boolean;
}

export interface TrelloCard {
  id: string;
  name: string;
  /** RFC 3339, or "" when the card has no due date. */
  due: string;
  dueComplete: boolean;
  board: string;
  boardId: string;
  url: string;
}

export interface MeetingTask {
  text: string;
  owner: string;
  /** "AAAA-MM-DD" or "". */
  due: string;
  cardUrl: string;
  /** What was said that makes it a task. */
  quote: string;
  /** Who said it: "Você" (microphone) | "Outros" (the call) | "". */
  from: string;
  /** Left out in the review (not sent to Trello). */
  skip: boolean;
}

export interface Meeting {
  id: string;
  title: string;
  /** Unix seconds. */
  started: number;
  ended: number;
  durationSecs: number;
  status: "recording" | "transcribing" | "summarizing" | "done" | "error";
  progress: string;
  error: string;
  pieces: number;
  transcript: string;
  /** The transcript before the AI fixed misheard words ("" = not fixed). */
  transcriptRaw: string;
  summary: string;
  decisions: string[];
  tasks: MeetingTask[];
  note: string;
  sources: string;
  /** The tasks wait for the user's review before going to Trello. */
  trelloPending: boolean;
  /** The meeting's own Trello card (checklist format), its id. */
  trelloCard: string;
  /** The meeting's page in the Notion ("" = none). */
  notionUrl: string;
}

export interface MeetingRecording {
  id: string;
  title: string;
  elapsedSecs: number;
}

export type WaReadStep = { kind: "say"; text: string } | { kind: "play"; id: string; secs: number };

export interface WaReadPlan {
  chat: string;
  steps: WaReadStep[];
}

export interface TrelloLabel {
  name: string;
  /** Trello color id: "green", "red_dark", "sky_light"… or "". */
  color: string;
}

export interface TrelloBoardCard {
  id: string;
  name: string;
  due: string;
  dueComplete: boolean;
  pos: number;
  url: string;
  labels: TrelloLabel[];
  members: string[];
  hasDesc: boolean;
  comments: number;
  checkItems: number;
  checkDone: number;
  attachments: number;
  cover: string;
}

export interface TrelloList {
  id: string;
  name: string;
  cards: TrelloBoardCard[];
}

export interface TrelloBoardView {
  id: string;
  name: string;
  url: string;
  bgColor: string;
  bgImage: string;
  lists: TrelloList[];
}

export interface SpotifyApiStatus {
  clientIdSet: boolean;
  connected: boolean;
  redirectUri: string;
}

export interface SpotifyItem {
  kind: "track" | "album" | "playlist" | "artist";
  uri: string;
  id: string;
  name: string;
  subtitle: string;
  image: string;
  durationMs: number;
}

export interface SpotifyDevice {
  id: string;
  name: string;
  kind: string;
  active: boolean;
  volume: number | null;
}

export interface SpotifyPlayer {
  playing: boolean;
  title: string;
  artist: string;
  album: string;
  image: string;
  uri: string;
  contextUri: string;
  progressMs: number;
  durationMs: number;
  shuffle: boolean;
  repeat: "off" | "context" | "track";
  volume: number | null;
  device: string;
}

export interface NowPlaying {
  title: string;
  artist: string;
  album: string;
  playing: boolean;
  coverUrl: string;
}

export interface PcStats {
  cpuPercent: number;
  memUsedGb: number;
  memTotalGb: number;
  memPercent: number;
  diskFreeGb: number;
  diskTotalGb: number;
  diskPercent: number;
}

export interface MemoryNode {
  id: string;
  label: string;
  category: string;
  notes?: string;
  createdAt: number;
}

export interface MemoryEdge {
  from: string;
  to: string;
  label: string;
}

export interface TaskItem {
  id: string;
  title: string;
  done: boolean;
  project?: string;
  createdAt: number;
}

export interface ReminderItem {
  id: string;
  title: string;
  time: string;
  done: boolean;
}

export interface HabitItem {
  id: string;
  name: string;
  streak: number;
  doneToday: boolean;
}

export interface RoutineItem {
  id: string;
  name: string;
  description: string;
  targets: string[];
  /** "" manual, "app:valorant", "time:18:00". */
  trigger?: string;
}

export interface ContactNickname {
  nick: string;
  contact: string;
}

export interface JarvisData {
  userName: string;
  assistantName?: string;
  accentColor: string;
  mochiColor?: string;
  mochiOutfit?: string;
  /** "solid" | "gradient" | "metallic" | "neon". */
  mochiFinish?: string;
  /** Character: "mochi" | "cat" | "fox" | "robot" | "ghost" | "slime" | "owl" (species.ts). */
  mochiSpecies?: string;
  /** Drawn as 8-bit pixel art. */
  mochiPixel?: boolean;
  level?: number;
  xp?: number;
  memories: MemoryNode[];
  edges?: MemoryEdge[];
  tasks: TaskItem[];
  reminders: ReminderItem[];
  habits: HabitItem[];
  routines: RoutineItem[];
  contactNicknames?: ContactNickname[];
  /** WhatsApp contacts whose new messages Jarvis announces. */
  whatsappWatch?: string[];
}

export interface AgentOption {
  id: string;
  label: string;
  description: string;
}

export interface PendingAction {
  id: string;
  kind: string;
  command: string;
  description: string;
  riskLevel: string;
}

export interface ActionExecutionResult {
  id: string;
  executed: boolean;
  success: boolean;
  output: string;
}

export type AiProviderId = "claude" | "gemini" | "openai" | "groq";
export type { AiUsage, AiLimit } from "../jarvis/ai_usage_util";
import type { AiUsage } from "../jarvis/ai_usage_util";

/** One window of a plan (5 h, week…) and how much of it is left. */
export interface PlanWindow {
  name: string;
  /** 0–100. */
  left: number;
  resetsAt: string | null;
}

/** A CLI signed in to a plan (Antigravity, Claude Code) and its windows. */
export interface CliPlanStatus {
  installed: boolean;
  loggedIn: boolean;
  email: string;
  plan: string;
  windows: PlanWindow[];
  error: string | null;
}

/** Claude Code (the CLI) installed and signed in to a Claude plan. */
export interface ClaudeCliStatus {
  installed: boolean;
  loggedIn: boolean;
  email: string;
  plan: string;
}

export interface AiAccount {
  id: string;
  provider: AiProviderId;
  label: string;
  authMethod: "oauth" | "token" | "api_key";
  email?: string | null;
  active: boolean;
  createdAt: number;
  expiresAt?: number | null;
}

export interface JarvisBrainStatus {
  groqConfigured: boolean;
  geminiConfigured: boolean;
  openaiConfigured?: boolean;
  claudeConfigured?: boolean;
  ollamaUrl: string;
  brainMode: string;
  claudeCliInstalled: boolean;
  claudeCliLoggedIn: boolean;
  geminiCliInstalled: boolean;
  geminiCliLoggedIn: boolean;
  claudeOauthConfigured: boolean;
  geminiOauthConfigured: boolean;
  availableProviders: string[];
  availableAgents: AgentOption[];
  accounts?: AiAccount[];
}

export interface JarvisReply {
  text: string;
  providerUsed: string;
  actions: string[];
  pendingActions: PendingAction[];
}

export type SpotifyAction = "playPause" | "next" | "previous" | "seek" | "shuffle" | "repeat" | "volume";

export type ShortcutStatus =
  | "active" | "off" | "inUse" | "duplicate" | "invalid"
  | "typesCharacter" | "unsupported" | "notPorted"
  /** Wayland: handed to the desktop's portal, no answer yet / left out by it. */
  | "pending" | "refused";

export interface ShortcutsReport {
  /** `trigger`: on Wayland, the keys the desktop says run it, in its words. */
  actions: { id: string; status: ShortcutStatus; typed?: string; trigger?: string }[];
  /** "wayland" or "no-display" when no key grab can be made. */
  blocked: string | null;
  /** `<executable> --shortcut`: append an action id for a desktop shortcut. */
  command: string;
  /** Wayland: the shortcuts went to the desktop's GlobalShortcuts portal. */
  portal?: "pending" | "active" | null;
}

/** How the desktop Mochi's window works here (platform::DesktopMode). */
export type DesktopMode = "poll" | "window" | "layer" | "off";

export interface DesktopInfo {
  mode: DesktopMode;
  /** He was on the desktop when the app last quit. */
  onDesktop: boolean;
}

/** An event for one window only (island ⇄ desktop Mochi). Never throws. */
export async function emitToWindow(label: string, event: string, payload?: unknown) {
  if (!IS_TAURI) return;
  try {
    await emitTo(label, event, payload);
  } catch (err) {
    console.error(`[openjarvis] emit ${event} failed`, err);
  }
}

export interface IntegrationUpdate {
  id: string;
  data: Record<string, unknown>;
  error: string | null;
  event: { success: boolean; label: string; detail: string | null } | null;
}

export type ChatContext =
  | { kind: "file"; name: string; path: string }
  | { kind: "window"; appName: string; title: string; url?: string };

export interface ModelInfo {
  id: string;
  label: string;
}

export interface LocalServer {
  /** The address as it is stored. */
  url: string;
  models: string[];
  /** The address is this machine. */
  loopback: boolean;
}

export interface DroppedFile {
  name: string;
  path: string;
  size: number;
}

export interface HookStatus {
  installed: boolean;
  /** OpenJarvis's status line relay (plan usage) is the status line in settings.json. */
  planRelayInstalled: boolean;
  settingsPath: string;
  hookPath: string;
  hookReady: boolean;
}

/** One agent other than Claude Code, as agents.rs reports it. */
export interface AgentHookStatus {
  /** The `--agent` name; its pill is `agent_<id>`. */
  id: string;
  name: string;
  installed: boolean;
  /** The file (or files, one per line) OpenJarvis writes. */
  path: string;
  hookReady: boolean;
  /** The island can allow or deny this agent's permission requests. */
  approvals: boolean;
  /** What to do once it is written. */
  note: string;
}

export interface AgentHookPlan {
  diff: string;
  /** Where each existing file is copied first, one per line; "" when none. */
  backup: string;
  path: string;
  fingerprint: string;
}

export interface HookPreview {
  diff: string;
  backup: string;
  settingsPath: string;
  /** Hand back to hooksApply so only the reviewed diff is ever written. */
  fingerprint: string;
}

/** Same as `call`, but surfaces the error so the UI can show what went wrong. */
async function callOrThrow<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (!IS_TAURI) throw new Error("not running inside OpenJarvis");
  return invoke<T>(cmd, args);
}

export type BridgeEvent =
  | { name: "cursor"; payload: { x: number; y: number } }
  | { name: "tray"; payload: string }
  | { name: "hook"; payload: Record<string, unknown> }
  | { name: "screen-changed"; payload: null };

export interface DragDropPayload {
  type: "enter" | "over" | "drop" | "leave";
  paths?: string[];
}

interface WebView2Bridge {
  postMessageWithAdditionalObjects(message: unknown, objects: ArrayLike<unknown>): void;
}

/**
 * Files dragged onto the island. Only reaches us when the window takes the mouse.
 *
 * On Windows WebView2 takes the drop itself, as in Edge — Tauri's drop handling
 * never sees drags from the classic Explorer folder view (see
 * src-tauri/src/webview_drop.rs). Enter/over/leave come straight from the page;
 * the drop hands the File objects to Rust, which answers with their real paths
 * as a `file-drag` event. Elsewhere (Linux) Tauri's own drag events still do it.
 */
export async function onDragDrop(handler: (e: DragDropPayload) => void) {
  if (!IS_TAURI) return () => {};
  const webview = (window as unknown as { chrome?: { webview?: WebView2Bridge } }).chrome?.webview;
  if (!webview) {
    return getCurrentWebview().onDragDropEvent((event) => {
      handler(event.payload as DragDropPayload);
    });
  }
  const hasFiles = (e: DragEvent) => e.dataTransfer?.types.includes("Files") ?? false;
  // dragenter/dragleave fire for every element crossed; only the outermost pair counts.
  let depth = 0;

  const onEnter = (e: DragEvent) => {
    if (!hasFiles(e)) return;
    e.preventDefault();
    if (depth++ === 0) handler({ type: "enter" });
  };
  const onOver = (e: DragEvent) => {
    if (!hasFiles(e)) return;
    // Without this WebView2 refuses the drop — or navigates to the file.
    e.preventDefault();
    if (e.dataTransfer) e.dataTransfer.dropEffect = "copy";
    handler({ type: "over" });
  };
  const onLeave = (e: DragEvent) => {
    if (!hasFiles(e) || depth === 0) return;
    if (--depth === 0) handler({ type: "leave" });
  };
  const onDrop = (e: DragEvent) => {
    e.preventDefault();
    depth = 0;
    const files = e.dataTransfer?.files;
    if (!files || files.length === 0) {
      handler({ type: "drop", paths: [] });
      return;
    }
    webview.postMessageWithAdditionalObjects("openjarvis-file-drop", files);
  };

  window.addEventListener("dragenter", onEnter);
  window.addEventListener("dragover", onOver);
  window.addEventListener("dragleave", onLeave);
  window.addEventListener("drop", onDrop);
  const unlisten = await listen<DragDropPayload>("file-drag", (e) => handler(e.payload));
  return () => {
    window.removeEventListener("dragenter", onEnter);
    window.removeEventListener("dragover", onOver);
    window.removeEventListener("dragleave", onLeave);
    window.removeEventListener("drop", onDrop);
    unlisten();
  };
}

export async function onEvent<T>(name: string, handler: (payload: T) => void) {
  if (!IS_TAURI) return () => {};
  return listen<T>(name, (e) => handler(e.payload));
}
