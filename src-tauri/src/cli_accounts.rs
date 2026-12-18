//! Accounts signed in through the AIs' own CLIs: the Antigravity CLI (`agy`,
//! the Google account and its Google AI Pro / Ultra quota, Gemini 4 Neon)
//! and Claude Code. The Jarvis asks the CLI itself for answers and for what
//! is left of the plan; it never reads their tokens. (The same approach as
//! the Agentes Hub project.)

use serde::Serialize;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::process::Stdio;
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

/// The model for answers: the newest Gemini, as the user runs it in Antigravity.
pub const AGY_MODEL: &str = "gemini-4-neon-high";
/// The official installer (what Antigravity's site gives).
pub const AGY_INSTALL: &str = "irm https://antigravity.google/cli/install.ps1 | iex";
/// The same installer for macOS and Linux (installs to ~/.local/bin/agy).
#[cfg(unix)]
pub const AGY_INSTALL_UNIX: &str = "curl -fsSL https://antigravity.google/cli/install.sh | bash";

fn home() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(PathBuf::from)
}

/// `agy`: its installer's folder (%LOCALAPPDATA%\agy\bin) first — right after
/// installing it is not on the PATH yet — then the PATH.
pub fn agy_binary() -> Option<PathBuf> {
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        let exe = PathBuf::from(local).join("agy").join("bin").join(if cfg!(windows) { "agy.exe" } else { "agy" });
        if exe.is_file() {
            return Some(exe);
        }
    }
    // macOS: the installer puts it in ~/.local/bin, which an app opened from
    // Finder does not have on its PATH.
    #[cfg(target_os = "macos")]
    if let Some(p) = crate::platform::find_on_path("agy") {
        return Some(p);
    }
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .filter(|d| !d.to_string_lossy().to_lowercase().contains("openbot"))
        .flat_map(|d| [d.join("agy.exe"), d.join("agy.cmd"), d.join("agy")])
        .find(|p| p.is_file())
}

/// The Google account signed in to Antigravity (its CLI shares the file).
pub fn agy_account() -> Option<String> {
    let raw = std::fs::read_to_string(home()?.join(".gemini").join("google_accounts.json")).ok()?;
    let v: Value = serde_json::from_str(&raw).ok()?;
    v["active"].as_str().map(str::trim).filter(|s| !s.is_empty()).map(String::from)
}

/// Installed and signed in: the Gemini route goes through it first.
pub fn agy_ready() -> bool {
    agy_binary().is_some() && agy_account().is_some()
}

fn command(exe: &std::path::Path) -> tokio::process::Command {
    let mut cmd = tokio::process::Command::new(exe);
    // Never as a child of a Claude Code session (when the Jarvis runs from one).
    for (k, _) in std::env::vars_os() {
        let k = k.to_string_lossy().to_string();
        if k == "CLAUDECODE" || k.starts_with("CLAUDE_CODE_") {
            cmd.env_remove(&k);
        }
    }
    cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true);
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000);
    cmd
}

/// One answer from Gemini through Antigravity. The CLI has tools of its own,
/// so it runs in an empty folder: it acts only through the Jarvis's tags.
pub async fn agy_ask(full_prompt: &str) -> Result<String, String> {
    let exe = agy_binary().ok_or("Antigravity não instalado. Em Ajustes → IA & Voz → Contas, clique em Entrar com Antigravity.")?;
    let dir = std::env::temp_dir().join(format!("jarvis-agy-{}", std::process::id()));
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let started = Instant::now();
    let mut child = command(&exe)
        .args(["--input-format", "stream-json", "--output-format", "stream-json", "--model", AGY_MODEL])
        .current_dir(&dir)
        .spawn()
        .map_err(|e| format!("Antigravity: não iniciou ({e})."))?;
    if let Some(mut stdin) = child.stdin.take() {
        let line = format!("{}\n", json!({ "event": "user", "message": { "content": full_prompt } }));
        stdin.write_all(line.as_bytes()).await.map_err(|e| e.to_string())?;
    }
    let out = tokio::time::timeout(Duration::from_secs(120), child.wait_with_output())
        .await
        .map_err(|_| "Antigravity demorou demais para responder.".to_string())?
        .map_err(|e| e.to_string())?;
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    let r = parse_agy_result(&stdout).map_err(|e| if e.is_empty() { agy_error(&stderr) } else { e });
    crate::log::line(format!("antigravity: {AGY_MODEL} {} em {} ms", if r.is_ok() { "respondeu" } else { "falhou" }, started.elapsed().as_millis()));
    r
}

