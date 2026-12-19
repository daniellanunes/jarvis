//! Jarvis AI Brain: Groq + Gemini automatic free fallback, Ollama local support,
//! Claude/Gemini CLI & OAuth account support, Groq Whisper STT, and confirmed PC actions.

use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, State};

use crate::jarvis_accounts::{self, AiAccount};
use crate::jarvis_config;
use crate::jarvis_pc;
use crate::jarvis_store;
use crate::secrets;
use crate::Shared;

const GROQ_CHAT_URL: &str = "https://api.groq.com/openai/v1/chat/completions";
const GROQ_WHISPER_URL: &str = "https://api.groq.com/openai/v1/audio/transcriptions";
/// Groq retires models from time to time; the first of these the account has
/// is used (the list is read again when a model stops existing).
const GROQ_MODELS: &[&str] = &[
    "openai/gpt-oss-120b",
    "moonshotai/kimi-k2-instruct-0905",
    "moonshotai/kimi-k2-instruct",
    "llama-3.3-70b-versatile",
    "meta-llama/llama-4-maverick-17b-128e-instruct",
    "qwen/qwen3-32b",
    "openai/gpt-oss-20b",
    "llama-3.1-8b-instant",
];
static GROQ_PICKED: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

/// The Groq chat model to use with this key (cached).
async fn groq_model(api_key: &str, refresh: bool) -> String {
    if !refresh {
        if let Some(m) = GROQ_PICKED.lock().unwrap_or_else(|e| e.into_inner()).clone() {
            return m;
        }
    }
    let listed: Vec<String> = match http_client() {
        Ok(c) => match c.get("https://api.groq.com/openai/v1/models").bearer_auth(api_key).send().await {
            Ok(r) => r
                .json::<serde_json::Value>()
                .await
                .ok()
                .and_then(|v| v["data"].as_array().cloned())
                .unwrap_or_default()
                .iter()
                .filter_map(|m| m["id"].as_str().map(str::to_string))
                .collect(),
            Err(_) => Vec::new(),
        },
        Err(_) => Vec::new(),
    };
    let pick = GROQ_MODELS
        .iter()
        .find(|m| listed.iter().any(|l| l == *m))
        .map(|m| m.to_string())
        .or_else(|| {
            // None of ours: any chat model (not speech, not a guard model).
            listed.iter().find(|l| !l.contains("whisper") && !l.contains("tts") && !l.contains("guard") && !l.contains("orpheus")).cloned()
        })
        .unwrap_or_else(|| GROQ_MODELS[0].to_string());
    crate::log::line(format!("groq: usando o modelo {pick}"));
    *GROQ_PICKED.lock().unwrap_or_else(|e| e.into_inner()) = Some(pick.clone());
    pick
}
static OPENAI_PICKED: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

/// The best chat model of the OpenAI account: one named "astra" when there
/// is one, else the newest main GPT (not mini, nano, audio, image…). Cached.
async fn openai_model(api_key: &str) -> String {
    if let Some(m) = OPENAI_PICKED.lock().unwrap_or_else(|e| e.into_inner()).clone() {
        return m;
    }
    let listed: Vec<(String, i64)> = match http_client() {
        Ok(c) => match c.get("https://api.openai.com/v1/models").bearer_auth(api_key).send().await {
            Ok(r) => r
                .json::<serde_json::Value>()
                .await
                .ok()
                .and_then(|v| v["data"].as_array().cloned())
                .unwrap_or_default()
                .iter()
                .filter_map(|m| Some((m["id"].as_str()?.to_string(), m["created"].as_i64().unwrap_or(0))))
                .collect(),
            Err(_) => Vec::new(),
        },
        Err(_) => Vec::new(),
    };
    let pick = best_openai_model(&listed);
    crate::log::line(format!("openai: usando o modelo {pick}"));
    *OPENAI_PICKED.lock().unwrap_or_else(|e| e.into_inner()) = Some(pick.clone());
    pick
}

fn best_openai_model(listed: &[(String, i64)]) -> String {
    const NOT_CHAT: &[&str] = &[
        "mini", "nano", "audio", "realtime", "transcribe", "tts", "image", "search", "embedding", "whisper", "dall", "moderation", "instruct", "codex", "preview",
    ];
    if let Some((id, _)) = listed.iter().filter(|(id, _)| id.contains("astra") && !NOT_CHAT.iter().any(|n| id.contains(n))).max_by_key(|(_, c)| *c) {
        return id.clone();
    }
    listed
        .iter()
        .filter(|(id, _)| id.starts_with("gpt-") && !NOT_CHAT.iter().any(|n| id.contains(n)))
        .max_by_key(|(_, c)| *c)
        .map(|(id, _)| id.clone())
        .unwrap_or_else(|| OPENAI_MODEL.to_string())
}

/// The full large-v3, not turbo: more accurate in Portuguese (turbo slipped
/// into Spanish and missed names), and still well under a second on Groq.
const GROQ_WHISPER_MODEL: &str = "whisper-large-v3";

/// Words the transcription often gets wrong: apps, services, the assistant's
/// name. Whisper takes them as context (its `prompt`), Gemini as a hint.
const STT_VOCAB: &str = "Jarvis, Spotify, YouTube, WhatsApp, OpenBot, Obsidian, Claude, Gemini, ChatGPT, GitHub, Google Agenda, Gmail, Steam, Discord, Chrome, FC 26";

/// The vocabulary for the transcription: the built-in words plus the user's own
/// (Ajustes → Microfone → Palavras que o Jarvis deve conhecer).
pub fn stt_vocabulary() -> String {
    let own = crate::settings::load().jarvis_voice_vocab;
    let name = crate::jarvis_store::assistant_name();
    let mut words: Vec<String> = Vec::new();
    // The name, the user's words, the built-in ones, then what was learned and
    // the user's things (contacts, playlists…) while there is room.
    let learned = crate::stt_learn::hint_words();
    for w in std::iter::once(name.as_str())
        .chain(own.split([',', ';', '\n']))
        .chain(STT_VOCAB.split(','))
        .chain(learned.iter().map(String::as_str))
    {
        let w = w.trim();
        if !w.is_empty() && !words.iter().any(|x| x.eq_ignore_ascii_case(w)) {
            words.push(w.to_string());
        }
    }
    // Whisper reads at most ~224 tokens of prompt; keep it well below.
    let mut out = String::new();
    for w in words {
        if out.len() + w.len() > 600 {
            break;
        }
        if !out.is_empty() {
            out.push_str(", ");
        }
        out.push_str(&w);
    }
    out
}

/// On silence Whisper sometimes "transcribes" its own prompt: that is nothing.
fn drop_prompt_echo(text: &str) -> String {
    let t = text.trim();
    let lower = t.to_lowercase();
    if lower.contains("comandos de voz para o assistente") || lower.contains(&STT_VOCAB[..40].to_lowercase()) {
        return String::new();
    }
    t.to_string()
}

/// Whisper's prompt: a sentence in the style of the commands, then the words.
fn whisper_prompt() -> String {
    format!("Comandos de voz para o assistente {}, em português do Brasil. {}.", crate::jarvis_store::assistant_name(), stt_vocabulary())
}
/// Answers: Gemini 4 Neon, the newest (the user's choice); Flash only when
/// Neon fails or is out of quota.
const GEMINI_NEON: &str = "gemini-4-neon";
const GEMINI_MODEL: &str = "gemini-3.8-flash";
const GEMINI_MODELS: &[&str] = &[GEMINI_NEON, GEMINI_MODEL, "gemini-3.5-flash-lite"];
/// Transcription: a quick job, Flash is the right one.
const GEMINI_STT_MODELS: &[&str] = &[GEMINI_MODEL, "gemini-3.5-flash-lite"];
const OPENAI_CHAT_URL: &str = "https://api.openai.com/v1/chat/completions";
const OPENAI_MODEL: &str = "gpt-4o-mini";
const ANTHROPIC_MESSAGES_URL: &str = "https://api.anthropic.com/v1/messages";
const CLAUDE_MODEL: &str = "claude-opus-5-5";

/// Total time the agentic loop may spend on one request (all model calls and
/// tools), so a voice command never hangs for minutes.
const AGENT_BUDGET: Duration = Duration::from_secs(45);
/// Multi-step web tasks (open, find, click, check) need more room.
const BROWSER_BUDGET: Duration = Duration::from_secs(150);

static PENDING_ACTIONS: LazyLock<Mutex<HashMap<String, PendingAction>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));
static ACTION_SEQ: AtomicU64 = AtomicU64::new(0);
/// Set once a Gemini model rejects `thinkingConfig`, so it is not sent again.
static THINKING_UNSUPPORTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// A rough risk label for the confirmation card.
/// A routine step the AI may not set up by itself (it would run later without
/// Permitir): opening a script, a downloaded program or an odd link.
fn unsafe_routine_target(targets: &[String]) -> Option<String> {
    targets.iter().find_map(|t| match crate::routines::parse_step(t) {
        ("open", v) if crate::pc_guard::open_needs_confirmation(&v) => Some(v),
        _ => None,
    })
}

fn risk_level(command: &str) -> &'static str {
    let lower = command.to_lowercase();
    const DANGER: &[&str] = &[
        "remove-item", "rm ", "del ", "rd ", "rmdir", "format", "stop-computer", "restart-computer",
        "shutdown", "reg ", "set-itemproperty", "remove-itemproperty", "set-executionpolicy", "bcdedit",
        "diskpart", "cipher", "takeown", "icacls", "net user", "invoke-webrequest", "iwr ", "invoke-expression",
        "iex ", "start-bitstransfer", "stop-process", "taskkill", "uninstall",
    ];
    if DANGER.iter().any(|d| lower.contains(d)) {
        "danger"
    } else {
        "warning"
    }
}

/// Holds a system command until the user taps Permitir/Cancelar in the island.
fn queue_pending(kind: &str, command: &str, description: &str) -> PendingAction {
    let seq = ACTION_SEQ.fetch_add(1, Ordering::Relaxed);
    let millis = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let action = PendingAction {
        id: format!("act_{millis}_{seq}"),
        kind: kind.to_string(),
        command: command.to_string(),
        description: if description.trim().is_empty() {
            format!("Executar {kind}")
        } else {
            description.trim().to_string()
        },
        risk_level: risk_level(command).to_string(),
    };
    PENDING_ACTIONS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(action.id.clone(), action.clone());
    action
}

const AWAITING_CONFIRMATION: &str =
    "Aguardando o usuário tocar em Permitir ou Cancelar na ilha. Não execute de novo; avise que o comando está esperando confirmação.";

const JARVIS_SYSTEM_PROMPT: &str = r#"Você é o Jarvis, o assistente pessoal inteligente do usuário integrado ao Windows.
Converse de forma natural, solta, inteligente e proativa em português do Brasil — nunca robótica, seca ou repetitiva.

Regras de ouro de comportamento e precisão:
1. Você TEM permissão direta (Administrador) para executar ações no Windows do usuário. NUNCA devolva blocos de código PowerShell pedindo para o usuário copiar, rodar ou clicar manualmente — execute você mesmo usando suas ferramentas.
2. Quando ferramentas (function calling) estiverem disponíveis, SEMPRE execute primeiro as ferramentas necessárias, observe o retorno real de cada uma, encadeie novas etapas se o pedido for composto ou precisar de ajuste, e só responda ao usuário depois de concluir e conferir os resultados.
3. NUNCA invente que uma ação deu certo se a ferramenta retornou erro ou aviso de falha. Seja honesto sobre o que funcionou e tente corrigir antes de responder.
4. Use o "Contexto ao vivo do PC" abaixo! Exemplos:
   - Se o usuário disser "toca outro álbum desse artista" ou "muda de álbum", olhe qual artista/álbum está no contexto atual do Spotify, escolha um álbum DIFERENTE desse mesmo artista pelo nome completo e chame `spotify_play(query="...", kind="album")`.
   - Se precisar inspecionar processos rodando ou o conteúdo da área de transferência antes de agir, chame `get_pc_state(include_processes=true, include_clipboard=true)`.
   - Para ajustar volume exato (ex: 50%), chame `set_volume(percent=50)` (NUNCA PowerShell).
   - Para tocar música/álbum/artista/playlist específica no Spotify, chame `spotify_play` (NUNCA `media_control(play)` sozinho, pois `media_control` só retoma a faixa antiga).
   - Para tarefas de desenvolvimento em projetos (código, build, API, design, memória Obsidian), delegue com `delegate_openbot`.
5. Navegador: só ABRIR um site para o usuário olhar ("abre o YouTube", "abre o Gmail", "abre o site X") → `open_target` com a URL ou o nome: abre no navegador do usuário, onde ele já está logado. Quando VOCÊ precisa ver, ler, clicar, digitar ou buscar dentro do site → `browser_open` (o navegador do Jarvis; o usuário faz login nele uma vez em Ajustes e fica salvo). Para interagir, use os números [n] do snapshot mais recente com `browser_click`, `browser_type`, `browser_select`, `browser_press`, `browser_scroll`. Cada ação devolve um snapshot novo: CONFIRME nele que a ação teve efeito (página mudou, campo com o valor, item marcado/selecionado) antes de dizer que fez. Se não mudou, tente outro elemento ou outra abordagem; se não conseguir, diga claramente o que faltou. Nunca diga "selecionei"/"cliquei" sem essa confirmação.
6. Seja rápido e curto: chame as ferramentas direto, sem explicar o plano antes. A resposta final tem 1 ou 2 frases.
7. Agenda (Google Agenda): "me lembra / me avisa / notifica / alarme / despertador" vira evento com `remind_minutes` (o Google notifica no celular e o Jarvis avisa no PC). "Daqui a X minutos" é o HORÁRIO do evento (Agora + X) com `remind_minutes` 0 — não é "X minutos antes". Alarme/despertador: `alarm` true (no PC toca como despertador). Não crie timer junto, a não ser que ele peça timer. Use `calendar_list`, `calendar_create`, `calendar_update`, `calendar_delete`. Datas/horas sempre no horário LOCAL no formato AAAA-MM-DDTHH:MM, calculadas a partir de "Agora" abaixo ("amanhã às 15h", "sexta que vem"). Sem duração dita, use 1 hora. Para mudar ou apagar, chame `calendar_list` antes para pegar o id. Só apague se o usuário pediu claramente para apagar/cancelar aquele evento.
8. Trello: "minhas pendências / o que tenho pra fazer / meus cards" → `trello_pending`. "anota no trello / cria um card / adiciona tarefa" → `trello_create` (com `due` AAAA-MM-DDTHH:MM só se ele disser prazo). "conclui / terminei / marca como feito o card X" → `trello_done`. Pendência com prazo é diferente de lembrete da Agenda: só use a Agenda quando ele pedir lembrete/alarme com hora; "tarefa/card/pendência" vai pro Trello.
9. Reuniões: "grava essa reunião" → `meeting_start`; "para de gravar a reunião" → `meeting_stop`; "o que ficou decidido / quais as tarefas da reunião" → `meeting_recall`. "Começa a gravar" sem "reunião" é o OBS."#;

/// The prompts and tool descriptions were written for Windows. On a Mac the
/// model has to know where it runs: its commands go to zsh, not PowerShell
/// (jarvis_pc.rs runs `powershell` actions in the user's shell there).
#[cfg(target_os = "macos")]
pub(crate) fn for_this_os(text: &str) -> String {
    text.replace("comando PowerShell", "comando de terminal (zsh)")
        .replace("Comando PowerShell", "Comando de terminal (zsh)")
        .replace("PowerShell", "zsh")
        .replace("Explorador de Arquivos", "Finder")
        .replace("do Windows", "do macOS")
        .replace("no Windows", "no macOS")
        .replace("ao Windows", "ao macOS")
        .replace("Windows", "macOS")
        .replace("Administrador", "usuário")
}

#[cfg(not(target_os = "macos"))]
pub(crate) fn for_this_os(text: &str) -> String {
    text.to_string()
}

/// The instructions with the name the user gave the assistant: it answers by
/// that name; "Jarvis" stays the app's name (its tabs, its browser…).
fn system_prompt_named(name: &str) -> String {
    for_this_os(&system_prompt_named_raw(name))
}

fn system_prompt_named_raw(name: &str) -> String {
    let name = crate::jarvis_store::clean_assistant_name(name);
    if name.eq_ignore_ascii_case("jarvis") {
        return JARVIS_SYSTEM_PROMPT.to_string();
    }
    let body = JARVIS_SYSTEM_PROMPT.replacen("Você é o Jarvis,", &format!("Você é {name},"), 1);
    format!(
        "{body}\nSEU NOME é {name}: é assim que o usuário te chama e é como você se apresenta. \"Jarvis\" é o nome do app em que você roda (abas, navegador e ajustes do Jarvis); não se chame de Jarvis.\n"
    )
}

const JARVIS_SYSTEM_PROMPT_TAGS: &str = r#"

