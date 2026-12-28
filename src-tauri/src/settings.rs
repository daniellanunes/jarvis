// Preferences, stored as plain JSON in settings.json under platform::config_dir().
// No secret ever lands here — API keys live in the OS keychain (see secrets.rs).

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

/// A field the file lacks takes its value from `Default`, so a settings.json
/// written by an older build still loads, whatever has been added since.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub sound_enabled: bool,
    pub sound_volume: f64,
    pub auto_close_interval: f64,
    /// Hovering the island opens it all the way, and it folds again shortly
    /// after the pointer leaves (the Mac's "Open on hover"). Off by default.
    pub open_on_hover: bool,
    pub absence_interval: f64,
    pub active_integrations: Vec<String>,
    /// The always-on workspace pill (src/core/pills.ts checks it is one).
    pub main_pill: String,
    /// "primary" = the main display, "cursor" = whichever display the mouse is on.
    pub screen: String,
    pub autostart: bool,
    pub hooks_installed: bool,
    /// Claude model used by the chat. Changeable in the settings window.
    pub model: String,
    /// Show the Claude plan pill (5 h and weekly limits) in the island's header.
    /// Off until the user turns it on, so the header stays as it shipped.
    pub show_plan_in_notch: bool,
    /// OpenJarvis's status line relay is the one in Claude Code's settings.json.
    /// Like `hooks_installed`, the real state wins at launch over what was stored.
    pub plan_relay_installed: bool,
    /// Show the Codex plan pill (5 h / weekly limits from `codex app-server`).
    /// Off by default; nothing is installed for it.
    pub show_codex_plan_in_notch: bool,
    /// Who the chat talks to: "anthropic", a cloud provider of
    /// openai_compat.rs ("openai", "google", "openrouter"), or a model server
    /// of local_chat.rs ("ollama", "lmstudio", "custom"). Picked in the chat view.
    pub chat_provider: String,
    /// The model picked for each provider other than Anthropic (whose model is
    /// `model`), by provider id.
    pub chat_models: BTreeMap<String, String>,
    /// Addresses of the model servers once connected; empty means not connected.
    pub ollama_url: String,
    pub lmstudio_url: String,
    /// Any other OpenAI-compatible server; its key, if any, is in the keychain.
    pub custom_url: String,
    /// Global shortcuts the user changed, by action id; the others keep their
    /// default (see shortcuts.rs).
    pub shortcuts: crate::shortcuts::Bindings,
    /// Mochi's outfit, picked in the wardrobe: "auto" (dresses for the
    /// season), "none" or an outfit id — the Mac's raw values. The island reads
    /// anything it doesn't know as "auto", so the value is stored as it comes.
    pub mochi_outfit: String,
    /// A colour of the user's own for a pill's Mochi, by pill ID ("#RRGGBB"),
    /// picked in Settings → Active pills. Empty means the catalog's colours.
    /// Kept as it comes, like `mochi_outfit`: src/core/pill-colors.ts reads
    /// whatever is not a colour as "no choice".
    pub pill_colors: BTreeMap<String, String>,
    /// Interface language: "" follows the system, else one of i18n::LANGUAGES
    /// ("fr", "pt-BR", "zh-Hans"…). Kept as it comes, like `mochi_outfit`: a
    /// code this build doesn't know reads as "".
    pub language: String,
    /// Mochi on the desktop: whether he lives there, and his spot. Owned by
    /// the Rust side (desktop.rs) — what a webview sends back is ignored.
    pub desktop_mochi: DesktopMochiPref,
    /// Jarvis AI brain mode: "auto" (Groq -> Gemini fallback), "groq", "gemini", or "ollama".
    pub jarvis_brain_mode: String,
    /// Jarvis continuous wake word listener ("Ei, Jarvis").
    pub jarvis_wake_word_enabled: bool,
    /// Jarvis spoken voice replies (TTS).
    pub jarvis_tts_enabled: bool,
    /// Jarvis wake word phrase (lowercase).
    pub jarvis_wake_word: String,
    /// Obsidian "Memoria-Unificada" folder; empty = env/default (jarvis_config.rs).
    pub jarvis_obsidian_vault: String,
    /// Workspace scanned for projects; empty = env/default.
    pub jarvis_projects_dir: String,
    /// How Jarvis calls the user; empty = keep the store's name.
    pub jarvis_user_name: String,
    /// OpenBot webhook endpoint; empty = env/default.
    pub jarvis_openbot_webhook_url: String,
    /// Ask Permitir/Cancelar before PowerShell/CMD actions (off = run directly).
    pub jarvis_confirm_system_actions: bool,
    /// Client ID of the user's Spotify developer app (Web API); empty = not set.
    pub jarvis_spotify_client_id: String,
    /// "always" = the pill stays at the top; "hidden" = only an invisible strip,
    /// the pill appears on hover or when Jarvis is listening/working.
    pub jarvis_notch_mode: String,
    /// Notch widgets: weather (city below), PC usage rings, FPS in games.
    pub jarvis_notch_weather: bool,
    pub jarvis_weather_city: String,
    pub jarvis_notch_pc: bool,
    pub jarvis_notch_fps: bool,
    /// Ping / offline in the notch.
    pub jarvis_notch_net: bool,
    /// While a game runs: notch reduced to FPS, no sounds or toasts; a
    /// session summary at the end.
    pub jarvis_game_mode: bool,
    /// "Bom dia": the day's summary on the first start of the day.
    pub jarvis_morning_briefing: bool,
    /// When the chosen AI fails (quota, invalid key, offline), try the other
    /// saved accounts and then the other AIs.
    pub jarvis_ai_failover: bool,
    /// The order "Automático" tries the AIs in ("gemini", "groq", "openai",
    /// "claude"); empty or missing ones keep the default order after these.
    pub jarvis_ai_order: Vec<String>,
    /// Fullscreen game: the notch (with the FPS) goes to the other monitor.
    pub jarvis_game_other_screen: bool,
    /// The installer's first-run defaults (start with Windows on) were applied.
    pub jarvis_install_defaults_applied: bool,
    /// Which revision of the recommended performance setup was applied
    /// (`apply_perf_defaults`); 0 = never.
    pub jarvis_perf_defaults_rev: u32,
    /// Microphone the Jarvis listens to ("" = Windows default for apps,
    /// "communications" = the default for calls, else a device id).
    pub jarvis_mic_device: String,
    /// "alta" | "media" | "baixa": how loud a voice must be to count.
    pub jarvis_mic_sensitivity: String,
    /// Name of that microphone (the native side finds it by name).
    pub jarvis_mic_name: String,
    /// "local" (the user's enrolled "Jarvis", on the PC) or "cloud".
    pub jarvis_wake_engine: String,
    /// Local wake word threshold, 0.3 (easy) – 0.8 (strict).
    pub jarvis_wake_threshold: f32,
    /// Words the transcription should know (names, games, apps), comma separated.
    pub jarvis_voice_vocab: String,
    /// The program projects open in ("" = the first editor found).
    pub jarvis_code_editor: String,
    /// The notch's look: "graphite" (default) | "glass" (Cristal) | "midnight".
    pub jarvis_theme: String,
    /// The Jarvis voice (edge_tts.rs id), or "windows" for the offline one.
    pub jarvis_tts_voice: String,
    /// How much faster the voice speaks, in percent (negative = slower).
    pub jarvis_tts_rate: i32,
    /// The notch's shape: "notch" (default) | "island" | "tab".
    pub jarvis_notch_shape: String,
    /// Where the notch sits: "top" (default), "left" or "right" (the side of the monitor).
    pub jarvis_notch_edge: String,
    /// The sound when the Jarvis starts listening: "loud" | "soft" | "classic" | "off".
    pub jarvis_listen_chime: String,
    /// Keep quiet (hold messages and reminders) in full screen or while OBS records.
    pub jarvis_auto_dnd: bool,
    /// Suspended in full screen or with a game open: no mascot, no
    /// animations, no polling; the notch shows only the FPS (if on).
    pub jarvis_suspend: bool,
    /// Seasonal looks: "auto" (the calendar), "off", or a season by hand.
    pub jarvis_season: String,
    /// The user's birthday, "DD/MM" (its own look and greeting that day).
    pub jarvis_birthday: String,
    /// Trello boards to watch (ids); empty = all of the user's boards.
    pub jarvis_trello_watch: Vec<String>,
    /// Board id new voice-created cards go to ("" = the first watched board).
    pub jarvis_trello_default_board: String,
    /// Speak a morning summary of the Trello pending cards once a day.
    pub jarvis_trello_summary: bool,
    /// Meetings: the tasks found become Trello cards.
    pub jarvis_meeting_trello: bool,
    /// Meetings: written as a note in the Obsidian vault (Reuniões/).
    pub jarvis_meeting_obsidian: bool,
    /// Meetings: keep the audio after transcribing (deleted by default).
    pub jarvis_meeting_keep_audio: bool,
    /// Meetings: names, projects and terms the transcription must know.
    pub jarvis_meeting_vocab: String,
    /// Meetings: an AI pass fixes words the transcription got wrong.
    pub jarvis_meeting_fix: bool,
    /// Meetings: which tasks count: "all" (everyone) | "mine" (only what the
    /// user said into the microphone).
    pub jarvis_meeting_tasks_from: String,
    /// Meetings: tasks wait for the user's review before going to Trello.
    pub jarvis_meeting_review: bool,
    /// Meetings: Trello board for the tasks ("" = the default board).
    pub jarvis_meeting_trello_board: String,
    /// Meetings: Trello list for the tasks ("" = the board's to-do list).
    pub jarvis_meeting_trello_list: String,
    /// Meetings: "cards" (one card per task) | "checklist" (one card per
    /// meeting, the tasks as its checklist).
    pub jarvis_meeting_trello_mode: String,
    /// Home Assistant's address ("http://homeassistant.local:8123"); the token
    /// is in the keychain.
    pub jarvis_ha_url: String,
    /// Home Assistant: alerts in the notch (doors, smoke, leaks, alarm).
    pub jarvis_ha_alerts: bool,
    /// Home Assistant: the devices shown first in the Casa tab (entity ids).
    pub jarvis_ha_favorites: Vec<String>,
    /// Microsoft 365: the client id of the user's app registration (Entra).
    pub jarvis_ms_client_id: String,
    /// Smart Life / Tuya: the data center of the user's cloud project ("us", "eu"…).
    pub jarvis_tuya_region: String,
    /// Notion: where new notes go ("page:<id>" or "data_source:<id>", "" = not chosen).
    pub jarvis_notion_notes: String,
    /// Notion: the tasks database (a data source id, "" = none).
    pub jarvis_notion_tasks: String,
    /// Notion: where each meeting's summary goes ("page:<id>" / "data_source:<id>", "" = off).
    pub jarvis_notion_meetings: String,
    /// Write what is said, names and messages into the log (off: only sizes).
    pub jarvis_log_content: bool,
    /// "system" (follow Windows) | "light" | "dark".
    pub jarvis_scheme: String,
    /// "lime" | "cyan" | "amber" | "violet" | "graphite".
    pub jarvis_accent: String,
    /// Panel background: "none" | "grid" | "dots" | "lines" | "image" | "wallpaper".
    pub jarvis_background: String,
    /// How much of the scheme's ground covers a picture background (20–90 %).
    pub jarvis_background_dim: u32,
    /// Ajustes → Área de trabalho: "default" (Windows as it is) | "pixel".
    pub jarvis_desk_theme: String,
    /// The theme's widgets on the desktop.
    pub jarvis_desk_widgets: bool,
    /// The theme's own icons, on the desktop and the taskbar.
    pub jarvis_desk_icons: bool,
    /// The theme's own Start menu in place of Windows'.
    pub jarvis_desk_start: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DesktopMochiPref {
    /// He was on the desktop when the app quit: he flies back out at launch.
    pub on_desktop: bool,
    /// Top-left corner of his window where the user last left him.
    pub spot: Option<DesktopSpot>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DesktopSpot {
    pub x: f64,
    pub y: f64,
    /// What x and y are measured in (`DesktopMode::space`).
    pub space: String,
}

fn default_model() -> String {
    crate::claude::DEFAULT_MODEL.to_string()
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            sound_enabled: true,
            sound_volume: 0.12,
            auto_close_interval: 15.0,
            open_on_hover: false,
            absence_interval: 180.0,
            active_integrations: vec![
                "integration_resend".into(),
                "integration_n8n".into(),
                "integration_vercel".into(),
            ],
            main_pill: "integration_claude".into(),
            screen: "primary".into(),
            autostart: true,
            hooks_installed: false,
            model: default_model(),
            show_plan_in_notch: false,
            plan_relay_installed: false,
            show_codex_plan_in_notch: false,
            chat_provider: crate::chat::ANTHROPIC.into(),
            chat_models: BTreeMap::new(),
            ollama_url: String::new(),
            lmstudio_url: String::new(),
            custom_url: String::new(),
            shortcuts: Default::default(),
            mochi_outfit: "auto".into(),
            pill_colors: BTreeMap::new(),
            language: String::new(),
            desktop_mochi: DesktopMochiPref::default(),
            jarvis_brain_mode: "auto".into(),
            jarvis_wake_word_enabled: true,
            jarvis_tts_enabled: true,
            jarvis_wake_word: "jarvis".into(),
            jarvis_obsidian_vault: String::new(),
            jarvis_projects_dir: String::new(),
            jarvis_user_name: String::new(),
            jarvis_openbot_webhook_url: String::new(),
            jarvis_confirm_system_actions: false,
            jarvis_spotify_client_id: String::new(),
            jarvis_notch_mode: "always".into(),
            jarvis_notch_weather: false,
            jarvis_weather_city: String::new(),
            jarvis_notch_pc: false,
            jarvis_notch_fps: true,
            jarvis_notch_net: false,
            jarvis_game_mode: true,
            jarvis_morning_briefing: true,
            jarvis_ai_failover: true,
            jarvis_ai_order: Vec::new(),
            jarvis_game_other_screen: true,
            jarvis_install_defaults_applied: false,
            jarvis_perf_defaults_rev: 0,
            jarvis_mic_device: String::new(),
            jarvis_mic_sensitivity: "alta".into(),
            jarvis_mic_name: String::new(),
            jarvis_wake_engine: "local".into(),
            jarvis_wake_threshold: 0.5,
            jarvis_voice_vocab: String::new(),
            jarvis_code_editor: String::new(),
            jarvis_theme: "graphite".into(),
            jarvis_tts_voice: "pt-BR-AntonioNeural".into(),
            jarvis_tts_rate: 8,
            jarvis_notch_shape: "notch".into(),
            jarvis_notch_edge: "top".into(),
            jarvis_listen_chime: "loud".into(),
            jarvis_auto_dnd: true,
            jarvis_suspend: true,
            jarvis_season: "auto".into(),
            jarvis_birthday: String::new(),
            jarvis_trello_watch: Vec::new(),
            jarvis_trello_default_board: String::new(),
            jarvis_trello_summary: true,
            jarvis_meeting_trello: true,
            jarvis_meeting_obsidian: true,
            jarvis_meeting_keep_audio: false,
            jarvis_meeting_vocab: String::new(),
            jarvis_meeting_fix: true,
            jarvis_meeting_tasks_from: "all".into(),
            jarvis_meeting_review: true,
            jarvis_meeting_trello_board: String::new(),
            jarvis_meeting_trello_list: String::new(),
            jarvis_meeting_trello_mode: "cards".into(),
            jarvis_ha_url: String::new(),
            jarvis_ha_alerts: true,
            jarvis_ha_favorites: Vec::new(),
            jarvis_ms_client_id: String::new(),
            jarvis_tuya_region: "us".into(),
            jarvis_notion_notes: String::new(),
            jarvis_notion_tasks: String::new(),
            jarvis_notion_meetings: String::new(),
            jarvis_log_content: false,
            jarvis_scheme: "system".into(),
            jarvis_accent: "lime".into(),
            jarvis_background: "none".into(),
            jarvis_background_dim: 62,
            jarvis_desk_theme: "default".into(),
            jarvis_desk_widgets: true,
            jarvis_desk_icons: true,
            jarvis_desk_start: true,
        }
    }
}

