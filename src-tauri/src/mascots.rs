//! Imported mascots (Ajustes → Mascote → Importar): a Lottie animation per
//! state (JSON) or one Rive file (.riv), kept in the app's own folder
//! (%LOCALAPPDATA%\OpenJarvis\mascots\<id>\) with a meta.json beside them.
//! Only files written here are ever read back, by id and a known name.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// Largest file accepted (Lottie JSON with embedded images can be big).
const MAX_BYTES: usize = 12 * 1024 * 1024;
const STATES: [&str; 3] = ["idle", "working", "thinking"];

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MascotMeta {
    pub id: String,
    pub name: String,
    /// "lottie" | "rive".
    pub kind: String,
    /// Lottie: the states that have their own animation ("idle" always).
    #[serde(default)]
    pub states: Vec<String>,
    /// Rive: the state machine to run ("" = the file's first one).
    #[serde(default)]
    pub state_machine: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MascotFileIn {
    /// "idle" | "working" | "thinking" (Lottie) or "rive".
    pub state: String,
    pub base64: String,
}

fn root() -> PathBuf {
    crate::settings::local_dir().join("mascots")
}

/// Ids are ours: lowercase letters, digits and dashes only.
fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// "Meu Gato Ninja!" → "meu-gato-ninja".
pub fn slug(name: &str) -> String {
    let mut out = String::new();
    for c in name.trim().to_lowercase().chars() {
        let c = match c {
            'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            c => c,
        };
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    let s = out.trim_matches('-').chars().take(40).collect::<String>();
    if s.is_empty() { "mascote".into() } else { s }
}

/// Whether a Lottie loads images from outside the file (an http(s) address
/// or a path), instead of carrying them inside as data: URLs.
pub fn lottie_fetches_outside(v: &serde_json::Value) -> bool {
    v["assets"].as_array().is_some_and(|assets| {
        assets.iter().any(|a| {
            let p = a["p"].as_str().unwrap_or("");
            let u = a["u"].as_str().unwrap_or("");
            // Image assets have "p"; precomps have "layers" and no file.
            !p.is_empty() && !p.starts_with("data:") || u.starts_with("http") || u.starts_with("//")
        })
    })
}

/// The file a state is stored in.
fn file_for(kind: &str, state: &str) -> Option<String> {
    match kind {
        "rive" if state == "rive" => Some("mascot.riv".into()),
        "lottie" if STATES.contains(&state) => Some(format!("{state}.json")),
        _ => None,
    }
}

#[tauri::command]
pub fn mascot_list() -> Vec<MascotMeta> {
    let Ok(dirs) = std::fs::read_dir(root()) else { return Vec::new() };
    let mut out: Vec<MascotMeta> = dirs
        .flatten()
        .filter_map(|d| {
            let text = std::fs::read_to_string(d.path().join("meta.json")).ok()?;
            let m: MascotMeta = serde_json::from_str(&text).ok()?;
            valid_id(&m.id).then_some(m)
        })
        .collect();
    out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    out
}

#[tauri::command]
pub fn mascot_save(name: String, kind: String, files: Vec<MascotFileIn>, state_machine: Option<String>) -> Result<MascotMeta, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Dê um nome ao mascote.".into());
    }
    if kind != "lottie" && kind != "rive" {
        return Err("Tipo de mascote desconhecido (use Lottie .json ou Rive .riv).".into());
    }
    let mut decoded: Vec<(String, Vec<u8>)> = Vec::new();
    for f in &files {
        let file = file_for(&kind, &f.state).ok_or_else(|| format!("Arquivo inesperado: {}", f.state))?;
        let bytes = crate::jarvis_brain::decode_base64_pub(&f.base64)?;
        if bytes.is_empty() {
            return Err("Um dos arquivos está vazio.".into());
        }
        if bytes.len() > MAX_BYTES {
            return Err("Arquivo grande demais (máximo 12 MB).".into());
        }
        if kind == "lottie" {
            // Must be a Lottie animation: JSON with layers.
            let v: serde_json::Value = serde_json::from_slice(&bytes).map_err(|_| "Esse arquivo não é um JSON do Lottie.".to_string())?;
            if !v["layers"].is_array() {
                return Err("Esse JSON não parece uma animação Lottie (sem \"layers\").".into());
            }
            if lottie_fetches_outside(&v) {
                return Err("Essa animação busca imagens na internet (o que mostraria seu IP a terceiros). Baixe a versão com as imagens embutidas.".into());
            }
        } else if !bytes.starts_with(b"RIVE") {
            return Err("Esse arquivo não parece um .riv do Rive.".into());
        }
        decoded.push((file, bytes));
    }
    let states: Vec<String> = files.iter().map(|f| f.state.clone()).filter(|s| s != "rive").collect();
    if kind == "lottie" && !states.iter().any(|s| s == "idle") {
        return Err("Escolha pelo menos a animação de \"Parado\".".into());
    }
    if kind == "rive" && decoded.is_empty() {
        return Err("Escolha o arquivo .riv.".into());
    }

    let mut suffix = [0u8; 3];
    let _ = getrandom::getrandom(&mut suffix);
    let id = format!("{}-{}", slug(name), hex::encode(suffix));
    let dir = root().join(&id);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    for (file, bytes) in &decoded {
        std::fs::write(dir.join(file), bytes).map_err(|e| e.to_string())?;
    }
    let meta = MascotMeta {
        id,
        name: name.chars().take(40).collect(),
        kind,
        states,
        state_machine: state_machine.unwrap_or_default().trim().to_string(),
    };
    std::fs::write(dir.join("meta.json"), serde_json::to_vec_pretty(&meta).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    crate::log::line(format!("mascote importado: {} ({})", meta.name, meta.kind));
    Ok(meta)
}

/// A stored file, as base64. `state` as in `mascot_save`.
#[tauri::command]
pub fn mascot_file(id: String, kind: String, state: String) -> Result<String, String> {
    if !valid_id(&id) {
        return Err("Mascote inválido.".into());
    }
    let file = file_for(&kind, &state).ok_or("Arquivo inválido.")?;
    let bytes = std::fs::read(root().join(&id).join(file)).map_err(|_| "Arquivo do mascote não encontrado.".to_string())?;
    Ok(crate::claude::base64_for(&bytes))
}

#[tauri::command]
pub fn mascot_delete(id: String) -> Result<(), String> {
    if !valid_id(&id) {
        return Err("Mascote inválido.".into());
    }
    let dir = root().join(&id);
    if dir.exists() {
        std::fs::remove_dir_all(dir).map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_become_safe_ids() {
        assert_eq!(slug("Meu Gato Ninja!"), "meu-gato-ninja");
        assert_eq!(slug("  Ação Única  "), "acao-unica");
        assert_eq!(slug("!!!"), "mascote");
        assert!(valid_id("meu-gato-1a2b3c"));
        assert!(!valid_id("../etc"));
        assert!(!valid_id("Maiúscula"));
    }

    #[test]
    fn lottie_images_must_come_inside_the_file() {
        let inside = serde_json::json!({ "assets": [{ "id": "i", "p": "data:image/png;base64,AAAA", "u": "" }, { "id": "c", "layers": [] }] });
        assert!(!lottie_fetches_outside(&inside));
        let outside = serde_json::json!({ "assets": [{ "id": "i", "p": "img.png", "u": "https://cdn.example.com/" }] });
        assert!(lottie_fetches_outside(&outside));
        let relative = serde_json::json!({ "assets": [{ "id": "i", "p": "img_0.png", "u": "images/" }] });
        assert!(lottie_fetches_outside(&relative));
        assert!(!lottie_fetches_outside(&serde_json::json!({ "layers": [] })));
    }

    #[test]
    fn only_known_files_are_touched() {
        assert_eq!(file_for("lottie", "idle").as_deref(), Some("idle.json"));
        assert_eq!(file_for("lottie", "rive"), None);
        assert_eq!(file_for("lottie", "../x"), None);
        assert_eq!(file_for("rive", "rive").as_deref(), Some("mascot.riv"));
        assert_eq!(file_for("rive", "idle"), None);
    }
}
