//! The panel's background picture (Ajustes → Notch → Aparência): an image the
//! user picks, kept in the app's folder, or the current Windows wallpaper.
//! Both go to the panel as data: URLs (the page only shows local data).

use std::path::PathBuf;

/// Largest picture accepted (bigger wallpapers are rare; they are refused).
const MAX_BYTES: usize = 15 * 1024 * 1024;

fn own_path() -> PathBuf {
    crate::settings::local_dir().join("background-image")
}

/// The image's type by its first bytes (no trust in names or extensions).
pub fn sniff(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("image/jpeg")
    } else if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if bytes.len() > 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some("image/webp")
    } else if bytes.starts_with(b"BM") {
        Some("image/bmp")
    } else {
        None
    }
}

fn data_url(bytes: &[u8]) -> Result<String, String> {
    let mime = sniff(bytes).ok_or("Esse arquivo não é uma imagem (use JPG, PNG ou WebP).")?;
    Ok(format!("data:{mime};base64,{}", crate::claude::base64_for(bytes)))
}

/// Saves the picked image as the panel background (replacing the previous one).
#[tauri::command]
pub fn appearance_save_image(base64: String) -> Result<(), String> {
    let bytes = crate::jarvis_brain::decode_base64_pub(&base64)?;
    if bytes.len() > MAX_BYTES {
        return Err("Imagem grande demais (máximo 15 MB).".into());
    }
    if sniff(&bytes).is_none() {
        return Err("Esse arquivo não é uma imagem (use JPG, PNG ou WebP).".into());
    }
    let p = own_path();
    if let Some(dir) = p.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    std::fs::write(p, bytes).map_err(|e| e.to_string())
}

/// The saved image, or None when there is none yet.
#[tauri::command]
pub fn appearance_image() -> Option<String> {
    let bytes = std::fs::read(own_path()).ok()?;
    data_url(&bytes).ok()
}

/// The current Windows wallpaper: the copy Windows keeps of it, else the file
/// the registry names.
#[tauri::command]
pub fn appearance_wallpaper() -> Result<String, String> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(appdata) = std::env::var("APPDATA") {
        candidates.push(PathBuf::from(appdata).join(r"Microsoft\Windows\Themes\TranscodedWallpaper"));
    }
    #[cfg(windows)]
    if let Some(p) = registry_wallpaper() {
        candidates.push(p);
    }
    #[cfg(target_os = "macos")]
    if let Some(p) = mac_wallpaper() {
        candidates.push(p);
    }
    for p in candidates {
        if let Ok(bytes) = std::fs::read(&p) {
            if bytes.len() <= MAX_BYTES && sniff(&bytes).is_some() {
                return data_url(&bytes);
            }
        }
    }
    Err("Não achei o papel de parede do Windows (com uma cor sólida ou apresentação de slides não há uma imagem para usar).".into())
}

/// macOS: the main display's picture (System Events asks for the Automation
/// permission once), converted to a JPEG no wider than 2560 px with `sips` —
/// wallpapers are often HEIC and far over the size limit.
#[cfg(target_os = "macos")]
fn mac_wallpaper() -> Option<PathBuf> {
    let src = crate::macos_sys::osascript("tell application \"System Events\" to get picture of current desktop").ok()?;
    let src = src.trim();
    if src.is_empty() || !std::path::Path::new(src).is_file() {
        return None;
    }
    let out = std::env::temp_dir().join(format!("jarvis-wallpaper-{}.jpg", std::process::id()));
    let ok = std::process::Command::new("/usr/bin/sips")
        .args(["-s", "format", "jpeg", "-s", "formatOptions", "80", "--resampleWidth", "2560", src, "--out"])
        .arg(&out)
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);
    ok.then_some(out)
}

/// HKCU\Control Panel\Desktop\WallPaper.
#[cfg(windows)]
fn registry_wallpaper() -> Option<PathBuf> {
    use std::os::windows::process::CommandExt;
    let out = std::process::Command::new("reg")
        .args(["query", r"HKCU\Control Panel\Desktop", "/v", "WallPaper"])
        .creation_flags(0x0800_0000)
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    let line = text.lines().find(|l| l.contains("WallPaper"))?;
    let path = line.split("REG_SZ").nth(1)?.trim();
    (!path.is_empty()).then(|| PathBuf::from(path))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn images_are_told_by_their_bytes() {
        assert_eq!(sniff(&[0xFF, 0xD8, 0xFF, 0xE0]), Some("image/jpeg"));
        assert_eq!(sniff(b"\x89PNG\r\n\x1a\n...."), Some("image/png"));
        assert_eq!(sniff(b"RIFF\0\0\0\0WEBPVP8 "), Some("image/webp"));
        assert_eq!(sniff(b"<svg onload=alert(1)>"), None);
        assert_eq!(sniff(b"MZ\x90\0"), None);
        assert!(data_url(&[0xFF, 0xD8, 0xFF, 0xE0]).unwrap().starts_with("data:image/jpeg;base64,"));
    }

    /// Live: reads this PC's wallpaper. `cargo test reads_the_wallpaper -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn reads_the_wallpaper() {
        match appearance_wallpaper() {
            Ok(u) => println!("papel de parede: {} ({} KB em base64)", &u[..30], u.len() / 1024),
            Err(e) => println!("{e}"),
        }
    }
}