pub use crate::platform::{config_dir, local_dir};

pub fn hook_exe_path() -> PathBuf {
    local_dir().join("bin").join(crate::platform::HOOK_EXE)
}

fn settings_path() -> PathBuf {
    config_dir().join("settings.json")
}

/// Revision of the recommended performance setup. Raise it to apply a new
/// setup once more to everyone, on their next start.
pub const PERF_DEFAULTS_REV: u32 = 1;

/// The recommended setup for games, applied once per revision on start, to
/// new installs and to updates alike (people reported the PC stuttering in
/// games): the widgets that poll all the time off (weather, PC usage rings,
/// ping), and what keeps the Jarvis out of the way while playing on (FPS
/// meter, fullscreen game on the other monitor, suspend, game mode, automatic
/// do-not-disturb), plus the morning briefing. After that the user's own
/// choices stay. True when something was applied (the caller saves).
pub fn apply_perf_defaults(s: &mut Settings) -> bool {
    if s.jarvis_perf_defaults_rev >= PERF_DEFAULTS_REV {
        return false;
    }
    s.jarvis_notch_weather = false;
    s.jarvis_notch_pc = false;
    s.jarvis_notch_net = false;
    s.jarvis_notch_fps = true;
    s.jarvis_game_other_screen = true;
    s.jarvis_suspend = true;
    s.jarvis_game_mode = true;
    s.jarvis_auto_dnd = true;
    s.jarvis_morning_briefing = true;
    s.jarvis_perf_defaults_rev = PERF_DEFAULTS_REV;
    true
}

