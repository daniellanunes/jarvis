// macOS equivalents of the Windows-only helpers the assistant uses: volume,
// media keys, what is playing, screenshots, system stats, processes, the
// clipboard and the app list.
//
// Everything goes through the tools every Mac has (osascript, screencapture,
// pbcopy/pbpaste, sysctl, vm_stat, df, ps, pkill), each started with its
// arguments one by one, never through a shell. Text from the user only ever
// reaches AppleScript as a quoted string literal (see `quote`).

use std::collections::HashSet;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

// ── AppleScript ───────────────────────────────────────────────────────────────

/// Runs an AppleScript and returns what it printed, trimmed.
pub fn osascript(script: &str) -> Result<String, String> {
    let out = Command::new("/usr/bin/osascript")
        .args(["-e", script])
        .output()
        .map_err(|e| format!("osascript: {e}"))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).trim_end().to_string())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

/// A Rust string as an AppleScript string literal.
pub fn quote(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

fn app_running(name: &str) -> bool {
    osascript(&format!("return application {} is running", quote(name))).as_deref() == Ok("true")
}

// ── Volume ────────────────────────────────────────────────────────────────────

pub fn set_volume(percent: u32) -> Result<(), String> {
    osascript(&format!("set volume output volume {}", percent.min(100))).map(|_| ())
}

pub fn get_volume() -> Option<u32> {
    osascript("output volume of (get volume settings)").ok()?.trim().parse().ok()
}

pub fn set_mute(mute: bool) -> Result<(), String> {
    osascript(&format!("set volume output muted {mute}")).map(|_| ())
}

pub fn set_mic_mute(mute: bool) -> Result<(), String> {
    // There is no input mute on a Mac: the input volume at 0 is the same thing.
    // Unmuting brings it back to a sensible level.
    let level = if mute { 0 } else { 75 };
    osascript(&format!("set volume input volume {level}")).map(|_| ())
}

// ── Media ─────────────────────────────────────────────────────────────────────

/// The player app that is running, Spotify first, then Music.
fn player() -> Option<&'static str> {
    ["Spotify", "Music"].into_iter().find(|app| app_running(app))
}

/// Play/pause/next/previous on Spotify or Music, and the volume keys.
pub fn media_control(action: &str) -> Result<String, String> {
    let lower = action.trim().to_lowercase();
    let step = |delta: i32| -> Result<String, String> {
        let now = get_volume().unwrap_or(50) as i32;
        set_volume((now + delta).clamp(0, 100) as u32)?;
        Ok(if delta > 0 { "Aumentar volume".into() } else { "Diminuir volume".into() })
    };
    let (command, label) = match lower.as_str() {
        "play" => ("play", "Play"),
        "pause" => ("pause", "Pause"),
        "play_pause" | "toggle" | "playpause" => ("playpause", "Play/Pause"),
        "next" | "proxima" | "próxima" => ("next track", "Próxima faixa"),
        "prev" | "previous" | "anterior" => ("previous track", "Faixa anterior"),
        "vol_up" | "volume_up" | "aumentar" => return step(10),
        "vol_down" | "volume_down" | "diminuir" => return step(-10),
        "mute" | "mudo" => {
            let muted = osascript("output muted of (get volume settings)").as_deref() == Ok("true");
            set_mute(!muted)?;
            return Ok("Mudo".into());
        }
        _ => return Err(format!("Ação de mídia desconhecida: {action}")),
    };
    let app = player().ok_or("Nenhum player aberto (Spotify ou Música)")?;
    osascript(&format!("tell application {} to {command}", quote(app)))?;
    Ok(label.to_string())
}

/// What Spotify or Music is playing: (title, artist, album, playing, app).
pub fn now_playing() -> Option<(String, String, String, bool, String)> {
    let app = player()?;
    let script = format!(
        "tell application {}\nif player state is stopped then return \"\"\nset t to current track\nreturn (name of t) & linefeed & (artist of t) & linefeed & (album of t) & linefeed & (player state as string)\nend tell",
        quote(app)
    );
    let text = osascript(&script).ok()?;
    let mut lines = text.lines();
    let title = lines.next()?.trim().to_string();
    if title.is_empty() {
        return None;
    }
    let artist = lines.next().unwrap_or("").trim().to_string();
    let album = lines.next().unwrap_or("").trim().to_string();
    let playing = lines.next().map(|s| s.trim() == "playing").unwrap_or(false);
    Some((title, artist, album, playing, app.to_string()))
}

