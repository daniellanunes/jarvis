// OpenJarvis for Windows — app wiring and the commands the island calls.

mod agent_hooks;
mod ai_usage;
mod app_update;
mod alerts;
mod appearance;
mod agents;
mod audio;
mod chat;
mod claude;
mod codex_plan;
mod config_file;
mod desktop;
pub mod desk_start;
pub mod desk_theme;
mod dnd;
mod edge_tts;
mod file_search;
mod files;
mod gmail;
mod google_calendar;
mod hooks;
mod i18n;
mod identity;
mod integrations;
mod island;
mod jarvis_accounts;
mod cli_accounts;
mod jarvis_brain;
mod jarvis_browser;
mod jarvis_config;
mod jarvis_fastpath;
mod jarvis_pc;
mod jarvis_store;
mod jarvis_tools;
mod local_chat;
mod log;
mod home_assistant;
mod meetings;
mod microsoft;
// Admin rights asked once (main.rs uses it before the app starts).
pub mod elevation;
mod media_sessions;
mod migrate;
mod net;
mod notes;
mod obs;
mod openai_compat;
mod pc_control;
mod pc_guard;
mod pc_monitor;
mod win_events;
mod pipe;
mod platform;
#[cfg(target_os = "macos")]
mod macos_sys;
#[cfg(target_os = "linux")]
mod portal;
mod recap;
mod routines;
mod secrets;
mod selection;
mod session_window;
mod settings;
mod shortcuts;
mod sounds;
mod spotify;
mod spotify_api;
mod tray;
mod trello;
mod tuya;
mod notion;
mod stt_learn;
mod wakeword;
mod whatsapp;
mod weather;
#[cfg(windows)]
mod webview_drop;

use std::process::Command;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_autostart::{ManagerExt, MacosLauncher};

use chat::{Chat, ChatContext, ChatReply, ModelInfo};
use files::DroppedFile;
use hooks::{HookPreview, HookStatus};
use island::{PollGate, ScreenInfo};
use pipe::Pending;
use settings::Settings;

pub struct Shared {
    pub settings: Mutex<Settings>,
    pub gate: Arc<PollGate>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BootInfo {
    settings: Settings,
    screen: ScreenInfo,
    version: String,
    hook_path: String,
    /// False where the OS has no global cursor (Wayland): the page then reports
    /// the cursor from its own mouse events.
    cursor_poll: bool,
}

#[tauri::command]
fn boot(app: AppHandle, shared: State<Shared>) -> BootInfo {
    let mut settings = shared.settings.lock().unwrap().clone();
    // The real state of ~/.claude/settings.json wins over whatever we stored.
    let hooks_status = hooks::status();
    settings.hooks_installed = hooks_status.installed;
    settings.plan_relay_installed = hooks_status.plan_relay_installed;
    let screen = island::screen_info(&app, &settings.screen);
    BootInfo {
        settings,
        screen,
        version: env!("CARGO_PKG_VERSION").to_string(),
        hook_path: settings::hook_exe_path().to_string_lossy().to_string(),
        cursor_poll: platform::CURSOR_POLL,
    }
}

#[tauri::command]
fn save_settings(app: AppHandle, shared: State<Shared>, settings: Settings) {
    let (screen_changed, autostart_changed, shortcuts_changed) = {
        let mut current = shared.settings.lock().unwrap();
        let screen_changed = current.screen != settings.screen || current.jarvis_notch_edge != settings.jarvis_notch_edge;
        let autostart_changed = current.autostart != settings.autostart;
        let shortcuts_changed = current.shortcuts != settings.shortcuts;
        // Where Mochi sits on the desktop is desktop.rs's to say, not a webview's.
        let mut settings = settings.clone();
        settings.desktop_mochi = current.desktop_mochi.clone();
        *current = settings;
        (screen_changed, autostart_changed, shortcuts_changed)
    };
    let settings = shared.settings.lock().unwrap().clone();
    jarvis_config::apply_settings(&settings);
    pc_monitor::configure(settings.jarvis_notch_pc, settings.jarvis_notch_fps, settings.jarvis_notch_net);
    pc_monitor::set_game_other_screen(settings.jarvis_game_other_screen);
    pc_monitor::set_suspend(settings.jarvis_suspend);
    desk_theme::configure(&settings.jarvis_desk_theme, settings.jarvis_desk_widgets, settings.jarvis_desk_icons, settings.jarvis_desk_start);
    if let Err(err) = settings::save(&settings) {
        log::line(format!("could not save settings: {err}"));
    }
    if autostart_changed {
        let manager = app.autolaunch();
        let result = if settings.autostart { manager.enable() } else { manager.disable() };
        if let Err(err) = result {
            eprintln!("[openjarvis] autostart: {err}");
        }
    }
    if screen_changed {
        let collapsed = shared.gate.collapsed.load(Ordering::Relaxed);
        island::apply_geometry(&app, &settings.screen, collapsed);
    }
    spotify::sync(&app, &settings.active_integrations);
    if shortcuts_changed {
        shortcuts::apply(&app, &settings.shortcuts);
    }
    if i18n::set_picked(&settings.language) {
        language_changed(&app);
    }
    // Keep the other window in step (island ⇄ settings window).
    let _ = app.emit("settings-changed", settings);
}

/// The island reports the system's languages at launch, for "System" in
/// Settings → Language (WebView2 and WebKitGTK know them best).
#[tauri::command]
fn set_system_languages(app: AppHandle, languages: Vec<String>) {
    if i18n::set_system(languages) {
        language_changed(&app);
    }
}

/// What Rust labels itself follows the new language: the tray menu and the
/// settings window's title. The webviews switch on their own.
fn language_changed(app: &AppHandle) {
    tray::retitle(app);
    if let Some(window) = app.get_webview_window("settings") {
        let _ = window.set_title(&i18n::t("Settings — OpenJarvis"));
    }
}

/// Hidden island → shrink the window to the invisible wake strip and park the
/// cursor poll; anything else → full panel and 60 Hz polling.
#[tauri::command]
fn set_collapsed(app: AppHandle, shared: State<Shared>, collapsed: bool) {
    let pref = shared.settings.lock().unwrap().screen.clone();
    shared.gate.collapsed.store(collapsed, Ordering::Relaxed);
    // Park the poll before shrinking, so no tick can turn click-through back
    // on for the strip (the poll also never does while `collapsed` is set).
    if collapsed {
        shared.gate.set_active(false);
    }
    island::apply_geometry(&app, &pref, collapsed);
    // The wake strip must always take the mouse, and a resize invalidates the flag.
    island::refresh_click_through(&app, &shared.gate);
    if !collapsed {
        shared.gate.set_active(true);
    }
    platform::set_pointer_watch(!collapsed);
}

/// The front end pushes the island shape; Rust decides click-through from it.
#[tauri::command]
fn set_island_rect(app: AppHandle, shared: State<Shared>, x: f64, y: f64, width: f64, height: f64) {
    shared.gate.set_rect(island::IslandRect { x, y, w: width, h: height });
    // Without the cursor poll the input region is the click-through: it follows the island.
    if !platform::CURSOR_POLL {
        island::refresh_click_through(&app, &shared.gate);
    }
}

#[tauri::command]
fn focus_window(app: AppHandle, focused: bool) {
    let Some(win) = island::window(&app) else { return };
    platform::set_activating(&win, focused);
    if focused {
        let _ = win.set_focus();
    }
}

#[tauri::command]
fn reposition(app: AppHandle, shared: State<Shared>) {
    let pref = shared.settings.lock().unwrap().screen.clone();
    let collapsed = shared.gate.collapsed.load(Ordering::Relaxed);
    island::apply_geometry(&app, &pref, collapsed);
}

/// The displays the island can be pinned to, for Settings.
#[tauri::command]
fn list_monitors(app: AppHandle) -> Vec<island::MonitorChoice> {
    island::monitor_choices(&app)
}

#[tauri::command]
fn open_url(url: String) {
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return;
    }
    platform::open_url(&url);
}