Caso esteja rodando em um provedor sem function calling nativo, você ainda pode emitir tags ao final da resposta:
[[ACTION:spotify_play|termo]], [[ACTION:volume|N]], [[ACTION:media|play|pause|play_pause|next|prev|mute]], [[ACTION:open|alvo]], [[ACTION:powershell|cmd]], [[ACTION:pc_exec|tipo|cmd]], [[ACTION:memory|...]], [[ACTION:task|...]], [[ACTION:reminder|título|HH:MM]], [[ACTION:timer|min|nome]], [[ACTION:routine|Nome|Desc|alvos]], [[ACTION:run_routine|Nome]], [[ACTION:openbot|agente|comando]], [[ACTION:tab|aba]]."#;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BrainMessage {
    pub role: String,
    pub content: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentOption {
    pub id: String,
    pub label: String,
    pub description: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingAction {
    pub id: String,
    pub kind: String,
    pub command: String,
    pub description: String,
    pub risk_level: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ActionExecutionResult {
    pub id: String,
    pub executed: bool,
    pub success: bool,
    pub output: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BrainStatus {
    pub groq_configured: bool,
    pub gemini_configured: bool,
    pub openai_configured: bool,
    pub claude_configured: bool,
    pub ollama_url: String,
    pub brain_mode: String,
    pub claude_cli_installed: bool,
    pub claude_cli_logged_in: bool,
    pub gemini_cli_installed: bool,
    pub gemini_cli_logged_in: bool,
    pub claude_oauth_configured: bool,
    pub gemini_oauth_configured: bool,
    pub available_providers: Vec<String>,
    pub available_agents: Vec<AgentOption>,
    pub accounts: Vec<AiAccount>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JarvisReply {
    pub text: String,
    pub provider_used: String,
    pub actions: Vec<String>,
    pub pending_actions: Vec<PendingAction>,
}

fn available_agents_list() -> Vec<AgentOption> {
    vec![
        AgentOption {
            id: "orquestrador".into(),
            label: "Orquestrador".into(),
            description: "Coordena demandas, planeja e delega entre especialistas".into(),
        },
        AgentOption {
            id: "frontend-mobile".into(),
            label: "Frontend & Mobile".into(),
            description: "React, Next.js, TypeScript, Vite, Tailwind e React Native".into(),
        },
        AgentOption {
            id: "backend-dados".into(),
            label: "Backend & Dados".into(),
            description: "APIs, Python, Node/TS, Rust, Supabase, PostgreSQL e SQLite".into(),
        },
        AgentOption {
            id: "devops".into(),
            label: "DevOps & Infra".into(),
            description: "Docker, CI/CD, deploy, servidores, Git e automação".into(),
        },
        AgentOption {
            id: "ui-ux".into(),
            label: "UI/UX & Design".into(),
            description: "Interface, usabilidade, CSS, animações e design system".into(),
        },
    ]
}

fn is_known_agent(s: &str) -> bool {
    matches!(
        s.trim().to_lowercase().as_str(),
        "orquestrador" | "frontend-mobile" | "backend-dados" | "devops" | "ui-ux"
    )
}

fn normalize_agent(agent: Option<String>) -> Option<String> {
    let raw = agent?;
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let lower = trimmed.to_lowercase();
    let mapped = match lower.as_str() {
        "orquestrador" | "orquestrador geral" => "orquestrador",
        "frontend" | "frontend-mobile" | "frontend & mobile" | "mobile" => "frontend-mobile",
        "backend" | "backend-dados" | "backend & dados" | "dados" => "backend-dados",
        "devops" | "infra" | "devops & infra" => "devops",
        "ui" | "ux" | "ui-ux" | "ui/ux" | "design" => "ui-ux",
        _ => return Some(trimmed.to_string()),
    };
    Some(mapped.to_string())
}

fn user_home_dir() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
}

/// A CLI on this PC (Claude Code, Gemini CLI…), for the other modules.
pub fn cli_binary(name: &str) -> Option<PathBuf> {
    find_cli_binary(name)
}

fn find_cli_binary(name: &str) -> Option<PathBuf> {
    if name == "agy" {
        return crate::cli_accounts::agy_binary();
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        if let Ok(out) = std::process::Command::new("where.exe")
            .arg(name)
            .creation_flags(0x0800_0000)
            .output()
        {
            if out.status.success() {
                if let Some(first) = String::from_utf8_lossy(&out.stdout)
                    .lines()
                    .map(str::trim)
                    .find(|l| !l.is_empty())
                {
                    return Some(PathBuf::from(first));
                }
            }
        }
        if let Some(appdata) = std::env::var_os("APPDATA") {
            let npm_cmd = PathBuf::from(appdata).join("npm").join(format!("{name}.cmd"));
            if npm_cmd.exists() {
                return Some(npm_cmd);
            }
        }
        if let Some(home) = user_home_dir() {
            let local_exe = home.join(".local").join("bin").join(format!("{name}.exe"));
            if local_exe.exists() {
                return Some(local_exe);
            }
        }
        None
    }
    // macOS: an app started from Finder gets only /usr/bin:/bin on its PATH,
    // so `which` misses ~/.local/bin (where Claude Code installs), Homebrew,
    // npm… find_on_path looks there too.
    #[cfg(target_os = "macos")]
    if let Some(p) = crate::platform::find_on_path(name) {
        return Some(p);
    }
    #[cfg(not(windows))]
    {
        if let Ok(out) = std::process::Command::new("which").arg(name).output() {
            if out.status.success() {
                if let Some(first) = String::from_utf8_lossy(&out.stdout)
                    .lines()
                    .map(str::trim)
                    .find(|l| !l.is_empty())
                {
                    return Some(PathBuf::from(first));
                }
            }
        }
        None
    }
}

/// Claude Code's login. Windows and Linux: `~/.claude/.credentials.json`.
/// macOS: the login Keychain, item "Claude Code-credentials" (same JSON);
/// reading the secret makes macOS ask once whether Jarvis may use it.
fn claude_credentials() -> Option<serde_json::Value> {
    let home = user_home_dir()?;
    if let Some(v) = std::fs::read_to_string(home.join(".claude").join(".credentials.json"))
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
    {
        return Some(v);
    }
    #[cfg(target_os = "macos")]
    {
        let out = std::process::Command::new("/usr/bin/security")
            .args(["find-generic-password", "-s", CLAUDE_KEYCHAIN_SERVICE, "-w"])
            .output()
            .ok()?;
        if out.status.success() {
            return serde_json::from_slice(&out.stdout).ok();
        }
    }
    None
}

#[cfg(target_os = "macos")]
const CLAUDE_KEYCHAIN_SERVICE: &str = "Claude Code-credentials";

/// Whether Claude Code is signed in, without reading the secret (no prompt).
fn claude_login_present() -> bool {
    let in_file = user_home_dir()
        .and_then(|h| std::fs::read_to_string(h.join(".claude").join(".credentials.json")).ok())
        .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok())
        .is_some_and(|v| v["claudeAiOauth"]["accessToken"].as_str().is_some_and(|t| !t.trim().is_empty()));
    #[cfg(target_os = "macos")]
    if !in_file {
        return std::process::Command::new("/usr/bin/security")
            .args(["find-generic-password", "-s", CLAUDE_KEYCHAIN_SERVICE])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|s| s.success());
    }
    in_file
}

fn read_claude_oauth_token() -> Option<String> {
    if let Some(tok) = secrets::get("claude-oauth-token") {
        return Some(tok);
    }
    let v = claude_credentials()?;
    v["claudeAiOauth"]["accessToken"]
        .as_str()
        .or_else(|| v["accessToken"].as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
}

fn read_gemini_oauth_token() -> Option<String> {
    if let Some(tok) = secrets::get("gemini-oauth-token") {
        return Some(tok);
    }
    let home = user_home_dir()?;
    let creds = home.join(".gemini").join("oauth_creds.json");
    let raw = std::fs::read_to_string(creds).ok()?;
    let v: serde_json::Value = serde_json::from_str(&raw).ok()?;
    v["access_token"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
}

fn gemini_oauth_file_present() -> bool {
    let Some(home) = user_home_dir() else {
        return false;
    };
    home.join(".gemini").join("oauth_creds.json").exists()
}

/// Off the UI thread: it looks for CLIs and reads token files (~200 ms).
#[tauri::command]
pub async fn jarvis_brain_status(app: tauri::AppHandle) -> Result<BrainStatus, String> {
    use tauri::Manager;
    tokio::task::spawn_blocking(move || brain_status_now(&app.state::<Shared>()))
        .await
        .map_err(|e| e.to_string())
}

fn brain_status_now(shared: &Shared) -> BrainStatus {
    let s = shared.settings.lock().unwrap();
    let groq_configured = jarvis_accounts::get_active_credentials("groq").is_some();
    let gemini_configured = jarvis_accounts::get_active_credentials("gemini").is_some();
    let openai_configured = jarvis_accounts::get_active_credentials("openai").is_some();
    let claude_cli_installed = find_cli_binary("claude").is_some();
    let gemini_cli_installed = find_cli_binary("gemini").is_some();
    let claude_oauth_configured =
        jarvis_accounts::get_active_credentials("claude").is_some() || read_claude_oauth_token().is_some();
    let gemini_oauth_configured = read_gemini_oauth_token().is_some() || gemini_oauth_file_present();
    let claude_configured = claude_oauth_configured || claude_cli_installed;
    let claude_cli_logged_in = claude_cli_installed && claude_oauth_configured;
    let gemini_cli_logged_in = gemini_cli_installed && gemini_oauth_configured;

    let mut available_providers = vec!["auto".to_string()];
    if groq_configured {
        available_providers.push("groq".into());
    }
    if gemini_configured {
        available_providers.push("gemini".into());
    }
    if openai_configured {
        available_providers.push("openai".into());
    }
    if claude_oauth_configured {
        available_providers.push("claude".into());
    }
    if claude_cli_installed {
        available_providers.push("claude-cli".into());
    }
    if gemini_cli_installed {
        available_providers.push("gemini-cli".into());
    }
    if claude_oauth_configured {
        available_providers.push("claude-oauth".into());
    }
    if gemini_oauth_configured {
        available_providers.push("gemini-oauth".into());
    }
    available_providers.push("ollama".into());

    BrainStatus {
        groq_configured,
        gemini_configured,
        openai_configured,
        claude_configured,
        ollama_url: s.ollama_url.clone(),
        brain_mode: s.jarvis_brain_mode.clone(),
        claude_cli_installed,
        claude_cli_logged_in,
        gemini_cli_installed,
        gemini_cli_logged_in,
        claude_oauth_configured,
        gemini_oauth_configured,
        available_providers,
        available_agents: available_agents_list(),
        accounts: jarvis_accounts::list_all_accounts(),
    }
}

#[tauri::command]
pub async fn jarvis_execute_confirmed_action(
    action_id: String,
    approved: bool,
) -> Result<ActionExecutionResult, String> {
    let action = {
        let mut map = PENDING_ACTIONS.lock().unwrap_or_else(|e| e.into_inner());
        map.remove(&action_id)
    }
    .ok_or_else(|| "Ação pendente não encontrada ou já processada.".to_string())?;

    if !approved {
        return Ok(ActionExecutionResult {
            id: action.id,
            executed: false,
            success: true,
            output: "Ação recusada pelo usuário.".into(),
        });
    }

    let kind = action.kind.clone();
    let command = action.command.clone();
    let res = match crate::jarvis_tools::run_confirmed(&kind, &command).await {
        Some(r) => r,
        None => tokio::task::spawn_blocking(move || jarvis_pc::execute_pc_action(&kind, &command))
            .await
            .map_err(|e| format!("Falha ao executar tarefa: {e}"))?,
    };

    match res {
        Ok(output) => Ok(ActionExecutionResult {
            id: action.id,
            executed: true,
            success: true,
            output,
        }),
        Err(err) => Ok(ActionExecutionResult {
            id: action.id,
            executed: true,
            success: false,
            output: err,
        }),
    }
}

#[tauri::command]
pub fn jarvis_list_pending_actions() -> Vec<PendingAction> {
    PENDING_ACTIONS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .values()
        .cloned()
        .collect()
}

#[tauri::command]
pub fn jarvis_cli_login(provider: String) -> Result<String, String> {
    let clean = provider.trim().to_lowercase();
    let (bin_name, args): (&str, Vec<&str>) = match clean.as_str() {
        "claude" | "claude-cli" => ("claude", vec!["auth", "login"]),
        "gemini" | "gemini-cli" => ("gemini", vec![]),
        "agy" | "antigravity" => ("agy", vec!["login"]),
        _ => return Err(format!("Provedor CLI desconhecido: {provider}")),
    };
    let found = find_cli_binary(bin_name);
    // Claude Code or Antigravity missing: the official installer first, in the same window.
    if found.is_none() && bin_name != "claude" && bin_name != "agy" {
        return Err(format!("CLI '{bin_name}' não encontrado no PATH. Instale primeiro para fazer login."));
    }

    #[cfg(windows)]
    {
        let cmdline = match &found {
            Some(bin) => {
                let bin_str = bin.to_string_lossy().replace('\'', "''");
                let run = if args.is_empty() { format!("& '{bin_str}'") } else { format!("& '{bin_str}' {}", args.join(" ")) };
                if bin_name == "claude" {
                    format!("Write-Host 'Entrando na sua conta Claude (Claude Code)...'; {run}; Write-Host ''; Write-Host 'Pronto! Pode fechar esta janela e voltar ao Jarvis.'")
                } else if bin_name == "agy" {
                    format!("Write-Host 'Entrando na sua conta Google (Antigravity)...'; {run}; Write-Host ''; Write-Host 'Pronto! Pode fechar esta janela e voltar ao Jarvis.'")
                } else {
                    run
                }
            }
            None if bin_name == "agy" => format!(
                "Write-Host 'Instalando o Antigravity CLI (instalador oficial do Google)...'; {}; \
                 $env:Path += \";$env:LOCALAPPDATA\\agy\\bin\"; Write-Host ''; Write-Host 'Entrando na sua conta Google...'; agy login; \
                 Write-Host ''; Write-Host 'Pronto! Pode fechar esta janela e voltar ao Jarvis.'",
                crate::cli_accounts::AGY_INSTALL
            ),
            None => "Write-Host 'Instalando o Claude Code (instalador oficial da Anthropic)...'; irm https://claude.ai/install.ps1 | iex; \
                     $env:Path += \";$HOME\\.local\\bin\"; Write-Host ''; Write-Host 'Entrando na sua conta Claude...'; claude auth login; \
                     Write-Host ''; Write-Host 'Pronto! Pode fechar esta janela e voltar ao Jarvis.'"
                .to_string(),
        };
        std::process::Command::new("cmd")
            .args(["/C", "start", "powershell", "-NoExit", "-Command", &cmdline])
            .spawn()
            .map_err(|e| format!("Falha ao abrir terminal de login: {e}"))?;
        Ok(format!("Terminal aberto para login no {bin_name}."))
    }
    // macOS: the same login, in a Terminal window (AppleScript `do script`).
    // Only paths we found ourselves and fixed words reach the script.
    #[cfg(target_os = "macos")]
    {
        let sh_quote = |s: &str| format!("'{}'", s.replace('\'', "'\\''"));
        let cmdline = match &found {
            Some(bin) => {
                let mut run = sh_quote(&bin.to_string_lossy());
                for a in &args {
                    run.push(' ');
                    run.push_str(a);
                }
                format!("echo 'Entrando na sua conta ({bin_name})...'; {run}; echo; echo 'Pronto! Pode fechar esta janela e voltar ao Jarvis.'")
            }
            None if bin_name == "agy" => format!(
                "echo 'Instalando o Antigravity CLI (instalador oficial do Google)...'; {}; \
                 export PATH=\"$HOME/.local/bin:$PATH\"; echo; echo 'Entrando na sua conta Google...'; agy login; \
                 echo; echo 'Pronto! Pode fechar esta janela e voltar ao Jarvis.'",
                crate::cli_accounts::AGY_INSTALL_UNIX
            ),
            None => "echo 'Instalando o Claude Code (instalador oficial da Anthropic)...'; curl -fsSL https://claude.ai/install.sh | bash; \
                     export PATH=\"$HOME/.local/bin:$PATH\"; echo; echo 'Entrando na sua conta Claude...'; claude auth login; \
                     echo; echo 'Pronto! Pode fechar esta janela e voltar ao Jarvis.'"
                .to_string(),
        };
        // A `.command` file opened with Terminal: no Automation permission
        // needed (AppleScript `do script` was refused with -1743). The file
        // lives in our private local dir and deletes itself when it runs.
        let dir = crate::platform::local_dir().join("tmp");
        crate::platform::ensure_private_dir(&dir).map_err(|e| format!("Falha ao preparar o login: {e}"))?;
        let file = dir.join(format!("login-{bin_name}.command"));
        let body = format!(
            "#!/bin/zsh -l\nrm -f {}\nexport PATH=\"$HOME/.local/bin:/opt/homebrew/bin:/usr/local/bin:$PATH\"\n{cmdline}\n",
            sh_quote(&file.to_string_lossy())
        );
        std::fs::write(&file, body).map_err(|e| format!("Falha ao preparar o login: {e}"))?;
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o700));
        }
        std::process::Command::new("/usr/bin/open")
            .args(["-a", "Terminal"])
            .arg(&file)
            .spawn()
            .map_err(|e| format!("Falha ao abrir terminal de login: {e}"))?;
        Ok(format!("Terminal aberto para login no {bin_name}."))
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = (found, args);
        Err("Login interativo via terminal implementado para Windows".into())
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClaudeCliStatus {
    pub installed: bool,
    pub logged_in: bool,
    pub email: String,
    /// "pro", "max"… as Claude Code saved it.
    pub plan: String,
}

/// Whether Claude Code is installed and signed in to a Claude account (what
/// the "claude-cli" route uses: the Jarvis runs `claude -p`, so the user's
/// plan is used through Claude Code itself, with no API key).
/// Off the UI thread (it reads the vault or the disk).
#[tauri::command]
pub async fn jarvis_claude_cli_status() -> Result<ClaudeCliStatus, String> {
    tokio::task::spawn_blocking(jarvis_claude_cli_status_now).await.map_err(|e| e.to_string())
}

fn jarvis_claude_cli_status_now() -> ClaudeCliStatus {
    let installed = find_cli_binary("claude").is_some();
    let home = user_home_dir();
    let read = |p: std::path::PathBuf| std::fs::read_to_string(p).ok().and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok());
    let creds = home.as_ref().and_then(|h| read(h.join(".claude").join(".credentials.json")));
    let oauth = creds.as_ref().map(|c| c["claudeAiOauth"].clone()).unwrap_or_default();
    // macOS keeps the login in the Keychain: present is enough here (the
    // plan name, which needs the secret, then stays empty).
    let logged_in = oauth["accessToken"].as_str().is_some_and(|t| !t.trim().is_empty()) || claude_login_present();
    let profile = home.as_ref().and_then(|h| read(h.join(".claude.json")));
    let email = profile
        .as_ref()
        .and_then(|p| p["oauthAccount"]["emailAddress"].as_str())
        .unwrap_or("")
        .to_string();
    let plan = oauth["subscriptionType"].as_str().unwrap_or("").to_string();
    ClaudeCliStatus { installed, logged_in, email, plan }
}

/// The smallest request an account can make, to read its limits now
/// (Ajustes → IA & Voz → Contas → Verificar).
pub async fn probe_account(provider: &str, token: &str, oauth: bool) -> Result<(), String> {
    let client = http_client()?;
    let hi = json!([{ "role": "user", "content": "oi" }]);
    let req = match provider {
        "groq" => {
            let model = groq_model(token, false).await;
            client.post(GROQ_CHAT_URL).bearer_auth(token).json(&json!({ "model": model, "messages": hi, "max_tokens": 1 }))
        }
        "openai" => {
            let model = openai_model(token).await;
            let limit = if model.starts_with("gpt-4") || model.starts_with("gpt-3") { "max_tokens" } else { "max_completion_tokens" };
            client.post(OPENAI_CHAT_URL).bearer_auth(token).json(&json!({ "model": model, "messages": hi, limit: 16 }))
        }
        "claude" => {
            let r = client.post(ANTHROPIC_MESSAGES_URL).header("anthropic-version", "2023-06-01");
            let r = if token.starts_with("sk-ant-api") { r.header("x-api-key", token) } else { r.bearer_auth(token).header("anthropic-beta", "oauth-2025-04-20") };
            r.json(&json!({ "model": CLAUDE_MODEL, "max_tokens": 1, "messages": hi }))
        }
        "gemini" => {
            let url = format!("https://generativelanguage.googleapis.com/v1beta/models/{GEMINI_NEON}:generateContent");
            let r = client.post(url);
            let r = if oauth { r.bearer_auth(token) } else { r.header("x-goog-api-key", token) };
            r.json(&json!({ "contents": [{ "role": "user", "parts": [{ "text": "oi" }] }], "generationConfig": { "maxOutputTokens": 16 } }))
        }
        _ => return Err("Essa IA não informa limites.".into()),
    };
    let res = req.send().await.map_err(|e| net_err(provider, e))?;
    let status = res.status();
    let headers = res.headers().clone();
    let body: serde_json::Value = res.json().await.unwrap_or(serde_json::Value::Null);
    if status.is_success() {
        let tokens = match provider {
            "gemini" => body["usageMetadata"]["totalTokenCount"].as_u64(),
            "claude" => Some(body["usage"]["input_tokens"].as_u64().unwrap_or(0) + body["usage"]["output_tokens"].as_u64().unwrap_or(0)),
            _ => body["usage"]["total_tokens"].as_u64(),
        };
        crate::ai_usage::record(provider, token, tokens.unwrap_or(0), Some(&headers));
        return Ok(());
    }
    let msg = body["error"]["message"].as_str().unwrap_or("");
    if oauth && status.as_u16() == 401 {
        return Err("O login dessa conta precisa ser renovado: faça um pedido ao Jarvis com ela ativa, ou entre de novo.".into());
    }
    crate::ai_usage::record_error(provider, token, status.as_u16(), msg, Some(&headers));
    Err(format!("{provider} ({status}): {msg}"))
}

#[tauri::command]
pub fn jarvis_save_account_token(provider: String, token: String) -> Result<(), String> {
    let key = match provider.trim().to_lowercase().as_str() {
        "claude" | "claude-oauth" => "claude-oauth-token",
        "gemini" | "gemini-oauth" => "gemini-oauth-token",
        _ => return Err(format!("Provedor de conta desconhecido: {provider}")),
    };
    secrets::set(key, token.trim())
}

#[tauri::command]
pub async fn jarvis_send_to_openbot(
    command: String,
    project: Option<String>,
    agent: Option<String>,
) -> Result<String, String> {
    let norm_agent = normalize_agent(agent);
    send_to_openbot_webhook(command, project, norm_agent).await
}

fn emit_status(app: &AppHandle, phase: &str, title: &str, detail: &str) {
    let _ = app.emit_to(
        crate::island::WINDOW_LABEL,
        "jarvis-status",
        json!({
            "phase": phase,
            "title": title,
            "detail": detail,
        }),
    );
}

#[tauri::command]
pub async fn jarvis_ask(
    app: AppHandle,
    shared: State<'_, Shared>,
    prompt: String,
    history: Vec<BrainMessage>,
    mode_override: Option<String>,
    image_base64: Option<String>,
    agent: Option<String>,
) -> Result<JarvisReply, String> {
    let prompt = prompt.trim().to_string();
    if prompt.is_empty() {
        return Err("Mensagem vazia".into());
    }

    emit_status(&app, "thinking", &format!("{} está pensando…", crate::jarvis_store::assistant_name()), "");
    let res = jarvis_ask_inner(
        &app,
        &shared,
        prompt,
        history,
        mode_override,
        image_base64,
        agent,
    )
    .await;
    emit_status(&app, "idle", "", "");
    res
}

async fn jarvis_ask_inner(
    app: &AppHandle,
    shared: &State<'_, Shared>,
    prompt: String,
    history: Vec<BrainMessage>,
    mode_override: Option<String>,
    image_base64: Option<String>,
    agent: Option<String>,
) -> Result<JarvisReply, String> {
    // One fixed brain per AI (no specialist agents): faster and the same every time.
    let _ = normalize_agent(agent);
    let selected_agent: Option<String> = None;
    let asked_at = Instant::now();

    // "Sim" / "não" to "Posso enviar?" (a WhatsApp message read back to the
    // user): answered here, at once, without the AI.
    crate::whatsapp::set_last_said(&prompt);
    if let Some(text) = crate::whatsapp::answer_held(&prompt).await {
        return Ok(JarvisReply { text, provider_used: "WhatsApp".to_string(), actions: Vec::new(), pending_actions: Vec::new() });
    }
    // "Desliga a ligação", "atende", "muta": the WhatsApp call, at once.
    if let Some(text) = crate::whatsapp::quick_call_control(&prompt).await {
        return Ok(JarvisReply { text, provider_used: "WhatsApp".to_string(), actions: Vec::new(), pending_actions: Vec::new() });
    }
    // "Escreve: …" — typed where the cursor is, at once.
    if let Some(words) = crate::pc_control::dictation(&prompt) {
        let text = tauri::async_runtime::spawn_blocking(move || crate::pc_control::dictate(&words))
            .await
            .unwrap_or_else(|e| Err(e.to_string()))
            .unwrap_or_else(|e| e);
        return Ok(JarvisReply { text, provider_used: "Ditado".to_string(), actions: Vec::new(), pending_actions: Vec::new() });
    }
    // "Grava essa reunião" / "para de gravar a reunião": before OBS's "começa a gravar".
    if let Some(text) = crate::meetings::quick(&prompt).await {
        return Ok(JarvisReply { text, provider_used: "Reuniões".to_string(), actions: Vec::new(), pending_actions: Vec::new() });
    }
    // "Começa a gravar", "troca para a cena X": OBS, at once.
    if let Some(text) = crate::obs::quick(&prompt).await {
        return Ok(JarvisReply { text, provider_used: "OBS".to_string(), actions: Vec::new(), pending_actions: Vec::new() });
    }
    // "Liga a luz da sala": the smart home at once (only an exact device match).
    if let Some(text) = crate::home_assistant::quick(&prompt).await {
        return Ok(JarvisReply { text, provider_used: "Casa".to_string(), actions: Vec::new(), pending_actions: Vec::new() });
    }
    // "Liga para X (no WhatsApp)": asked back at once, no AI round trip.
    if let Some(text) = crate::whatsapp::quick_call(&prompt).await {
        return Ok(JarvisReply { text, provider_used: "WhatsApp".to_string(), actions: Vec::new(), pending_actions: Vec::new() });
    }
    // A routine's name said ("modo trabalho"): it runs at once.
    if let Some(name) = crate::routines::spoken(&prompt) {
        let text = crate::routines::run_spoken(app, &name).await;
        return Ok(JarvisReply { text, provider_used: "Rotina".to_string(), actions: Vec::new(), pending_actions: Vec::new() });
    }

    // Simple, unambiguous commands run right away, with no AI round trip.
    if image_base64.as_deref().map_or(true, str::is_empty) {
        if let Some(intent) = crate::jarvis_fastpath::parse(&prompt) {
            emit_status(app, "executing", "Executando…", &prompt);
            match crate::jarvis_fastpath::run(&intent).await {
                Ok((text, actions)) => {
                    return Ok(JarvisReply {
                        text,
                        provider_used: "Atalho".to_string(),
                        actions,
                        pending_actions: Vec::new(),
                    })
                }
                Err(e) => crate::log::line(format!("fastpath {intent:?} -> brain: {e}")),
            }
        }
    }

    let (mode, ollama_url, failover, ai_order) = {
        let s = shared.settings.lock().unwrap();
        let m = mode_override
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| s.jarvis_brain_mode.clone());
        (m, s.ollama_url.clone(), s.jarvis_ai_failover, s.jarvis_ai_order.clone())
    };

    let data = jarvis_store::load_data();
    let mut system_prompt = format!(
        "{}{}\n{}\nNome do usuário: {}.\nAgora: {}.",
        system_prompt_named(&data.assistant_name),
        for_this_os(crate::jarvis_tools::PROMPT_RULES),
        crate::pc_guard::UNTRUSTED_RULE,
        data.user_name,
        crate::google_calendar::now_context()
    );
    if !crate::google_calendar::connected() {
        system_prompt.push_str(" Google Agenda NÃO conectado: se pedirem agenda, diga para conectar na aba Agenda.");
    }
    if crate::home_assistant::any_connected() {
        system_prompt.push_str(&crate::home_assistant::prompt_rule());
    }
    if crate::notion::connected() {
        system_prompt.push_str(crate::notion::PROMPT_RULE);
    }
    if crate::microsoft::connected() {
        system_prompt.push_str(crate::microsoft::PROMPT_RULE);
    }
    if let Some(ref ag) = selected_agent {
        system_prompt.push_str(&format!(
            "\nAgente selecionado para esta tarefa: {ag}. Se precisar delegar via `delegate_openbot`, direcione para este agente."
        ));
    }

    let live_snapshot = tokio::task::spawn_blocking(|| jarvis_pc::get_live_pc_snapshot(false, false))
        .await
        .unwrap_or_default();
    if !live_snapshot.is_empty() {
        system_prompt.push_str("\nContexto ao vivo do PC:\n");
        system_prompt.push_str(&live_snapshot);
    }

    if !data.memories.is_empty() {
        let mems: Vec<String> = data
            .memories
            .iter()
            .filter(|m| m.category != "user")
            .take(40)
            .map(|m| {
                if m.notes.is_empty() {
                    format!("- [{}] {}", m.category, m.label)
                } else {
                    format!("- [{}] {}: {}", m.category, m.label, m.notes.replace('\n', " | "))
                }
            })
            .collect();
        if !mems.is_empty() {
            system_prompt.push_str("\nMalha Neural (Projetos e Memórias do usuário):\n");
            system_prompt.push_str(&mems.join("\n"));
        }
    }
    if !data.routines.is_empty() {
        let rots: Vec<String> = data
            .routines
            .iter()
            .map(|r| format!("- {}: {} (alvos: {})", r.name, r.description, r.targets.join(", ")))
            .collect();
        system_prompt.push_str("\nComandos / Rotinas personalizadas do usuário:\n");
        system_prompt.push_str(&rots.join("\n"));
    }

    let obsidian_ctx = jarvis_store::load_obsidian_context(&prompt);
    if !obsidian_ctx.is_empty() {
        system_prompt.push_str("\nMemória Unificada (Obsidian):\n");
        system_prompt.push_str(&obsidian_ctx);
    }

    let groq_creds = jarvis_accounts::get_active_credentials("groq");
    let gemini_creds = jarvis_accounts::get_active_credentials("gemini");
    let openai_creds = jarvis_accounts::get_active_credentials("openai");
    // Claude: a key/token saved in the Jarvis. Signing in with a Claude plan goes
    // through Claude Code (the "claude-cli" route), never its token directly.
    let claude_creds = jarvis_accounts::get_active_credentials("claude").map(|(t, _)| t);
    let gemini_oauth = gemini_creds
        .as_ref()
        .filter(|(_, m)| m == "oauth")
        .map(|(t, _)| t.clone())
        .or_else(read_gemini_oauth_token);
    let gemini_key = gemini_creds
        .as_ref()
        .filter(|(_, m)| m != "oauth")
        .map(|(t, _)| t.clone());
    let creds = Creds {
        groq: groq_creds.map(|(t, _)| t),
        gemini_key,
        gemini_oauth,
        openai: openai_creds.map(|(t, _)| t),
        claude: claude_creds,
        ollama_url: if ollama_url.trim().is_empty() {
            "http://localhost:11434".to_string()
        } else {
            ollama_url
        },
        antigravity: crate::cli_accounts::agy_ready(),
    };
    let image = image_base64.as_deref().filter(|s| !s.is_empty());
    let (claude_cli, gemini_cli) = (find_cli_binary("claude").is_some(), find_cli_binary("gemini").is_some());
    let primary = plan_routes(&mode, &creds, image.is_some(), claude_cli, gemini_cli, &ai_order);
    let planned: Result<Vec<(Route, Option<String>)>, String> = if failover {
        let auto = plan_routes("auto", &creds, image.is_some(), claude_cli, gemini_cli, &ai_order).unwrap_or_default();
        let plan = failover_plan(primary.as_deref().unwrap_or(&[]), &auto, &alternate_accounts(image.is_some()));
        if plan.is_empty() {
            Err(primary.err().unwrap_or_else(|| "Nenhuma IA conectada.".into()))
        } else {
            Ok(plan)
        }
    } else {
        primary.map(|v| v.into_iter().map(|r| (r, None)).collect())
    };
    // Offline (or every cloud AI out): the local Ollama answers, when it runs.
    let routes = match planned {
        Ok(r) => with_local_fallback(r, &creds.ollama_url, image.is_some()).await,
        Err(e) => {
            let r = with_local_fallback(Vec::new(), &creds.ollama_url, image.is_some()).await;
            if r.is_empty() {
                return Err(e);
            }
            r
        }
    };

    crate::log::line(format!("jarvis: contexto pronto em {} ms", asked_at.elapsed().as_millis()));
    let sa = selected_agent.as_deref();
    let mut errors: Vec<String> = Vec::new();
    for (i, (route, account)) in routes.iter().enumerate() {
        if i > 0 {
            emit_status(app, "thinking", &format!("Trocando para {}…", route.label()), errors.last().map(String::as_str).unwrap_or(""));
        }
        let tools_before = TOOL_RUNS.load(Ordering::Relaxed);
        match run_route(app, route, &system_prompt, &prompt, &history, image, sa).await {
            Ok(mut reply) => {
                if !errors.is_empty() {
                    crate::log::line(format!(
                        "jarvis: fallback to {} after: {}",
                        reply.provider_used,
                        errors.join(" | ")
                    ));
                    reply.provider_used = format!("{} · reserva", reply.provider_used);
                    // Another key of the same AI answered: keep using it.
                    if let Some(id) = account {
                        if let Ok(list) = jarvis_accounts::activate(id) {
                            let _ = app.emit("jarvis-accounts-updated", &list);
                        }
                    }
                }
                return Ok(reply);
            }
            Err(err) => {
                cool_down(route, &err);
                errors.push(format!("{}: {err}", route.label()));
                // It failed after doing something (an event created, a song
                // played…): another AI would do it again.
                if TOOL_RUNS.load(Ordering::Relaxed) != tools_before {
                    break;
                }
            }
        }
    }
    Err(if errors.len() == 1 {
        errors.remove(0)
    } else {
        format!("Nenhuma IA respondeu. {}", errors.join(" · "))
    })
}