pub fn load() -> Settings {
    let s = load_from(&settings_path());
    crate::log::LOG_CONTENT.store(s.jarvis_log_content, std::sync::atomic::Ordering::Relaxed);
    s
}

pub fn save(settings: &Settings) -> std::io::Result<()> {
    crate::log::LOG_CONTENT.store(settings.jarvis_log_content, std::sync::atomic::Ordering::Relaxed);
    let dir = config_dir();
    crate::platform::ensure_private_dir(&dir)?;
    save_to(&settings_path(), settings)
}

/// How many copies `set_aside` can make within one second before it gives up.
const MAX_COPIES_PER_SECOND: u32 = 100;

/// settings.json files that are there but whose contents never made it into
/// memory: they could not be read, or could not be used and could not be copied
/// aside either. What is in memory for them is the defaults, so the next save
/// must not quietly replace them — see `keep_what_was_not_loaded`.
static NOT_LOADED: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

fn not_loaded() -> MutexGuard<'static, Vec<PathBuf>> {
    NOT_LOADED.lock().unwrap_or_else(PoisonError::into_inner)
}

/// One line in openjarvis.log. Tests must never write to the real one.
fn note(message: String) {
    #[cfg(not(test))]
    crate::log::line(message);
    #[cfg(test)]
    eprintln!("{message}");
}