/// A project folder in the code editor (Antigravity, else VS Code). Returns the
/// editor's name, for the button.
#[tauri::command]
fn open_project(path: String) -> Result<String, String> {
    jarvis_pc::open_in_editor(&path)
}

/// The editor projects open in ("Antigravity IDE", "VS Code"…), for the button label.
#[tauri::command]
fn code_editor_name() -> String {
    jarvis_pc::code_editor().map(|(_, n)| n).unwrap_or_else(|| "editor".into())
}

/// The code editors installed on this PC, for the choice in Ajustes.
#[tauri::command]
fn list_code_editors() -> Vec<jarvis_pc::EditorInfo> {
    jarvis_pc::installed_editors()
}

/// "Open terminal" opens the working folder in VS Code when `code` is on PATH,
/// and falls back to the file manager otherwise.
#[tauri::command]
fn open_in_vscode(path: Option<String>) -> bool {
    // No shell anywhere near this. The path is a project folder chosen by
    // whoever is using Claude Code, and a shell would happily read `&`, `^`, `%`
    // or `$` in a folder name as syntax. Finding the launcher ourselves and
    // handing the path over as a separate argument keeps it a path.
    let path = path.filter(|p| !p.is_empty());
    // It arrives in a hook payload: only an existing folder, given by its full
    // path, goes any further. `code` would read `--something` as an option, and
    // xdg-open would launch a file with whatever handles its type.
    if let Some(p) = path.as_deref() {
        let p = std::path::Path::new(p);
        if !(p.is_absolute() && p.is_dir()) {
            return false;
        }
    }
    if let Some(code) = platform::find_on_path("code") {
        let mut cmd = Command::new(code);
        if let Some(p) = path.as_deref() {
            cmd.arg(p);
        }
        if platform::no_console(&mut cmd).spawn().is_ok() {
            return true;
        }
    }
    if let Some(p) = path.as_deref() {
        platform::reveal_folder(p);
    }
    false
}

/// "Open terminal": brings forward the terminal or editor window the session
/// runs in, when it was found (see session_window.rs); otherwise opens the
/// folder in VS Code, as before.
#[tauri::command]
fn open_session(session_id: Option<String>, path: Option<String>) -> bool {
    let Some(owners) = session_id.as_deref().and_then(session_window::lookup) else {
        return open_in_vscode(path);
    };
    let folder = path.as_deref().map(session_window::folder_name).unwrap_or_default().to_string();
    #[cfg(windows)]
    {
        if platform::focus_session_window(&owners, &folder) {
            return true;
        }
        open_in_vscode(path)
    }
    // Linux asks the display server, KWin or the terminal, which can take a
    // moment: never on the UI thread a sync command runs on. VS Code still
    // opens when none of them could bring the window forward.
    #[cfg(unix)]
    {
        std::thread::spawn(move || {
            if !platform::focus_session_window(&owners, &folder) {
                open_in_vscode(path);
            }
        });
        true
    }
}