// ── Screen ────────────────────────────────────────────────────────────────────

/// The main display as a base64 PNG. The first time, macOS asks for the
/// Screen Recording permission; without it only the wallpaper is captured.
pub fn capture_screen_base64() -> Result<String, String> {
    let path = std::env::temp_dir().join(format!("jarvis-screen-{}.png", std::process::id()));
    let status = Command::new("/usr/sbin/screencapture")
        .args(["-x", "-m", "-t", "png"])
        .arg(&path)
        .status()
        .map_err(|e| format!("Falha ao capturar tela: {e}"))?;
    let bytes = std::fs::read(&path);
    let _ = std::fs::remove_file(&path);
    if !status.success() {
        return Err("Falha ao capturar tela".into());
    }
    let bytes = bytes.map_err(|e| format!("Falha ao ler a captura: {e}"))?;
    if bytes.is_empty() {
        return Err("Captura de tela vazia".into());
    }
    Ok(crate::claude::base64_for(&bytes))
}

// ── System stats ──────────────────────────────────────────────────────────────

fn sysctl(name: &str) -> Option<String> {
    let out = Command::new("/usr/sbin/sysctl").args(["-n", name]).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// (used GB, total GB): "used" the way Activity Monitor counts it — app
/// memory (active + wired + compressed).
pub fn memory_gb() -> Option<(f64, f64)> {
    let total: f64 = sysctl("hw.memsize")?.parse().ok()?;
    let out = Command::new("/usr/bin/vm_stat").output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    let page: f64 = text
        .lines()
        .next()
        .and_then(|l| l.split("page size of ").nth(1))
        .and_then(|s| s.split_whitespace().next())
        .and_then(|s| s.parse().ok())
        .unwrap_or(4096.0);
    let pages = |key: &str| -> f64 {
        text.lines()
            .find(|l| l.starts_with(key))
            .and_then(|l| l.rsplit(':').next())
            .and_then(|v| v.trim().trim_end_matches('.').parse::<f64>().ok())
            .unwrap_or(0.0)
    };
    let used = (pages("Pages active") + pages("Pages wired down") + pages("Pages occupied by compressor")) * page;
    let gb = 1024.0 * 1024.0 * 1024.0;
    Some(((used / gb * 10.0).round() / 10.0, (total / gb * 10.0).round() / 10.0))
}

/// CPU in use, 0…100: the sum of every process's share over the core count.
pub fn cpu_percent() -> u32 {
    let cores: f64 = sysctl("hw.logicalcpu").and_then(|s| s.parse().ok()).unwrap_or(1.0);
    let Ok(out) = Command::new("/bin/ps").args(["-A", "-o", "%cpu="]).output() else { return 0 };
    let sum: f64 = String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|l| l.trim().replace(',', ".").parse::<f64>().ok())
        .sum();
    (sum / cores).round().clamp(0.0, 100.0) as u32
}

/// (free GB, total GB) of the startup disk's data volume.
pub fn disk_gb() -> Option<(f64, f64)> {
    let out = Command::new("/bin/df").args(["-k", "/System/Volumes/Data"]).output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    let line = text.lines().nth(1)?;
    let cols: Vec<&str> = line.split_whitespace().collect();
    let total_kb: f64 = cols.get(1)?.parse().ok()?;
    let free_kb: f64 = cols.get(3)?.parse().ok()?;
    let gb = 1024.0 * 1024.0;
    Some(((free_kb / gb).round(), (total_kb / gb).round()))
}

// ── Processes ─────────────────────────────────────────────────────────────────

/// Names of the running processes of this user, lower-cased.
pub fn running_programs() -> HashSet<String> {
    let mut set = HashSet::new();
    let uid = unsafe { libc::getuid() }.to_string();
    let Ok(out) = Command::new("/bin/ps").args(["-U", &uid, "-o", "comm="]).output() else { return set };
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        let path = line.trim();
        // `comm` is the executable's path: "/Applications/Safari.app/Contents/MacOS/Safari".
        if let Some(name) = path.rsplit('/').next() {
            if !name.is_empty() {
                set.insert(name.to_lowercase());
            }
        }
    }
    set
}

/// Quits an app by name, the polite way first (like Cmd-Q), then `pkill`.
pub fn close_program(name: &str) -> Result<String, String> {
    let name = name.trim().trim_end_matches(".exe").trim_end_matches(".app");
    if name.is_empty() {
        return Err("Nome vazio".into());
    }
    if app_running(name) && osascript(&format!("tell application {} to quit", quote(name))).is_ok() {
        return Ok(format!("{name} fechado"));
    }
    kill(name)
}