/// The settings held in the bytes of a settings.json, or `None` when there is
/// nothing usable in them. Split from `load_from` so it can be tested without a
/// file.
fn parse(bytes: &[u8]) -> Option<Settings> {
    // PowerShell 5 and Notepad write a UTF-8 BOM, and serde_json refuses it.
    let text = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    if text.iter().all(u8::is_ascii_whitespace) {
        return Some(Settings::default());
    }
    let Value::Object(fields) = serde_json::from_slice(text).ok()? else {
        return None;
    };
    let whole = serde_json::from_value(Value::Object(fields.clone()));
    Some(whole.unwrap_or_else(|_| salvage(fields)))
}

/// Settings from the fields of a settings.json that does not load as a whole.
/// Each field is taken on its own: one that is not the kind of value expected
/// falls back to its default instead of costing every other setting.
fn salvage(fields: Map<String, Value>) -> Settings {
    let Ok(Value::Object(mut kept)) = serde_json::to_value(Settings::default()) else {
        return Settings::default();
    };
    for (key, value) in fields {
        let mut candidate = kept.clone();
        candidate.insert(key.clone(), value);
        if serde_json::from_value::<Settings>(Value::Object(candidate.clone())).is_ok() {
            kept = candidate;
        } else {
            note(unusable_field(&key));
        }
    }
    serde_json::from_value(Value::Object(kept)).unwrap_or_default()
}

/// The log line for a field `salvage` had to drop. The name comes straight from
/// the file, so it is written escaped: a line break in it must not be able to
/// start what looks like another line of openjarvis.log.
fn unusable_field(key: &str) -> String {
    format!("settings.json: {key:?} is not usable — its default is used instead")
}

/// `load`, for the file at `path`: tests point it at a temporary directory.
///
/// Only a file that is not there means "start from the defaults" with nothing
/// more to do. One that cannot be read, or cannot be used, also gives the
/// defaults, but it still holds what the user had: it is kept, not written over.
fn load_from(path: &Path) -> Settings {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(err) if err.kind() == ErrorKind::NotFound => return Settings::default(),
        Err(err) => {
            note(format!("can't read {}: {err} — using the defaults", path.display()));
            protect(path);
            return Settings::default();
        }
    };
    parse(&bytes).unwrap_or_else(|| {
        match set_aside(path, "corrupt", &bytes) {
            Ok(copy) => note(format!(
                "{} is not usable — kept as {}, using the defaults",
                path.display(),
                copy.display()
            )),
            Err(err) => {
                note(format!("{} is not usable and could not be copied: {err}", path.display()));
                protect(path);
            }
        }
        Settings::default()
    })
}

/// Marks `path` as holding something the next save must not write over.
fn protect(path: &Path) {
    let mut pending = not_loaded();
    if !pending.iter().any(|p| p == path) {
        pending.push(path.to_path_buf());
    }
}

/// Before the first save over a file `load_from` could not load: copies it
/// aside if it can be read by now, and refuses the save if it still cannot.
fn keep_what_was_not_loaded(path: &Path) -> std::io::Result<()> {
    let mut pending = not_loaded();
    let Some(index) = pending.iter().position(|p| p == path) else {
        return Ok(());
    };
    match std::fs::read(path) {
        Ok(bytes) => {
            let copy = set_aside(path, "unread", &bytes)?;
            note(format!("{} was never loaded — kept as {}", path.display(), copy.display()));
        }
        // Gone since: nothing is left to protect.
        Err(err) if err.kind() == ErrorKind::NotFound => {}
        Err(err) => {
            return Err(std::io::Error::new(
                err.kind(),
                format!("{} still can't be read, so it is left as it is: {err}", path.display()),
            ));
        }
    }
    pending.swap_remove(index);
    Ok(())
}

/// Keeps `bytes`, the contents of `path`, in a file beside it named after it
/// with `.<kind>-YYYYMMDD-HHMMSS` appended. Contents an earlier copy of that
/// kind already holds are not copied again: a file nobody repairs would
/// otherwise leave one more copy behind at every launch.
fn set_aside(path: &Path, kind: &str, bytes: &[u8]) -> std::io::Result<PathBuf> {
    if let Some(copy) = same_copy(path, kind, bytes) {
        return Ok(copy);
    }
    let t = crate::platform::local_time();
    let stamp = format!(
        "{:04}{:02}{:02}-{:02}{:02}{:02}",
        t.year, t.month, t.day, t.hour, t.minute, t.second
    );
    set_aside_as(path, kind, &stamp, bytes, write_whole)
}

/// The copy of `path` of this `kind` that already holds exactly `bytes`.
fn same_copy(path: &Path, kind: &str, bytes: &[u8]) -> Option<PathBuf> {
    let prefix = format!("{}.{kind}-", path.file_name()?.to_string_lossy());
    std::fs::read_dir(path.parent()?)
        .ok()?
        .filter_map(Result::ok)
        .filter(|entry| entry.file_name().to_string_lossy().starts_with(&prefix))
        .filter(|entry| entry.metadata().is_ok_and(|m| m.len() == bytes.len() as u64))
        .map(|entry| entry.path())
        .find(|copy| std::fs::read(copy).is_ok_and(|held| held == bytes))
}

/// `set_aside` for a given time stamp, writing through `write`. `-1`, `-2`… are
/// appended while the name is taken, so a copy that is already there is never
/// written over; and a copy that could not be written whole is removed, never
/// left looking like a faithful one.
fn set_aside_as(
    path: &Path,
    kind: &str,
    stamp: &str,
    bytes: &[u8],
    write: fn(&mut std::fs::File, &[u8]) -> std::io::Result<()>,
) -> std::io::Result<PathBuf> {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let base = format!("{name}.{kind}-{stamp}");
    for attempt in 0..MAX_COPIES_PER_SECOND {
        let copy = match attempt {
            0 => path.with_file_name(&base),
            n => path.with_file_name(format!("{base}-{n}")),
        };
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&copy) {
            Ok(mut file) => {
                let written = write(&mut file, bytes);
                drop(file);
                if written.is_err() {
                    let _ = std::fs::remove_file(&copy);
                }
                return written.map(|()| copy);
            }
            Err(err) if err.kind() == ErrorKind::AlreadyExists => continue,
            Err(err) => return Err(err),
        }
    }
    Err(std::io::Error::new(ErrorKind::AlreadyExists, format!("too many copies named {base}")))
}

/// Writes `bytes` to `file` and waits until they are on the disk.
fn write_whole(file: &mut std::fs::File, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    file.write_all(bytes)?;
    file.sync_all()
}