/// The Claude Desktop pill's target: the Claude app (Windows only — it has no
/// Linux build).
#[tauri::command]
fn open_claude_desktop() -> bool {
    platform::open_claude_desktop()
}

/// The file behind a live diff, if it may be handed to the editor: an existing
/// regular file given by its full path. Anything else — a relative path, a
/// folder, a path `code` could read as an option — goes no further.
fn diff_file(path: &str) -> Option<&std::path::Path> {
    let p = std::path::Path::new(path);
    (p.is_absolute() && p.is_file()).then_some(p)
}

/// The diff card's ↗: opens the edited file in VS Code when `code` is on PATH,
/// otherwise shows its folder. The file itself is never opened by its type —
/// xdg-open or Explorer would run a script that Claude just wrote.
#[tauri::command]
fn open_file_in_vscode(path: String) -> bool {
    let Some(file) = diff_file(&path) else { return false };
    if let Some(code) = platform::find_on_path("code") {
        let mut cmd = Command::new(code);
        cmd.arg(file);
        if platform::no_console(&mut cmd).spawn().is_ok() {
            return true;
        }
    }
    if let Some(folder) = file.parent().filter(|d| d.is_dir()) {
        platform::reveal_folder(&folder.to_string_lossy());
    }
    false
}

#[tauri::command]
fn quit_app(app: AppHandle) {
    app.exit(0);
}

/// Tray → Pause. Paused means paused: the pollers stop talking to the network,
/// not just the island stopping showing things.
#[tauri::command]
fn set_paused(paused: bool) {
    integrations::set_paused(paused);
}

// ── Claude Code hooks ─────────────────────────────────────────────────────────

#[tauri::command]
fn hooks_status() -> HookStatus {
    hooks::status()
}

/// Pill ID → whether that agent's hooks reach OpenJarvis. Read-only.
#[tauri::command]
fn agent_hooks_status() -> std::collections::HashMap<String, bool> {
    agent_hooks::status()
}

/// Returns the diff the user has to look at before anything is written.
#[tauri::command]
fn hooks_preview(install: bool) -> Result<HookPreview, String> {
    hooks::preview(install)
}

/// Only ever called from an explicit click in the settings window.
#[tauri::command]
fn hooks_apply(
    app: AppHandle,
    shared: State<Shared>,
    install: bool,
    fingerprint: String,
) -> Result<String, String> {
    if install && !settings::hook_exe_path().exists() {
        return Err("openjarvis-hook não encontrado no disco; instalação automática ignorada.".into());
    }
    // The fingerprint comes from the preview the user actually looked at, so a
    // settings.json that changed in between is refused rather than overwritten.
    let backup = hooks::write(install, &fingerprint)?;
    let updated = {
        let mut current = shared.settings.lock().unwrap();
        current.hooks_installed = install;
        if let Err(err) = settings::save(&current) {
            log::line(format!("could not save settings: {err}"));
        }
        current.clone()
    };
    let _ = app.emit("settings-changed", updated);
    Ok(backup)
}

// ── Other agents' hooks and plugins ──────────────────────────────────────────

#[tauri::command]
fn agent_hooks_list() -> Vec<agents::AgentStatus> {
    agents::list()
}

/// The diff the user has to look at before anything is written.
#[tauri::command]
fn agent_hooks_preview(agent: String, install: bool) -> Result<config_file::Plan, String> {
    agents::preview(&agent, install)
}

/// Only ever called from an explicit click in the settings window, with the
/// fingerprint of the preview the user looked at.
#[tauri::command]
fn agent_hooks_apply(agent: String, install: bool, fingerprint: String) -> Result<String, String> {
    if install && !settings::hook_exe_path().exists() {
        return Err("openjarvis-hook não encontrado no disco; instalação automática ignorada.".into());
    }
    let backups = agents::apply(&agent, install, &fingerprint)?;
    let done = if install { "installed" } else { "removed" };
    log::line(format!("agent hooks {done} for {agent}"));
    Ok(backups)
}

// ── Plan usage ────────────────────────────────────────────────────────────────

/// The diff of putting the plan usage relay into (or taking it out of) the
/// status line, before anything is written.
#[tauri::command]
fn status_line_preview(install: bool) -> Result<HookPreview, String> {
    hooks::status_line_preview(install)
}

/// Only ever called from an explicit click in the settings window.
#[tauri::command]
fn status_line_apply(
    app: AppHandle,
    shared: State<Shared>,
    install: bool,
    fingerprint: String,
) -> Result<String, String> {
    let backup = hooks::status_line_write(install, &fingerprint)?;
    let updated = {
        let mut current = shared.settings.lock().unwrap();
        current.plan_relay_installed = install;
        // As on the Mac: taking the relay out turns the pill off with it.
        if !install {
            current.show_plan_in_notch = false;
        }
        if let Err(err) = settings::save(&current) {
            log::line(format!("could not save settings: {err}"));
        }
        current.clone()
    };
    let _ = app.emit("settings-changed", updated);
    Ok(backup)
}