/// `kill:<name or PID>`.
pub fn kill(target: &str) -> Result<String, String> {
    let t = target.trim();
    let status = if !t.is_empty() && t.chars().all(|c| c.is_ascii_digit()) {
        Command::new("/bin/kill").arg(t).status()
    } else {
        Command::new("/usr/bin/pkill").args(["-x", t]).status()
    }
    .map_err(|e| e.to_string())?;
    if status.success() {
        Ok(format!("Processo {t} encerrado."))
    } else {
        Err(format!("{t} não estava aberto"))
    }
}

/// The ten processes using the most memory, as text.
pub fn top_processes() -> Option<String> {
    let out = Command::new("/bin/ps").args(["-A", "-m", "-o", "pid=,rss=,comm="]).output().ok()?;
    let lines: Vec<String> = String::from_utf8_lossy(&out.stdout)
        .lines()
        .take(10)
        .filter_map(|l| {
            let mut it = l.split_whitespace();
            let pid = it.next()?;
            let kb: f64 = it.next()?.parse().ok()?;
            let comm: String = it.collect::<Vec<_>>().join(" ");
            let name = comm.rsplit('/').next().unwrap_or(&comm).to_string();
            Some(format!("{name} (PID {pid}): {:.1} MB", kb / 1024.0))
        })
        .collect();
    (!lines.is_empty()).then(|| lines.join("\n"))
}

// ── Clipboard ─────────────────────────────────────────────────────────────────

pub fn clipboard_text() -> String {
    Command::new("/usr/bin/pbpaste")
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default()
}

pub fn write_clipboard(text: &str) {
    let Ok(mut child) = Command::new("/usr/bin/pbcopy").stdin(Stdio::piped()).spawn() else { return };
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(text.as_bytes());
    }
    let _ = child.wait();
}

// ── Apps ──────────────────────────────────────────────────────────────────────

/// The folders apps live in, searched for `*.app` bundles.
pub fn app_roots() -> Vec<PathBuf> {
    let home = crate::platform::home_dir();
    [
        PathBuf::from("/Applications"),
        PathBuf::from("/Applications/Utilities"),
        PathBuf::from("/System/Applications"),
        PathBuf::from("/System/Applications/Utilities"),
        home.join("Applications"),
    ]
    .into_iter()
    .filter(|p| p.is_dir())
    .collect()
}

/// Opens a URL, a file, a folder or an app bundle with LaunchServices.
pub fn open(target: &str) -> Result<(), String> {
    let status = Command::new("/usr/bin/open").arg(target).status().map_err(|e| format!("Falha ao abrir {target}: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        // Not a path or URL: maybe an app's name ("Safari", "Google Chrome").
        let by_name = Command::new("/usr/bin/open").args(["-a", target]).status().map_err(|e| e.to_string())?;
        if by_name.success() {
            Ok(())
        } else {
            Err(format!("Falha ao abrir {target}"))
        }
    }
}

/// Runs a command line in the user's login shell, as a terminal would.
pub fn shell(command: &str) -> std::io::Result<std::process::Output> {
    let sh = std::env::var("SHELL").ok().filter(|s| s.starts_with('/')).unwrap_or_else(|| "/bin/zsh".into());
    Command::new(sh).args(["-l", "-c", command]).output()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strings_reach_applescript_quoted() {
        assert_eq!(quote("Spotify"), "\"Spotify\"");
        assert_eq!(quote("a\"b\\c"), "\"a\\\"b\\\\c\"");
    }

    #[test]
    fn this_mac_reports_memory_and_disk() {
        let (used, total) = memory_gb().expect("vm_stat and sysctl answer");
        assert!(total > 0.0 && used >= 0.0 && used <= total);
        let (free, size) = disk_gb().expect("df answers");
        assert!(size > 0.0 && free <= size);
        assert!(cpu_percent() <= 100);
    }

    #[test]
    fn our_own_process_is_among_the_running_programs() {
        let me = std::env::current_exe().unwrap();
        let name = me.file_name().unwrap().to_string_lossy().to_lowercase();
        let running = running_programs();
        assert!(running.iter().any(|n| name.starts_with(n.as_str()) || n.starts_with(&name)), "{name} not in list");
    }
}