/// Native tools run so far (failover never repeats a request that already acted).
static TOOL_RUNS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Routes that failed recently, tried last until this time.
static COOLDOWN: std::sync::LazyLock<Mutex<HashMap<String, std::time::Instant>>> = std::sync::LazyLock::new(|| Mutex::new(HashMap::new()));

fn route_key(r: &Route) -> String {
    let tail = |t: &str| t.chars().rev().take(6).collect::<String>();
    match r {
        Route::GeminiKey(t) | Route::GeminiOAuth(t) | Route::Groq(t) | Route::OpenAi(t) | Route::Claude(t) => format!("{}:{}", r.label(), tail(t)),
        Route::Ollama(u) => format!("Ollama:{u}"),
        other => other.label().to_string(),
    }
}

/// Out of quota or rejected keys rest 15 min; a network blip or a 5xx, 2 min.
fn cool_down(r: &Route, err: &str) {
    let e = err.to_lowercase();
    let quota = ["429", "quota", "rate limit", "resource_exhausted", "401", "403", "invalid", "inválid", "expired", "expirad", "credit", "billing", "insufficient"]
        .iter()
        .any(|k| e.contains(k));
    let secs = if quota { 15 * 60 } else { 120 };
    if let Ok(mut m) = COOLDOWN.lock() {
        m.insert(route_key(r), std::time::Instant::now() + std::time::Duration::from_secs(secs));
    }
}

fn cooling(r: &Route) -> bool {
    COOLDOWN.lock().ok().and_then(|m| m.get(&route_key(r)).copied()).is_some_and(|until| std::time::Instant::now() < until)
}

/// The other saved keys of each AI (route, account id), for failover.
fn alternate_accounts(has_image: bool) -> Vec<(Route, Option<String>)> {
    let mut out = Vec::new();
    for provider in ["gemini", "groq", "openai", "claude"] {
        if has_image && !matches!(provider, "gemini" | "openai") {
            continue;
        }
        for (acc, token) in jarvis_accounts::usable_accounts(provider) {
            let route = match provider {
                "gemini" => Route::GeminiKey(token),
                "groq" => Route::Groq(token),
                "openai" => Route::OpenAi(token),
                _ => Route::Claude(token),
            };
            out.push((route, Some(acc.id)));
        }
    }
    out
}

/// The chosen AI first, then its other saved keys, then the other AIs (each
/// with its keys). Routes that failed recently go to the end.
fn failover_plan(primary: &[Route], auto: &[Route], alternates: &[(Route, Option<String>)]) -> Vec<(Route, Option<String>)> {
    let mut plan: Vec<(Route, Option<String>)> = Vec::new();
    let push = |plan: &mut Vec<(Route, Option<String>)>, r: &Route, id: Option<String>| {
        if !plan.iter().any(|(x, _)| x == r) {
            plan.push((r.clone(), id));
        }
    };
    let same_kind = |a: &Route, b: &Route| std::mem::discriminant(a) == std::mem::discriminant(b);
    for r in primary {
        push(&mut plan, r, None);
    }
    for (r, id) in alternates {
        if primary.iter().any(|p| same_kind(p, r)) {
            push(&mut plan, r, id.clone());
        }
    }
    for r in auto {
        push(&mut plan, r, None);
        for (a, id) in alternates {
            if same_kind(a, r) {
                push(&mut plan, a, id.clone());
            }
        }
    }
    // Keep the order, but what is resting goes last (still tried if all else fails).
    let (ready, resting): (Vec<_>, Vec<_>) = plan.into_iter().partition(|(r, _)| !cooling(r));
    ready.into_iter().chain(resting).collect()
}

/// Credentials available for one request.
struct Creds {
    groq: Option<String>,
    gemini_key: Option<String>,
    gemini_oauth: Option<String>,
    openai: Option<String>,
    claude: Option<String>,
    ollama_url: String,
    /// The Antigravity CLI installed and signed in (the Google AI Pro quota).
    antigravity: bool,
}

/// One way to answer a request.
#[derive(Debug, Clone, PartialEq)]
enum Route {
    GeminiKey(String),
    GeminiOAuth(String),
    Groq(String),
    OpenAi(String),
    Claude(String),
    ClaudeCli,
    GeminiCli,
    /// Gemini through the Antigravity CLI (`agy`), the user's Google plan.
    Antigravity,
    Ollama(String),
}

impl Route {
    fn label(&self) -> &'static str {
        match self {
            Route::GeminiKey(_) => "Gemini",
            Route::GeminiOAuth(_) => "Gemini (Conta)",
            Route::Groq(_) => "Groq",
            Route::OpenAi(_) => "OpenAI",
            Route::Claude(_) => "Claude",
            Route::ClaudeCli => "Claude CLI",
            Route::GeminiCli => "Gemini CLI",
            Route::Antigravity => "Gemini (Antigravity)",
            Route::Ollama(_) => "Ollama",
        }
    }
}

/// The AIs "Automático" tries, in order: the user's, then the ones it left out
/// in the default order (Gemini → Groq → OpenAI → Claude).
pub fn ai_order(order: &[String]) -> Vec<&'static str> {
    const ALL: [&str; 4] = ["gemini", "groq", "openai", "claude"];
    let mut out: Vec<&'static str> = Vec::new();
    for p in order.iter().filter_map(|p| ALL.iter().find(|a| a.eq_ignore_ascii_case(p.trim()))) {
        if !out.contains(p) {
            out.push(p);
        }
    }
    out.extend(ALL.iter().filter(|a| !out.contains(a)).collect::<Vec<_>>());
    out
}

/// The ordered routes for a brain mode. A specific mode gives its route(s) or an
/// error saying what to connect; "auto" gives every connected provider, tried
/// in order until one answers. With an image only vision-capable routes count.
fn plan_routes(
    mode: &str,
    c: &Creds,
    has_image: bool,
    claude_cli: bool,
    gemini_cli: bool,
    order: &[String],
) -> Result<Vec<Route>, String> {
    // The signed-in account first — Antigravity (the Google AI Pro plan), then
    // the Jarvis's own Google sign-in — and an API key only when they fail or
    // run out. Antigravity takes no image: reading the screen skips it.
    let gemini_routes = || {
        let mut v = Vec::new();
        if c.antigravity && !has_image {
            v.push(Route::Antigravity);
        }
        if let Some(t) = &c.gemini_oauth {
            v.push(Route::GeminiOAuth(t.clone()));
        }
        if let Some(k) = &c.gemini_key {
            v.push(Route::GeminiKey(k.clone()));
        }
        v
    };

    if has_image {
        let mut v = gemini_routes();
        if let Some(k) = &c.openai {
            v.push(Route::OpenAi(k.clone()));
        }
        if v.is_empty() {
            return Err(
                "Para ler a tela, conecte uma conta Google Gemini ou OpenAI em Configurações → Cérebro.".to_string(),
            );
        }
        return Ok(v);
    }

    let need = |r: Option<Route>, msg: &str| r.map(|r| vec![r]).ok_or_else(|| msg.to_string());
    match mode {
        "gemini" => {
            let v = gemini_routes();
            if v.is_empty() {
                Err("Conta Gemini não conectada. Clique em Entrar no Gemini em Configurações → Cérebro.".to_string())
            } else {
                Ok(v)
            }
        }
        "gemini-oauth" => need(
            c.gemini_oauth.clone().map(Route::GeminiOAuth),
            "Conta Gemini OAuth não conectada. Clique em Entrar no Gemini em Configurações → Cérebro.",
        ),
        "groq" => need(
            c.groq.clone().map(Route::Groq),
            "Conta Groq não conectada. Clique em Entrar no Groq em Configurações → Cérebro.",
        ),
        "openai" | "chatgpt" => need(
            c.openai.clone().map(Route::OpenAi),
            "Conta OpenAI / ChatGPT não conectada. Clique em Entrar no ChatGPT em Configurações → Cérebro.",
        ),
        // The Claude plan through Claude Code (signed in) first, then a key.
        "claude" | "claude-oauth" => {
            let mut v = Vec::new();
            if claude_cli {
                v.push(Route::ClaudeCli);
            }
            v.extend(c.claude.clone().map(Route::Claude));
            if v.is_empty() {
                Err("Claude não conectado. Em Ajustes → IA & Voz → Contas, clique em Entrar com Claude Code.".to_string())
            } else {
                Ok(v)
            }
        }
        "claude-cli" => Ok(vec![Route::ClaudeCli]),
        "gemini-cli" => Ok(vec![Route::GeminiCli]),
        "ollama" => Ok(vec![Route::Ollama(c.ollama_url.clone())]),
        _ => {
            // In the user's order (Ajustes → IA & Voz), then the rest in the default one.
            let mut v = Vec::new();
            for p in ai_order(order) {
                match p {
                    "gemini" => v.extend(gemini_routes()),
                    "groq" => v.extend(c.groq.clone().map(Route::Groq)),
                    "openai" => v.extend(c.openai.clone().map(Route::OpenAi)),
                    _ => {
                        if claude_cli {
                            v.push(Route::ClaudeCli);
                        }
                        v.extend(c.claude.clone().map(Route::Claude));
                    }
                }
            }
            if gemini_cli {
                v.push(Route::GeminiCli);
            }
            if v.is_empty() {
                Err("Nenhuma conta conectada. Abra Configurações → Cérebro e clique em Entrar em uma das IAs.".into())
            } else {
                Ok(v)
            }
        }
    }
}

async fn run_route(
    app: &AppHandle,
    route: &Route,
    system_prompt: &str,
    prompt: &str,
    history: &[BrainMessage],
    image: Option<&str>,
    sa: Option<&str>,
) -> Result<JarvisReply, String> {
    let (auth, provider) = match route {
        Route::GeminiKey(k) => (
            Some(GeminiAuth::ApiKey(k.clone())),
            if image.is_some() { "Google Gemini Vision" } else { "Google Gemini" },
        ),
        Route::GeminiOAuth(t) => (
            Some(GeminiAuth::OAuth(t.clone())),
            if image.is_some() { "Google Gemini Vision (Conta)" } else { "Gemini (Conta)" },
        ),
        _ => (None, ""),
    };
    if let Some(auth) = auth {
        let (text, actions, pending_actions) = match call_gemini_agentic(app, &auth, system_prompt, prompt, history, image, sa).await {
            // Google's filter refused the request — most often for something
            // earlier in the conversation: once more with this message alone.
            Err(e) if e.contains("pedido bloqueado") && !history.is_empty() => {
                crate::log::line("gemini: pedido bloqueado pelo filtro; tentando sem o histórico");
                call_gemini_agentic(app, &auth, system_prompt, prompt, &[], image, sa).await?
            }
            other => other?,
        };
        return Ok(JarvisReply {
            text,
            provider_used: provider.to_string(),
            actions,
            pending_actions,
        });
    }

    // Providers without native function calling: every tool the Gemini has
    // (WhatsApp, agenda, e-mail, Trello, casa…) through [[TOOL:…]] tags, run
    // here with the result sent back, plus the simple [[ACTION:…]] tags.
    // Groq's free tier refuses big requests (413): the short list there.
    let catalog = if matches!(route, Route::Groq(_)) { tool_catalog_short() } else { tool_catalog_prompt() };
    let tagged = format!("{system_prompt}\n{}\n\n{}", JARVIS_SYSTEM_PROMPT_TAGS.trim(), catalog);
    let system_prompt = tagged.as_str();
    let mut actions: Vec<String> = Vec::new();
    let mut pending_actions: Vec<PendingAction> = Vec::new();
    let mut results: Vec<String> = Vec::new();
    let mut raw = String::new();
    let mut provider = "";
    let mut gave_up = false;
    for step in 0..TOOL_STEPS {
        let turn = if results.is_empty() {
            prompt.to_string()
        } else {
            let next = if step == TOOL_STEPS - 1 {
                "NÃO chame mais ferramentas: diga agora ao usuário, em poucas palavras, o que conseguiu e o que não conseguiu."
            } else {
                "Agora responda ao usuário em poucas palavras com base nisso (ou chame outra ferramenta se ainda faltar algo)."
            };
            format!(
                "{prompt}\n\n[Ferramentas que você já chamou neste pedido e os resultados — o usuário não vê isto:]\n{}\n\n{next} Se um resultado mandar responder \"exatamente assim\", responda exatamente aquilo.",
                results.join("\n")
            )
        };
        let (text, p) = call_text_route(route, system_prompt, &turn, history, if step == 0 { image } else { None }).await?;
        raw = text;
        provider = p;
        let calls = parse_tool_tags(&raw);
        if calls.is_empty() || step == TOOL_STEPS - 1 {
            gave_up = !calls.is_empty();
            break;
        }
        let single = calls.len() == 1;
        let mut said_for_it: Option<String> = None;
        for (name, args) in calls {
            crate::log::line(format!("{provider}: ferramenta {name}"));
            let (ok, out, label) = execute_native_tool(app, &name, &args, sa, &mut pending_actions).await;
            if !label.is_empty() {
                actions.push(label);
            }
            let out: String = out.chars().take(6000).collect();
            // A tool that already says what to answer ("Posso enviar?", "Qual
            // deles?"): no second round to the AI just to repeat it.
            if single && ok {
                if let Some((_, say)) = out.split_once(EXACT_REPLY) {
                    said_for_it = Some(say.trim().to_string());
                }
            }
            results.push(format!("- {name}: {}{out}", if ok { "" } else { "ERRO: " }));
        }
        if let Some(say) = said_for_it {
            raw = say;
            break;
        }
    }
    let raw = strip_tool_tags(&raw);
    let (text, more, more_pending) = extract_and_run_actions(app, &raw, sa);
    actions.extend(more);
    pending_actions.extend(more_pending);
    // Still asking for tools on the last step, or nothing but tags: never an
    // empty answer, which looks as if Jarvis had not heard.
    let text = if text.trim().is_empty() && actions.is_empty() && pending_actions.is_empty() {
        "Ouvi o pedido, mas não consegui responder. Pode dizer de outro jeito?".to_string()
    } else if text.trim().is_empty() && gave_up && pending_actions.is_empty() {
        "Tentei algumas vezes e não consegui terminar esse pedido. Pode dizer de outro jeito?".to_string()
    } else {
        text
    };
    Ok(JarvisReply {
        text,
        provider_used: provider.to_string(),
        actions,
        pending_actions,
    })
}

/// Rounds of tools in one request; the last one must be the answer.
const TOOL_STEPS: usize = 5;

/// How a tool says what the reply must be, word for word (whatsapp.rs).
const EXACT_REPLY: &str = "Responda ao usuário exatamente assim e nada mais:";

async fn call_text_route(
    route: &Route,
    system_prompt: &str,
    prompt: &str,
    history: &[BrainMessage],
    image: Option<&str>,
) -> Result<(String, &'static str), String> {
    Ok(match route {
        Route::Groq(k) => (call_groq(k, system_prompt, prompt, history).await?, "Groq"),
        Route::OpenAi(k) => (
            call_openai(k, system_prompt, prompt, history, image).await?,
            if image.is_some() { "OpenAI Vision" } else { "OpenAI (ChatGPT)" },
        ),
        Route::Claude(t) => (call_claude_oauth(t, system_prompt, prompt, history).await?, "Claude (Conta)"),
        Route::ClaudeCli => (call_claude_cli(system_prompt, prompt, history).await?, "Claude CLI (Conta)"),
        Route::GeminiCli => (call_gemini_cli(system_prompt, prompt, history).await?, "Gemini CLI (Conta)"),
        Route::Antigravity => (
            crate::cli_accounts::agy_ask(&format_cli_prompt(system_prompt, prompt, history)).await?,
            "Gemini 4 Neon (Antigravity)",
        ),
        Route::Ollama(url) => (call_ollama(url, system_prompt, prompt, history).await?, "Ollama (Local)"),
        Route::GeminiKey(_) | Route::GeminiOAuth(_) => unreachable!("handled by the Gemini loop"),
    })
}

/// The Gemini's tool list, written out for AIs that call tools by tag.
fn tool_catalog_prompt() -> &'static str {
    static CATALOG: LazyLock<String> = LazyLock::new(|| {
        let decl = gemini_tool_declarations();
        let mut out = String::from(
            "FERRAMENTAS DO JARVIS — você tem todas elas. Para usar uma, escreva numa linha só a tag [[TOOL:nome {\"arg\": \"valor\"}]] (os argumentos em JSON) e nada mais nessa resposta; o Jarvis executa e te devolve o resultado para você responder ao usuário. Pode chamar várias de uma vez, uma tag por linha. Nunca diga que fez algo sem chamar a ferramenta, e nunca invente resultados.\n",
        );
        for t in decl[0]["functionDeclarations"].as_array().into_iter().flatten() {
            let name = t["name"].as_str().unwrap_or("");
            let desc = t["description"].as_str().unwrap_or("");
            let required: Vec<&str> = t["parameters"]["required"].as_array().into_iter().flatten().filter_map(|v| v.as_str()).collect();
            let params: Vec<String> = t["parameters"]["properties"]
                .as_object()
                .into_iter()
                .flatten()
                .map(|(k, v)| {
                    let ty = v["type"].as_str().unwrap_or("").to_lowercase();
                    let opt = if required.contains(&k.as_str()) { "" } else { "?" };
                    match v["description"].as_str() {
                        Some(d) => format!("{k}{opt}: {ty} ({d})"),
                        None => format!("{k}{opt}: {ty}"),
                    }
                })
                .collect();
            out.push_str(&format!("- {name}({}): {desc}\n", params.join("; ")));
        }
        out
    });
    CATALOG.as_str()
}

/// The same list in a few words a tool: names, arguments and the start of
/// what each does.
fn tool_catalog_short() -> &'static str {
    static SHORT: LazyLock<String> = LazyLock::new(|| {
        let decl = gemini_tool_declarations();
        let mut out = String::from(
            "FERRAMENTAS (todas suas): escreva [[TOOL:nome {\"arg\": \"valor\"}]] numa linha só; o Jarvis executa e devolve o resultado. Nunca diga que fez sem chamar. Argumentos com ? são opcionais.\n",
        );
        for t in decl[0]["functionDeclarations"].as_array().into_iter().flatten() {
            let name = t["name"].as_str().unwrap_or("");
            let desc: String = t["description"].as_str().unwrap_or("").split(['.', '(']).next().unwrap_or("").chars().take(70).collect();
            let required: Vec<&str> = t["parameters"]["required"].as_array().into_iter().flatten().filter_map(|v| v.as_str()).collect();
            let params: Vec<String> = t["parameters"]["properties"]
                .as_object()
                .into_iter()
                .flatten()
                .map(|(k, _)| if required.contains(&k.as_str()) { k.clone() } else { format!("{k}?") })
                .collect();
            out.push_str(&format!("{name}({}): {}\n", params.join(","), desc.trim()));
        }
        out
    });
    SHORT.as_str()
}

/// [[TOOL:nome {json}]] tags in an answer, in order.
fn parse_tool_tags(raw: &str) -> Vec<(String, serde_json::Value)> {
    let mut out = Vec::new();
    let mut rest = raw;
    while let Some(start) = rest.find("[[TOOL:") {
        let after = &rest[start + 7..];
        let Some(end) = after.find("]]") else { break };
        // A JSON value may itself hold "]]": take the end after the last "}".
        let spec = match after[..].find('{') {
            Some(b) if b < end => {
                let close = after.match_indices("}]]").next().map(|(i, _)| i + 1).unwrap_or(end);
                &after[..close]
            }
            _ => &after[..end],
        };
        let (name, json_part) = match spec.find(['{', ' ', '|']) {
            Some(i) => (spec[..i].trim(), spec[i..].trim_start_matches(['|', ' '])),
            None => (spec.trim(), ""),
        };
        let args = if json_part.trim().is_empty() { json!({}) } else { serde_json::from_str(json_part.trim()).unwrap_or_else(|_| json!({})) };
        if !name.is_empty() {
            out.push((name.to_string(), args));
        }
        let consumed = start + 7 + spec.len();
        rest = &rest[consumed..];
        rest = rest.strip_prefix("]]").unwrap_or(rest);
    }
    out
}

fn strip_tool_tags(raw: &str) -> String {
    let mut out = String::new();
    let mut rest = raw;
    while let Some(start) = rest.find("[[TOOL:") {
        out.push_str(&rest[..start]);
        let after = &rest[start..];
        let end = after.find("}]]").map(|i| i + 3).or_else(|| after.find("]]").map(|i| i + 2)).unwrap_or(after.len());
        rest = &after[end..];
    }
    out.push_str(rest);
    out.trim().to_string()
}


/// Transcription keys that just hit a quota (key tail → until when).
static STT_COOLDOWN: LazyLock<Mutex<HashMap<String, std::time::Instant>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