/// Codex plan usage, asked of the Codex CLI (`codex app-server`) when its pill
/// shows. Off the main thread: it can take a few seconds.
#[tauri::command]
async fn codex_plan_usage() -> Option<serde_json::Value> {
    tauri::async_runtime::spawn_blocking(codex_plan::read).await.ok().flatten()
}

#[tauri::command]
fn approval_decision(app: AppHandle, request_id: String, decision: String) {
    recap::record_decision(&app, &request_id, &decision);
    pipe::answer(&app, &request_id, &decision);
}

/// An option picked on the island for a question Claude Code asked.
#[tauri::command]
fn approval_answer(
    app: AppHandle,
    request_id: String,
    answers: std::collections::HashMap<String, serde_json::Value>,
) {
    // An answered question is not an Allow / Deny: nothing for the recap.
    recap::forget_request(&app, &request_id);
    pipe::answer_question(&app, &request_id, &answers);
}

/// The island has the card on screen, so the long wait for a human may begin.
/// Until this arrives the relay only waits a few hundred milliseconds, which is
/// what stops a paused or unresponsive island from freezing Claude Code.
#[tauri::command]
fn approval_ack(app: AppHandle, request_id: String) {
    pipe::acknowledge(&app, &request_id);
}

/// Nobody can act on this request — the island is paused, or another card is
/// already up. Claude Code falls back to asking in the terminal immediately.
#[tauri::command]
fn approval_decline(app: AppHandle, request_id: String) {
    recap::forget_request(&app, &request_id);
    pipe::decline(&app, &request_id);
}

// ── Chat, files and secrets ───────────────────────────────────────────────────

/// One chat turn with the provider picked in the chat view. API keys and any
/// file bytes stay on the Rust side.
#[tauri::command]
async fn chat_send(
    app: AppHandle,
    shared: State<'_, Shared>,
    chat: State<'_, Chat>,
    query: String,
    context: Option<ChatContext>,
) -> Result<ChatReply, String> {
    let settings = shared.settings.lock().unwrap().clone();
    chat::send(&app, &chat, &settings, query, context).await
}

/// The models a provider offers, for the picker in the chat view. Only asked
/// once the user picked that provider, and only with its key or address.
#[tauri::command]
async fn chat_models(shared: State<'_, Shared>, provider: String) -> Result<Vec<ModelInfo>, String> {
    let settings = shared.settings.lock().unwrap().clone();
    chat::models(&settings, &provider).await
}

/// Settings → Local models → Connect: does the server answer, and with which models?
#[tauri::command]
async fn local_connect(provider: String, url: String) -> Result<local_chat::Connected, String> {
    local_chat::connect(&provider, &url).await
}

/// Stores the custom server's key for the address typed next to it; it is only
/// ever sent to that address.
#[tauri::command]
fn local_set_key(url: String, key: String) -> Result<(), String> {
    local_chat::set_custom_key(&url, &key)
}

#[tauri::command]
fn chat_reset(chat: State<Chat>) {
    chat.reset();
}

/// A line from the island in the log (voice diagnostics), capped in length.
#[tauri::command]
fn jarvis_log(line: String) {
    let clean: String = line.chars().filter(|c| !c.is_control()).take(400).collect();
    log::line(clean);
}