/// `save`, for the file at `path`, whose directory already exists.
fn save_to(path: &Path, settings: &Settings) -> std::io::Result<()> {
    keep_what_was_not_loaded(path)?;
    let json = serde_json::to_vec_pretty(settings)
        .map_err(|e| std::io::Error::new(ErrorKind::InvalidData, e))?;

    // A dotfiles setup can make settings.json a symlink: write to the file it
    // points at, so the link survives the rename below.
    #[cfg(unix)]
    let resolved = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    #[cfg(unix)]
    let path = resolved.as_path();

    // Write beside the target and rename over it: a crash, a full disk or a
    // power cut leaves the previous settings.json intact rather than half a file.
    let temp = path.with_extension(format!("json.openjarvis-{}", std::process::id()));
    let written = std::fs::File::create(&temp)
        .and_then(|mut file| write_whole(&mut file, &json))
        .and_then(|()| std::fs::rename(&temp, path));
    if written.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    written
}

#[cfg(test)]
mod tests {
    #[test]
    fn perf_defaults_apply_once_and_then_respect_the_user() {
        // Someone updating, with everything on and suspend off.
        let mut s = Settings { jarvis_notch_weather: true, jarvis_notch_pc: true, jarvis_notch_net: true, jarvis_notch_fps: false, jarvis_suspend: false, jarvis_game_mode: false, jarvis_auto_dnd: false, jarvis_morning_briefing: false, jarvis_game_other_screen: false, ..Settings::default() };
        assert!(apply_perf_defaults(&mut s));
        assert!(!s.jarvis_notch_weather && !s.jarvis_notch_pc && !s.jarvis_notch_net);
        assert!(s.jarvis_notch_fps && s.jarvis_game_other_screen && s.jarvis_suspend && s.jarvis_game_mode && s.jarvis_auto_dnd && s.jarvis_morning_briefing);
        assert_eq!(s.jarvis_perf_defaults_rev, PERF_DEFAULTS_REV);
        // Turned the weather back on afterwards: stays on.
        s.jarvis_notch_weather = true;
        assert!(!apply_perf_defaults(&mut s));
        assert!(s.jarvis_notch_weather);
    }

    #[test]
    fn perf_defaults_reach_a_fresh_install() {
        let mut s = Settings::default();
        assert!(apply_perf_defaults(&mut s));
        assert!(s.jarvis_notch_fps && !s.jarvis_notch_pc);
    }

    use super::*;
    use serde_json::{json, Value};