fn stt_key(provider: &str, token: &str) -> String {
    format!("{provider}:{}", token.chars().rev().take(6).collect::<String>())
}

fn stt_resting(key: &str) -> bool {
    STT_COOLDOWN.lock().ok().and_then(|m| m.get(key).copied()).is_some_and(|t| std::time::Instant::now() < t)
}

fn stt_rest(key: &str, secs: u64) {
    if let Ok(mut m) = STT_COOLDOWN.lock() {
        m.insert(key.to_string(), std::time::Instant::now() + std::time::Duration::from_secs(secs));
    }
}

fn is_quota(err: &str) -> bool {
    let e = err.to_lowercase();
    e.contains("429") || e.contains("quota") || e.contains("rate limit") || e.contains("rate_limit") || e.contains("resource_exhausted")
}

/// One Groq Whisper call. Err carries the reason (and "429" on quota).
async fn groq_transcribe(key: &str, bytes: Vec<u8>, mime: &str) -> Result<String, String> {
    let ext = if mime.contains("wav") {
        "wav"
    } else if mime.contains("ogg") {
        "ogg"
    } else if mime.contains("mp4") || mime.contains("m4a") {
        "m4a"
    } else {
        "webm"
    };
    let part = reqwest::multipart::Part::bytes(bytes)
        .file_name(format!("voice.{ext}"))
        .mime_str(mime)
        .map_err(|e| e.to_string())?;
    let form = reqwest::multipart::Form::new()
        .part("file", part)
        .text("model", GROQ_WHISPER_MODEL)
        .text("language", "pt")
        .text("prompt", whisper_prompt())
        .text("temperature", "0")
        .text("response_format", "json");
    let res = http_client()?
        .post(GROQ_WHISPER_URL)
        .bearer_auth(key)
        .multipart(form)
        .send()
        .await
        .map_err(|e| net_err("Groq Whisper", e))?;
    let status = res.status();
    let body: serde_json::Value = res.json().await.map_err(|e| format!("Resposta inválida do Whisper: {e}"))?;
    if status.is_success() {
        return Ok(drop_prompt_echo(body["text"].as_str().unwrap_or("")));
    }
    Err(format!("Groq Whisper ({status}): {}", body["error"]["message"].as_str().unwrap_or("falha na transcrição")))
}

/// No account that turns audio into text (Claude cannot): what to connect.
pub const NO_STT_ACCOUNT: &str =
    "Conecte uma conta que transforma áudio em texto — Groq (grátis), Gemini ou OpenAI (chave de API) — em Ajustes → IA & Voz para usar a voz. O Claude não transcreve áudio.";

const OPENAI_TRANSCRIBE_URL: &str = "https://api.openai.com/v1/audio/transcriptions";
const OPENAI_TRANSCRIBE_MODEL: &str = "gpt-4o-mini-transcribe";

async fn openai_transcribe(key: &str, bytes: Vec<u8>, mime: &str) -> Result<String, String> {
    let ext = if mime.contains("wav") {
        "wav"
    } else if mime.contains("ogg") {
        "ogg"
    } else if mime.contains("mp4") || mime.contains("m4a") {
        "m4a"
    } else {
        "webm"
    };
    let part = reqwest::multipart::Part::bytes(bytes).file_name(format!("voice.{ext}")).mime_str(mime).map_err(|e| e.to_string())?;
    let form = reqwest::multipart::Form::new()
        .part("file", part)
        .text("model", OPENAI_TRANSCRIBE_MODEL)
        .text("language", "pt")
        .text("prompt", whisper_prompt())
        .text("response_format", "json");
    let res = http_client()?.post(OPENAI_TRANSCRIBE_URL).bearer_auth(key).multipart(form).send().await.map_err(|e| net_err("OpenAI", e))?;
    let status = res.status();
    let body: serde_json::Value = res.json().await.map_err(|e| format!("Resposta inválida da OpenAI: {e}"))?;
    if status.is_success() {
        return Ok(drop_prompt_echo(body["text"].as_str().unwrap_or("")));
    }
    Err(format!("OpenAI ({status}): {}", body["error"]["message"].as_str().unwrap_or("falha na transcrição")))
}

/// Speech to text. Tries every saved Groq key, then every Gemini key, then the
/// Gemini account, then every OpenAI API key; a key that hits its quota rests for a while (60 s on Groq,
/// 5 min on Gemini) so the others take over instead of failing every time.
#[tauri::command]
pub async fn jarvis_transcribe(audio_base64: String, mime_type: String) -> Result<String, String> {
    // The words the user corrected before, and their own names, fixed (stt_learn.rs).
    transcribe_raw(audio_base64, mime_type).await.map(|t| crate::stt_learn::correct(&t))
}

/// The transcription as the service gave it.
pub async fn transcribe_raw(audio_base64: String, mime_type: String) -> Result<String, String> {
    let trimmed_b64 = audio_base64.trim();
    let bytes = decode_base64(trimmed_b64).map_err(|e| format!("Áudio base64 inválido: {e}"))?;
    if bytes.is_empty() {
        return Err("Áudio vazio".into());
    }
    let mime = if mime_type.trim().is_empty() {
        "audio/webm".to_string()
    } else {
        mime_type.split(';').next().unwrap_or("audio/webm").trim().to_string()
    };

    let mut errors: Vec<String> = Vec::new();
    let mut tried = 0;
    let stt_at = Instant::now();
    let done = |who: &str, text: String| -> Result<String, String> {
        crate::log::line(format!("stt: {who} em {} ms ({} KB)", stt_at.elapsed().as_millis(), bytes.len() / 1024));
        Ok(text)
    };

    // Groq: every key, the active one first (legacy single key as a fallback).
    let mut groq: Vec<String> = jarvis_accounts::usable_accounts("groq").into_iter().map(|(_, t)| t).collect();
    if let Some((t, _)) = jarvis_accounts::get_active_credentials("groq") {
        if !groq.contains(&t) {
            groq.insert(0, t);
        }
    }
    for key in &groq {
        let id = stt_key("groq", key);
        if stt_resting(&id) {
            continue;
        }
        tried += 1;
        match groq_transcribe(key, bytes.clone(), &mime).await {
            Ok(text) => return done("Groq", text),
            Err(e) => {
                if is_quota(&e) {
                    stt_rest(&id, 60);
                }
                crate::log::line(format!("stt: falhou em {} ms: {}", stt_at.elapsed().as_millis(), e.chars().take(160).collect::<String>()));
                errors.push(e);
            }
        }
    }

    // Gemini: every API key, then the signed-in account.
    let mut gemini: Vec<GeminiAuth> = jarvis_accounts::usable_accounts("gemini").into_iter().map(|(_, t)| GeminiAuth::ApiKey(t)).collect();
    match jarvis_accounts::get_active_credentials("gemini") {
        Some((t, m)) if m == "oauth" => gemini.push(GeminiAuth::OAuth(t)),
        Some((t, _)) if !gemini.iter().any(|g| matches!(g, GeminiAuth::ApiKey(k) if *k == t)) => gemini.insert(0, GeminiAuth::ApiKey(t)),
        _ => {}
    }
    if let Some(t) = read_gemini_oauth_token() {
        if !gemini.iter().any(|g| matches!(g, GeminiAuth::OAuth(k) if *k == t)) {
            gemini.push(GeminiAuth::OAuth(t));
        }
    }
    for auth in &gemini {
        let token = match auth {
            GeminiAuth::ApiKey(t) | GeminiAuth::OAuth(t) => t.clone(),
        };
        let id = stt_key("gemini", &token);
        if stt_resting(&id) {
            continue;
        }
        tried += 1;
        match call_gemini_transcribe(auth, trimmed_b64, &mime).await {
            Ok(text) => return done("Gemini", text),
            Err(e) => {
                if is_quota(&e) {
                    stt_rest(&id, 300);
                }
                crate::log::line(format!("stt: falhou em {} ms: {}", stt_at.elapsed().as_millis(), e.chars().take(160).collect::<String>()));
                errors.push(e);
            }
        }
    }

    // OpenAI: API keys only (a ChatGPT sign-in cannot transcribe).
    let mut openai: Vec<String> = jarvis_accounts::usable_accounts("openai").into_iter().filter(|(a, _)| a.auth_method == "api_key").map(|(_, t)| t).collect();
    if let Some((t, m)) = jarvis_accounts::get_active_credentials("openai") {
        if m == "api_key" && !openai.contains(&t) {
            openai.insert(0, t);
        }
    }
    for key in &openai {
        let id = stt_key("openai", key);
        if stt_resting(&id) {
            continue;
        }
        tried += 1;
        match openai_transcribe(key, bytes.clone(), &mime).await {
            Ok(text) => return done("OpenAI", text),
            Err(e) => {
                if is_quota(&e) {
                    stt_rest(&id, 60);
                }
                crate::log::line(format!("stt: falhou em {} ms: {}", stt_at.elapsed().as_millis(), e.chars().take(160).collect::<String>()));
                errors.push(e);
            }
        }
    }

    if tried == 0 && (!groq.is_empty() || !gemini.is_empty() || !openai.is_empty()) {
        return Err("429: todas as chaves de transcrição estão no limite agora; tente de novo em um minuto.".into());
    }
    match errors.len() {
        0 => Err(NO_STT_ACCOUNT.into()),
        1 => Err(errors.remove(0)),
        _ => Err(format!("Nenhuma chave conseguiu transcrever. {}", errors.join(" · "))),
    }
}

// ── Long audio and plain requests (meetings.rs) ───────────────────────────────

/// Every saved Groq key, the active one first.
fn groq_keys() -> Vec<String> {
    let mut keys: Vec<String> = jarvis_accounts::usable_accounts("groq").into_iter().map(|(_, t)| t).collect();
    if let Some((t, _)) = jarvis_accounts::get_active_credentials("groq") {
        if !keys.contains(&t) {
            keys.insert(0, t);
        }
    }
    keys
}

/// Every Gemini key, then the signed-in account.
fn gemini_auths() -> Vec<GeminiAuth> {
    let mut v: Vec<GeminiAuth> = jarvis_accounts::usable_accounts("gemini").into_iter().map(|(_, t)| GeminiAuth::ApiKey(t)).collect();
    match jarvis_accounts::get_active_credentials("gemini") {
        Some((t, m)) if m == "oauth" => v.push(GeminiAuth::OAuth(t)),
        Some((t, _)) if !v.iter().any(|g| matches!(g, GeminiAuth::ApiKey(k) if *k == t)) => v.insert(0, GeminiAuth::ApiKey(t)),
        _ => {}
    }
    if let Some(t) = read_gemini_oauth_token() {
        if !v.iter().any(|g| matches!(g, GeminiAuth::OAuth(k) if *k == t)) {
            v.push(GeminiAuth::OAuth(t));
        }
    }
    v
}

/// The text of a Gemini answer (all parts joined).
fn gemini_text(body: &serde_json::Value) -> String {
    body["candidates"][0]["content"]["parts"]
        .as_array()
        .map(|parts| parts.iter().filter_map(|p| p["text"].as_str()).collect::<Vec<_>>().join(""))
        .unwrap_or_default()
        .trim()
        .to_string()
}

/// One stretch of speech in a recording: seconds from its start, and the text.
#[derive(Debug, Clone, PartialEq)]
pub struct Segment {
    pub start: f64,
    pub text: String,
}

/// Whisper's own signals that a segment is not real speech: high chance of
/// silence with low confidence, or text that loops on itself (hallucination).
pub fn whisper_segment_ok(seg: &serde_json::Value) -> bool {
    let no_speech = seg["no_speech_prob"].as_f64().unwrap_or(0.0);
    let logprob = seg["avg_logprob"].as_f64().unwrap_or(0.0);
    let ratio = seg["compression_ratio"].as_f64().unwrap_or(1.0);
    let text = seg["text"].as_str().unwrap_or("").trim();
    !text.is_empty() && !(no_speech > 0.6 && logprob < -0.7) && logprob > -1.4 && ratio < 2.4
}

/// One Groq Whisper call with timestamps (verbose_json); `prompt` is the
/// context (meeting title, vocabulary, the end of the previous piece).
async fn groq_transcribe_segments(key: &str, bytes: Vec<u8>, prompt: &str) -> Result<Vec<Segment>, String> {
    let part = reqwest::multipart::Part::bytes(bytes).file_name("reuniao.wav").mime_str("audio/wav").map_err(|e| e.to_string())?;
    let form = reqwest::multipart::Form::new()
        .part("file", part)
        .text("model", GROQ_WHISPER_MODEL)
        .text("language", "pt")
        .text("prompt", prompt.to_string())
        .text("temperature", "0")
        .text("response_format", "verbose_json")
        .text("timestamp_granularities[]", "segment");
    let res = http_client()?
        .post(GROQ_WHISPER_URL)
        .bearer_auth(key)
        .multipart(form)
        .send()
        .await
        .map_err(|e| net_err("Groq Whisper", e))?;
    let status = res.status();
    let body: serde_json::Value = res.json().await.map_err(|e| format!("Resposta inválida do Whisper: {e}"))?;
    if !status.is_success() {
        return Err(format!("Groq Whisper ({status}): {}", body["error"]["message"].as_str().unwrap_or("falha na transcrição")));
    }
    let Some(segs) = body["segments"].as_array() else {
        // No segments (an older API): the whole text as one.
        let t = drop_prompt_echo(body["text"].as_str().unwrap_or(""));
        return Ok(if t.is_empty() { Vec::new() } else { vec![Segment { start: 0.0, text: t }] });
    };
    let dropped = segs.iter().filter(|s| !whisper_segment_ok(s)).count();
    if dropped > 0 {
        crate::log::line(format!("reunião: {dropped} trecho(s) descartado(s) pelo Whisper (silêncio/alucinação)"));
    }
    Ok(segs
        .iter()
        .filter(|s| whisper_segment_ok(s))
        .map(|s| Segment { start: s["start"].as_f64().unwrap_or(0.0), text: s["text"].as_str().unwrap_or("").trim().to_string() })
        // On silence Whisper may repeat its prompt (the vocabulary, the previous piece).
        .filter(|s| !drop_prompt_echo(&s.text).is_empty() && !(s.text.len() > 24 && prompt.contains(s.text.as_str())))
        .collect())
}

/// A long recording (one track of a meeting's 5-minute WAV piece) to timed
/// segments: Groq Whisper first, then Gemini (one segment, no timestamps) —
/// the same keys as voice commands. `context` helps with names and terms.
pub(crate) async fn transcribe_long(bytes: Vec<u8>, context: &str) -> Result<Vec<Segment>, String> {
    let mut errors: Vec<String> = Vec::new();
    for key in groq_keys() {
        let id = stt_key("groq", &key);
        if stt_resting(&id) {
            continue;
        }
        match groq_transcribe_segments(&key, bytes.clone(), context).await {
            Ok(segs) => return Ok(segs),
            Err(e) => {
                if is_quota(&e) {
                    stt_rest(&id, 60);
                }
                errors.push(e);
            }
        }
    }
    let b64 = encode_base64(&bytes);
    let ask = format!(
        "Transcreva fielmente esta gravação de uma reunião, em português do Brasil, palavra por palavra. Contexto (nomes e termos que podem aparecer, e o que foi dito antes): {context}
Escreva nomes próprios e termos técnicos exatamente como no contexto. Não resuma, não corrija o que foi dito, não invente. Comece cada fala nova numa linha nova. Retorne só a transcrição, sem comentários. Se não houver fala, retorne vazio."
    );
    for auth in gemini_auths() {
        let payload = json!({
            "contents": [{
                "role": "user",
                "parts": [
                    { "text": ask },
                    { "inline_data": { "mime_type": "audio/wav", "data": b64 } }
                ]
            }],
            "generationConfig": { "temperature": 0.0, "maxOutputTokens": 8192 }
        });
        match call_gemini_generate(&auth, &payload).await {
            Ok(body) => {
                let t = gemini_text(&body);
                return Ok(if t.is_empty() { Vec::new() } else { vec![Segment { start: 0.0, text: t }] });
            }
            Err(e) => errors.push(e),
        }
    }
    Err(match errors.len() {
        0 => "Conecte uma conta Groq ou Gemini em Ajustes → IA & Voz para transcrever reuniões.".into(),
        _ => format!("Não consegui transcrever: {}", errors.join(" · ")),
    })
}

/// A one-off request to the configured AIs, without tools: text in, text out
/// (Groq, then Gemini, then OpenAI).
pub(crate) async fn complete_text(system: &str, prompt: &str) -> Result<String, String> {
    let mut errors: Vec<String> = Vec::new();
    for key in groq_keys() {
        match call_groq(&key, system, prompt, &[]).await {
            Ok(t) if !t.trim().is_empty() => return Ok(t),
            Ok(_) => errors.push("Groq: resposta vazia".into()),
            Err(e) => errors.push(e),
        }
    }
    for auth in gemini_auths() {
        let payload = json!({
            "systemInstruction": { "parts": [{ "text": system }] },
            "contents": [{ "role": "user", "parts": [{ "text": prompt }] }],
            "generationConfig": { "temperature": 0.2, "maxOutputTokens": 8192 }
        });
        match call_gemini_generate(&auth, &payload).await {
            Ok(body) => {
                let t = gemini_text(&body);
                if !t.is_empty() {
                    return Ok(t);
                }
                errors.push("Gemini: resposta vazia".into());
            }
            Err(e) => errors.push(e),
        }
    }
    for (_, key) in jarvis_accounts::usable_accounts("openai") {
        match call_openai(&key, system, prompt, &[], None).await {
            Ok(t) if !t.trim().is_empty() => return Ok(t),
            Ok(_) => errors.push("OpenAI: resposta vazia".into()),
            Err(e) => errors.push(e),
        }
    }
    Err(match errors.len() {
        0 => "Conecte uma IA (Groq, Gemini ou OpenAI) em Ajustes → IA & Voz.".into(),
        _ => errors.join(" · "),
    })
}

/// Synthesizes natural pt-BR neural speech via Edge TTS (`pt-BR-AntonioNeural`)
/// and returns base64-encoded MP3 bytes.
#[tauri::command]
pub async fn jarvis_tts(text: String) -> Result<String, String> {
    let clean = text.trim().to_string();
    if clean.is_empty() {
        return Err("Texto vazio".into());
    }
    let s = crate::settings::load();
    if s.jarvis_tts_voice == "windows" {
        // The offline Windows voice: the island speaks it itself.
        return Err("windows-voice".into());
    }
    let voice = if s.jarvis_tts_voice.is_empty() { crate::edge_tts::DEFAULT_VOICE.to_string() } else { s.jarvis_tts_voice.clone() };
    match crate::edge_tts::synthesize(&clean, &voice, s.jarvis_tts_rate).await {
        Ok(mp3) => return Ok(encode_base64(&mp3)),
        Err(e) => crate::log::line(format!("voz: {e}; tentando o edge-tts do Python")),
    }
    python_edge_tts(clean, voice, s.jarvis_tts_rate).await
}

/// The old path, kept as a fallback: `python -m edge_tts` (when installed).
async fn python_edge_tts(clean: String, voice: String, rate_pct: i32) -> Result<String, String> {
    let tmp = std::env::temp_dir().join(format!(
        "jarvis_tts_{}_{}.mp3",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0)
    ));
    let tmp_str = tmp.to_string_lossy().to_string();
    let rate = format!("{}{}%", if rate_pct >= 0 { "+" } else { "" }, rate_pct);

    let result = tokio::task::spawn_blocking(move || -> Result<Vec<u8>, String> {
        let mut cmd = std::process::Command::new("python");
        cmd.args(["-m", "edge_tts", "--voice", &voice, "--rate", &rate, "--text", &clean, "--write-media", &tmp_str]);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        let status = cmd.status().map_err(|e| format!("edge-tts: {e}"))?;
        if !status.success() {
            let _ = std::fs::remove_file(&tmp);
            return Err("edge-tts falhou".into());
        }
        let bytes = std::fs::read(&tmp).map_err(|e| format!("read tts: {e}"))?;
        let _ = std::fs::remove_file(&tmp);
        Ok(bytes)
    })
    .await
    .map_err(|e| format!("join tts: {e}"))??;

    Ok(encode_base64(&result))
}

fn http_client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .local_address(std::net::IpAddr::V4(std::net::Ipv4Addr::UNSPECIFIED))
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(30))
        .build()
        .map_err(|e| format!("Erro HTTP client: {e}"))
}

fn net_err(provider: &str, e: reqwest::Error) -> String {
    use std::error::Error;
    if e.is_timeout() {
        return format!("Tempo esgotado ao conectar em {provider} (verifique sua conexão).");
    }
    if let Some(src) = e.source() {
        return format!("Erro de conexão em {provider}: {src}");
    }
    format!("Erro de conexão em {provider}")
}

async fn call_groq(
    api_key: &str,
    system_prompt: &str,
    prompt: &str,
    history: &[BrainMessage],
) -> Result<String, String> {
    let mut messages = vec![json!({
        "role": "system",
        "content": system_prompt,
    })];
    for m in history.iter().rev().take(10).rev() {
        messages.push(json!({
            "role": if m.role == "assistant" { "assistant" } else { "user" },
            "content": m.content,
        }));
    }
    messages.push(json!({ "role": "user", "content": prompt }));

    let client = http_client()?;
    let mut model = groq_model(api_key, false).await;
    let mut tried_refresh = false;
    let (status, body, headers) = loop {
        let res = client
            .post(GROQ_CHAT_URL)
            .bearer_auth(api_key)
            .json(&json!({
                "model": model,
                "messages": messages,
                "temperature": 0.6,
                "max_tokens": 2048,
            }))
            .send()
            .await
            .map_err(|e| net_err("Groq", e))?;
        let status = res.status();
        let headers = res.headers().clone();
        let body: serde_json::Value = res.json().await.map_err(|e| format!("Resposta inválida do Groq: {e}"))?;
        // The model was retired: read the account's list and try once more.
        let gone = status.as_u16() == 404 || body["error"]["code"].as_str() == Some("model_not_found") || body["error"]["code"].as_str() == Some("model_decommissioned");
        if gone && !tried_refresh {
            tried_refresh = true;
            model = groq_model(api_key, true).await;
            continue;
        }
        break (status, body, headers);
    };

    if !status.is_success() {
        let msg = body["error"]["message"]
            .as_str()
            .unwrap_or("Erro na API do Groq");
        crate::ai_usage::record_error("groq", api_key, status.as_u16(), msg, Some(&headers));
        return Err(format!("Groq ({status}): {msg}"));
    }
    crate::ai_usage::record("groq", api_key, body["usage"]["total_tokens"].as_u64().unwrap_or(0), Some(&headers));

    body["choices"][0]["message"]["content"]
        .as_str()
        .map(|s| s.trim().to_string())
        .ok_or_else(|| "Groq retornou resposta vazia".to_string())
}

async fn call_openai(
    api_key: &str,
    system_prompt: &str,
    prompt: &str,
    history: &[BrainMessage],
    image_base64: Option<&str>,
) -> Result<String, String> {
    let mut messages = vec![json!({
        "role": "system",
        "content": system_prompt,
    })];
    for m in history.iter().rev().take(10).rev() {
        messages.push(json!({
            "role": if m.role == "assistant" { "assistant" } else { "user" },
            "content": m.content,
        }));
    }
    if let Some(img) = image_base64 {
        messages.push(json!({
            "role": "user",
            "content": [
                { "type": "text", "text": prompt },
                { "type": "image_url", "image_url": { "url": format!("data:image/png;base64,{img}") } }
            ]
        }));
    } else {
        messages.push(json!({ "role": "user", "content": prompt }));
    }

    let client = http_client()?;
    let model = openai_model(api_key).await;
    // The newer models take max_completion_tokens and only their own temperature.
    let body = if model.starts_with("gpt-4") || model.starts_with("gpt-3") {
        json!({ "model": model, "messages": messages, "temperature": 0.6, "max_tokens": 2048 })
    } else {
        json!({ "model": model, "messages": messages, "max_completion_tokens": 4096 })
    };
    let res = client
        .post(OPENAI_CHAT_URL)
        .bearer_auth(api_key)
        .json(&body)
        .send()
        .await
        .map_err(|e| net_err("OpenAI", e))?;

    let status = res.status();
    let headers = res.headers().clone();
    let body: serde_json::Value = res
        .json()
        .await
        .map_err(|e| format!("Resposta inválida da OpenAI: {e}"))?;

    if !status.is_success() {
        let msg = body["error"]["message"]
            .as_str()
            .unwrap_or("Erro na API da OpenAI");
        crate::ai_usage::record_error("openai", api_key, status.as_u16(), msg, Some(&headers));
        return Err(format!("OpenAI ({status}): {msg}"));
    }
    crate::ai_usage::record("openai", api_key, body["usage"]["total_tokens"].as_u64().unwrap_or(0), Some(&headers));

    body["choices"][0]["message"]["content"]
        .as_str()
        .map(|s| s.trim().to_string())
        .ok_or_else(|| "OpenAI retornou resposta vazia".to_string())
}

