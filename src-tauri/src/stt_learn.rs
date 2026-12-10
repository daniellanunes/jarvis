//! Words the transcription gets wrong, fixed on the PC.
//!
//! Two sources, both kept only on this PC (never in the log):
//!
//! - **Vocabulary from the user's own things**: contact names, WhatsApp chats,
//!   Spotify playlists, Trello boards, calendar events, project folders, the
//!   assistant's name. It is a hint for the transcription and, after it, a word
//!   heard almost like one of these ("trelo", "spotifai") becomes that one.
//! - **What the user corrects**: a command said again right away, typed after a
//!   voice command, or "não, eu disse X" / "não é X, é Y". The words that
//!   changed — and sound alike — are learned ("ouvi → era") and fixed next time.
//!
//! Ajustes → IA & Voz → Microfone lists what was learned, and can forget it.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

/// A command said again within this time is taken as a correction.
const REPEAT_WINDOW: Duration = Duration::from_secs(40);
const MAX_LEARNED: usize = 300;
const MAX_VOCAB: usize = 150;

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Learned {
    /// As the transcription wrote it.
    pub heard: String,
    /// What the user meant.
    pub meant: String,
    /// Times seen (an explicit correction counts 2).
    pub count: u32,
    /// Unix seconds, last time learned or used.
    pub last: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct Store {
    learned: Vec<Learned>,
    /// The vocabulary gathered from the user's things.
    vocab: Vec<String>,
    /// How many terms each source gave ("Contatos", 12).
    sources: Vec<(String, usize)>,
    vocab_at: i64,
}

static STORE: LazyLock<Mutex<Store>> = LazyLock::new(|| Mutex::new(load()));
/// The last voice command: what a correction refers to.
static LAST: LazyLock<Mutex<Option<(String, Instant)>>> = LazyLock::new(|| Mutex::new(None));

fn path() -> PathBuf {
    crate::settings::local_dir().join("stt_learned.json")
}

fn load() -> Store {
    std::fs::read_to_string(path()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

fn save(s: &Store) {
    if let Ok(json) = serde_json::to_string_pretty(s) {
        let _ = std::fs::create_dir_all(crate::settings::local_dir());
        let _ = std::fs::write(path(), json);
    }
}

fn now() -> i64 {
    chrono::Utc::now().timestamp()
}

// ── Text helpers ─────────────────────────────────────────────────────────────

/// Lowercase, no accents, only letters and digits.
pub fn fold_word(w: &str) -> String {
    w.to_lowercase()
        .chars()
        .filter_map(|c| {
            Some(match c {
                'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
                'é' | 'ê' | 'è' | 'ë' => 'e',
                'í' | 'ì' | 'î' | 'ï' => 'i',
                'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
                'ú' | 'ù' | 'û' | 'ü' => 'u',
                'ç' => 'c',
                'ñ' => 'n',
                c if c.is_alphanumeric() => c,
                _ => return None,
            })
        })
        .collect()
}

/// How a (folded) word sounds in Brazilian Portuguese, roughly: the
/// spellings the transcription mixes up become the same.
fn sound(w: &str) -> String {
    let mut s = w.to_string();
    for (a, b) in [("ph", "f"), ("th", "t"), ("sh", "x"), ("ch", "x"), ("lh", "li"), ("nh", "ni"), ("qu", "k"), ("ck", "k"), ("ss", "s"), ("sc", "s"), ("w", "u"), ("y", "i"), ("z", "s"), ("c", "k"), ("h", "")] {
        s = s.replace(a, b);
    }
    // "spotify" sounds "spotifai"; "app" / "ap".
    if let Some(stem) = s.strip_suffix("ai") {
        s = format!("{stem}i");
    }
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if !out.ends_with(c) {
            out.push(c);
        }
    }
    out
}

pub(crate) fn levenshtein(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for i in 1..=a.len() {
        let mut cur = vec![i; b.len() + 1];
        for j in 1..=b.len() {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            cur[j] = (prev[j] + 1).min(cur[j - 1] + 1).min(prev[j - 1] + cost);
        }
        prev = cur;
    }
    prev[b.len()]
}

/// 0..1: how alike two word sequences sound.
fn alike(a: &[String], b: &[String]) -> f32 {
    let a: String = a.iter().map(|w| sound(w)).collect();
    let b: String = b.iter().map(|w| sound(w)).collect();
    let n = a.chars().count().max(b.chars().count());
    if n == 0 {
        return 0.0;
    }
    1.0 - levenshtein(&a, &b) as f32 / n as f32
}

/// The words of a text with where they are (byte offsets) and folded.
fn tokens(text: &str) -> Vec<(usize, usize, String)> {
    let mut out = Vec::new();
    let mut start = None;
    for (i, c) in text.char_indices() {
        if c.is_alphanumeric() {
            start.get_or_insert(i);
        } else if let Some(s) = start.take() {
            out.push((s, i, fold_word(&text[s..i])));
        }
    }
    if let Some(s) = start {
        out.push((s, text.len(), fold_word(&text[s..])));
    }
    out
}

fn words(text: &str) -> Vec<String> {
    tokens(text).into_iter().map(|t| t.2).collect()
}

/// Everyday words of commands: never "corrected" into a name.
const COMMON: &[&str] = &[
    "abre", "abrir", "abra", "fecha", "fechar", "toca", "tocar", "toque", "coloca", "coloque", "bota", "poe", "pausa", "pausar",
    "marca", "marcar", "manda", "mandar", "envia", "enviar", "liga", "ligar", "desliga", "desligar", "mostra", "mostrar", "procura",
    "procurar", "pesquisa", "pesquisar", "busca", "buscar", "cria", "criar", "apaga", "apagar", "muda", "mudar", "lembra", "lembrar",
    "lembrete", "avisa", "avisar", "anota", "anotar", "escreve", "escrever", "responde", "responder", "manda", "musica", "musicas",
    "playlist", "volume", "agenda", "reuniao", "tarefa", "tarefas", "amanha", "hoje", "ontem", "semana", "mensagem", "mensagens",
    "email", "emails", "proxima", "proximo", "anterior", "aumenta", "abaixa", "diminui", "minha", "minhas", "meu", "meus", "para",
    "porque", "quando", "quanto", "quantos", "obrigado", "obrigada", "tudo", "nada", "agora", "depois", "antes", "tempo", "horas",
    "minutos", "segundos", "timer", "alarme", "tela", "computador", "janela", "pasta", "arquivo", "projeto", "projetos", "quadro",
    "cartao", "lista", "evento", "eventos", "dentista", "trabalho", "casa", "luz", "luzes", "sala", "quarto", "cozinha",
];

// ── Correcting ───────────────────────────────────────────────────────────────

/// The transcription with the learned words and the user's vocabulary fixed.
pub fn correct(text: &str) -> String {
    let store = STORE.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let mut out = apply_learned(text, &store.learned);
    let mut vocab = store.vocab.clone();
    vocab.push(crate::jarvis_store::assistant_name());
    out = apply_vocab(&out, &vocab);
    out
}

/// Learned pairs that are used: typed or said as a correction ("não é X, é
/// Y" counts 2 at once), or the same voice repetition seen twice.
fn trusted(l: &Learned) -> bool {
    l.count >= 2
}

fn apply_learned(text: &str, learned: &[Learned]) -> String {
    let mut out = text.to_string();
    for l in learned.iter().filter(|l| trusted(l)) {
        let heard = words(&l.heard);
        if heard.is_empty() {
            continue;
        }
        // Replace every occurrence, from the end so offsets stay valid.
        let toks = tokens(&out);
        let mut spans = Vec::new();
        let mut i = 0;
        while i + heard.len() <= toks.len() {
            if toks[i..i + heard.len()].iter().map(|t| &t.2).eq(heard.iter()) {
                spans.push((toks[i].0, toks[i + heard.len() - 1].1));
                i += heard.len();
            } else {
                i += 1;
            }
        }
        for (s, e) in spans.into_iter().rev() {
            out.replace_range(s..e, &l.meant);
        }
    }
    out
}

/// A word (or 2–3 words) heard almost like one of the user's terms becomes it.
fn apply_vocab(text: &str, vocab: &[String]) -> String {
    let terms: Vec<(Vec<String>, String, &String)> = vocab
        .iter()
        .map(|t| {
            let w = words(t);
            let key: String = w.iter().map(|x| sound(x)).collect();
            (w, key, t)
        })
        .filter(|(w, key, _)| !w.is_empty() && key.chars().count() >= 5)
        .collect();
    if terms.is_empty() {
        return text.to_string();
    }
    let toks = tokens(text);
    let mut replace: Vec<(usize, usize, String)> = Vec::new();
    let mut i = 0;
    'outer: while i < toks.len() {
        for n in (1..=3).rev() {
            if i + n > toks.len() {
                continue;
            }
            let window: Vec<String> = toks[i..i + n].iter().map(|t| t.2.clone()).collect();
            if window.iter().any(|w| w.chars().count() < 3) && n == 1 {
                continue;
            }
            if n == 1 && COMMON.contains(&window[0].as_str()) {
                continue;
            }
            let key: String = window.iter().map(|x| sound(x)).collect();
            let mut best: Option<(f32, &String)> = None;
            for (tw, tkey, term) in &terms {
                // Already right (or the same word with other accents).
                if *tw == window {
                    i += n;
                    continue 'outer;
                }
                // As many words as the term — or a one-word name split in two
                // ("whats app"). Never swallow an article ("o trelo").
                let split_name = tw.len() == 1 && n == 2 && window.iter().all(|w| w.chars().count() >= 3);
                if tw.len() != n && !split_name {
                    continue;
                }
                let len = tkey.chars().count().max(key.chars().count());
                let d = levenshtein(&key, tkey);
                // A short name only when it sounds the same, spelled otherwise
                // ("trelo" / Trello, "sousa" / Souza) — one sound off would turn
                // everyday words into names ("marcou" / Marcos). Longer names
                // allow one, very long ones two.
                let ok = match len {
                    0..=7 => d == 0,
                    8..=11 => d <= 1,
                    _ => d <= 2,
                };
                let score = 1.0 - d as f32 / len as f32;
                if ok && best.is_none_or(|(b, _)| score > b) {
                    best = Some((score, term));
                }
            }
            if let Some((_, term)) = best {
                replace.push((toks[i].0, toks[i + n - 1].1, (*term).clone()));
                i += n;
                continue 'outer;
            }
        }
        i += 1;
    }
    let mut out = text.to_string();
    for (s, e, t) in replace.into_iter().rev() {
        out.replace_range(s..e, &t);
    }
    out
}

// ── Learning ─────────────────────────────────────────────────────────────────

/// The spans that differ between two word lists (longest common subsequence),
/// as (from a, from b) word lists.
fn diffs(a: &[String], b: &[String]) -> Vec<(Vec<String>, Vec<String>)> {
    let (n, m) = (a.len(), b.len());
    let mut dp = vec![vec![0usize; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            dp[i][j] = if a[i] == b[j] { dp[i + 1][j + 1] + 1 } else { dp[i + 1][j].max(dp[i][j + 1]) };
        }
    }
    let (mut i, mut j) = (0, 0);
    let mut out = Vec::new();
    let (mut da, mut db) = (Vec::new(), Vec::new());
    while i < n || j < m {
        if i < n && j < m && a[i] == b[j] {
            if !da.is_empty() || !db.is_empty() {
                out.push((std::mem::take(&mut da), std::mem::take(&mut db)));
            }
            i += 1;
            j += 1;
        } else if j < m && (i == n || dp[i][j + 1] >= dp[i + 1][j]) {
            db.push(b[j].clone());
            j += 1;
        } else {
            da.push(a[i].clone());
            i += 1;
        }
    }
    if !da.is_empty() || !db.is_empty() {
        out.push((da, db));
    }
    out
}

/// The word pairs a corrected command teaches: few changes, each one short and
/// sounding like what was heard ("toca o trelo" → "toca o Trello": trelo →
/// Trello). A different request ("toca rock" → "toca jazz") teaches nothing.
pub fn pairs_from(heard: &str, meant: &str) -> Vec<(String, String)> {
    let a = words(heard);
    let b = words(meant);
    if a.is_empty() || b.is_empty() || a == b {
        return Vec::new();
    }
    let changes = diffs(&a, &b);
    let same = a.len().min(b.len()).saturating_sub(changes.iter().map(|(x, y)| x.len().max(y.len())).sum::<usize>());
    // Mostly the same sentence, with at most two spots changed.
    if changes.len() > 2 || same * 2 < a.len().max(b.len()).saturating_sub(1) {
        return Vec::new();
    }
    let mut out = Vec::new();
    for (x, y) in changes {
        if x.is_empty() || y.is_empty() || x.len() > 3 || y.len() > 3 {
            continue;
        }
        let xs: String = x.concat();
        let ys: String = y.concat();
        if xs.chars().count() < 3 || ys.chars().count() < 3 || xs == ys {
            continue;
        }
        if alike(&x, &y) >= 0.45 {
            out.push((original_span(heard, &x), original_span(meant, &y)));
        }
    }
    out
}

/// The words of `text` matching the folded `span`, as written there.
fn original_span(text: &str, span: &[String]) -> String {
    let toks = tokens(text);
    for i in 0..toks.len() {
        if i + span.len() <= toks.len() && toks[i..i + span.len()].iter().map(|t| &t.2).eq(span.iter()) {
            return text[toks[i].0..toks[i + span.len() - 1].1].to_string();
        }
    }
    span.join(" ")
}

fn learn(pairs: &[(String, String)], weight: u32) -> Vec<Learned> {
    if pairs.is_empty() {
        return Vec::new();
    }
    let mut s = STORE.lock().unwrap_or_else(|e| e.into_inner());
    let mut out = Vec::new();
    for (heard, meant) in pairs {
        let key = words(heard).join(" ");
        let entry = match s.learned.iter_mut().find(|l| words(&l.heard).join(" ") == key) {
            Some(l) => {
                if words(&l.meant) == words(meant) {
                    l.count += weight;
                } else {
                    l.meant = meant.clone();
                    l.count = weight;
                }
                l.last = now();
                l.clone()
            }
            None => {
                let l = Learned { heard: heard.clone(), meant: meant.clone(), count: weight, last: now() };
                s.learned.push(l.clone());
                l
            }
        };
        out.push(entry);
    }
    if s.learned.len() > MAX_LEARNED {
        s.learned.sort_by_key(|l| std::cmp::Reverse(l.last));
        s.learned.truncate(MAX_LEARNED);
    }
    save(&s);
    crate::log::line(format!("stt: aprendi {} palavra(s) com uma correção", out.len()));
    out
}

/// "não é X, é Y" → (X, Y).
fn explicit_swap(text: &str) -> Option<(String, String)> {
    let t = text.trim().trim_end_matches(['.', '!']);
    let lower = t.to_lowercase();
    let rest_at = ["não é ", "nao é ", "não e ", "nao e ", "não era ", "nao era "].iter().find_map(|p| lower.starts_with(p).then_some(p.len()))?;
    let rest = &t[rest_at..];
    let rest_lower = &lower[rest_at..];
    let sep = [", é ", ", e ", " é ", ", era ", " e sim "].iter().filter_map(|s| rest_lower.find(s).map(|i| (i, s.len()))).min_by_key(|x| x.0)?;
    let x = rest[..sep.0].trim().trim_matches(['"', '“', '”', ',']).to_string();
    let y = rest[sep.0 + sep.1..].trim().trim_matches(['"', '“', '”', ',', '.']).to_string();
    (!x.is_empty() && !y.is_empty() && words(&x).len() <= 4 && words(&y).len() <= 4).then_some((x, y))
}

/// "não, eu disse X" / "eu falei X" → X.
fn explicit_said(text: &str) -> Option<String> {
    let t = text.trim();
    let lower = fold_sentence(t);
    for p in ["nao eu disse ", "nao eu falei ", "eu disse ", "eu falei ", "nao falei ", "nao disse "] {
        if lower.starts_with(p) {
            // The same number of words into the original text.
            let n = p.split_whitespace().count();
            let toks = tokens(t);
            if toks.len() > n {
                return Some(t[toks[n].0..].trim().trim_end_matches(['.', '!']).trim_matches(['"', '“', '”']).to_string());
            }
        }
    }
    None
}

fn fold_sentence(t: &str) -> String {
    format!("{} ", words(t).join(" "))
}

/// The best window of `prev` to swap for the short correction `said`.
fn best_window(prev: &str, said: &str) -> Option<String> {
    let p = words(prev);
    let s = words(said);
    let mut best: Option<(f32, usize, usize)> = None;
    for n in s.len().saturating_sub(1).max(1)..=(s.len() + 1).min(p.len()) {
        for i in 0..=p.len().saturating_sub(n) {
            let score = alike(&p[i..i + n], &s);
            if best.is_none_or(|b| score > b.0) {
                best = Some((score, i, n));
            }
        }
    }
    let (score, i, n) = best?;
    (score >= 0.45).then(|| original_span(prev, &p[i..i + n]))
}

fn replace_words(text: &str, from: &str, to: &str) -> String {
    apply_learned(text, &[Learned { heard: from.into(), meant: to.into(), count: 2, last: 0 }])
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Observed {
    /// The command to run (a correction becomes the corrected command).
    pub command: String,
    /// What was learned now (for the island to say so).
    pub learned: Vec<Learned>,
}

/// Every command, before it runs. `voice`: it came from the microphone (and
/// may be misheard); otherwise it was typed.
pub fn observe(text: &str, voice: bool) -> Observed {
    let prev = LAST.lock().unwrap_or_else(|e| e.into_inner()).clone().filter(|(_, at)| at.elapsed() < REPEAT_WINDOW).map(|(t, _)| t);
    let mut command = text.to_string();
    let mut learned = Vec::new();

    if let Some((x, y)) = explicit_swap(text) {
        learned = learn(&[(x.clone(), y.clone())], 2);
        if let Some(p) = &prev {
            let fixed = replace_words(p, &x, &y);
            if fixed != *p {
                command = fixed;
            }
        }
    } else if let (Some(said), Some(p)) = (explicit_said(text), &prev) {
        if words(&said).len() * 2 < words(p).len() {
            // A piece: "eu disse Trello" → swap the part of the command that sounds like it.
            if let Some(w) = best_window(p, &said) {
                learned = learn(&[(w.clone(), said.clone())], 2);
                command = replace_words(p, &w, &said);
            }
        } else {
            learned = learn(&pairs_from(p, &said), 2);
            command = said;
        }
    } else if let Some(p) = &prev {
        // Said again (or typed) right after: what changed was misheard.
        learned = learn(&pairs_from(p, text), if voice { 1 } else { 2 });
    }

    *LAST.lock().unwrap_or_else(|e| e.into_inner()) = if voice { Some((command.clone(), Instant::now())) } else { None };
    // Only what is already used to fix the next transcriptions is announced.
    Observed { command, learned: learned.into_iter().filter(trusted).collect() }
}

// ── Vocabulary ───────────────────────────────────────────────────────────────

/// Words for the transcription's hint: only a few the user corrected. The
/// gathered names stay out of it: a long list of names in Whisper's prompt
/// makes it "hear" those names in short clips — even the wake word's.
pub fn hint_words() -> Vec<String> {
    let s = STORE.lock().unwrap_or_else(|e| e.into_inner());
    let mut learned: Vec<&Learned> = s.learned.iter().filter(|l| trusted(l)).collect();
    learned.sort_by_key(|l| std::cmp::Reverse(l.count));
    learned.into_iter().take(12).map(|l| l.meant.clone()).collect()
}

/// A name from a list as a term: emoji and symbols out, 1–4 words.
fn clean_term(raw: &str) -> Option<String> {
    let t: String = raw.chars().map(|c| if c.is_alphanumeric() || c == '-' || c == '\'' || c == '&' { c } else { ' ' }).collect();
    let t = t.split_whitespace().collect::<Vec<_>>().join(" ");
    let n = t.split_whitespace().count();
    ((1..=4).contains(&n) && t.chars().count() >= 3 && t.chars().any(|c| c.is_alphabetic())).then_some(t)
}

/// Gathers the vocabulary again (at start, then every few hours).
pub async fn refresh_vocab() {
    let mut sources: Vec<(String, Vec<String>)> = Vec::new();
    // Only the contacts the user named (nicknames, watched chats): the whole
    // WhatsApp list and the calendar's titles are hundreds of names and
    // everyday words, which turned normal words into names.
    let data = crate::jarvis_store::load_data();
    let mut contacts: Vec<String> = data.contact_nicknames.iter().flat_map(|c| [c.nick.clone(), c.contact.clone()]).collect();
    contacts.extend(data.whatsapp_watch.iter().cloned());
    sources.push(("Contatos".into(), contacts));
    if crate::spotify_api::connected() {
        if let Ok(Ok(list)) = tokio::time::timeout(Duration::from_secs(20), crate::spotify_api::spotify_my_playlists()).await {
            sources.push(("Spotify".into(), list.into_iter().map(|i| i.name).collect()));
        }
    }
    if crate::trello::connected() {
        if let Ok(Ok(list)) = tokio::time::timeout(Duration::from_secs(20), crate::trello::trello_boards()).await {
            sources.push(("Trello".into(), list.into_iter().map(|b| b.name).collect()));
        }
    }
    if let Ok(rd) = std::fs::read_dir(crate::jarvis_config::projects_dir()) {
        let dirs = rd.flatten().filter(|e| e.path().is_dir()).map(|e| e.file_name().to_string_lossy().replace(['-', '_', '.'], " ")).filter(|n| !n.starts_with(' ')).collect();
        sources.push(("Projetos".into(), dirs));
    }

    let mut vocab: Vec<String> = Vec::new();
    let mut counts = Vec::new();
    for (name, list) in sources {
        let before = vocab.len();
        for t in list.iter().filter_map(|t| clean_term(t)) {
            if vocab.len() < MAX_VOCAB && !vocab.iter().any(|v| v.eq_ignore_ascii_case(&t)) {
                vocab.push(t);
            }
        }
        counts.push((name, vocab.len() - before));
    }
    let mut s = STORE.lock().unwrap_or_else(|e| e.into_inner());
    s.vocab = vocab;
    s.sources = counts;
    s.vocab_at = now();
    save(&s);
    crate::log::line(format!("stt: vocabulário do usuário com {} termos", s.vocab.len()));
}

/// At start (once things are connected), then every 6 hours.
pub fn start() {
    tauri::async_runtime::spawn(async {
        tokio::time::sleep(Duration::from_secs(90)).await;
        loop {
            refresh_vocab().await;
            tokio::time::sleep(Duration::from_secs(6 * 3600)).await;
        }
    });
}

// ── Commands ─────────────────────────────────────────────────────────────────

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SttInfo {
    pub learned: Vec<Learned>,
    pub vocab_count: usize,
    pub sources: Vec<(String, usize)>,
}

#[tauri::command]
pub fn stt_observe(text: String, voice: bool) -> Observed {
    observe(&text, voice)
}

#[tauri::command]
pub fn stt_info() -> SttInfo {
    let s = STORE.lock().unwrap_or_else(|e| e.into_inner());
    let mut learned = s.learned.clone();
    learned.sort_by_key(|l| std::cmp::Reverse(l.last));
    SttInfo { learned, vocab_count: s.vocab.len(), sources: s.sources.clone() }
}

#[tauri::command]
pub fn stt_forget(heard: Option<String>) -> SttInfo {
    {
        let mut s = STORE.lock().unwrap_or_else(|e| e.into_inner());
        match heard {
            Some(h) => s.learned.retain(|l| l.heard != h),
            None => s.learned.clear(),
        }
        save(&s);
    }
    stt_info()
}

#[tauri::command]
pub async fn stt_refresh_vocab() -> SttInfo {
    refresh_vocab().await;
    stt_info()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &str) -> Vec<String> {
        words(v)
    }

    #[test]
    fn alike_words_sound_alike() {
        assert!(alike(&s("trelo"), &s("Trello")) > 0.8);
        assert!(alike(&s("spotifai"), &s("Spotify")) > 0.8);
        assert!(alike(&s("rock"), &s("jazz")) < 0.45);
    }

    #[test]
    fn a_repeated_command_teaches_what_was_misheard() {
        assert_eq!(pairs_from("abre o trelo", "abre o Trello"), vec![("trelo".to_string(), "Trello".to_string())]);
        assert_eq!(pairs_from("manda mensagem pra Ana sousa", "manda mensagem pra Ana Souza"), vec![("sousa".to_string(), "Souza".to_string())]);
        // Another request, not a correction.
        assert!(pairs_from("toca rock", "toca jazz").is_empty());
        assert!(pairs_from("abre o Spotify", "qual a previsão do tempo amanhã").is_empty());
        // The same thing again (it failed for another reason).
        assert!(pairs_from("abre o Spotify", "Abre o Spotify!").is_empty());
    }

    #[test]
    fn learned_words_are_fixed_next_time() {
        let l = vec![Learned { heard: "trelo".into(), meant: "Trello".into(), count: 2, last: 0 }];
        assert_eq!(apply_learned("Abre o trelo, por favor.", &l), "Abre o Trello, por favor.");
        // One voice repetition is not enough: the second one may be misheard too.
        let once = vec![Learned { heard: "trelo".into(), meant: "Trello".into(), count: 1, last: 0 }];
        assert_eq!(apply_learned("abre o trelo", &once), "abre o trelo");
    }

    #[test]
    fn a_word_heard_almost_like_a_users_term_becomes_it() {
        let v = vec!["Trello".to_string(), "Projeto Aluga".to_string(), "Marta Ribeiro".to_string(), "Spotify".to_string()];
        assert_eq!(apply_vocab("abre o trelo", &v), "abre o Trello");
        assert_eq!(apply_vocab("toca no spotifai", &v), "toca no Spotify");
        assert_eq!(apply_vocab("abre o projeto aluja", &v), "abre o Projeto Aluga");
        // Already right: left as said.
        assert_eq!(apply_vocab("abre o projeto aluga", &v), "abre o projeto aluga");
        assert_eq!(apply_vocab("abre o whats app", &["WhatsApp".to_string()]), "abre o WhatsApp");
        assert_eq!(apply_vocab("liga pra marta ribero", &v), "liga pra Marta Ribeiro");
        // Everyday words stay.
        assert_eq!(apply_vocab("marca dentista amanhã", &v), "marca dentista amanhã");
        assert_eq!(apply_vocab("que horas são", &v), "que horas são");
        // A short name only when it sounds the same: these are everyday words.
        let names = vec!["Marcos".to_string(), "Carla".to_string(), "Pastor".to_string(), "Trabalho".to_string(), "Renata".to_string()];
        for s in ["ele marcou comigo", "manda uma carta", "abre a pasta", "estou trabalhando", "paga a renda"] {
            assert_eq!(apply_vocab(s, &names), s);
        }
    }

    #[test]
    fn explicit_corrections_are_understood() {
        assert_eq!(explicit_swap("Não é trelo, é Trello."), Some(("trelo".into(), "Trello".into())));
        assert_eq!(explicit_said("Não, eu disse abre o Trello"), Some("abre o Trello".into()));
        assert_eq!(explicit_said("abre o Trello"), None);
        assert_eq!(best_window("manda mensagem pra Ana sousa", "Souza").as_deref(), Some("sousa"));
    }
}