    /// A settings.json in which no value is the default one.
    // Two #: the colours in it are written "#RRGGBB".
    const CUSTOM: &str = r##"{
  "soundEnabled": false,
  "soundVolume": 0.5,
  "autoCloseInterval": 30.0,
  "openOnHover": true,
  "absenceInterval": 60.0,
  "activeIntegrations": ["integration_notion"],
  "mainPill": "agent_cursor",
  "screen": "cursor",
  "autostart": true,
  "hooksInstalled": true,
  "model": "some-model",
  "showPlanInNotch": true,
  "planRelayInstalled": true,
  "showCodexPlanInNotch": true,
  "chatProvider": "ollama",
  "chatModels": { "ollama": "llama3.2", "openai": "gpt-x" },
  "ollamaUrl": "http://127.0.0.1:11434",
  "lmstudioUrl": "http://127.0.0.1:1234",
  "customUrl": "https://llm.example.com",
  "shortcuts": { "openChat": { "keys": "Ctrl+Shift+K", "enabled": false } },
  "mochiOutfit": "witchHat",
  "pillColors": { "integration_claude": "#2DD4BF" },
  "language": "pt-BR",
  "desktopMochi": { "onDesktop": true, "spot": { "x": 1500.5, "y": -300.0, "space": "screen" } },
  "jarvisBrainMode": "groq",
  "jarvisWakeWordEnabled": false,
  "jarvisTtsEnabled": false,
  "jarvisWakeWord": "sexta-feira",
  "jarvisObsidianVault": "X:\\Vault",
  "jarvisProjectsDir": "X:\\Code",
  "jarvisUserName": "Ana",
  "jarvisOpenbotWebhookUrl": "https://example.test/hook",
  "jarvisConfirmSystemActions": true,
  "jarvisSpotifyClientId": "abc123",
  "jarvisNotchMode": "hidden",
  "jarvisNotchWeather": true,
  "jarvisWeatherCity": "Recife",
  "jarvisNotchPc": true,
  "jarvisNotchFps": true,
  "jarvisNotchNet": true,
  "jarvisGameMode": true,
  "jarvisMorningBriefing": true,
  "jarvisAiFailover": false,
  "jarvisAiOrder": ["claude", "gemini"],
  "jarvisGameOtherScreen": false,
  "jarvisInstallDefaultsApplied": true,
  "jarvisPerfDefaultsRev": 1,
  "jarvisMicDevice": "communications",
  "jarvisMicSensitivity": "media",
  "jarvisMicName": "Microfone (3- M8)",
  "jarvisWakeEngine": "cloud",
  "jarvisWakeThreshold": 0.625,
  "jarvisVoiceVocab": "FC 26, Daniel",
  "jarvisCodeEditor": "C:\\Editor\\editor.exe",
  "jarvisTheme": "glass",
  "jarvisTtsVoice": "pt-BR-FranciscaNeural",
  "jarvisTtsRate": -5,
  "jarvisNotchShape": "island",
  "jarvisNotchEdge": "right",
  "jarvisListenChime": "soft",
  "jarvisAutoDnd": false,
  "jarvisSuspend": false,
  "jarvisSeason": "natal",
  "jarvisBirthday": "07/08",
  "jarvisTrelloWatch": ["b1", "b2"],
  "jarvisTrelloDefaultBoard": "b1",
  "jarvisTrelloSummary": false,
  "jarvisMeetingTrello": false,
  "jarvisMeetingObsidian": false,
  "jarvisMeetingKeepAudio": true,
  "jarvisMeetingVocab": "Bia, Supabase",
  "jarvisMeetingFix": false,
  "jarvisMeetingTasksFrom": "mine",
  "jarvisMeetingReview": false,
  "jarvisMeetingTrelloBoard": "b2",
  "jarvisMeetingTrelloList": "l1",
  "jarvisMeetingTrelloMode": "checklist",
  "jarvisHaUrl": "http://casa.local:8123",
  "jarvisHaAlerts": false,
  "jarvisHaFavorites": ["light.sala"],
  "jarvisMsClientId": "1b9a2c3d-4e5f-6789-abcd-ef0123456789",
  "jarvisTuyaRegion": "eu",
  "jarvisNotionNotes": "page:n1",
  "jarvisNotionTasks": "d1",
  "jarvisNotionMeetings": "data_source:m1",
  "jarvisLogContent": true,
  "jarvisScheme": "light",
  "jarvisAccent": "cyan",
  "jarvisBackground": "grid",
  "jarvisBackgroundDim": 40,
  "jarvisDeskTheme": "pixel",
  "jarvisDeskWidgets": false,
  "jarvisDeskIcons": false,
  "jarvisDeskStart": false
}"##;

    fn custom() -> Value {
        serde_json::from_str(CUSTOM).unwrap()
    }

    /// `CUSTOM` with one key replaced, or removed when `value` is `None`.
    fn custom_with(key: &str, value: Option<Value>) -> Vec<u8> {
        let mut object = custom().as_object().unwrap().clone();
        match value {
            Some(value) => object.insert(key.to_string(), value),
            None => object.remove(key),
        };
        serde_json::to_vec(&object).unwrap()
    }

    /// Settings compare through their JSON: the struct has no `PartialEq`.
    fn shown(settings: &Settings) -> Value {
        serde_json::to_value(settings).unwrap()
    }

    fn defaults() -> Value {
        shown(&Settings::default())
    }

    /// A fresh directory of our own, and the settings.json it will hold.
    fn scratch(name: &str) -> (PathBuf, PathBuf) {
        let dir = std::env::temp_dir()
            .join(format!("openjarvis-settings-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("settings.json");
        (dir, file)
    }

    fn names(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().to_string())
            .collect();
        names.sort();
        names
    }

    /// What was set aside under `settings.json.<kind>-…`.
    fn kept(dir: &Path, kind: &str) -> Vec<Vec<u8>> {
        let prefix = format!("settings.json.{kind}-");
        names(dir)
            .iter()
            .filter(|name| name.starts_with(&prefix))
            .map(|name| std::fs::read(dir.join(name)).unwrap())
            .collect()
    }

    // ── Reading ───────────────────────────────────────────────────────────────

    #[test]
    fn a_missing_file_is_the_defaults_and_is_not_created() {
        let (dir, file) = scratch("missing");
        assert_eq!(shown(&load_from(&file)), defaults());
        assert!(names(&dir).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_empty_file_is_the_defaults_and_nothing_is_set_aside() {
        let (dir, file) = scratch("empty");
        for nothing in [&b""[..], &b" \r\n\t "[..]] {
            std::fs::write(&file, nothing).unwrap();
            assert_eq!(shown(&load_from(&file)), defaults());
        }
        assert_eq!(names(&dir), ["settings.json"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn unknown_fields_are_ignored_and_the_known_ones_kept() {
        let bytes = custom_with("somethingFromALaterVersion", Some(json!({ "a": [1, 2] })));
        assert_eq!(shown(&parse(&bytes).unwrap()), custom());
    }

    #[test]
    fn a_file_from_before_the_model_setting_keeps_everything_else() {
        let loaded = shown(&parse(&custom_with("model", None)).unwrap());
        let mut expected = custom();
        expected["model"] = json!(crate::claude::DEFAULT_MODEL);
        assert_eq!(loaded, expected);
    }

    #[test]
    fn a_file_from_before_the_wardrobe_dresses_mochi_for_the_seasons() {
        let loaded = parse(&custom_with("mochiOutfit", None)).unwrap();
        assert_eq!(loaded.mochi_outfit, "auto");
        assert_eq!(loaded.model, "some-model");
        assert!(!loaded.sound_enabled);
    }

    #[test]
    fn a_file_from_before_the_desktop_mochi_keeps_him_in_the_island() {
        let loaded = parse(&custom_with("desktopMochi", None)).unwrap();
        assert_eq!(loaded.desktop_mochi, DesktopMochiPref::default());
        assert!(!loaded.desktop_mochi.on_desktop);
        assert_eq!(loaded.mochi_outfit, "witchHat");
    }

    #[test]
    fn a_half_written_desktop_spot_costs_only_the_spot() {
        let loaded = parse(&custom_with(
            "desktopMochi",
            Some(json!({ "onDesktop": true, "spot": { "x": "left" } })),
        ))
        .unwrap();
        // The whole field falls back, and nothing else does.
        assert_eq!(loaded.desktop_mochi, DesktopMochiPref::default());
        assert_eq!(loaded.model, "some-model");

        let loaded = parse(&custom_with("desktopMochi", Some(json!({ "onDesktop": true })))).unwrap();
        assert!(loaded.desktop_mochi.on_desktop);
        assert_eq!(loaded.desktop_mochi.spot, None);
    }

    #[test]
    fn a_file_from_before_the_colours_paints_every_pill_as_the_catalog_says() {
        let loaded = parse(&custom_with("pillColors", None)).unwrap();
        assert!(loaded.pill_colors.is_empty());
        assert_eq!(loaded.mochi_outfit, "witchHat");
    }

    #[test]
    fn pill_colours_are_kept_as_written_and_cost_nothing_else_when_unusable() {
        // A pill a newer build added keeps its colour through a save by this one.
        let loaded = parse(&custom_with("pillColors", Some(json!({ "agent_new": "#abcdef" })))).unwrap();
        assert_eq!(loaded.pill_colors.get("agent_new").map(String::as_str), Some("#abcdef"));
        // Not a map of strings: the colours fall back, and nothing else does.
        let loaded = parse(&custom_with("pillColors", Some(json!(["#2DD4BF"])))).unwrap();
        assert!(loaded.pill_colors.is_empty());
        assert_eq!(loaded.model, "some-model");
    }

    #[test]
    fn an_outfit_this_build_does_not_know_is_kept_as_written() {
        // A newer build may add outfits: the island shows "auto" for it, but
        // the choice must survive a save made by this one.
        let loaded = parse(&custom_with("mochiOutfit", Some(json!("topHat")))).unwrap();
        assert_eq!(loaded.mochi_outfit, "topHat");
        // The language too: "" (follow the system) when absent, as it comes otherwise.
        assert_eq!(parse(&custom_with("language", None)).unwrap().language, "");
        assert_eq!(parse(&custom_with("language", Some(json!("xx")))).unwrap().language, "xx");
    }

    #[test]
    fn a_missing_field_takes_its_default_and_the_rest_are_kept() {
        for key in custom().as_object().unwrap().keys() {
            let loaded = parse(&custom_with(key, None))
                .unwrap_or_else(|| panic!("a file without {key} was thrown away"));
            let mut expected = custom();
            expected[key] = defaults()[key].clone();
            assert_eq!(shown(&loaded), expected, "without {key}");
        }
    }

    #[test]
    fn a_field_of_the_wrong_type_takes_its_default_and_the_rest_are_kept() {
        for (key, wrong) in [
            ("soundVolume", json!("loud")),
            ("soundEnabled", json!(1)),
            ("activeIntegrations", json!("integration_n8n")),
            ("mainPill", json!(["agent_cursor"])),
            ("screen", Value::Null),
            ("shortcuts", json!("Ctrl+Alt+A")),
        ] {
            let loaded = parse(&custom_with(key, Some(wrong)))
                .unwrap_or_else(|| panic!("a file with a bad {key} was thrown away"));
            let mut expected = custom();
            expected[key] = defaults()[key].clone();
            assert_eq!(shown(&loaded), expected, "bad {key}");
        }
    }

    #[test]
    fn a_utf8_bom_is_not_corruption() {
        // What PowerShell 5's `Set-Content -Encoding utf8` and Notepad write.
        let (dir, file) = scratch("bom");
        let mut bytes = vec![0xEF, 0xBB, 0xBF];
        bytes.extend_from_slice(CUSTOM.as_bytes());
        std::fs::write(&file, &bytes).unwrap();
        assert_eq!(shown(&load_from(&file)), custom());
        assert_eq!(names(&dir), ["settings.json"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_unusable_file_is_the_defaults_and_is_set_aside_byte_for_byte() {
        for (name, bad) in [
            ("invalid", &b"{ \"soundVolume\": 0.5, \xff oops"[..]),
            ("not-an-object", &b"[1, 2, 3]"[..]),
        ] {
            let (dir, file) = scratch(name);
            std::fs::write(&file, bad).unwrap();
            assert_eq!(shown(&load_from(&file)), defaults());
            assert_eq!(kept(&dir, "corrupt"), [bad.to_vec()], "{name}");
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    #[test]
    fn a_second_unusable_file_never_replaces_the_copy_of_the_first() {
        // Both within the same second: the names must still differ.
        let (dir, file) = scratch("twice");
        let (first, second) = (&b"{ first"[..], &b"{ second"[..]);
        std::fs::write(&file, first).unwrap();
        load_from(&file);
        std::fs::write(&file, second).unwrap();
        load_from(&file);
        let mut copies = kept(&dir, "corrupt");
        copies.sort();
        assert_eq!(copies, [first.to_vec(), second.to_vec()]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn something_that_is_not_a_readable_file_is_the_defaults_and_is_left_alone() {
        // A directory in the file's place: a read error that is not "not found".
        let (dir, file) = scratch("unreadable");
        std::fs::create_dir(&file).unwrap();
        assert_eq!(shown(&load_from(&file)), defaults());
        assert_eq!(names(&dir), ["settings.json"]);
        assert!(file.is_dir());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Opens `path` the way a process that shares nothing does: nobody else can
    /// read or write it until the handle is dropped.
    #[cfg(windows)]
    fn locked(path: &Path) -> std::fs::File {
        use std::os::windows::fs::OpenOptionsExt;
        std::fs::OpenOptions::new().read(true).share_mode(0).open(path).unwrap()
    }

    #[cfg(windows)]
    #[test]
    fn a_file_that_could_not_be_read_is_set_aside_before_it_is_saved_over() {
        let (dir, file) = scratch("locked-then-free");
        std::fs::write(&file, CUSTOM).unwrap();
        let lock = locked(&file);
        let loaded = load_from(&file);
        assert_eq!(shown(&loaded), defaults());
        drop(lock);

        save_to(&file, &loaded).unwrap();
        assert_eq!(kept(&dir, "unread"), [CUSTOM.as_bytes().to_vec()]);
        assert_eq!(shown(&load_from(&file)), defaults());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(windows)]
    #[test]
    fn a_file_that_still_cannot_be_read_is_not_saved_over() {
        let (dir, file) = scratch("locked");
        std::fs::write(&file, CUSTOM).unwrap();
        let lock = locked(&file);
        let loaded = load_from(&file);
        assert!(save_to(&file, &loaded).is_err());
        drop(lock);
        assert_eq!(std::fs::read(&file).unwrap(), CUSTOM.as_bytes());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn what_could_not_be_read_is_never_saved_over_unseen() {
        // The same as the two locked-file tests above, on every platform: a
        // directory in the file's place cannot be read either.
        let (dir, file) = scratch("unread");
        std::fs::create_dir(&file).unwrap();
        let loaded = load_from(&file);

        // Still unreadable: the save is refused and nothing is touched.
        assert!(save_to(&file, &loaded).is_err());
        assert!(file.is_dir());
        assert_eq!(names(&dir), ["settings.json"]);

        // Readable by now: kept aside first, and only then saved over.
        std::fs::remove_dir(&file).unwrap();
        std::fs::write(&file, CUSTOM).unwrap();
        save_to(&file, &loaded).unwrap();
        assert_eq!(kept(&dir, "unread"), [CUSTOM.as_bytes().to_vec()]);
        assert_eq!(shown(&load_from(&file)), defaults());
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ── Copies set aside ──────────────────────────────────────────────────────

    #[test]
    fn an_unusable_file_is_set_aside_once_however_often_it_is_loaded() {
        let (dir, file) = scratch("once");
        std::fs::write(&file, b"{ broken").unwrap();
        for _ in 0..3 {
            load_from(&file);
        }
        assert_eq!(kept(&dir, "corrupt"), [b"{ broken".to_vec()]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn copies_made_within_the_same_second_are_numbered_and_none_is_written_over() {
        let (dir, file) = scratch("numbered");
        let stamp = "20260102-030405";
        let contents = [&b"one"[..], &b"two"[..], &b"three"[..]];
        let copies: Vec<PathBuf> = contents
            .iter()
            .map(|bytes| set_aside_as(&file, "corrupt", stamp, bytes, write_whole).unwrap())
            .collect();

        let named = |suffix: &str| dir.join(format!("settings.json.corrupt-{stamp}{suffix}"));
        assert_eq!(copies, [named(""), named("-1"), named("-2")]);
        for (copy, bytes) in copies.iter().zip(contents) {
            assert_eq!(std::fs::read(copy).unwrap(), bytes);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_copy_that_could_not_be_written_whole_is_removed() {
        fn half_then_fail(file: &mut std::fs::File, bytes: &[u8]) -> std::io::Result<()> {
            use std::io::Write;
            file.write_all(&bytes[..bytes.len() / 2])?;
            Err(std::io::Error::other("the disk is full"))
        }
        let (dir, file) = scratch("half");
        let copy = set_aside_as(&file, "corrupt", "20260102-030405", b"all of it", half_then_fail);
        assert!(copy.is_err());
        assert!(names(&dir).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_field_name_cannot_start_a_line_of_its_own_in_the_log() {
        let forged = "volume\r\n2026-01-02 03:04:05 hook id=1 answered allow";
        let line = unusable_field(forged);
        assert!(!line.contains(['\r', '\n']));
        assert!(line.contains(r"volume\r\n2026-01-02"));
    }

    // ── Writing ───────────────────────────────────────────────────────────────

    /// A dotfiles setup keeps the real file elsewhere and links to it.
    #[cfg(unix)]
    #[test]
    fn a_save_through_a_symlink_keeps_the_link_and_writes_its_target() {
        let (dir, file) = scratch("symlink");
        let real = dir.join("dotfiles-settings.json");
        std::fs::write(&real, CUSTOM).unwrap();
        std::os::unix::fs::symlink(&real, &file).unwrap();

        save_to(&file, &Settings::default()).unwrap();
        assert!(std::fs::symlink_metadata(&file).unwrap().file_type().is_symlink());
        assert_eq!(shown(&parse(&std::fs::read(&real).unwrap()).unwrap()), defaults());
        assert_eq!(names(&dir), ["dotfiles-settings.json", "settings.json"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn every_field_survives_a_save_and_a_load() {
        let (dir, file) = scratch("round-trip");
        let settings: Settings = serde_json::from_str(CUSTOM).unwrap();
        save_to(&file, &settings).unwrap();
        assert_eq!(shown(&load_from(&file)), custom());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_file_holds_the_camel_case_keys_the_front_end_uses() {
        let (dir, file) = scratch("keys");
        save_to(&file, &Settings::default()).unwrap();
        let written: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        let keys: Vec<&str> = written.as_object().unwrap().keys().map(String::as_str).collect();
        assert_eq!(
            keys,
            [
                "soundEnabled",
                "soundVolume",
                "autoCloseInterval",
                "openOnHover",
                "absenceInterval",
                "activeIntegrations",
                "mainPill",
                "screen",
                "autostart",
                "hooksInstalled",
                "model",
                "showPlanInNotch",
                "planRelayInstalled",
                "showCodexPlanInNotch",
                "chatProvider",
                "chatModels",
                "ollamaUrl",
                "lmstudioUrl",
                "customUrl",
                "shortcuts",
                "mochiOutfit",
                "pillColors",
                "language",
                "desktopMochi",
                "jarvisBrainMode",
                "jarvisWakeWordEnabled",
                "jarvisTtsEnabled",
                "jarvisWakeWord",
                "jarvisObsidianVault",
                "jarvisProjectsDir",
                "jarvisUserName",
                "jarvisOpenbotWebhookUrl",
                "jarvisConfirmSystemActions",
                "jarvisSpotifyClientId",
                "jarvisNotchMode",
                "jarvisNotchWeather",
                "jarvisWeatherCity",
                "jarvisNotchPc",
                "jarvisNotchFps",
                "jarvisNotchNet",
                "jarvisGameMode",
                "jarvisMorningBriefing",
                "jarvisAiFailover",
                "jarvisAiOrder",
                "jarvisGameOtherScreen",
                "jarvisInstallDefaultsApplied",
                "jarvisPerfDefaultsRev",
                "jarvisMicDevice",
                "jarvisMicSensitivity",
                "jarvisMicName",
                "jarvisWakeEngine",
                "jarvisWakeThreshold",
                "jarvisVoiceVocab",
                "jarvisCodeEditor",
                "jarvisTheme",
                "jarvisTtsVoice",
                "jarvisTtsRate",
                "jarvisNotchShape",
                "jarvisNotchEdge",
                "jarvisListenChime",
                "jarvisAutoDnd",
                "jarvisSuspend",
                "jarvisSeason",
                "jarvisBirthday",
                "jarvisTrelloWatch",
                "jarvisTrelloDefaultBoard",
                "jarvisTrelloSummary",
                "jarvisMeetingTrello",
                "jarvisMeetingObsidian",
                "jarvisMeetingKeepAudio",
                "jarvisMeetingVocab",
                "jarvisMeetingFix",
                "jarvisMeetingTasksFrom",
                "jarvisMeetingReview",
                "jarvisMeetingTrelloBoard",
                "jarvisMeetingTrelloList",
                "jarvisMeetingTrelloMode",
                "jarvisHaUrl",
                "jarvisHaAlerts",
                "jarvisHaFavorites",
                "jarvisMsClientId",
                "jarvisTuyaRegion",
                "jarvisNotionNotes",
                "jarvisNotionTasks",
                "jarvisNotionMeetings",
                "jarvisLogContent",
                "jarvisScheme",
                "jarvisAccent",
                "jarvisBackground",
                "jarvisBackgroundDim",
                "jarvisDeskTheme",
                "jarvisDeskWidgets",
                "jarvisDeskIcons",
                "jarvisDeskStart",
            ]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_save_replaces_the_file_that_was_there() {
        let (dir, file) = scratch("replace");
        std::fs::write(&file, CUSTOM).unwrap();
        save_to(&file, &Settings::default()).unwrap();
        assert_eq!(shown(&load_from(&file)), defaults());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_save_leaves_nothing_but_settings_json_behind() {
        let (dir, file) = scratch("tidy");
        save_to(&file, &Settings::default()).unwrap();
        save_to(&file, &Settings::default()).unwrap();
        assert_eq!(names(&dir), ["settings.json"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_temporary_file_that_cannot_be_written_leaves_the_original_alone() {
        // The new contents go to a file beside the target first. With a
        // directory squatting on that name, the write cannot even start.
        let (dir, file) = scratch("blocked");
        std::fs::write(&file, CUSTOM).unwrap();
        let temp = dir.join(format!("settings.json.openjarvis-{}", std::process::id()));
        std::fs::create_dir(&temp).unwrap();

        assert!(save_to(&file, &Settings::default()).is_err());
        assert_eq!(std::fs::read(&file).unwrap(), CUSTOM.as_bytes());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