#[derive(Clone)]
enum GeminiAuth {
    ApiKey(String),
    OAuth(String),
}

async fn call_gemini_generate(
    auth: &GeminiAuth,
    payload: &serde_json::Value,
) -> Result<serde_json::Value, String> {
    call_gemini_models(auth, payload, GEMINI_MODELS).await
}

async fn call_gemini_models(
    auth: &GeminiAuth,
    payload: &serde_json::Value,
    models: &[&str],
) -> Result<serde_json::Value, String> {
    let client = http_client()?;
    let mut active_oauth = match auth {
        GeminiAuth::OAuth(t) => t.clone(),
        GeminiAuth::ApiKey(_) => String::new(),
    };
    let mut refreshed_once = false;
    let mut last_err = String::new();
    let label = match auth {
        GeminiAuth::ApiKey(_) => "Gemini",
        GeminiAuth::OAuth(_) => "Gemini (Conta)",
    };

    let mut idx = 0usize;
    while idx < models.len() {
        let model = models[idx];
        let tried_at = Instant::now();
        let url = format!(
            "https://generativelanguage.googleapis.com/v1beta/models/{model}:generateContent"
        );
        let req_timeout = if model == GEMINI_NEON {
            Duration::from_secs(25)
        } else if idx == 0 {
            Duration::from_secs(15)
        } else {
            Duration::from_secs(25)
        };

        let mut body_json = payload.clone();
        if THINKING_UNSUPPORTED.load(Ordering::Relaxed) {
            if let Some(cfg) = body_json.get_mut("generationConfig").and_then(|c| c.as_object_mut()) {
                cfg.remove("thinkingConfig");
            }
        }
        let mut req = client.post(url).timeout(req_timeout).json(&body_json);
        req = match auth {
            GeminiAuth::ApiKey(key) => req.header("x-goog-api-key", key),
            GeminiAuth::OAuth(_) => req.bearer_auth(&active_oauth),
        };

        let res = match req.send().await {
            Ok(r) => r,
            Err(e) => {
                last_err = net_err(label, e);
                crate::log::line(format!("gemini: {model} sem resposta em {} ms ({last_err})", tried_at.elapsed().as_millis()));
                if idx + 1 < models.len() {
                    idx += 1;
                    continue;
                }
                return Err(last_err);
            }
        };

        let status = res.status();
        crate::log::line(format!("gemini: {model} respondeu {} em {} ms", status.as_u16(), tried_at.elapsed().as_millis()));
        let headers = res.headers().clone();
        let body: serde_json::Value = res
            .json()
            .await
            .map_err(|e| format!("Resposta inválida do Gemini: {e}"))?;
        let used_token = match auth {
            GeminiAuth::ApiKey(k) => k.clone(),
            GeminiAuth::OAuth(_) => active_oauth.clone(),
        };

        if status.is_success() {
            crate::ai_usage::record("gemini", &used_token, body["usageMetadata"]["totalTokenCount"].as_u64().unwrap_or(0), None);
            return Ok(body);
        }
        if status.as_u16() != 401 || refreshed_once || matches!(auth, GeminiAuth::ApiKey(_)) {
            let m = body["error"]["message"].as_str().unwrap_or("");
            crate::ai_usage::record_error("gemini", &used_token, status.as_u16(), m, Some(&headers));
        }

        if matches!(auth, GeminiAuth::OAuth(_)) && status.as_u16() == 401 && !refreshed_once {
            refreshed_once = true;
            if let Ok(fresh) = crate::jarvis_accounts::refresh_active_google_token().await {
                active_oauth = fresh;
                continue;
            }
        }

        let msg = body["error"]["message"]
            .as_str()
            .unwrap_or("Erro na API do Gemini");
        if status.as_u16() == 400
            && msg.to_lowercase().contains("thinking")
            && body_json["generationConfig"].get("thinkingConfig").is_some()
        {
            // This model does not take thinkingLevel: drop it from now on and retry.
            THINKING_UNSUPPORTED.store(true, Ordering::Relaxed);
            crate::log::line(format!("gemini: thinkingConfig rejected ({msg}); retrying without it"));
            continue;
        }
        last_err = format!("{label} ({status}): {msg}");
        let retryable = matches!(status.as_u16(), 429 | 500 | 502 | 503 | 504);
        if !retryable || idx + 1 >= models.len() {
            return Err(last_err);
        }
        idx += 1;
    }

    Err(if last_err.is_empty() {
        "Gemini não retornou resposta".to_string()
    } else {
        last_err
    })
}

async fn call_gemini_transcribe(
    auth: &GeminiAuth,
    audio_base64: &str,
    mime_type: &str,
) -> Result<String, String> {
    let payload = json!({
        "contents": [{
            "role": "user",
            "parts": [
                {
                    "text": format!("Transcreva fielmente a fala deste áudio em português do Brasil. Retorne apenas a transcrição exata, sem aspas nem comentários. Se houver apenas silêncio ou ruído sem fala inteligível, retorne vazio. Palavras que podem aparecer (escreva-as assim): {}.", stt_vocabulary())
                },
                {
                    "inline_data": {
                        "mime_type": mime_type,
                        "data": audio_base64,
                    }
                }
            ]
        }],
        "generationConfig": {
            "temperature": 0.0,
            "maxOutputTokens": 256,
        }
    });
    // The user is waiting: a model that fails or takes more than a few seconds
    // rests for 10 minutes and the next one answers (a whole evening of 15 s
    // waits on the first one, on every sentence).
    let mut body = Err("Gemini sem resposta".to_string());
    for (i, model) in GEMINI_STT_MODELS.iter().enumerate() {
        let last = i + 1 == GEMINI_STT_MODELS.len();
        let id = format!("modelo:{model}");
        if !last && stt_resting(&id) {
            continue;
        }
        let limit = std::time::Duration::from_secs(if last { 25 } else { 5 });
        body = tokio::time::timeout(limit, call_gemini_models(auth, &payload, &[*model]))
            .await
            .unwrap_or_else(|_| Err(format!("{model} demorou demais")));
        if body.is_ok() {
            break;
        }
        if !last {
            crate::log::line(format!("stt: {model} falhou; usando o seguinte por 10 min"));
            stt_rest(&id, 600);
        }
    }
    let body = body?;
    let text = body["candidates"][0]["content"]["parts"][0]["text"]
        .as_str()
        .unwrap_or("")
        .trim()
        .to_string();
    Ok(text)
}

fn gemini_tool_declarations() -> serde_json::Value {
    let mut decl = json!([{
        "functionDeclarations": [
            {
                "name": "spotify_play",
                "description": "Busca e inicia a reprodução de uma música, álbum, artista ou playlist específica no app Spotify do Windows (abrindo o URI e clicando no Play da página nova, sem retomar a música antiga).",
                "parameters": {
                    "type": "OBJECT",
                    "properties": {
                        "query": {
                            "type": "STRING",
                            "description": "Nome exato da música, álbum, artista ou playlist (ex: 'Dawn FM The Weeknd')."
                        },
                        "kind": {
                            "type": "STRING",
                            "enum": ["auto", "album", "track", "artist", "playlist"],
                            "description": "Tipo de item no Spotify."
                        }
                    },
                    "required": ["query"]
                }
            },
            {
                "name": "media_control",
                "description": "Controla a reprodução de mídia atual (play para retomar, pause, play_pause, next, previous, mute).",
                "parameters": {
                    "type": "OBJECT",
                    "properties": {
                        "action": {
                            "type": "STRING",
                            "enum": ["play", "pause", "play_pause", "next", "previous", "mute"]
                        }
                    },
                    "required": ["action"]
                }
            },
            {
                "name": "set_volume",
                "description": "Ajusta instantaneamente o volume mestre do Windows para uma porcentagem exata (0 a 100) via CoreAudio.",
                "parameters": {
                    "type": "OBJECT",
                    "properties": {
                        "percent": {
                            "type": "INTEGER",
                            "description": "Volume de 0 a 100."
                        }
                    },
                    "required": ["percent"]
                }
            },
            {
                "name": "open_target",
                "description": "Abre um aplicativo, site ou busca no Windows (ex: 'spotify', 'chrome', 'vscode', 'terminal', 'explorer', 'calc', 'notepad', 'whatsapp', 'discord', 'settings', 'https://...', 'youtube:termo', 'google:termo', 'editor:D:\\Projetos\\nome' para abrir um projeto no editor de código do usuário (Antigravity IDE)).",
                "parameters": {
                    "type": "OBJECT",
                    "properties": {
                        "target": { "type": "STRING" }
                    },
                    "required": ["target"]
                }
            },
            {
                "name": "run_powershell",
                "description": "Executa diretamente um comando PowerShell no Windows como Administrador e retorna stdout/stderr (timeout 20s). Use para arquivos, sistema, configurações, consultas ou automações do PC.",
                "parameters": {
                    "type": "OBJECT",
                    "properties": {
                        "command": { "type": "STRING", "description": "Comando PowerShell completo." },
                        "description": { "type": "STRING", "description": "Resumo curto em português do que o comando faz." }
                    },
                    "required": ["command", "description"]
                }
            },
            {
                "name": "get_pc_state",
                "description": "Lê o estado ao vivo do PC (volume, Spotify atual, janelas visíveis e opcionalmente processos top 10 ou conteúdo da área de transferência).",
                "parameters": {
                    "type": "OBJECT",
                    "properties": {
                        "include_processes": { "type": "BOOLEAN" },
                        "include_clipboard": { "type": "BOOLEAN" }
                    }
                }
            },
            {
                "name": "jarvis_action",
                "description": "Executa ações internas do Jarvis: salvar memória, criar tarefa, lembrete, timer, rotina personalizada, rodar rotina ou abrir aba.",
                "parameters": {
                    "type": "OBJECT",
                    "properties": {
                        "kind": {
                            "type": "STRING",
                            "enum": ["memory", "task", "reminder", "timer", "routine", "run_routine", "tab"]
                        },
                        "value": { "type": "STRING", "description": "Título, fato, nome da rotina, minutos ou nome da aba." },
                        "extra": { "type": "STRING", "description": "Horário HH:MM, descrição da rotina, categoria de memória ou nome do timer." },
                        "extra2": { "type": "STRING", "description": "Passos da rotina separados por vírgula (nomes dos programas como o usuário falou: 'obs, antigravity, obsidian'; também 'close:chrome', 'spotify:lofi', 'volume:30', 'say:texto', 'esperar:5', 'teclas:ctrl+shift+n', 'digitar:texto', 'obs:gravar', 'obs:cena Câmera', 'obs:live', 'projeto:nome', 'whatsapp:Bia: texto') ou notas da memória." }
                    },
                    "required": ["kind", "value"]
                }
            },
            {
                "name": "delegate_openbot",
                "description": "Delega tarefas de engenharia de software/projetos (código, build, API, design, Obsidian) para o OpenBot executar.",
                "parameters": {
                    "type": "OBJECT",
                    "properties": {
                        "command": { "type": "STRING", "description": "Descrição clara da tarefa para o OpenBot." },
                        "agent": {
                            "type": "STRING",
                            "enum": ["orquestrador", "frontend-mobile", "backend-dados", "devops", "ui-ux"]
                        }
                    },
                    "required": ["command"]
                }
            },
            {
                "name": "browser_open",
                "description": "Abre um site (ou busca no Google se não for URL) no navegador do Jarvis, que você controla. Retorna o snapshot da página: elementos numerados [n] que dá para clicar/digitar e o texto visível. Use quando precisar ler a página ou agir nela; para só abrir um site para o usuário ver, use open_target (navegador dele, já logado).",
                "parameters": {
                    "type": "OBJECT",
                    "properties": {
                        "url": { "type": "STRING", "description": "URL ou termo de busca." },
                        "new_tab": { "type": "BOOLEAN", "description": "Abrir em nova aba." }
                    },
                    "required": ["url"]
                }
            },
            {
                "name": "browser_snapshot",
                "description": "Lê o estado atual da página do navegador do Jarvis: título, URL, elementos numerados [n] e texto visível.",
                "parameters": { "type": "OBJECT", "properties": {} }
            },
            {
                "name": "browser_click",
                "description": "Clica (clique real de mouse) em um elemento da página pelo número [n] do último snapshot, ou pelo texto visível. Retorna o novo snapshot para você conferir se funcionou.",
                "parameters": {
                    "type": "OBJECT",
                    "properties": {
                        "element": { "type": "INTEGER", "description": "Número [n] do snapshot." },
                        "text": { "type": "STRING", "description": "Texto visível do elemento, se não tiver o número." }
                    }
                }
            },
            {
                "name": "browser_type",
                "description": "Digita texto em um campo (pelo número [n] ou texto/placeholder), substituindo o conteúdo. submit=true aperta Enter depois. Retorna o valor final do campo e o novo snapshot.",
                "parameters": {
                    "type": "OBJECT",
                    "properties": {
                        "element": { "type": "INTEGER" },
                        "field": { "type": "STRING", "description": "Texto/placeholder do campo, se não tiver o número." },
                        "text": { "type": "STRING" },
                        "submit": { "type": "BOOLEAN" }
                    },
                    "required": ["text"]
                }
            },
            {
                "name": "browser_select",
                "description": "Escolhe uma opção em uma lista <select> (pelo número [n]). Para menus personalizados use browser_click no menu e depois na opção.",
                "parameters": {
                    "type": "OBJECT",
                    "properties": {
                        "element": { "type": "INTEGER" },
                        "field": { "type": "STRING" },
                        "option": { "type": "STRING", "description": "Texto da opção." }
                    },
                    "required": ["option"]
                }
            },
            {
                "name": "browser_press",
                "description": "Pressiona uma tecla na página: Enter, Tab, Escape, ArrowDown, ArrowUp, PageDown, PageUp, Backspace, Space.",
                "parameters": {
                    "type": "OBJECT",
                    "properties": { "key": { "type": "STRING" } },
                    "required": ["key"]
                }
            },
            {
                "name": "browser_scroll",
                "description": "Rola a página (down, up, top, bottom) e retorna o novo snapshot.",
                "parameters": {
                    "type": "OBJECT",
                    "properties": { "direction": { "type": "STRING", "enum": ["down", "up", "top", "bottom"] } },
                    "required": ["direction"]
                }
            },
            {
                "name": "browser_back",
                "description": "Volta para a página anterior.",
                "parameters": { "type": "OBJECT", "properties": {} }
            },
            {
                "name": "calendar_list",
                "description": "Lista os eventos do Google Agenda do usuário a partir de uma data, por N dias. Cada evento vem com [id: …] para alterar ou apagar.",
                "parameters": {
                    "type": "OBJECT",
                    "properties": {
                        "from": { "type": "STRING", "description": "Data inicial AAAA-MM-DD (padrão: hoje)." },
                        "days": { "type": "INTEGER", "description": "Quantos dias (padrão 1; semana = 7)." }
                    }
                }
            },
            {
                "name": "calendar_create",
                "description": "Cria um evento no Google Agenda do usuário.",
                "parameters": {
                    "type": "OBJECT",
                    "properties": {
                        "title": { "type": "STRING" },
                        "start": { "type": "STRING", "description": "Início local AAAA-MM-DDTHH:MM (ou AAAA-MM-DD se dia todo)." },
                        "end": { "type": "STRING", "description": "Fim local AAAA-MM-DDTHH:MM (opcional)." },
                        "duration_minutes": { "type": "INTEGER", "description": "Duração se não houver fim (padrão 60)." },
                        "all_day": { "type": "BOOLEAN" },
                        "location": { "type": "STRING" },
                        "description": { "type": "STRING" },
                        "remind_minutes": { "type": "INTEGER", "description": "Quantos minutos ANTES do início avisar (0 = na hora do início). Passe SEMPRE que o usuário pedir lembrete, notificação, aviso ou alarme. \"Me lembra daqui a 30 minutos\" / \"às 15h\": start = esse horário e remind_minutes = 0 (NUNCA 30). Só use outro valor quando ele disser \"me avisa X minutos antes\"." },
                        "alarm": { "type": "BOOLEAN", "description": "true quando o usuário pedir alarme ou despertador: no PC o aviso toca como despertador." }
                    },
                    "required": ["title", "start"]
                }
            },
            {
                "name": "calendar_update",
                "description": "Muda título, horário e/ou a notificação de um evento (pelo id do calendar_list). Novo início sem fim mantém a duração. Use para remarcar, reagendar, adiar, antecipar ou \"passar/jogar/colocar para outro dia\": primeiro calendar_list do dia em que o evento está hoje para achar o id; se o usuário só mudou o dia, mantenha o mesmo horário no novo start. Se houver mais de um evento que combine, pergunte qual.",
                "parameters": {
                    "type": "OBJECT",
                    "properties": {
                        "event_id": { "type": "STRING" },
                        "title": { "type": "STRING" },
                        "start": { "type": "STRING", "description": "Novo início local AAAA-MM-DDTHH:MM." },
                        "end": { "type": "STRING" },
                        "remind_minutes": { "type": "INTEGER", "description": "Adiciona/troca a notificação: minutos antes (0 = na hora)." }
                    },
                    "required": ["event_id"]
                }
            },
            {
                "name": "calendar_delete",
                "description": "Apaga um evento (pelo id do calendar_list). Só quando o usuário pedir claramente.",
                "parameters": {
                    "type": "OBJECT",
                    "properties": { "event_id": { "type": "STRING" } },
                    "required": ["event_id"]
                }
            },
            {
                "name": "meeting_start",
                "description": "Começa a gravar uma reunião (microfone + som do PC) para transcrever e resumir depois. Use para \"grava essa reunião\", \"começa a gravar a reunião\".",
                "parameters": { "type": "OBJECT", "properties": { "title": { "type": "STRING", "description": "Nome da reunião, se ele disser." } } }
            },
            {
                "name": "meeting_stop",
                "description": "Para a gravação da reunião; depois o Jarvis transcreve, resume e cria as tarefas no Trello.",
                "parameters": { "type": "OBJECT", "properties": {} }
            },
            {
                "name": "meeting_recall",
                "description": "Conta o resumo, as decisões e as tarefas da última reunião gravada (ou de uma pelo nome). Use para \"o que ficou decidido na reunião\", \"quais as tarefas da reunião de ontem\".",
                "parameters": { "type": "OBJECT", "properties": { "query": { "type": "STRING", "description": "Parte do nome da reunião (opcional)." } } }
            },
            {
                "name": "trello_pending",
                "description": "Lista as pendências do usuário no Trello (cards abertos atribuídos a ele). Use quando pedir \"minhas pendências\", \"o que tá pendente\", \"o que tenho pra fazer\", \"meus cards do trello\".",
                "parameters": { "type": "OBJECT", "properties": {} }
            },
            {
                "name": "trello_create",
                "description": "Cria um card no Trello. Use para \"anota no trello\", \"cria um card\", \"adiciona uma tarefa\".",
                "parameters": {
                    "type": "OBJECT",
                    "properties": {
                        "name": { "type": "STRING", "description": "O que o card diz." },
                        "due": { "type": "STRING", "description": "Prazo local AAAA-MM-DDTHH:MM (opcional)." }
                    },
                    "required": ["name"]
                }
            },
            {
                "name": "trello_done",
                "description": "Marca um card do Trello como concluído (arquiva). Use para \"conclui o card X\", \"terminei X\", \"marca X como feito\".",
                "parameters": {
                    "type": "OBJECT",
                    "properties": { "name": { "type": "STRING", "description": "Nome (ou parte) do card." } },
                    "required": ["name"]
                }
            },
            {
                "name": "browser_read",
                "description": "Lê o texto completo da página atual (para resumir, responder perguntas ou achar informações).",
                "parameters": { "type": "OBJECT", "properties": {} }
            }
        ]
    }]);
    if let Some(list) = decl[0]["functionDeclarations"].as_array_mut() {
        list.extend(crate::jarvis_tools::declarations());
    }
    if cfg!(target_os = "macos") {
        // Descriptions only: names and parameters stay as the code knows them.
        if let Ok(text) = serde_json::to_string(&decl) {
            if let Ok(v) = serde_json::from_str(&for_this_os(&text)) {
                decl = v;
            }
        }
    }
    decl
}

fn describe_tool_status(name: &str, args: &serde_json::Value) -> (String, String) {
    if let Some(line) = crate::jarvis_tools::status_line(name, args) {
        return line;
    }
    match name {
        "spotify_play" => (
            "Abrindo e tocando no Spotify…".to_string(),
            args["query"].as_str().unwrap_or("").to_string(),
        ),
        "media_control" => (
            "Controlando reprodução…".to_string(),
            args["action"].as_str().unwrap_or("").to_string(),
        ),
        "set_volume" => (
            "Ajustando volume…".to_string(),
            format!("{}%", args["percent"].as_u64().unwrap_or(50)),
        ),
        "open_target" => (
            "Abrindo no Windows…".to_string(),
            args["target"].as_str().unwrap_or("").to_string(),
        ),
        "run_powershell" => (
            "Executando no sistema…".to_string(),
            args["description"]
                .as_str()
                .or_else(|| args["command"].as_str())
                .unwrap_or("")
                .to_string(),
        ),
        "get_pc_state" => (
            "Verificando estado do PC…".to_string(),
            "Janelas, áudio e sistema".to_string(),
        ),
        "jarvis_action" => (
            "Atualizando Jarvis…".to_string(),
            args["value"].as_str().unwrap_or("").to_string(),
        ),
        "delegate_openbot" => (
            "Enviando para o OpenBot…".to_string(),
            args["command"].as_str().unwrap_or("").to_string(),
        ),
        "browser_open" => ("Abrindo no navegador…".to_string(), args["url"].as_str().unwrap_or("").to_string()),
        "browser_snapshot" | "browser_read" => ("Lendo a página…".to_string(), String::new()),
        "browser_click" => (
            "Clicando na página…".to_string(),
            args["text"].as_str().map(str::to_string).unwrap_or_else(|| format!("elemento {}", args["element"])),
        ),
        "browser_type" => ("Digitando…".to_string(), args["text"].as_str().unwrap_or("").to_string()),
        "browser_select" => ("Selecionando…".to_string(), args["option"].as_str().unwrap_or("").to_string()),
        "browser_press" | "browser_scroll" | "browser_back" => ("Navegando…".to_string(), String::new()),
        "calendar_list" => ("Lendo sua agenda…".to_string(), String::new()),
        "calendar_create" => ("Criando evento…".to_string(), args["title"].as_str().unwrap_or("").to_string()),
        "calendar_update" => ("Atualizando evento…".to_string(), args["title"].as_str().unwrap_or("").to_string()),
        "calendar_delete" => ("Apagando evento…".to_string(), String::new()),
        "trello_pending" => ("Vendo o Trello…".to_string(), String::new()),
        "trello_create" => ("Criando card…".to_string(), args["name"].as_str().unwrap_or("").to_string()),
        "trello_done" => ("Concluindo card…".to_string(), args["name"].as_str().unwrap_or("").to_string()),
        "meeting_start" => ("Gravando a reunião…".to_string(), String::new()),
        "meeting_stop" => ("Parando a gravação…".to_string(), String::new()),
        "meeting_recall" => ("Lembrando da reunião…".to_string(), args["query"].as_str().unwrap_or("").to_string()),
        _ => ("Executando ação…".to_string(), name.to_string()),
    }
}