/// The last {"event":"result"} line: the answer, or why it failed ("" = none).
fn parse_agy_result(stdout: &str) -> Result<String, String> {
    let fim = stdout
        .lines()
        .rev()
        .filter_map(|l| serde_json::from_str::<Value>(l.trim()).ok())
        .find(|v| v["event"] == "result")
        .ok_or_else(String::new)?;
    let res = &fim["result"];
    if res["status"] != "SUCCESS" {
        return Err(format!("Antigravity: {}", res["error"].as_str().unwrap_or("falhou")));
    }
    let text = res["response"].as_str().unwrap_or_default().trim().to_string();
    if text.is_empty() {
        return Err("Antigravity não retornou resposta.".into());
    }
    Ok(text)
}

fn agy_error(stderr: &str) -> String {
    let s = stderr.trim();
    let low = s.to_lowercase();
    if low.contains("login") || low.contains("sign in") || low.contains("unauthenticated") {
        return "Antigravity sem login: em Ajustes → IA & Voz → Contas, clique em Entrar com Antigravity.".into();
    }
    if low.contains("quota") || low.contains("exhausted") || low.contains("429") {
        return "429: o limite do plano no Antigravity acabou por agora.".into();
    }
    format!("Antigravity falhou: {}", s.chars().take(300).collect::<String>())
}

// ── What is left of each plan ────────────────────────────────────────────────

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct PlanWindow {
    /// "Gemini · 5 h", "Semana"…
    pub name: String,
    /// What is left, 0–100.
    pub left: f64,
    /// When it starts over (ISO 8601), when the account says.
    pub resets_at: Option<String>,
}

#[derive(Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct CliStatus {
    pub installed: bool,
    pub logged_in: bool,
    pub email: String,
    pub plan: String,
    pub windows: Vec<PlanWindow>,
    pub error: Option<String>,
}

async fn run(exe: &std::path::Path, args: &[&str]) -> Result<String, String> {
    let child = command(exe).args(args).current_dir(std::env::temp_dir()).spawn().map_err(|e| e.to_string())?;
    let out = tokio::time::timeout(Duration::from_secs(45), child.wait_with_output())
        .await
        .map_err(|_| "demorou demais para responder".to_string())?
        .map_err(|e| e.to_string())?;
    Ok(String::from_utf8_lossy(&out.stdout).to_string())
}

fn agy_windows(v: &Value) -> Vec<PlanWindow> {
    let mut out = Vec::new();
    for g in v["command"]["data"]["groups"].as_array().into_iter().flatten() {
        let group = g["name"].as_str().unwrap_or("Modelos").replace(" Models", "").replace(" models", "").replace(" and ", " e ");
        for b in g["buckets"].as_array().into_iter().flatten() {
            let window = match b["window"].as_str() {
                Some("5h") => "5 h",
                Some("weekly") => "semana",
                Some(o) => o,
                None => "",
            };
            out.push(PlanWindow {
                name: format!("{group} · {window}"),
                left: (b["remaining_fraction"].as_f64().unwrap_or(0.0) * 100.0).clamp(0.0, 100.0),
                resets_at: b["reset_time"].as_str().filter(|s| !s.is_empty()).map(String::from),
            });
        }
    }
    out
}

/// Antigravity: installed, the Google account, and what is left of the plan.
#[tauri::command]
pub async fn jarvis_agy_status(usage: Option<bool>) -> Result<CliStatus, String> {
    let mut s = CliStatus { email: agy_account().unwrap_or_default(), ..Default::default() };
    let Some(exe) = agy_binary() else { return Ok(s) };
    s.installed = true;
    s.logged_in = !s.email.is_empty();
    if !s.logged_in || usage != Some(true) {
        return Ok(s);
    }
    match run(&exe, &["usage", "--json"]).await {
        Ok(out) => {
            let v: Value = serde_json::from_str(out.trim()).unwrap_or(Value::Null);
            s.plan = v["command"]["data"]["plan"].as_str().or(v["command"]["data"]["tier"].as_str()).unwrap_or("").to_string();
            s.windows = agy_windows(&v);
            if s.windows.is_empty() {
                s.error = Some(v["error"].as_str().unwrap_or("O Antigravity não informou o consumo.").to_string());
            }
        }
        Err(e) => s.error = Some(e),
    }
    Ok(s)
}

