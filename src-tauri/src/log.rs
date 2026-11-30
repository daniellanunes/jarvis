// Small append-only log at %LOCALAPPDATA%\OpenJarvis\openjarvis.log (Windows) or
// ~/.local/share/openjarvis/openjarvis.log (Linux) — the equivalent of nbLog() in
// HookServer.swift. Nothing leaves the machine.

use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::{platform, settings};

/// "Detalhes no log" (Ajustes): personal text is written as it is. Off by
/// default: only its size goes in. Kept current by settings::load / save.
pub static LOG_CONTENT: AtomicBool = AtomicBool::new(false);

/// Personal text (what was said, names, messages, titles) as it may go into
/// the log: itself only with "Detalhes no log" on, otherwise just its size.
pub fn private(text: &str) -> String {
    if LOG_CONTENT.load(Ordering::Relaxed) {
        text.to_string()
    } else {
        format!("[{} caracteres]", text.chars().count())
    }
}

/// Once: a log from before the privacy setting (it may hold conversations,
/// names and messages) is cleared.
pub fn purge_old_content() {
    let dir = settings::local_dir();
    let marker = dir.join("log-privacy-1");
    if marker.exists() {
        return;
    }
    let _ = std::fs::remove_file(dir.join("openjarvis.log"));
    if platform::ensure_private_dir(&dir).is_ok() {
        let _ = std::fs::write(&marker, "o log antigo foi apagado por privacidade\n");
    }
}

pub fn line(message: impl AsRef<str>) {
    let t = platform::local_time();
    let stamp = format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
        t.year, t.month, t.day, t.hour, t.minute, t.second
    );
    let dir = settings::local_dir();
    if platform::ensure_private_dir(&dir).is_err() {
        return;
    }
    let path = dir.join("openjarvis.log");
    // Keep it from growing forever: start fresh past ~1 MB.
    if std::fs::metadata(&path).map(|m| m.len() > 1_000_000).unwrap_or(false) {
        let _ = std::fs::remove_file(&path);
    }
    let mut options = std::fs::OpenOptions::new();
    options.create(true).append(true);
    // Readable by us only, like the macOS log.
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    if let Ok(mut file) = options.open(path) {
        let _ = writeln!(file, "{stamp} {}", message.as_ref());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn personal_text_goes_in_only_with_details_on() {
        LOG_CONTENT.store(false, Ordering::Relaxed);
        assert_eq!(private("Bia: me liga às 15h"), "[19 caracteres]");
        LOG_CONTENT.store(true, Ordering::Relaxed);
        assert_eq!(private("Bia: me liga às 15h"), "Bia: me liga às 15h");
        LOG_CONTENT.store(false, Ordering::Relaxed);
    }
}