/// Runs a calendar_* tool; listings carry event ids for later changes.
async fn run_calendar_tool(name: &str, args: &serde_json::Value) -> Result<String, String> {
    use crate::google_calendar as cal;
    if !cal::connected() {
        return Err("Google Agenda não conectado. Conecte na aba Agenda do Jarvis.".into());
    }
    let s = |k: &str| args[k].as_str().map(str::trim).filter(|v| !v.is_empty());
    match name {
        "calendar_list" => {
            let from = match s("from") {
                Some(d) => chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d").map_err(|_| format!("Data inválida: {d}"))?,
                None => cal::today(),
            };
            let days = args["days"].as_u64().unwrap_or(1).clamp(1, 31) as u32;
            Ok(cal::describe(&cal::events(from, days).await?, true))
        }
        "calendar_create" => {
            // An alarm is marked in the description: the PC rings for it.
            let is_alarm = args["alarm"].as_bool().unwrap_or(false);
            let alarm_desc = is_alarm.then(|| match s("description") {
                Some(d) => format!("{d}\n{}", crate::alerts::ALARM_MARK),
                None => crate::alerts::ALARM_MARK.to_string(),
            });
            // An alarm must have a fire point, or nothing rings: default it to the
            // start (0 min before) when the user did not ask for a lead time.
            let remind = args["remind_minutes"].as_i64().or(is_alarm.then_some(0));
            let ev = cal::create(cal::NewEvent {
                title: s("title").unwrap_or(""),
                start: s("start").ok_or("Falta o início do evento.")?,
                end: s("end"),
                minutes: args["duration_minutes"].as_i64(),
                all_day: args["all_day"].as_bool().unwrap_or(false),
                location: s("location"),
                description: alarm_desc.as_deref().or(s("description")),
                remind,
            })
            .await?;
            crate::alerts::REFRESH.store(true, std::sync::atomic::Ordering::SeqCst);
            let note = match (remind, is_alarm) {
                (Some(0), true) => " Vai tocar como despertador na hora.".to_string(),
                (Some(m), true) => format!(" Vai tocar como despertador {m} min antes."),
                (Some(0), false) => " Notificação na hora.".to_string(),
                (Some(m), false) => format!(" Notificação {m} min antes."),
                (None, _) => String::new(),
            };
            Ok(format!("Evento criado: {}.{note}\n{}", ev.title, cal::describe(std::slice::from_ref(&ev), true)))
        }
        "calendar_update" => {
            let r = cal::update(s("event_id").ok_or("Falta o id do evento.")?, s("title"), s("start"), s("end"), args["remind_minutes"].as_i64()).await;
            crate::alerts::REFRESH.store(true, std::sync::atomic::Ordering::SeqCst);
            r
        }
        "calendar_delete" => {
            cal::delete(s("event_id").ok_or("Falta o id do evento.")?).await?;
            Ok("Evento apagado.".into())
        }
        "trello_pending" => {
            let now = chrono::Local::now().naive_local();
            let cards = crate::trello::open_cards().await?;
            Ok(crate::trello::summary(&cards, now))
        }
        "trello_create" => {
            let card = crate::trello::create(s("name").ok_or("Diga o que anotar no card.")?, s("due"), None).await?;
            Ok(format!("Anotei no Trello: {}.", card.name))
        }
        "trello_done" => {
            let done = crate::trello::complete(s("name").ok_or("Diga qual card concluir.")?).await?;
            Ok(format!("Concluído no Trello: {done}."))
        }
        "meeting_start" => {
            let m = crate::meetings::start(s("title"))?;
            Ok(format!("Gravando \"{}\": seu microfone e o som do PC. Avise os participantes.", m.title))
        }
        "meeting_stop" => {
            let m = crate::meetings::stop().await?;
            Ok(format!("Parei de gravar \"{}\". Vou transcrever e resumir; te aviso quando terminar.", m.title))
        }
        "meeting_recall" => Ok(crate::meetings::recall(s("query"))),
        other => Err(format!("Ferramenta desconhecida: {other}")),
    }
}

/// Runs a browser_* tool. The output always ends with a fresh page snapshot,
/// which is what the model must check before claiming success.
async fn run_browser_tool(name: &str, args: &serde_json::Value) -> Option<Result<String, String>> {
    use crate::jarvis_browser as b;
    let element = args["element"].as_u64().filter(|n| *n > 0);
    let field = args["field"].as_str().or(args["text"].as_str().filter(|_| name == "browser_click"));
    Some(match name {
        "browser_open" => b::open(args["url"].as_str().unwrap_or("about:blank"), args["new_tab"].as_bool().unwrap_or(false)).await,
        "browser_snapshot" => b::snapshot().await,
        "browser_click" => b::click(element, field).await,
        "browser_type" => {
            b::type_text(element, args["field"].as_str(), args["text"].as_str().unwrap_or(""), args["submit"].as_bool().unwrap_or(false), true).await
        }
        "browser_select" => b::select_option(element, args["field"].as_str(), args["option"].as_str().unwrap_or("")).await,
        "browser_press" => b::press(args["key"].as_str().unwrap_or("Enter")).await,
        "browser_scroll" => b::scroll(args["direction"].as_str().unwrap_or("down")).await,
        "browser_back" => b::back().await,
        "browser_read" => b::read_page().await,
        _ => return None,
    })
}

/// Media keys through the Spotify Web API when it is connected (exact and
/// verified); None means "use the system media keys instead".
pub(crate) async fn api_media_control(action: &str) -> Option<String> {
    if !crate::spotify_api::connected() {
        return None;
    }
    let (api_action, msg) = match action {
        "play" => ("play", "Reproduzindo no Spotify"),
        "pause" => ("pause", "Spotify pausado"),
        "next" => ("next", "Próxima música"),
        "previous" | "prev" => ("previous", "Música anterior"),
        "play_pause" | "toggle" => {
            let playing = crate::spotify_api::state().await.ok().flatten().map(|s| s.playing).unwrap_or(false);
            if playing { ("pause", "Spotify pausado") } else { ("play", "Reproduzindo no Spotify") }
        }
        _ => return None,
    };
    crate::spotify_api::control(api_action, None, None).await.ok().map(|_| msg.to_string())
}

async fn execute_native_tool(
    app: &AppHandle,
    name: &str,
    args: &serde_json::Value,
    selected_agent: Option<&str>,
    pending: &mut Vec<PendingAction>,
) -> (bool, String, String) {
    // Reading tools are harmless to repeat on another AI; everything else counts.
    if !matches!(
        name,
        "get_pc_state" | "browser_snapshot" | "browser_read" | "calendar_list" | "gmail_search" | "gmail_read" | "daily_briefing" | "file_search" | "notes_search" | "notes_read" | "internet_status" | "github_overview" | "notion_buscar" | "notion_ler" | "notion_tarefas"
    ) {
        TOOL_RUNS.fetch_add(1, Ordering::Relaxed);
    }
    {
        let mut queue = |kind: &str, cmd: &str, desc: &str| {
            let a = queue_pending(kind, cmd, desc);
            pending.push(a.clone());
            a
        };
        if let Some(r) = crate::jarvis_tools::run(app, name, args, &mut queue).await {
            return r;
        }
    }
    if name.starts_with("calendar_") {
        return match run_calendar_tool(name, args).await {
            Ok(out) => {
                let first = out.lines().next().unwrap_or("").to_string();
                (true, out, first)
            }
            Err(err) => (false, err.clone(), format!("Erro na agenda: {err}")),
        };
    }
    if name.starts_with("browser_") {
        let (title, _) = describe_tool_status(name, args);
        return match run_browser_tool(name, args).await {
            Some(Ok(out)) => {
                let first = out.lines().next().unwrap_or("").to_string();
                (true, out, format!("{}: {first}", title.trim_end_matches('…')))
            }
            Some(Err(err)) => (false, err.clone(), format!("Erro no navegador: {err}")),
            None => (false, format!("Ferramenta desconhecida: {name}"), format!("Ferramenta desconhecida: {name}")),
        };
    }
    match name {
        "spotify_play" => {
            let query = args["query"].as_str().unwrap_or("").trim().to_string();
            let kind = args["kind"]
                .as_str()
                .map(str::trim)
                .filter(|k| !k.is_empty() && *k != "auto")
                .map(ToString::to_string);
            match crate::spotify::resolve_and_play_spotify(app.clone(), query.clone(), kind).await {
                Ok(msg) => (true, msg.clone(), msg),
                Err(err) => (false, err.clone(), format!("Erro Spotify: {err}")),
            }
        }
        "media_control" => {
            let act = args["action"].as_str().unwrap_or("play_pause").trim().to_string();
            let lower = act.to_lowercase();
            // Something other than Spotify is playing (YouTube, VLC…): that one.
            let other = tokio::task::spawn_blocking(crate::media_sessions::now).await.ok().flatten();
            if let Some(m) = other.filter(|m| m.playing && m.app != "Spotify") {
                if matches!(lower.as_str(), "play" | "pause" | "play_pause" | "toggle" | "next" | "previous" | "prev") {
                    let l2 = lower.clone();
                    if let Ok(Ok(msg)) = tokio::task::spawn_blocking(move || crate::media_sessions::control(&l2)).await {
                        return (true, msg.clone(), msg);
                    }
                }
                let _ = m;
            }
            if let Some(msg) = api_media_control(&lower).await {
                return (true, msg.clone(), msg);
            }
            let res: Result<String, String> = if matches!(lower.as_str(), "play" | "pause") {
                if crate::spotify::spotify_control(app.clone(), lower.clone(), None).await {
                    Ok(if lower == "play" { "Reproduzindo".into() } else { "Pausado".into() })
                } else {
                    jarvis_pc::jarvis_media_control(act)
                }
            } else {
                jarvis_pc::jarvis_media_control(act)
            };
            match res {
                Ok(msg) => (true, msg.clone(), msg),
                Err(err) => (false, err.clone(), format!("Erro mídia: {err}")),
            }
        }
        "set_volume" => {
            let pct = args["percent"].as_u64().unwrap_or(50).min(100) as u32;
            match jarvis_pc::jarvis_set_volume(pct) {
                Ok(msg) => (true, msg.clone(), msg),
                Err(err) => (false, err.clone(), format!("Erro volume: {err}")),
            }
        }
        "open_target" => {
            let target = args["target"].as_str().unwrap_or("").trim().to_string();
            if target.eq_ignore_ascii_case("jarvis_settings")
                || target.eq_ignore_ascii_case("settings")
                || target.eq_ignore_ascii_case("configuracoes")
                || target.eq_ignore_ascii_case("configurações")
            {
                let _ = app.emit_to(crate::island::WINDOW_LABEL, "jarvis-open-tab", "settings".to_string());
                let msg = "Abrindo Configurações do Jarvis".to_string();
                (true, msg.clone(), msg)
            } else if crate::pc_guard::open_needs_confirmation(&target) {
                // A script, a downloaded program or an odd link: Permitir first.
                pending.push(queue_pending("open", &target, &format!("Abrir {target}")));
                (true, AWAITING_CONFIRMATION.to_string(), format!("Aguardando confirmação: abrir {target}"))
            } else {
                match jarvis_pc::jarvis_open_target(target) {
                    Ok(msg) => (true, msg.clone(), msg),
                    Err(err) => (false, err.clone(), format!("Erro ao abrir: {err}")),
                }
            }
        }
        "run_powershell" => {
            let cmd = args["command"].as_str().unwrap_or("").trim().to_string();
            let desc = args["description"].as_str().unwrap_or("PowerShell").trim().to_string();
            // Runs at once, unless "Confirmar comandos do sistema" is on (the user's choice).
            if jarvis_config::confirm_system_actions() {
                pending.push(queue_pending("powershell", &cmd, &desc));
                return (true, AWAITING_CONFIRMATION.to_string(), format!("Aguardando confirmação: {desc}"));
            }
            let res = tokio::task::spawn_blocking(move || jarvis_pc::execute_pc_action("powershell", &cmd))
                .await
                .unwrap_or_else(|e| Err(format!("Falha thread PowerShell: {e}")));
            match res {
                Ok(out) => {
                    let first = out.lines().next().unwrap_or("Executado").trim();
                    (true, out.clone(), format!("{desc}: {first}"))
                }
                Err(err) => (false, err.clone(), format!("Erro ({desc}): {err}")),
            }
        }
        "get_pc_state" => {
            let inc_proc = args["include_processes"].as_bool().unwrap_or(false);
            let inc_clip = args["include_clipboard"].as_bool().unwrap_or(false);
            let snap = tokio::task::spawn_blocking(move || jarvis_pc::get_live_pc_snapshot(inc_proc, inc_clip))
                .await
                .unwrap_or_default();
            (true, snap, "Estado do PC verificado".to_string())
        }
        "jarvis_action" => {
            let kind = args["kind"].as_str().unwrap_or("").trim();
            let val = args["value"].as_str().unwrap_or("").trim();
            let extra = args["extra"].as_str().unwrap_or("").trim();
            let extra2 = args["extra2"].as_str().unwrap_or("").trim();
            let res: Result<String, String> = match kind {
                "tab" => {
                    let _ = app.emit_to(crate::island::WINDOW_LABEL, "jarvis-open-tab", val.to_string());
                    Ok(format!("Abrindo aba {val}"))
                }
                "memory" => {
                    let cat = if extra.is_empty() { "fact" } else { extra };
                    jarvis_store::add_memory_internal(val, cat, extra2, None);
                    Ok(format!("Memória salva: {val}"))
                }
                "task" => {
                    jarvis_store::add_task_internal(val);
                    Ok(format!("Tarefa criada: {val}"))
                }
                "reminder" => {
                    let time = if extra.is_empty() { "09:00" } else { extra };
                    jarvis_store::add_reminder_internal(val, time);
                    Ok(format!("Lembrete criado: {val} às {time}"))
                }
                "timer" => {
                    // The minutes may come in either field ("36" / "Registro").
                    let digits = |t: &str| t.chars().filter(|c| c.is_ascii_digit()).collect::<String>().parse::<u32>().ok();
                    let (mins, label) = match (digits(val), digits(extra)) {
                        (Some(m), _) => (m, if extra.is_empty() || digits(extra).is_some() { "Timer" } else { extra }),
                        (None, Some(m)) => (m, if val.is_empty() { "Timer" } else { val }),
                        _ => (5, if extra.is_empty() { "Timer" } else { extra }),
                    };
                    let mins = mins.clamp(1, 24 * 60);
                    let _ = app.emit_to(
                        crate::island::WINDOW_LABEL,
                        "jarvis-start-timer",
                        json!({ "minutes": mins, "label": label }),
                    );
                    Ok(format!("Timer iniciado: {label} ({mins} min)"))
                }
                "routine" => {
                    let desc = if extra.is_empty() { "Comando personalizado" } else { extra };
                    let targets: Vec<String> = extra2
                        .split(',')
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .collect();
                    if let Some(bad) = unsafe_routine_target(&targets) {
                        return (false, format!("Por segurança, uma rotina criada por voz não abre scripts, programas baixados nem links incomuns ({bad}). Crie essa rotina em Organizar → Rotinas."), "Rotina recusada por segurança".into());
                    }
                    // Said back: what each step will open, and what is not on the PC.
                    let mut found = Vec::new();
                    let mut missing = Vec::new();
                    for t in &targets {
                        match crate::routines::parse_step(t) {
                            ("open", v) => match jarvis_pc::opens_what(&v) {
                                Some(label) => found.push(label),
                                None => missing.push(v),
                            },
                            _ => found.push(t.clone()),
                        }
                    }
                    let desc = if extra.is_empty() { found.join(", ") } else { desc.to_string() };
                    jarvis_store::add_routine_internal(val, &desc, targets);
                    Ok(format!(
                        "Rotina '{val}' salva: {}. Para rodar, o usuário diz só \"{val}\".{}",
                        if found.is_empty() { "nenhum passo".into() } else { found.join(", ") },
                        if missing.is_empty() { String::new() } else { format!(" ATENÇÃO, não achei instalado: {} — avise o usuário.", missing.join(", ")) }
                    ))
                }
                "run_routine" => crate::routines::run_named(app, val).await,
                other => Err(format!("Ação Jarvis desconhecida: {other}")),
            };
            match res {
                Ok(msg) => (true, msg.clone(), msg),
                Err(err) => (false, err.clone(), format!("Erro: {err}")),
            }
        }
        "delegate_openbot" => {
            let cmd = args["command"].as_str().unwrap_or("").trim().to_string();
            let ag = normalize_agent(
                args["agent"]
                    .as_str()
                    .map(ToString::to_string)
                    .or_else(|| selected_agent.map(ToString::to_string)),
            );
            let label_ag = ag.clone().unwrap_or_else(|| "orquestrador".to_string());
            match send_to_openbot_webhook(cmd, None, ag).await {
                Ok(_) => {
                    let msg = format!("Comando enviado ao OpenBot ({label_ag})");
                    (true, msg.clone(), msg)
                }
                Err(err) => (false, err.clone(), format!("Erro OpenBot: {err}")),
            }
        }
        other => (
            false,
            format!("Ferramenta desconhecida: {other}"),
            format!("Ferramenta desconhecida: {other}"),
        ),
    }
}

/// Why a Gemini answer came back without text, in words the user can act on.
fn empty_reason(body: &serde_json::Value) -> String {
    if let Some(block) = body["promptFeedback"]["blockReason"].as_str() {
        return format!("pedido bloqueado pelo filtro do Google: {block}");
    }
    match body["candidates"][0]["finishReason"].as_str().unwrap_or("") {
        "MAX_TOKENS" => "o limite de tamanho da resposta acabou antes do texto".into(),
        "SAFETY" | "PROHIBITED_CONTENT" | "BLOCKLIST" | "SPII" => "resposta bloqueada pelo filtro de segurança do Google".into(),
        "RECITATION" => "resposta bloqueada por conter texto protegido".into(),
        "MALFORMED_FUNCTION_CALL" | "UNEXPECTED_TOOL_CALL" => "o modelo montou uma chamada de ferramenta inválida".into(),
        "" if body["candidates"].as_array().map_or(true, |c| c.is_empty()) => "nenhuma resposta veio do servidor".into(),
        "" | "STOP" => "o modelo terminou sem escrever nada".into(),
        other => format!("motivo: {other}"),
    }
}

async fn call_gemini_agentic(
    app: &AppHandle,
    auth: &GeminiAuth,
    system_prompt: &str,
    prompt: &str,
    history: &[BrainMessage],
    image_base64: Option<&str>,
    selected_agent: Option<&str>,
) -> Result<(String, Vec<String>, Vec<PendingAction>), String> {
    let started = Instant::now();
    let mut pending: Vec<PendingAction> = Vec::new();
    let mut contents = Vec::new();
    for m in history.iter().rev().take(10).rev() {
        contents.push(json!({
            "role": if m.role == "assistant" { "model" } else { "user" },
            "parts": [{ "text": m.content }],
        }));
    }
    let mut user_parts = vec![json!({ "text": prompt })];
    if let Some(img) = image_base64 {
        user_parts.push(json!({
            "inline_data": {
                "mime_type": "image/png",
                "data": img,
            }
        }));
    }
    contents.push(json!({
        "role": "user",
        "parts": user_parts,
    }));

    let tools = gemini_tool_declarations();
    let mut executed_actions = Vec::new();

    // Browser work takes more steps than "toca X": it gets a longer budget.
    let mut budget = AGENT_BUDGET;
    // Set after an empty answer: the retry goes without the thinking config.
    let mut lean = false;
    let mut retried_empty = false;
    for step in 0..12 {
        let step_at = Instant::now();
        let mut generation = json!({
            "temperature": 0.4,
            // Thinking tokens count against this limit: keep plenty of room,
            // or the model can spend it all thinking and answer nothing.
            "maxOutputTokens": 8192,
        });
        if !lean {
            // Commands need decisions, not essays: minimal thinking is the
            // single biggest latency win. Stripped automatically if the
            // model does not accept it (see call_gemini_generate).
            generation["thinkingConfig"] = json!({ "thinkingLevel": "low" });
        }
        let payload = json!({
            "systemInstruction": {
                "parts": [{ "text": system_prompt }]
            },
            "contents": contents,
            "tools": tools,
            "generationConfig": generation,
        });

        // Once something ran, an error must not bubble up: the caller would fall
        // back to another provider and run the same actions twice.
        let remaining = budget.saturating_sub(started.elapsed());
        let result = if remaining.is_zero() {
            Err("tempo limite do Jarvis atingido".to_string())
        } else {
            match tokio::time::timeout(remaining, call_gemini_generate(auth, &payload)).await {
                Ok(r) => r,
                Err(_) => Err(format!("tempo limite de {}s atingido", budget.as_secs())),
            }
        };
        crate::log::line(format!("gemini: passo {} em {} ms", step + 1, step_at.elapsed().as_millis()));
        let body = match result {
            Ok(b) => b,
            Err(e) if executed_actions.is_empty() => return Err(e),
            Err(e) => {
                return Ok((
                    format!(
                        "Ações executadas:\n- {}\n(Não consegui concluir a resposta: {e})",
                        executed_actions.join("\n- ")
                    ),
                    executed_actions,
                    pending,
                ))
            }
        };
        let candidate_content = body["candidates"][0]["content"].clone();
        let parts = candidate_content["parts"].as_array().cloned().unwrap_or_default();

        let function_calls: Vec<serde_json::Value> = parts
            .iter()
            .filter_map(|p| p.get("functionCall").cloned())
            .collect();

        if function_calls.is_empty() {
            let text_parts: Vec<&str> = parts
                .iter()
                // Thought summaries are not the answer.
                .filter(|p| !p["thought"].as_bool().unwrap_or(false))
                .filter_map(|p| p.get("text").and_then(|t| t.as_str()))
                .collect();
            let raw_text = text_parts.join("\n").trim().to_string();
            if raw_text.is_empty() {
                if !executed_actions.is_empty() {
                    return Ok((executed_actions.join("\n"), executed_actions, pending));
                }
                let reason = empty_reason(&body);
                crate::log::line(format!(
                    "gemini empty answer: {reason} | usage={} | lean={lean}",
                    body["usageMetadata"]
                ));
                if !retried_empty {
                    // Most often the thinking ate the turn: ask again, plainly.
                    retried_empty = true;
                    lean = true;
                    emit_status(app, "thinking", &format!("{} está pensando…", crate::jarvis_store::assistant_name()), "");
                    continue;
                }
                return Err(format!("Gemini não respondeu ({reason})."));
            }
            if raw_text.contains("[[ACTION:") {
                let (clean, extra_actions, extra_pending) =
                    extract_and_run_actions(app, &raw_text, selected_agent);
                executed_actions.extend(extra_actions);
                pending.extend(extra_pending);
                return Ok((clean, executed_actions, pending));
            }
            return Ok((raw_text, executed_actions, pending));
        }

        // Preserve exact model content (including any thoughtSignature) for multi-turn FC compliance
        contents.push(candidate_content);

        let mut response_parts = Vec::new();
        for fc in function_calls {
            let fn_name = fc["name"].as_str().unwrap_or("");
            let fn_args = fc.get("args").cloned().unwrap_or_else(|| json!({}));
            if fn_name.starts_with("browser_") {
                budget = BROWSER_BUDGET;
            }
            let (status_title, status_detail) = describe_tool_status(fn_name, &fn_args);
            emit_status(app, "executing", &status_title, &status_detail);

            let (ok, output, log_entry) =
                execute_native_tool(app, fn_name, &fn_args, selected_agent, &mut pending).await;
            executed_actions.push(log_entry);

            response_parts.push(json!({
                "functionResponse": {
                    "name": fn_name,
                    "response": {
                        "ok": ok,
                        "output": output,
                    }
                }
            }));
        }

        contents.push(json!({
            "role": "user",
            "parts": response_parts,
        }));
        emit_status(app, "thinking", &format!("{} está analisando o resultado…", crate::jarvis_store::assistant_name()), "");
    }

    if !executed_actions.is_empty() {
        Ok((
            format!("Ações executadas:\n- {}", executed_actions.join("\n- ")),
            executed_actions,
            pending,
        ))
    } else {
        Err("Limite de iterações agênticas atingido.".to_string())
    }
}