/// Ajustes → Privacidade → "Apagar log agora".
#[tauri::command]
fn jarvis_log_clear() -> Result<(), String> {
    let path = settings::local_dir().join("openjarvis.log");
    if path.exists() {
        std::fs::remove_file(path).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Copies a dropped file into the inbox and reports its name back.
#[tauri::command]
fn ingest_file(path: String) -> Result<DroppedFile, String> {
    files::ingest(&path)
}

/// The island may only ask whether a key exists — never read it.
#[tauri::command]
fn secret_present(key: String) -> bool {
    secrets::present(&key)
}

#[tauri::command]
fn secret_set(key: String, value: String) -> Result<(), String> {
    // Bound to its server's address: only local_set_key may store it.
    if key == local_chat::CUSTOM_KEY {
        return Err("use local_set_key".into());
    }
    secrets::set(&key, &value)
}

#[tauri::command]
fn secret_clear(key: String) -> Result<(), String> {
    secrets::clear(&key)
}

/// Opens the configured n8n instance — the URL lives in the Credential Manager.
#[tauri::command]
fn open_n8n() {
    if let Some(url) = secrets::get("n8n-url") {
        open_url(url);
    }
}

/// Refresh buttons in the integration cards.
#[tauri::command]
async fn refresh_integration(app: AppHandle, id: String) {
    integrations::poll_once(app, &id).await;
}

/// Lets the island write to the same log as the Rust side.
#[tauri::command]
fn log_line(message: String) {
    log::line(format!("ui  {message}"));
}

// ── Global shortcuts ──────────────────────────────────────────────────────────

/// How each global shortcut went: registered, taken by another app, and so on.
#[tauri::command]
fn shortcuts_status(app: AppHandle) -> shortcuts::Report {
    shortcuts::status(&app)
}

/// Settings is recording a new combination: let go of ours meanwhile, so the
/// keys reach the recorder instead of running an action. `false` takes them back.
#[tauri::command]
fn shortcuts_suspend(app: AppHandle, shared: State<Shared>, suspended: bool) {
    if suspended {
        shortcuts::suspend(&app);
    } else {
        let stored = shared.settings.lock().unwrap().shortcuts.clone();
        shortcuts::apply(&app, &stored);
    }
}

// ── Settings window ───────────────────────────────────────────────────────────

/// WebView2 allows exactly one browser environment per app, and its options are
/// fixed by whichever webview is created first. Every window must therefore ask
/// for the *same* arguments as the island (see `additionalBrowserArgs` in
/// tauri.conf.json) — a mismatch makes the second window come up blank, with no
/// error anywhere.
/// The WebView2 switches of every window that shares the app's data folder.
/// They must be exactly the island's (`additionalBrowserArgs` in
/// tauri.conf.json): WebView2 refuses a second window with other switches on
/// the same folder (HRESULT 0x8007139F) — Ajustes, the dashboard and the
/// desktop Mochi failed to open. WhatsApp has its own folder.
// CalculateNativeWinOcclusion / --disable-backgrounding-occluded-windows:
// the notch is a small always-on-top window; when WebView2 wrongly believed
// it covered, it stopped drawing (the mascot froze, clicks went through).
pub(crate) const BROWSER_ARGS: &str = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection,CalculateNativeWinOcclusion --autoplay-policy=no-user-gesture-required --use-fake-ui-for-media-stream --disable-background-timer-throttling --disable-renderer-backgrounding --disable-backgrounding-occluded-windows";

#[cfg(test)]
mod browser_args_tests {
    #[test]
    fn every_window_opens_webview2_with_the_islands_switches() {
        let conf: serde_json::Value = serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        let island = conf["app"]["windows"][0]["additionalBrowserArgs"].as_str().unwrap();
        assert_eq!(island, super::BROWSER_ARGS);
    }
}

/// In a dev build the pages are served by Vite, so the second window needs the
/// absolute dev URL; a bundled build resolves it inside the app bundle.
fn settings_page_url(app: &AppHandle) -> WebviewUrl {
    #[cfg(dev)]
    if let Some(mut base) = app.config().build.dev_url.clone() {
        base.set_path("/settings.html");
        return WebviewUrl::External(base);
    }
    let _ = app;
    WebviewUrl::App("settings.html".into())
}

/// The settings window is created hidden at launch and only ever shown and
/// hidden afterwards. A WebView2 window created later — on the main thread or
/// not — silently comes up blank in this app, so the window that works is the
/// one that exists before the island's webview does.
fn create_settings_window(app: &AppHandle) {
    let url = settings_page_url(app);
    match WebviewWindowBuilder::new(app, "settings", url)
        .additional_browser_args(BROWSER_ARGS)
        .title(i18n::t("Settings — OpenJarvis"))
        .inner_size(560.0, 680.0)
        .min_inner_size(460.0, 480.0)
        .resizable(true)
        .visible(false)
        .center()
        .build()
    {
        Ok(win) => {
            // Closing it must only hide it, or it could never be reopened.
            let hidden = win.clone();
            win.on_window_event(move |event| {
                if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                    api.prevent_close();
                    let _ = hidden.hide();
                }
            });
        }
        Err(err) => log::line(format!("settings window failed: {err}")),
    }
}

pub fn show_settings_window(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("dashboard") {
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_focus();
        let _ = app.emit_to("dashboard", "dashboard-open-tab", "settings".to_string());
        return;
    }
    let Some(win) = app.get_webview_window("settings") else {
        log::line("settings window missing");
        return;
    };
    let _ = win.unminimize();
    let _ = win.show();
    let _ = win.set_focus();
}

#[tauri::command]
fn open_settings_window(app: AppHandle) {
    show_settings_window(&app);
}

fn dashboard_page_url(app: &AppHandle) -> WebviewUrl {
    if cfg!(debug_assertions) {
        if let Some(url) = app.config().build.dev_url.as_ref() {
            let mut joined = url.clone();
            joined.set_path("/dashboard.html");
            return WebviewUrl::External(joined);
        }
    }
    WebviewUrl::App("dashboard.html".into())
}

fn create_dashboard_window(app: &AppHandle) {
    let url = dashboard_page_url(app);
    match WebviewWindowBuilder::new(app, "dashboard", url)
        .additional_browser_args(BROWSER_ARGS)
        .title("Jarvis")
        .inner_size(980.0, 640.0)
        .min_inner_size(760.0, 520.0)
        .resizable(true)
        .visible(false)
        .center()
        .build()
    {
        Ok(win) => {
            let hidden = win.clone();
            win.on_window_event(move |event| {
                if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                    api.prevent_close();
                    let _ = hidden.hide();
                }
            });
        }
        Err(err) => log::line(format!("dashboard window failed: {err}")),
    }
}

#[tauri::command]
fn open_dashboard_window(app: AppHandle) {
    let Some(win) = app.get_webview_window("dashboard") else {
        log::line("dashboard window missing");
        return;
    };
    let _ = win.unminimize();
    let _ = win.show();
    let _ = win.set_focus();
}