/// Claude Code in control mode (no task): its account and, from the plan,
/// what is left of the 5-hour and weekly windows.
#[tauri::command]
pub async fn jarvis_claude_usage() -> Result<CliStatus, String> {
    let mut s = CliStatus::default();
    let Some(exe) = crate::jarvis_brain::cli_binary("claude") else { return Ok(s) };
    s.installed = true;
    let mut child = command(&exe)
        .args(["-p", "--input-format", "stream-json", "--output-format", "stream-json", "--verbose", "--strict-mcp-config"])
        .current_dir(std::env::temp_dir())
        .spawn()
        .map_err(|e| e.to_string())?;
    let mut stdin = child.stdin.take().ok_or("sem stdin")?;
    let mut lines = BufReader::new(child.stdout.take().ok_or("sem stdout")?).lines();
    let ask = |id: &str, req: Value| format!("{}\n", json!({ "type": "control_request", "request_id": id, "request": req }));
    let work = async {
        stdin.write_all(ask("i1", json!({ "subtype": "initialize" })).as_bytes()).await.map_err(|e| e.to_string())?;
        let mut init = Value::Null;
        let mut usage = Value::Null;
        while let Some(l) = lines.next_line().await.map_err(|e| e.to_string())? {
            let Ok(v) = serde_json::from_str::<Value>(&l) else { continue };
            if v["type"] != "control_response" {
                continue;
            }
            let r = &v["response"];
            match r["request_id"].as_str() {
                Some("i1") => {
                    init = r["response"].clone();
                    stdin.write_all(ask("u1", json!({ "subtype": "get_usage", "skip_behaviors": true })).as_bytes()).await.map_err(|e| e.to_string())?;
                }
                Some("u1") => {
                    usage = r["response"].clone();
                    break;
                }
                _ => {}
            }
        }
        Ok::<_, String>((init, usage))
    };
    let r = tokio::time::timeout(Duration::from_secs(45), work).await.map_err(|_| "O Claude Code demorou demais.".to_string());
    let _ = child.kill().await;
    match r.and_then(|x| x) {
        Ok((init, usage)) => {
            s.logged_in = !(init["account"]["tokenSource"] == "none" && init["account"]["apiKeySource"].is_null());
            s.email = init["account"]["email"].as_str().unwrap_or("").to_string();
            s.plan = usage["subscription_type"].as_str().or(init["account"]["subscriptionType"].as_str()).unwrap_or("").to_string();
            s.windows = claude_windows(&usage["rate_limits"]);
            if s.logged_in && s.windows.is_empty() {
                s.error = Some("A conta não informou limites.".into());
            }
        }
        Err(e) => s.error = Some(e),
    }
    Ok(s)
}

fn claude_windows(rl: &Value) -> Vec<PlanWindow> {
    let mut out = Vec::new();
    for (key, name) in [("five_hour", "Sessão (5 h)"), ("seven_day", "Semana"), ("seven_day_opus", "Semana · Opus"), ("seven_day_sonnet", "Semana · Sonnet")] {
        let v = &rl[key];
        if let Some(used) = v["utilization_precise"].as_f64().or_else(|| v["utilization"].as_f64()) {
            out.push(PlanWindow { name: name.into(), left: (100.0 - used).clamp(0.0, 100.0), resets_at: v["resets_at"].as_str().map(String::from) });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_answer_is_the_last_result_line() {
        let out = "{\"event\":\"start\"}\n{\"event\":\"result\",\"result\":{\"status\":\"SUCCESS\",\"response\":\"A capital é Camberra.\\n\"}}\n";
        assert_eq!(parse_agy_result(out).unwrap(), "A capital é Camberra.");
        let fail = "{\"event\":\"result\",\"result\":{\"status\":\"ERROR\",\"error\":\"quota\"}}";
        assert!(parse_agy_result(fail).unwrap_err().contains("quota"));
        assert_eq!(parse_agy_result("nada").unwrap_err(), "");
    }

    #[test]
    fn plan_windows_are_read_from_agy_and_claude() {
        let agy = json!({"command":{"data":{"groups":[{"name":"Gemini Models","buckets":[{"window":"weekly","remaining_fraction":0.86,"reset_time":"2026-12-20T10:00:00Z"},{"window":"5h","remaining_fraction":1.0}]}]}}});
        let w = agy_windows(&agy);
        assert_eq!(w[0].name, "Gemini · semana");
        assert!((w[0].left - 86.0).abs() < 0.01);
        assert_eq!(w[1].name, "Gemini · 5 h");
        let cl = claude_windows(&json!({"five_hour":{"utilization":30.0,"resets_at":"x"},"seven_day":{"utilization_precise":12.5}}));
        assert_eq!(cl.len(), 2);
        assert!((cl[0].left - 70.0).abs() < 0.01);
        assert!((cl[1].left - 87.5).abs() < 0.01);
    }

    /// This PC's real Antigravity. Run: cargo test -- --ignored real_antigravity --nocapture
    #[tokio::test]
    #[ignore]
    async fn real_antigravity() {
        let s = jarvis_agy_status(Some(true)).await.unwrap();
        println!("instalado={} login={} plano={:?} erro={:?}", s.installed, s.logged_in, s.plan, s.error);
        for w in &s.windows {
            println!("  {} resta {:.0}% reinicia {:?}", w.name, w.left, w.resets_at);
        }
        let r = agy_ask("Responda só com a palavra: ok").await;
        println!("resposta: {r:?}");
        assert!(r.is_ok());
        let c = jarvis_claude_usage().await.unwrap();
        println!("claude login={} plano={:?} janelas={:?} erro={:?}", c.logged_in, c.plan, c.windows.iter().map(|w| (&w.name, w.left)).collect::<Vec<_>>(), c.error);
    }
}