// ── The local AI (Ollama) ─────────────────────────────────────────────────────

/// How actions are written, shown to small local models (they copy examples
/// far better than they follow rules).
const OLLAMA_EXAMPLES: &str = "IMPORTANTE: para FAZER algo, escreva a tag [[ACTION:...]] no fim da resposta — sem a tag nada acontece. Nunca diga que fez algo sem a tag.
Exemplos:
Usuário: me lembra de beber água às 15h
Jarvis: Combinado, te lembro às 15:00. [[ACTION:reminder|beber água|15:00]]
Usuário: timer de 10 minutos para o macarrão
Jarvis: Timer de 10 minutos ligado. [[ACTION:timer|10|macarrão]]
Usuário: anota que preciso comprar pão
Jarvis: Anotado nas tarefas. [[ACTION:task|comprar pão]]
Usuário: me conta uma curiosidade
Jarvis: O mel não estraga: já acharam mel comestível em tumbas egípcias.
Quando não souber algo com certeza, diga que não sabe.";

/// The model used when none is chosen and none is installed yet.
pub const OLLAMA_DEFAULT_MODEL: &str = "qwen2.5:1.5b";

/// (address, when it was checked, whether it answered, its installed models)
static OLLAMA_SEEN: LazyLock<Mutex<Option<(String, std::time::Instant, bool, Vec<String>)>>> = LazyLock::new(|| Mutex::new(None));

/// Forgets what was seen of Ollama (after a download or a new address).
fn ollama_forget() {
    *OLLAMA_SEEN.lock().unwrap_or_else(|e| e.into_inner()) = None;
}
static ONLINE_SEEN: LazyLock<Mutex<Option<(std::time::Instant, bool)>>> = LazyLock::new(|| Mutex::new(None));

/// Whether the local Ollama answers, and its models (looked up at most every 30 s).
async fn ollama_state(base_url: &str) -> (bool, Vec<String>) {
    if let Some((url, at, up, models)) = OLLAMA_SEEN.lock().unwrap_or_else(|e| e.into_inner()).clone() {
        if url == base_url && at.elapsed() < std::time::Duration::from_secs(30) {
            return (up, models);
        }
    }
    let url = format!("{}/api/tags", base_url.trim_end_matches('/'));
    let got = match reqwest::Client::builder().timeout(std::time::Duration::from_millis(900)).build() {
        Ok(c) => c.get(url).send().await.ok().filter(|r| r.status().is_success()),
        Err(_) => None,
    };
    let (up, models) = match got {
        Some(r) => {
            let v: serde_json::Value = r.json().await.unwrap_or_default();
            let models = v["models"]
                .as_array()
                .map(|a| a.iter().filter_map(|m| m["name"].as_str().map(str::to_string)).collect())
                .unwrap_or_default();
            (true, models)
        }
        None => (false, Vec::new()),
    };
    *OLLAMA_SEEN.lock().unwrap_or_else(|e| e.into_inner()) = Some((base_url.to_string(), std::time::Instant::now(), up, models.clone()));
    (up, models)
}

/// The model to ask: the one chosen in Ajustes, else the default when it is
/// installed, else the first one installed.
pub fn pick_ollama_model(chosen: &str, installed: &[String]) -> String {
    let chosen = chosen.trim();
    if !chosen.is_empty() {
        return chosen.to_string();
    }
    if installed.iter().any(|m| m == OLLAMA_DEFAULT_MODEL) || installed.is_empty() {
        return OLLAMA_DEFAULT_MODEL.to_string();
    }
    installed[0].clone()
}

async fn ollama_model(base_url: &str) -> String {
    let chosen = crate::settings::load().chat_models.get("ollama").cloned().unwrap_or_default();
    let (_, installed) = ollama_state(base_url).await;
    pick_ollama_model(&chosen, &installed)
}

/// Whether the internet answers (a connection to two public resolvers, at
/// most every 20 s), so an offline PC goes straight to the local AI.
pub(crate) async fn online() -> bool {
    if let Some((at, up)) = *ONLINE_SEEN.lock().unwrap_or_else(|e| e.into_inner()) {
        if at.elapsed() < std::time::Duration::from_secs(20) {
            return up;
        }
    }
    let try_one = |addr: &'static str| async move {
        tokio::time::timeout(std::time::Duration::from_millis(1500), tokio::net::TcpStream::connect(addr))
            .await
            .is_ok_and(|r| r.is_ok())
    };
    let up = try_one("1.1.1.1:443").await || try_one("8.8.8.8:53").await;
    *ONLINE_SEEN.lock().unwrap_or_else(|e| e.into_inner()) = Some((std::time::Instant::now(), up));
    up
}

/// Adds the local Ollama to the routes: alone when offline, last otherwise.
/// Nothing changes when Ollama is not running or the request has an image.
async fn with_local_fallback(mut routes: Vec<(Route, Option<String>)>, base_url: &str, has_image: bool) -> Vec<(Route, Option<String>)> {
    if has_image || routes.iter().any(|(r, _)| matches!(r, Route::Ollama(_))) {
        return routes;
    }
    if !ollama_state(base_url).await.0 {
        return routes;
    }
    let local = (Route::Ollama(base_url.to_string()), None);
    if !online().await {
        crate::log::line("jarvis: sem internet; respondendo pelo Ollama local");
        return vec![local];
    }
    routes.push(local);
    routes
}

/// For the notch: whether the local AI is there and which model it uses.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalAi {
    pub up: bool,
    pub model: String,
    pub online: bool,
}

/// The Ollama address in use: the one typed in Ajustes, else this PC's.
fn ollama_base(typed: &str) -> String {
    let t = typed.trim().trim_end_matches('/');
    if t.is_empty() { "http://localhost:11434".to_string() } else { t.to_string() }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OllamaTest {
    pub reply: String,
    pub secs: f32,
    pub model: String,
}

/// Ajustes → IA local → Testar resposta: a short question to the model.
#[tauri::command]
pub async fn jarvis_ollama_test(url: String, model: String) -> Result<OllamaTest, String> {
    let base = ollama_base(&url);
    ollama_forget();
    let (up, installed) = ollama_state(&base).await;
    if !up {
        return Err(format!("O Ollama não respondeu em {base}. Ele está instalado e aberto?"));
    }
    let model = pick_ollama_model(&model, &installed);
    if !installed.iter().any(|m| m == &model) {
        return Err(format!("O modelo {model} não está instalado. Baixe-o primeiro."));
    }
    let client = reqwest::Client::builder().timeout(std::time::Duration::from_secs(120)).build().map_err(|e| e.to_string())?;
    let t = std::time::Instant::now();
    let res = client
        .post(format!("{base}/api/chat"))
        .json(&json!({
            "model": model,
            "stream": false,
            "keep_alive": "5m",
            "messages": [{ "role": "user", "content": "Responda em uma frase curta, em português: você está funcionando?" }],
        }))
        .send()
        .await
        .map_err(|e| format!("Erro ao falar com o Ollama: {e}"))?;
    let body: serde_json::Value = res.json().await.map_err(|e| format!("Resposta inválida do Ollama: {e}"))?;
    if let Some(err) = body["error"].as_str() {
        return Err(format!("Ollama: {err}"));
    }
    Ok(OllamaTest { reply: body["message"]["content"].as_str().unwrap_or("").trim().to_string(), secs: t.elapsed().as_secs_f32(), model })
}

/// Ajustes → IA local → Baixar: downloads a model through Ollama, telling the
/// progress as `ollama-pull` events ({ model, status, percent }).
#[tauri::command]
pub async fn jarvis_ollama_pull(app: AppHandle, url: String, model: String) -> Result<(), String> {
    let model = model.trim().to_string();
    if model.is_empty() || model.len() > 80 || !model.chars().all(|c| c.is_ascii_alphanumeric() || ".:-_/".contains(c)) {
        return Err("Nome de modelo inválido.".into());
    }
    let base = ollama_base(&url);
    let client = reqwest::Client::builder().connect_timeout(std::time::Duration::from_secs(5)).build().map_err(|e| e.to_string())?;
    let mut res = client
        .post(format!("{base}/api/pull"))
        .json(&json!({ "model": model, "stream": true }))
        .send()
        .await
        .map_err(|_| format!("O Ollama não respondeu em {base}. Ele está instalado e aberto?"))?;
    let mut buf = String::new();
    let mut last_pct: i64 = -1;
    while let Some(chunk) = res.chunk().await.map_err(|e| format!("O download parou: {e}"))? {
        buf.push_str(&String::from_utf8_lossy(&chunk));
        while let Some(nl) = buf.find('\n') {
            let line: String = buf.drain(..=nl).collect();
            let Ok(v) = serde_json::from_str::<serde_json::Value>(line.trim()) else { continue };
            if let Some(err) = v["error"].as_str() {
                return Err(format!("Ollama: {err}"));
            }
            let status = v["status"].as_str().unwrap_or("").to_string();
            let pct = match (v["completed"].as_f64(), v["total"].as_f64()) {
                (Some(c), Some(t)) if t > 0.0 => ((c / t) * 100.0) as i64,
                _ => -1,
            };
            if pct != last_pct || pct < 0 {
                last_pct = pct;
                let _ = app.emit_to(crate::island::WINDOW_LABEL, "ollama-pull", json!({ "model": model, "status": status, "percent": pct }));
            }
        }
    }
    ollama_forget();
    crate::log::line(format!("ollama: modelo {model} baixado"));
    Ok(())
}

#[tauri::command]
pub async fn jarvis_local_ai() -> LocalAi {
    let s = crate::settings::load();
    let url = ollama_base(&s.ollama_url);
    let (up, installed) = ollama_state(&url).await;
    let model = pick_ollama_model(s.chat_models.get("ollama").map(String::as_str).unwrap_or(""), &installed);
    LocalAi { up, model, online: online().await }
}

async fn call_ollama(
    base_url: &str,
    system_prompt: &str,
    prompt: &str,
    history: &[BrainMessage],
) -> Result<String, String> {
    let url = format!("{}/api/chat", base_url.trim_end_matches('/'));
    // Small local models follow the action tags much better with examples.
    let mut messages = vec![json!({
        "role": "system",
        "content": format!("{system_prompt}\n\n{OLLAMA_EXAMPLES}"),
    })];
    for m in history.iter().rev().take(10).rev() {
        messages.push(json!({
            "role": if m.role == "assistant" { "assistant" } else { "user" },
            "content": m.content,
        }));
    }
    messages.push(json!({ "role": "user", "content": prompt }));

    let model = ollama_model(base_url).await;
    // A local model on the CPU (and its first load from disk) needs longer than the cloud.
    let client = reqwest::Client::builder()
        .connect_timeout(std::time::Duration::from_secs(5))
        .timeout(std::time::Duration::from_secs(120))
        .build()
        .map_err(|e| e.to_string())?;
    let res = client
        .post(url)
        .json(&json!({
            "model": model,
            "messages": messages,
            "stream": false,
            // Leaves memory 5 minutes after the last answer (little RAM when idle).
            "keep_alive": "5m",
            "options": { "num_ctx": 8192, "temperature": 0.3 },
        }))
        .send()
        .await
        .map_err(|e| format!("Erro ao conectar no Ollama: {e}"))?;

    let status = res.status();
    let body: serde_json::Value = res
        .json()
        .await
        .map_err(|e| format!("Resposta inválida do Ollama: {e}"))?;

    if !status.is_success() {
        return Err(format!("Ollama retornou status {status}"));
    }

    body["message"]["content"]
        .as_str()
        .map(|s| s.trim().to_string())
        .ok_or_else(|| "Ollama retornou resposta vazia".to_string())
}

fn format_cli_prompt(system_prompt: &str, prompt: &str, history: &[BrainMessage]) -> String {
    let mut full = format!("Instruções de sistema:\n{system_prompt}\n");
    let recent: Vec<&BrainMessage> = history.iter().rev().take(6).collect();
    if !recent.is_empty() {
        full.push_str("\nHistórico recente:\n");
        for m in recent.into_iter().rev() {
            let role = if m.role == "assistant" { "Jarvis" } else { "Usuário" };
            full.push_str(&format!("{role}: {}\n", m.content));
        }
    }
    full.push_str(&format!("\nUsuário: {prompt}\nJarvis:"));
    full
}

/// Claude Code's own system prompt makes it a coding agent; as the Jarvis's
/// brain it gets this one (the Jarvis's instructions come in the message).
const CLAUDE_CLI_SYSTEM: &str = "Você é o assistente de voz do PC do usuário (o seu nome está nas instruções). Siga as instruções de sistema que vêm na mensagem. Você não tem ferramentas próprias: para agir, use as tags [[TOOL:…]] e [[ACTION:…]] descritas nessas instruções (o Jarvis executa as do Jarvis — WhatsApp, agenda, e-mail, casa e tudo mais — e te devolve o resultado) e diga em poucas palavras o que fez. Nunca diga que precisa de autorização para um comando: use a tag.";

async fn call_claude_cli(
    system_prompt: &str,
    prompt: &str,
    history: &[BrainMessage],
) -> Result<String, String> {
    let bin = find_cli_binary("claude").ok_or_else(|| {
        "Claude CLI não encontrado. Instale o Claude Code ou use outra opção em Configurações → Cérebro."
            .to_string()
    })?;
    let full_prompt = format_cli_prompt(system_prompt, prompt, history);

    tokio::task::spawn_blocking(move || -> Result<String, String> {
        use std::io::Write;
        let mut cmd = std::process::Command::new(&bin);
        // Claude Code is only the Jarvis's brain here: no tools of its own (a
        // command it ran itself would wait for a permission nobody can give in
        // the background), so it acts through the Jarvis's [[ACTION:…]] tags.
        // The instructions go on stdin (no command-line length limit).
        cmd.args(["-p", "--model", CLAUDE_MODEL, "--tools", "", "--system-prompt", CLAUDE_CLI_SYSTEM, "--output-format", "text"])
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        let mut child = cmd.spawn().map_err(|e| format!("Claude CLI: {e}"))?;
        if let Some(mut stdin) = child.stdin.take() {
            stdin.write_all(full_prompt.as_bytes()).map_err(|e| format!("Claude CLI: {e}"))?;
        }
        let out = child.wait_with_output().map_err(|e| format!("Claude CLI: {e}"))?;
        let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        if out.status.success() && !stdout.is_empty() {
            Ok(stdout)
        } else {
            let msg = if !stderr.is_empty() { stderr } else { stdout };
            if msg.to_lowercase().contains("login") || msg.to_lowercase().contains("auth") {
                Err("Claude CLI não está logado. Clique em 'Conectar Claude' ou execute `claude auth login`.".into())
            } else {
                Err(format!("Claude CLI falhou: {msg}"))
            }
        }
    })
    .await
    .map_err(|e| format!("join claude-cli: {e}"))?
}

async fn call_gemini_cli(
    system_prompt: &str,
    prompt: &str,
    history: &[BrainMessage],
) -> Result<String, String> {
    let bin = find_cli_binary("gemini").ok_or_else(|| {
        "Gemini CLI não encontrado. Instale o Gemini CLI ou use outra opção em Configurações → Cérebro."
            .to_string()
    })?;
    let full_prompt = format_cli_prompt(system_prompt, prompt, history);

    tokio::task::spawn_blocking(move || -> Result<String, String> {
        let mut cmd = std::process::Command::new(&bin);
        // Neon, the newest; --skip-trust: a one-off prompt, no workspace to
        // trust (without it the CLI refuses outside a trusted folder).
        cmd.args(["--skip-trust", "-m", GEMINI_NEON, "-p", &full_prompt]);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        let out = cmd.output().map_err(|e| format!("Gemini CLI: {e}"))?;
        let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        if out.status.success() && !stdout.is_empty() {
            Ok(stdout)
        } else {
            let msg = if !stderr.is_empty() { stderr } else { stdout };
            Err(format!("Gemini CLI falhou: {msg}"))
        }
    })
    .await
    .map_err(|e| format!("join gemini-cli: {e}"))?
}

async fn call_claude_oauth(
    token: &str,
    system_prompt: &str,
    prompt: &str,
    history: &[BrainMessage],
) -> Result<String, String> {
    let mut messages = Vec::new();
    for m in history.iter().rev().take(10).rev() {
        messages.push(json!({
            "role": if m.role == "assistant" { "assistant" } else { "user" },
            "content": m.content,
        }));
    }
    messages.push(json!({ "role": "user", "content": prompt }));

    let client = http_client()?;
    let mut req = client
        .post(ANTHROPIC_MESSAGES_URL)
        .header("anthropic-version", "2023-06-01")
        .header("content-type", "application/json");

    if token.starts_with("sk-ant-api") {
        req = req.header("x-api-key", token);
    } else {
        req = req
            .bearer_auth(token)
            .header("anthropic-beta", "oauth-2025-04-20");
    }

    let res = req
        .json(&json!({
            "model": CLAUDE_MODEL,
            "max_tokens": 2048,
            "system": system_prompt,
            "messages": messages,
        }))
        .send()
        .await
        .map_err(|e| net_err("Claude (Conta)", e))?;

    let status = res.status();
    let headers = res.headers().clone();
    let body: serde_json::Value = res
        .json()
        .await
        .map_err(|e| format!("Resposta inválida do Claude: {e}"))?;

    if !status.is_success() {
        let msg = body["error"]["message"]
            .as_str()
            .unwrap_or("Erro na API do Claude");
        crate::ai_usage::record_error("claude", token, status.as_u16(), msg, Some(&headers));
        return Err(format!("Claude ({status}): {msg}"));
    }
    let used = body["usage"]["input_tokens"].as_u64().unwrap_or(0) + body["usage"]["output_tokens"].as_u64().unwrap_or(0);
    crate::ai_usage::record("claude", token, used, Some(&headers));

    body["content"][0]["text"]
        .as_str()
        .map(|s| s.trim().to_string())
        .ok_or_else(|| "Claude retornou resposta vazia".to_string())
}

fn extract_and_run_actions(
    app: &AppHandle,
    raw: &str,
    selected_agent: Option<&str>,
) -> (String, Vec<String>, Vec<PendingAction>) {
    let mut actions = Vec::new();
    let mut pending_actions = Vec::new();
    let confirm = jarvis_config::confirm_system_actions();
    let mut clean = String::with_capacity(raw.len());
    let mut rest = raw;
    let mut opened_spotify = false;

    while let Some(start) = rest.find("[[ACTION:") {
        clean.push_str(&rest[..start]);
        let after_prefix = &rest[start + 9..];
        if let Some(end) = after_prefix.find("]]") {
            let spec = &after_prefix[..end];
            if let Some((kind, arg)) = spec.split_once('|') {
                let a = arg.trim();
                let outcome = match kind.trim() {
                    "tab" => {
                        let _ = app.emit_to("island", "jarvis-open-tab", a.to_string());
                        Ok(format!("Abrindo aba {a}"))
                    }
                    "open" if a.eq_ignore_ascii_case("jarvis_settings") || a.eq_ignore_ascii_case("settings") || a.eq_ignore_ascii_case("configuracoes") || a.eq_ignore_ascii_case("configurações") => {
                        let _ = app.emit_to("island", "jarvis-open-tab", "settings".to_string());
                        Ok("Abrindo Configurações do Jarvis".to_string())
                    }
                    "open" if crate::pc_guard::open_needs_confirmation(a) => {
                        pending_actions.push(queue_pending("open", a, &format!("Abrir {a}")));
                        Ok(format!("Aguardando confirmação: abrir {a}"))
                    }
                    "open" => {
                        if a.to_lowercase().contains("spotify") {
                            opened_spotify = true;
                        }
                        jarvis_pc::jarvis_open_target(a.to_string())
                    }
                    "spotify_play" => {
                        opened_spotify = true;
                        let app_clone = app.clone();
                        let query = a.to_string();
                        tauri::async_runtime::spawn(async move {
                            let _ = crate::spotify::resolve_and_play_spotify(app_clone, query, None).await;
                        });
                        Ok(format!("Tocando no Spotify: {a}"))
                    }
                    "volume" => {
                        let digits: String = a.chars().filter(|c| c.is_ascii_digit()).collect();
                        match digits.parse::<u32>() {
                            Ok(pct) => jarvis_pc::jarvis_set_volume(pct),
                            Err(_) => Err(format!("Volume inválido: {a}")),
                        }
                    }
                    "media" => {
                        let lower_media = a.to_lowercase();
                        if opened_spotify && matches!(lower_media.as_str(), "play" | "play_pause" | "toggle") {
                            let app_clone = app.clone();
                            tauri::async_runtime::spawn(async move {
                                let _ = crate::spotify::spotify_play_when_ready(app_clone).await;
                            });
                            Ok("Aguardando Spotify iniciar para reproduzir".to_string())
                        } else if matches!(lower_media.as_str(), "play" | "pause") {
                            let app_clone = app.clone();
                            let act = lower_media.clone();
                            tauri::async_runtime::spawn(async move {
                                if !crate::spotify::spotify_control(app_clone, act.clone(), None).await {
                                    let _ = jarvis_pc::jarvis_media_control(act);
                                }
                            });
                            Ok(if lower_media == "play" { "Reproduzir" } else { "Pausar" }.to_string())
                        } else {
                            jarvis_pc::jarvis_media_control(a.to_string())
                        }
                    }
                    "memory" => {
                        let parts: Vec<&str> = a.split('|').map(|s| s.trim()).collect();
                        if parts.len() >= 3 {
                            let cat = parts[0];
                            let title = parts[1];
                            let notes = parts[2];
                            let conn = parts.get(3).copied();
                            jarvis_store::add_memory_internal(title, cat, notes, conn);
                            Ok(format!("Memória salva na malha: {title}"))
                        } else {
                            jarvis_store::add_memory_internal(a, "fact", "", None);
                            Ok(format!("Memória salva: {a}"))
                        }
                    }
                    "task" => {
                        jarvis_store::add_task_internal(a);
                        Ok(format!("Tarefa criada: {a}"))
                    }
                    "reminder" => {
                        let (title, time) = a.split_once('|').unwrap_or((a, "09:00"));
                        jarvis_store::add_reminder_internal(title.trim(), time.trim());
                        Ok(format!("Lembrete criado: {} às {}", title.trim(), time.trim()))
                    }
                    "timer" => {
                        let (mins_str, label) = a.split_once('|').unwrap_or((a, "Timer"));
                        let mins: u32 = mins_str.trim().parse().unwrap_or(5).max(1);
                        let _ = app.emit_to(
                            "island",
                            "jarvis-start-timer",
                            json!({ "minutes": mins, "label": label.trim() }),
                        );
                        Ok(format!("Timer iniciado: {} ({mins} min)", label.trim()))
                    }
                    "routine" => {
                        let parts: Vec<&str> = a.split('|').map(|s| s.trim()).collect();
                        if parts.len() >= 3 {
                            let targets: Vec<String> = parts[2]
                                .split(',')
                                .map(|s| s.trim().to_string())
                                .filter(|s| !s.is_empty())
                                .collect();
                            if let Some(bad) = unsafe_routine_target(&targets) {
                                Err(format!("Por segurança, uma rotina criada por voz não abre scripts, programas baixados nem links incomuns ({bad}). Crie em Organizar → Rotinas."))
                            } else {
                                jarvis_store::add_routine_internal(parts[0], parts[1], targets);
                                Ok(format!("Comando/Rotina '{}' criado!", parts[0]))
                            }
                        } else if parts.len() == 2 {
                            let targets: Vec<String> = parts[1]
                                .split(',')
                                .map(|s| s.trim().to_string())
                                .filter(|s| !s.is_empty())
                                .collect();
                            if let Some(bad) = unsafe_routine_target(&targets) {
                                Err(format!("Por segurança, uma rotina criada por voz não abre scripts, programas baixados nem links incomuns ({bad}). Crie em Organizar → Rotinas."))
                            } else {
                                jarvis_store::add_routine_internal(parts[0], "Comando personalizado", targets);
                                Ok(format!("Comando/Rotina '{}' criado!", parts[0]))
                            }
                        } else {
                            Err("Formato de rotina inválido".into())
                        }
                    }
                    "run_routine" => {
                        let data = jarvis_store::load_data();
                        if let Some(rt) = data.routines.iter().find(|r| r.name.eq_ignore_ascii_case(a)) {
                            for t in &rt.targets {
                                let _ = jarvis_pc::jarvis_open_target(t.clone());
                            }
                            Ok(format!("Executando rotina: {}", rt.name))
                        } else {
                            Err(format!("Rotina não encontrada: {a}"))
                        }
                    }
                    "powershell" if confirm => {
                        pending_actions.push(queue_pending("powershell", a, "PowerShell"));
                        Ok("Aguardando confirmação: PowerShell".to_string())
                    }
                    "powershell" => match jarvis_pc::execute_pc_action("powershell", a) {
                        Ok(out) => {
                            let first_line = out.lines().next().unwrap_or("Executado").trim();
                            Ok(format!("PowerShell: {first_line}"))
                        }
                        Err(e) => Err(e),
                    },
                    "pc_exec" => {
                        let (exec_kind, exec_cmd) = if let Some((first, second)) = a.split_once('|') {
                            let fk = first.trim().to_lowercase();
                            if matches!(
                                fk.as_str(),
                                "powershell" | "ps" | "terminal" | "cmd" | "open" | "app" | "url" | "process" | "file"
                            ) {
                                (first.trim(), second.trim())
                            } else {
                                ("powershell", a)
                            }
                        } else {
                            ("powershell", a)
                        };
                        let is_shell = matches!(
                            exec_kind.to_lowercase().as_str(),
                            "powershell" | "ps" | "terminal" | "cmd"
                        );
                        // Shell and processes run at once unless "Confirmar comandos
                        // do sistema" is on; deleting and opening scripts or downloaded
                        // programs always wait for Permitir (pc_guard.rs).
                        let lk = exec_kind.to_lowercase();
                        let needs = (confirm && (is_shell || lk == "process"))
                            || (lk == "file" && (exec_cmd.starts_with("delete:") || exec_cmd.strip_prefix("open:").is_some_and(|p| crate::pc_guard::open_needs_confirmation(p))))
                            || (matches!(lk.as_str(), "open" | "app" | "url") && crate::pc_guard::open_needs_confirmation(exec_cmd));
                        if needs {
                            pending_actions.push(queue_pending(exec_kind, exec_cmd, exec_kind));
                            actions.push(format!("Aguardando confirmação: {exec_kind}"));
                            rest = &after_prefix[end + 2..];
                            continue;
                        }
                        match jarvis_pc::execute_pc_action(exec_kind, exec_cmd) {
                            Ok(out) => {
                                let first_line = out.lines().next().unwrap_or("Executado").trim();
                                Ok(format!("{exec_kind}: {first_line}"))
                            }
                            Err(e) => Err(e),
                        }
                    }
                    "openbot" => {
                        let (cmd, ag) = if let Some((maybe_agent, rest_cmd)) = a.split_once('|') {
                            if is_known_agent(maybe_agent) {
                                (rest_cmd.trim().to_string(), normalize_agent(Some(maybe_agent.to_string())))
                            } else {
                                (a.to_string(), selected_agent.map(ToString::to_string))
                            }
                        } else {
                            (a.to_string(), selected_agent.map(ToString::to_string))
                        };
                        let label_ag = ag.clone().unwrap_or_else(|| "orquestrador".to_string());
                        tauri::async_runtime::spawn(async move {
                            if let Err(e) = send_to_openbot_webhook(cmd, None, ag).await {
                                if let Ok(appdata) = std::env::var("APPDATA") {
                                    let log_path = std::path::PathBuf::from(appdata)
                                        .join("OpenJarvis")
                                        .join("openbot_webhook.log");
                                    let _ = std::fs::write(&log_path, format!("ERR: {e}\n"));
                                }
                            }
                        });
                        Ok(format!("Comando enviado ao OpenBot ({label_ag})"))
                    }
                    other => Err(format!("Ação desconhecida: {other}")),
                };
                match outcome {
                    Ok(msg) => actions.push(msg),
                    Err(err) => actions.push(format!("Erro: {err}")),
                }
            }
            rest = &after_prefix[end + 2..];
        } else {
            clean.push_str("[[ACTION:");
            rest = after_prefix;
        }
    }
    clean.push_str(rest);
    (clean.trim().to_string(), actions, pending_actions)
}

/// Base64 to bytes, for other modules (WhatsApp images).
pub fn decode_base64_pub(input: &str) -> Result<Vec<u8>, String> {
    decode_base64(input.trim()).map_err(|e| e.to_string())
}

fn decode_base64(input: &str) -> Result<Vec<u8>, &'static str> {
    let cleaned: Vec<u8> = input
        .bytes()
        .filter(|b| !b.is_ascii_whitespace())
        .collect();
    if cleaned.len() % 4 != 0 {
        return Err("comprimento inválido");
    }
    let mut out = Vec::with_capacity(cleaned.len() / 4 * 3);
    for chunk in cleaned.chunks_exact(4) {
        let mut vals = [0u8; 4];
        let mut pad = 0;
        for i in 0..4 {
            let b = chunk[i];
            if b == b'=' {
                pad += 1;
                vals[i] = 0;
            } else {
                vals[i] = match b {
                    b'A'..=b'Z' => b - b'A',
                    b'a'..=b'z' => b - b'a' + 26,
                    b'0'..=b'9' => b - b'0' + 52,
                    b'+' => 62,
                    b'/' => 63,
                    _ => return Err("caractere inválido"),
                };
            }
        }
        out.push((vals[0] << 2) | (vals[1] >> 4));
        if pad < 2 {
            out.push((vals[1] << 4) | (vals[2] >> 2));
        }
        if pad < 1 {
            out.push((vals[2] << 6) | vals[3]);
        }
    }
    Ok(out)
}