pub fn run() {
    // Before anything reads or writes a data folder: carry the data over from
    // the app's former name.
    let migrated = migrate::data();
    for line in &migrated {
        log::line(format!("rename migration: {line}"));
    }
    platform::prepare_environment();
    let mut loaded = settings::load();
    // The recommended setup for games, once (new installs and updates).
    if settings::apply_perf_defaults(&mut loaded) {
        match settings::save(&loaded) {
            Ok(()) => log::line(format!("settings: recommended game setup applied (rev {})", settings::PERF_DEFAULTS_REV)),
            Err(err) => log::line(format!("settings: could not save the recommended game setup: {err}")),
        }
    }
    let loaded = loaded;
    i18n::set_picked(&loaded.language);
    jarvis_config::apply_settings(&loaded);
    let (loaded_pc, loaded_fps, loaded_net) = (loaded.jarvis_notch_pc, loaded.jarvis_notch_fps, loaded.jarvis_notch_net);
    pc_monitor::set_game_other_screen(loaded.jarvis_game_other_screen);
    pc_monitor::set_suspend(loaded.jarvis_suspend);
    desk_theme::configure(&loaded.jarvis_desk_theme, loaded.jarvis_desk_widgets, loaded.jarvis_desk_icons, loaded.jarvis_desk_start);
    let loaded_autostart = loaded.autostart;
    let gate = Arc::new(PollGate::new());

    let mut builder = tauri::Builder::default()
        // Without this Windows skips our keyboard hook (desk_start.rs) while one of
        // our own windows has the keyboard: the key would not close the menu.
        .device_event_filter(tauri::DeviceEventFilter::Always)
        .plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
            // `openjarvis --shortcut <action>`: what a desktop's own keyboard
            // settings run where we can't listen for keys ourselves (Wayland).
            match shortcuts::from_args(&argv) {
                Some(action) => shortcuts::dispatch(app, action),
                None => {
                    let _ = app.emit_to(island::WINDOW_LABEL, "tray", "open".to_string());
                }
            }
        }))
        .plugin(tauri_plugin_autostart::init(MacosLauncher::LaunchAgent, None))
        .plugin(tauri_plugin_updater::Builder::new().build());
    // Where no global shortcut can work, the plugin isn't even started.
    if platform::global_shortcuts_blocked().is_none() {
        builder = builder.plugin(shortcuts::plugin());
    }

    builder
        .manage(Shared {
            settings: Mutex::new(loaded.clone()),
            gate: gate.clone(),
        })
        .manage(Pending::default())
        .manage(Chat::default())
        .manage(shortcuts::Registry::default())
        .manage(recap::load())
        .invoke_handler({
            let handler: Box<dyn Fn(tauri::ipc::Invoke<tauri::Wry>) -> bool + Send + Sync> = Box::new(tauri::generate_handler![
            boot,
            save_settings,
            set_system_languages,
            set_collapsed,
            set_island_rect,
            focus_window,
            reposition,
            list_monitors,
            open_url,
            open_in_vscode,
            open_session,
            open_claude_desktop,
            open_file_in_vscode,
            quit_app,
            hooks_status,
            agent_hooks_status,
            hooks_preview,
            hooks_apply,
            agent_hooks_list,
            agent_hooks_preview,
            agent_hooks_apply,
            status_line_preview,
            status_line_apply,
            codex_plan_usage,
            approval_decision,
            approval_answer,
            approval_ack,
            approval_decline,
            log_line,
            chat_send,
            chat_models,
            local_connect,
            local_set_key,
            chat_reset,
            ingest_file,
            secret_present,
            secret_set,
            secret_clear,
            refresh_integration,
            open_n8n,
            open_settings_window,
            set_paused,
            shortcuts_status,
            shortcuts_suspend,
            recap::recap_history,
            recap::recap_prefs,
            recap::recap_set_enabled,
            recap::recap_set_hide_projects,
            recap::recap_mark_shown,
            recap::recap_clear,
            recap::recap_save_png,
            recap::recap_reveal_saved,
            desk_theme::desk_state,
            desk_theme::desk_alive,
            desk_theme::desk_bar_state,
            desk_theme::desk_bar_image,
            desk_theme::desk_icon_image,
            desk_start::desk_start_menu,
            desk_start::desk_start_photo,
            desk_start::desk_start_do,
            desktop::desktop_mochi_info,
            desktop::desktop_mochi_pick_up,
            desktop::desktop_mochi_carry,
            desktop::desktop_mochi_carry_end,
            desktop::desktop_mochi_drag_begin,
            desktop::desktop_mochi_drag_move,
            desktop::desktop_mochi_drag_end,
            desktop::desktop_mochi_fly_out,
            desktop::desktop_mochi_fly_home,
            desktop::desktop_mochi_set_asleep,
            sounds::custom_sounds,
            sounds::custom_sound,
            sounds::reveal_sounds_folder,
            sounds::reload_sounds,
            spotify::spotify_refresh,
            spotify::spotify_control,
            spotify::spotify_open,
            spotify::spotify_installed,
            spotify_api::spotify_api_status,
            spotify_api::spotify_login,
            spotify_api::spotify_logout,
            spotify_api::spotify_search,
            spotify_api::spotify_my_playlists,
            spotify_api::spotify_collection_tracks,
            spotify_api::spotify_devices,
            spotify_api::spotify_play_uri,
            spotify_api::spotify_player_state,
            spotify_api::spotify_api_control,
            spotify_api::spotify_recent,
            spotify_api::spotify_liked_count,
            spotify_api::spotify_play_list,
            google_calendar::calendar_status,
            google_calendar::calendar_login,
            google_calendar::calendar_logout,
            google_calendar::calendar_events,
            google_calendar::calendar_create,
            google_calendar::calendar_update,
            google_calendar::calendar_delete,
            trello::trello_status,
            trello::trello_authorize,
            trello::trello_connect,
            trello::trello_disconnect,
            trello::trello_boards,
            trello::trello_pending,
            trello::trello_board,
            trello::trello_lists,
            home_assistant::ha_status,
            home_assistant::ha_connect,
            home_assistant::ha_disconnect,
            home_assistant::ha_entities,
            home_assistant::ha_toggle,
            notion::notion_status,
            notion::notion_connect,
            notion::notion_disconnect,
            notion::notion_search,
            notion::notion_read,
            notion::notion_tasks,
            notion::notion_task_add,
            notion::notion_task_done,
            notion::notion_note,
            tuya::tuya_status,
            tuya::tuya_connect,
            tuya::tuya_disconnect,
            tuya::tuya_regions,
            microsoft::ms_status,
            microsoft::ms_login,
            microsoft::ms_logout,
            microsoft::ms_mail,
            microsoft::ms_mail_read,
            microsoft::ms_events,
            microsoft::ms_todo,
            microsoft::ms_todo_add,
            microsoft::ms_todo_done,
            microsoft::ms_drive,
            trello::trello_move,
            trello::trello_add_card,
            trello::trello_set_done,
            trello::trello_archive,
            whatsapp::whatsapp_take_read_plan,
            whatsapp::whatsapp_play_wait,
            meetings::meeting_start,
            meetings::meeting_stop,
            meetings::meeting_recording,
            meetings::meeting_list,
            meetings::meeting_retry,
            meetings::meeting_delete,
            meetings::meeting_open_note,
            meetings::meeting_save_tasks,
            weather::weather_now,
            jarvis_log,
            jarvis_log_clear,
            appearance::appearance_save_image,
            appearance::appearance_image,
            appearance::appearance_wallpaper,
            jarvis_brain::jarvis_local_ai,
            jarvis_brain::jarvis_ollama_test,
            jarvis_brain::jarvis_ollama_pull,
            app_update::update_check,
            app_update::update_install,
            wakeword::wakeword_status,
            stt_learn::stt_observe,
            stt_learn::stt_info,
            stt_learn::stt_forget,
            stt_learn::stt_refresh_vocab,
            wakeword::wakeword_record_sample,
            wakeword::wakeword_build,
            wakeword::wakeword_reset,
            wakeword::wakeword_listen_now,
            wakeword::wakeword_restart,
            gmail::gmail_list,
            gmail::gmail_read,
            audio::audio_state,
            audio::audio_set_output,
            audio::audio_set_mic_mute,
            audio::audio_set_mute,
            media_sessions::media_now,
            media_sessions::media_control,
            media_sessions::player_control,
            obs::obs_test,
            jarvis_browser::browser_login_open,
            selection::jarvis_selected_text,
            selection::jarvis_copy_text,
            pc_monitor::net_speed_test,
            file_search::files_search,
            file_search::files_open,
            file_search::files_warm,
            notes::notes_search,
            notes::notes_read,
            notes::notes_write,
            notes::notes_open,
            routines::jarvis_run_routine,
            jarvis_tools::jarvis_briefing,
            open_project,
            edge_tts::tts_voices,
            code_editor_name,
            list_code_editors,
            whatsapp::whatsapp_state,
            whatsapp::whatsapp_chats,
            whatsapp::whatsapp_play,
            whatsapp::whatsapp_image,
            whatsapp::whatsapp_save_image,
            whatsapp::whatsapp_voice,
            whatsapp::whatsapp_call,
            whatsapp::whatsapp_call_action,
            whatsapp::whatsapp_search,
            whatsapp::whatsapp_chats_cached,
            whatsapp::whatsapp_thread,
            whatsapp::whatsapp_send,
            jarvis_brain::jarvis_brain_status,
            jarvis_brain::jarvis_ask,
            jarvis_brain::jarvis_execute_confirmed_action,
            jarvis_brain::jarvis_list_pending_actions,
            jarvis_brain::jarvis_cli_login,
            jarvis_brain::jarvis_claude_cli_status,
            cli_accounts::jarvis_agy_status,
            cli_accounts::jarvis_claude_usage,
            ai_usage::jarvis_ai_usage,
            ai_usage::jarvis_ai_usage_check,
            jarvis_brain::jarvis_save_account_token,
            jarvis_brain::jarvis_send_to_openbot,
            jarvis_accounts::jarvis_list_accounts,
            jarvis_accounts::jarvis_login_account,
            jarvis_accounts::jarvis_switch_account,
            jarvis_accounts::jarvis_remove_account,
            jarvis_accounts::jarvis_add_account_manual,
            jarvis_brain::jarvis_transcribe,
            jarvis_brain::jarvis_tts,
            jarvis_pc::jarvis_open_target,
            jarvis_pc::jarvis_set_volume,
            jarvis_pc::jarvis_media_control,
            jarvis_pc::jarvis_capture_screen,
            jarvis_pc::jarvis_get_clipboard,
            jarvis_pc::jarvis_pc_stats,
            jarvis_pc::jarvis_now_playing,
            jarvis_store::jarvis_data_load,
            jarvis_store::jarvis_data_save,
            jarvis_store::jarvis_config_export,
            jarvis_store::jarvis_config_import,
            jarvis_store::jarvis_scan_projects,
            jarvis_store::jarvis_sync_obsidian,
            open_dashboard_window,
            ]);
            // A command that runs on the main thread (every non-async one) holds
            // up the whole UI while it runs: hover, the mascot's eyes, opening
            // windows. The slow ones are named in the log.
            move |invoke: tauri::ipc::Invoke<tauri::Wry>| {
                let name = invoke.message.command().to_string();
                let t = std::time::Instant::now();
                let handled = handler(invoke);
                let ms = t.elapsed().as_millis();
                if ms >= 100 {
                    log::line(format!("ui thread: command {name} took {ms} ms"));
                }
                handled
            }
        })
        .setup(move |app| {
            let handle = app.handle().clone();
            // macOS: an accessory app — no Dock icon, no menu bar of its own,
            // and clicking the island never pulls a window of ours forward.
            // The menu bar icon (tray) is how it is reached.
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);
            tray::build(&handle)?;
            // Before the island: see create_settings_window.
            create_settings_window(&handle);
            create_dashboard_window(&handle);
            // Same rule for Mochi's desktop window.
            desktop::setup(&handle);

            if let Some(win) = island::window(&handle) {
                // Where Tauri takes the drop itself (Linux), its paths are the
                // ones ingest_file may copy (files.rs).
                win.on_window_event(|event| {
                    if let tauri::WindowEvent::DragDrop(tauri::DragDropEvent::Drop { paths, .. }) = event {
                        files::allow_dropped(paths.iter().map(|p| p.to_string_lossy().to_string()));
                    }
                });
                platform::make_non_activating(&win);
                #[cfg(windows)]
                webview_drop::install(&handle);
                island::apply_geometry(&handle, &loaded.screen, false);
                let _ = win.show();
            }
            gate.collapsed.store(false, Ordering::Relaxed);
            // Nothing drawn yet, so nothing takes the mouse until the page
            // reports the island's shape.
            if !platform::CURSOR_POLL {
                island::refresh_click_through(&handle, &gate);
            }
            gate.set_active(true);
            island::spawn_cursor_poll(handle.clone(), gate.clone());
            island::spawn_screen_follow(handle.clone(), gate.clone());
            pc_monitor::spawn(handle.clone());
            desk_theme::spawn(handle.clone());
            // How late the main thread answers: a busy one is what makes the
            // notch slow to take the mouse and windows slow to open.
            {
                let probe = handle.clone();
                std::thread::spawn(move || loop {
                    std::thread::sleep(std::time::Duration::from_millis(500));
                    let asked = std::time::Instant::now();
                    let _ = probe.run_on_main_thread(move || {
                        let ms = asked.elapsed().as_millis();
                        if ms >= 250 {
                            log::line(format!("ui thread: answered {ms} ms late"));
                        }
                    });
                });
            }
            win_events::spawn(handle.clone());
            media_sessions::spawn(handle.clone());
            routines::spawn(handle.clone());
            alerts::spawn(handle.clone());
            trello::spawn(handle.clone());
            home_assistant::spawn(handle.clone());
            meetings::init(&handle);
            log::purge_old_content();
            dnd::spawn(handle.clone());
            wakeword::spawn(handle.clone());
            stt_learn::start();
            whatsapp::init(&handle);
            app_update::spawn(handle.clone());
            pc_monitor::configure(loaded_pc, loaded_fps, loaded_net);

            log::line(format!("--- OpenJarvis {} started ---", env!("CARGO_PKG_VERSION")));
            hooks::ensure_hook_exe(&handle);
            // "Start with Windows" follows the setting, and the entry follows
            // the exe (a reinstall elsewhere). Not from a dev build.
            if !cfg!(debug_assertions) {
                let manager = handle.autolaunch();
                let result = if loaded_autostart {
                    manager.enable()
                } else if manager.is_enabled().unwrap_or(false) {
                    manager.disable()
                } else {
                    Ok(())
                };
                if let Err(err) = result {
                    log::line(format!("autostart sync: {err}"));
                }
            }
            // Hooks installed under the former name now point at the renamed relay.
            migrate::hooks();
            pipe::start(handle.clone());
            integrations::start(handle.clone());
            spotify::sync(&handle, &loaded.active_integrations);
            shortcuts::apply(&handle, &loaded.shortcuts);
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while running OpenJarvis")
        .run(|_, event| {
            if let tauri::RunEvent::Exit = event {
                desk_theme::restore();
            }
        });
}

#[cfg(test)]
mod tests {
    use super::diff_file;

    #[test]
    fn only_an_existing_file_by_its_full_path_reaches_the_editor() {
        let dir = std::env::temp_dir().join(format!("openjarvis-diff-file-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("edited.ts");
        std::fs::write(&file, "x").unwrap();

        assert!(diff_file(&file.to_string_lossy()).is_some());
        // A folder, a missing file, a relative path or an option never pass.
        assert!(diff_file(&dir.to_string_lossy()).is_none());
        assert!(diff_file(&dir.join("missing.ts").to_string_lossy()).is_none());
        assert!(diff_file("edited.ts").is_none());
        assert!(diff_file("--help").is_none());
        assert!(diff_file("").is_none());

        let _ = std::fs::remove_dir_all(&dir);
    }
}