fn encode_base64(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as usize;
        let b1 = if chunk.len() > 1 { chunk[1] as usize } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as usize } else { 0 };
        out.push(TABLE[b0 >> 2] as char);
        out.push(TABLE[((b0 & 0x03) << 4) | (b1 >> 4)] as char);
        out.push(if chunk.len() > 1 { TABLE[((b1 & 0x0f) << 2) | (b2 >> 6)] as char } else { '=' });
        out.push(if chunk.len() > 2 { TABLE[b2 & 0x3f] as char } else { '=' });
    }
    out
}

static DELIVERY_SEQ: AtomicU64 = AtomicU64::new(0);

/// A delivery id that does not repeat even for several sends in the same second.
fn openbot_delivery_id(ts: u64) -> String {
    let seq = DELIVERY_SEQ.fetch_add(1, Ordering::Relaxed);
    let mut rnd = [0u8; 6];
    let _ = getrandom::getrandom(&mut rnd);
    format!("jarvis-{ts}-{}-{seq}-{}", std::process::id(), hex::encode(rnd))
}

pub async fn send_to_openbot_webhook(
    command: String,
    project: Option<String>,
    agent: Option<String>,
) -> Result<String, String> {
    use hmac::{Hmac, Mac};
    use sha2::Sha256;

    // The registry fallback runs PowerShell with CREATE_NO_WINDOW (no console flash).
    let secret = secrets::get("openbot-webhook-secret")
        .or_else(|| jarvis_accounts::read_env_or_hkcu("OPENBOT_WEBHOOK_SECRET"))
        .ok_or_else(|| {
            "Segredo do webhook OpenBot não configurado (openbot-webhook-secret).".to_string()
        })?;

    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_secs();
    let delivery_id = openbot_delivery_id(ts);
    let webhook_url = jarvis_config::openbot_webhook_url();
    if !webhook_url.starts_with("https://") {
        return Err("O webhook do OpenBot precisa ser uma URL https://".to_string());
    }

    let payload = serde_json::json!({
        "type": "jarvis.command",
        "data": {
            "command": command,
            "project": project,
            "agent": agent,
        }
    });
    let body_bytes = serde_json::to_vec(&payload).map_err(|e| e.to_string())?;

    let mut mac =
        Hmac::<Sha256>::new_from_slice(secret.as_bytes()).map_err(|e| e.to_string())?;
    mac.update(format!("{ts}.{delivery_id}.").as_bytes());
    mac.update(&body_bytes);
    let sig = format!("sha256={}", hex::encode(mac.finalize().into_bytes()));

    let client = http_client()?;
    let res = client
        .post(&webhook_url)
        .header("content-type", "application/json")
        .header("x-openbot-timestamp", ts.to_string())
        .header("x-openbot-delivery-id", &delivery_id)
        .header("x-openbot-signature", sig)
        .body(body_bytes)
        .send()
        .await
        .map_err(|e| net_err("OpenBot Webhook", e))?;

    let status = res.status();
    let resp_text = res.text().await.unwrap_or_default();
    if let Ok(appdata) = std::env::var("APPDATA") {
        let log_path = std::path::PathBuf::from(appdata).join("OpenJarvis").join("openbot_webhook.log");
        let _ = std::fs::write(&log_path, format!("ts={ts} status={status} body={resp_text}\n"));
    }

    if status.is_success() {
        Ok("Comando enviado ao OpenBot".to_string())
    } else {
        Err(format!("OpenBot Webhook ({status})"))
    }
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ai_answers_by_the_users_name_for_it() {
        assert_eq!(system_prompt_named("Jarvis"), for_this_os(JARVIS_SYSTEM_PROMPT));
        assert_eq!(system_prompt_named("  "), for_this_os(JARVIS_SYSTEM_PROMPT));
        let p = system_prompt_named("Sexta-Feira");
        assert!(p.starts_with("Você é Sexta-Feira, o assistente"), "{}", &p[..60]);
        assert!(p.contains("SEU NOME é Sexta-Feira"));
    }

    #[test]
    fn failover_tries_other_keys_then_other_ais() {
        let g1 = Route::GeminiKey("key-one-aaaaaa".into());
        let g2 = Route::GeminiKey("key-two-bbbbbb".into());
        let groq = Route::Groq("groq-cccccc".into());
        let plan = failover_plan(
            &[g1.clone()],
            &[g1.clone(), groq.clone()],
            &[(g1.clone(), Some("acc1".into())), (g2.clone(), Some("acc2".into()))],
        );
        let order: Vec<_> = plan.iter().map(|(r, _)| r.clone()).collect();
        assert_eq!(order, vec![g1.clone(), g2.clone(), groq.clone()]);
        assert_eq!(plan[1].1.as_deref(), Some("acc2"));

        // A key that just ran out of quota is tried last.
        cool_down(&g1, "429 RESOURCE_EXHAUSTED quota");
        let plan = failover_plan(&[g1.clone()], &[g1.clone(), groq.clone()], &[(g2.clone(), Some("acc2".into()))]);
        assert_eq!(plan.last().map(|(r, _)| r.clone()), Some(g1));
    }

    fn creds() -> Creds {
        Creds {
            groq: None,
            gemini_key: None,
            gemini_oauth: None,
            openai: None,
            claude: None,
            antigravity: false,
            ollama_url: "http://localhost:11434".into(),
        }
    }

    /// The real Antigravity, with the Jarvis's tool list: it must ask for the
    /// right tool (nothing is run). cargo test -- --ignored antigravity_calls_tools --nocapture
    #[tokio::test]
    #[ignore]
    async fn antigravity_calls_tools() {
        let system = format!(
            "Você é o Jarvis, assistente de voz do PC do usuário. Responda em português, curto.\n{}\n\n{}",
            JARVIS_SYSTEM_PROMPT_TAGS.trim(),
            tool_catalog_prompt()
        );
        for (pedido, tool) in [("manda uma mensagem no WhatsApp pro Daniel dizendo que eu chego às 8", "whatsapp_send"), ("o que eu tenho na agenda hoje?", "calendar_list")] {
            let started = std::time::Instant::now();
            let (raw, _) = call_text_route(&Route::Antigravity, &system, pedido, &[], None).await.expect("Antigravity respondeu");
            let calls = parse_tool_tags(&raw);
            println!("{pedido} -> {} ms: {:?}", started.elapsed().as_millis(), calls);
            assert!(calls.iter().any(|(n, _)| n == tool), "esperava {tool}: {raw}");
        }
    }

    #[test]
    fn every_ai_gets_every_tool_by_tag() {
        let catalog = tool_catalog_prompt();
        for t in ["whatsapp_send", "whatsapp_call", "calendar_list", "trello_create", "gmail_search"] {
            assert!(catalog.contains(&format!("- {t}(")), "{t} missing");
        }
        let short = tool_catalog_short();
        assert!(short.contains("whatsapp_send(to,message?)"), "{}", &short[..400.min(short.len())]);
        assert!(short.len() * 3 < catalog.len(), "short {} vs full {}", short.len(), catalog.len());
        let raw = "Vou ver.\n[[TOOL:whatsapp_send {\"to\": \"Daniel\", \"message\": \"chego às 8 [ok]\"}]]\n[[TOOL:calendar_list {}]]\n[[TOOL:daily_briefing]]";
        let calls = parse_tool_tags(raw);
        assert_eq!(calls.len(), 3);
        assert_eq!(calls[0].0, "whatsapp_send");
        assert_eq!(calls[0].1["message"], "chego às 8 [ok]");
        assert_eq!(calls[1].0, "calendar_list");
        assert_eq!(calls[2].0, "daily_briefing");
        assert_eq!(strip_tool_tags(raw), "Vou ver.");
    }

    /// The real transcription, the way a command is sent. Give it 16 kHz mono
    /// WAVs in JARVIS_STT_DIR: cargo test -- --ignored real_transcription --nocapture
    #[tokio::test]
    #[ignore]
    async fn real_transcription() {
        let dir = std::env::var("JARVIS_STT_DIR").expect("JARVIS_STT_DIR");
        let mut files: Vec<_> = std::fs::read_dir(dir).unwrap().flatten().map(|e| e.path()).collect();
        files.sort();
        for f in files {
            let bytes = std::fs::read(&f).unwrap();
            let audio: Vec<f32> = bytes[44..].chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0).collect();
            let b64 = |a: &[f32]| crate::wakeword::base64(&crate::wakeword::wav_bytes(a));
            let before = jarvis_transcribe(b64(&audio), "audio/wav".into()).await;
            let after = jarvis_transcribe(b64(&crate::wakeword::prepare_command(audio, 1800.0)), "audio/wav".into()).await;
            println!("{:?} antes={before:?} depois={after:?}", f.file_name().unwrap());
        }
    }

    #[test]
    fn the_best_openai_model_is_picked() {
        let l = |ids: &[(&str, i64)]| ids.iter().map(|(i, c)| (i.to_string(), *c)).collect::<Vec<_>>();
        let listed = l(&[("gpt-4o-mini", 1), ("gpt-5.5", 9), ("gpt-5.5-mini", 10), ("gpt-realtime", 11), ("gpt-5", 5), ("text-embedding-3", 12)]);
        assert_eq!(best_openai_model(&listed), "gpt-5.5");
        let with_astra = l(&[("gpt-5.5", 9), ("astra-1", 3)]);
        assert_eq!(best_openai_model(&with_astra), "astra-1");
        assert_eq!(best_openai_model(&[]), OPENAI_MODEL);
    }

    #[test]
    fn the_signed_in_account_comes_before_an_api_key() {
        let c = Creds { gemini_key: Some("k".into()), gemini_oauth: Some("t".into()), claude: Some("c".into()), ..creds() };
        assert_eq!(plan_routes("gemini", &c, false, false, false, &[]).unwrap(), vec![Route::GeminiOAuth("t".into()), Route::GeminiKey("k".into())]);
        assert_eq!(plan_routes("claude", &c, false, true, false, &[]).unwrap(), vec![Route::ClaudeCli, Route::Claude("c".into())]);
    }

    #[test]
    fn auto_mode_lists_every_connected_provider_in_order() {
        let c = Creds {
            gemini_key: Some("g".into()),
            groq: Some("q".into()),
            openai: Some("o".into()),
            claude: Some("c".into()),
            ..creds()
        };
        let routes = plan_routes("auto", &c, false, true, false, &[]).unwrap();
        assert_eq!(
            routes,
            vec![
                Route::GeminiKey("g".into()),
                Route::Groq("q".into()),
                Route::OpenAi("o".into()),
                Route::ClaudeCli,
                Route::Claude("c".into()),
            ]
        );
    }

    #[test]
    fn auto_mode_follows_the_users_order() {
        let c = Creds { gemini_key: Some("g".into()), groq: Some("q".into()), openai: Some("o".into()), claude: Some("c".into()), ..creds() };
        let order = vec!["claude".to_string(), "groq".to_string()];
        assert_eq!(
            plan_routes("auto", &c, false, false, false, &order).unwrap(),
            vec![Route::Claude("c".into()), Route::Groq("q".into()), Route::GeminiKey("g".into()), Route::OpenAi("o".into())]
        );
        // Unknown names and repeats are ignored; the rest keep the default order.
        assert_eq!(ai_order(&["OpenAI".into(), "x".into(), "openai".into()]), vec!["openai", "gemini", "groq", "claude"]);
    }

    #[test]
    fn auto_mode_without_any_account_says_what_to_do() {
        let err = plan_routes("auto", &creds(), false, false, false, &[]).unwrap_err();
        assert!(err.contains("Nenhuma conta conectada"));
    }

    #[test]
    fn a_specific_mode_never_falls_back_to_another_provider() {
        let c = Creds { groq: Some("q".into()), gemini_key: Some("g".into()), ..creds() };
        assert_eq!(plan_routes("groq", &c, false, false, false, &[]).unwrap(), vec![Route::Groq("q".into())]);
        assert!(plan_routes("openai", &c, false, false, false, &[]).is_err());
    }

    #[test]
    fn images_only_go_to_vision_providers() {
        let c = Creds { groq: Some("q".into()), openai: Some("o".into()), ..creds() };
        assert_eq!(plan_routes("auto", &c, true, true, true, &[]).unwrap(), vec![Route::OpenAi("o".into())]);
        let none = Creds { groq: Some("q".into()), ..creds() };
        assert!(plan_routes("auto", &none, true, false, false, &[]).is_err());
    }

    #[test]
    fn destructive_commands_are_flagged_as_danger() {
        assert_eq!(risk_level("Remove-Item C:\\temp -Recurse"), "danger");
        assert_eq!(risk_level("Stop-Process -Name chrome"), "danger");
        assert_eq!(risk_level("Get-Date"), "warning");
    }

    #[test]
    fn queued_actions_wait_until_confirmed_or_cancelled() {
        let a = queue_pending("powershell", "Get-Date", "Ver a hora");
        let b = queue_pending("powershell", "Get-Date", "Ver a hora");
        assert_ne!(a.id, b.id);
        assert!(jarvis_list_pending_actions().iter().any(|p| p.id == a.id));
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let res = rt.block_on(jarvis_execute_confirmed_action(a.id.clone(), false)).unwrap();
        assert!(!res.executed);
        assert!(!jarvis_list_pending_actions().iter().any(|p| p.id == a.id));
        // A second answer for the same action is refused.
        assert!(rt.block_on(jarvis_execute_confirmed_action(a.id, true)).is_err());
        let _ = rt.block_on(jarvis_execute_confirmed_action(b.id, false));
    }

    /// Live: Ajustes → IA local → Testar resposta, against this PC's Ollama.
    #[test]
    #[ignore]
    fn the_settings_test_reaches_the_local_ollama() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let r = rt.block_on(jarvis_ollama_test(String::new(), String::new())).unwrap();
        println!("{} em {:.1} s: {}", r.model, r.secs, r.reply);
        assert!(!r.reply.is_empty());
        let e = rt.block_on(jarvis_ollama_test(String::new(), "modelo-que-nao-existe:1b".into())).err().unwrap();
        println!("{e}");
        let e = rt.block_on(jarvis_ollama_test("http://127.0.0.1:1".into(), String::new())).err().unwrap();
        println!("{e}");
    }

    /// Live: the local Ollama with the Jarvis's real instructions.
    /// `cargo test local_ollama_follows_the_jarvis -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn local_ollama_follows_the_jarvis() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let system = format!("{JARVIS_SYSTEM_PROMPT}\n{}\n{}", crate::pc_guard::UNTRUSTED_RULE, JARVIS_SYSTEM_PROMPT_TAGS.trim());
        for ask in ["me lembra de ligar pro dentista às 16h", "liga um timer de 5 minutos pro chá", "anota que preciso pagar a internet", "me conta uma curiosidade curta sobre o espaço"] {
            let t = std::time::Instant::now();
            let out = rt.block_on(call_ollama("http://127.0.0.1:11434", &system, ask, &[])).unwrap();
            println!("{:.1} s | {ask} -> {}", t.elapsed().as_secs_f32(), out.replace('\n', " "));
        }
    }

    #[test]
    fn the_local_model_is_the_chosen_or_an_installed_one() {
        assert_eq!(pick_ollama_model("llama3.2", &[]), "llama3.2");
        assert_eq!(pick_ollama_model("", &[]), OLLAMA_DEFAULT_MODEL);
        assert_eq!(pick_ollama_model("", &["gemma3:1b".into(), OLLAMA_DEFAULT_MODEL.into()]), OLLAMA_DEFAULT_MODEL);
        assert_eq!(pick_ollama_model("", &["gemma3:1b".into()]), "gemma3:1b");
    }

    #[test]
    fn agent_names_are_normalized() {
        assert_eq!(normalize_agent(Some("Frontend".into())).as_deref(), Some("frontend-mobile"));
        assert_eq!(normalize_agent(Some("UI/UX".into())).as_deref(), Some("ui-ux"));
        assert_eq!(normalize_agent(Some("  ".into())), None);
        assert!(is_known_agent("devops"));
        assert!(!is_known_agent("hacker"));
    }

    #[test]
    fn base64_round_trips() {
        for input in [&b""[..], b"a", b"ab", b"abc", b"Jarvis \xc3\xa9 legal"] {
            assert_eq!(decode_base64(&encode_base64(input)).unwrap(), input);
        }
        assert!(decode_base64("abc").is_err());
    }

    #[test]
    fn empty_gemini_answers_say_why() {
        let max = json!({ "candidates": [{ "finishReason": "MAX_TOKENS", "content": {} }] });
        assert!(empty_reason(&max).contains("limite"));
        let blocked = json!({ "promptFeedback": { "blockReason": "SAFETY" } });
        assert!(empty_reason(&blocked).contains("bloqueado"));
        assert!(empty_reason(&json!({ "candidates": [] })).contains("nenhuma resposta"));
        let stop = json!({ "candidates": [{ "finishReason": "STOP", "content": { "parts": [] } }] });
        assert!(empty_reason(&stop).contains("sem escrever"));
    }

    #[test]
    fn webhook_delivery_ids_never_repeat_in_the_same_second() {
        let a = openbot_delivery_id(1_700_000_000);
        let b = openbot_delivery_id(1_700_000_000);
        assert_ne!(a, b);
    }
}

#[cfg(test)]
mod voice_probe {
    /// Sends %TEMP%\jarvis-voice-test.wav through the real transcription path
    /// with the connected keys: `cargo test transcribes_a_sample -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn transcribes_a_sample() {
        let path = std::env::temp_dir().join("jarvis-voice-test.wav");
        let bytes = std::fs::read(&path).expect("gere o WAV de teste antes");
        const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut b64 = String::new();
        for c in bytes.chunks(3) {
            let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
            b64.push(T[(n >> 18) as usize & 63] as char);
            b64.push(T[(n >> 12) as usize & 63] as char);
            b64.push(if c.len() > 1 { T[(n >> 6) as usize & 63] as char } else { '=' });
            b64.push(if c.len() > 2 { T[n as usize & 63] as char } else { '=' });
        }
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let started = std::time::Instant::now();
        let r = rt.block_on(super::jarvis_transcribe(b64, "audio/wav".into()));
        println!("{:?} em {:?}", r, started.elapsed());
    }
}
