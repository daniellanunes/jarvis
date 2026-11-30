//! Meetings: "grava essa reunião" records the microphone together with the
//! PC's sound (the other people in Meet / Zoom / Teams), in 5-minute WAV
//! pieces; "para de gravar a reunião" ends it, and then each piece is
//! transcribed (Groq Whisper / Gemini, the same keys as voice commands), the
//! whole is summarised with decisions and tasks, the tasks become Trello cards
//! and the meeting is written as a note in the Obsidian vault.
//!
//! Everything lives in %LOCALAPPDATA%\OpenJarvis\meetings\<id>\ (meeting.json
//! and the audio pieces, deleted once transcribed unless kept in Ajustes).

use std::io::{Seek, SeekFrom, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter};

/// The rate everything is resampled to (what speech recognition wants).
pub const RATE: u32 = 16_000;
/// One WAV piece: 5 minutes (≈ 9.6 MB, inside Groq's and Gemini's limits).
const PIECE_SECS: u32 = 300;
/// Below this loudness (RMS of 16-bit samples) a piece has no speech worth sending.
const SILENT_RMS: f64 = 90.0;

// ── Data ─────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct MeetingTask {
    pub text: String,
    pub owner: String,
    /// "AAAA-MM-DD" or "".
    pub due: String,
    /// The Trello card made for it.
    pub card_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Meeting {
    pub id: String,
    pub title: String,
    /// Unix seconds.
    pub started: i64,
    pub ended: i64,
    pub duration_secs: u64,
    /// "recording" | "transcribing" | "summarizing" | "done" | "error".
    pub status: String,
    /// "Transcrevendo 2 de 6…".
    pub progress: String,
    pub error: String,
    pub pieces: u32,
    pub transcript: String,
    pub summary: String,
    pub decisions: Vec<String>,
    pub tasks: Vec<MeetingTask>,
    /// The note written in the Obsidian vault (path inside it), if any.
    pub note: String,
    /// What was recorded: "microfone + som do PC" or one of them.
    pub sources: String,
}

fn root() -> PathBuf {
    crate::settings::local_dir().join("meetings")
}

fn dir_of(id: &str) -> PathBuf {
    root().join(id)
}

fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 40 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

fn load(id: &str) -> Option<Meeting> {
    if !valid_id(id) {
        return None;
    }
    serde_json::from_str(&std::fs::read_to_string(dir_of(id).join("meeting.json")).ok()?).ok()
}

fn save(m: &Meeting) -> Result<(), String> {
    let dir = dir_of(&m.id);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("meeting.json"), serde_json::to_vec_pretty(m).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
}

static APP: std::sync::OnceLock<AppHandle> = std::sync::OnceLock::new();

pub fn init(app: &AppHandle) {
    let _ = APP.set(app.clone());
    // A recording cut by a crash or a closed app: its pieces are processed now.
    for m in list_all() {
        if m.status == "recording" || m.status == "transcribing" || m.status == "summarizing" {
            let id = m.id.clone();
            tauri::async_runtime::spawn(async move {
                let _ = process(&id).await;
            });
        }
    }
}

fn emit(m: &Meeting) {
    if let Some(app) = APP.get() {
        let _ = app.emit_to(crate::island::WINDOW_LABEL, "meeting-update", m.clone());
    }
}

fn say(text: &str) {
    crate::log::line(format!("reunião: {}", crate::log::private(text)));
    if let Some(app) = APP.get() {
        let _ = app.emit_to(crate::island::WINDOW_LABEL, "jarvis-say", text.to_string());
    }
}

fn list_all() -> Vec<Meeting> {
    let Ok(dirs) = std::fs::read_dir(root()) else { return Vec::new() };
    let mut out: Vec<Meeting> = dirs.flatten().filter_map(|d| load(&d.file_name().to_string_lossy())).collect();
    out.sort_by(|a, b| b.started.cmp(&a.started));
    out
}

// ── Audio: resampling, mixing, WAV pieces ────────────────────────────────────

/// Mono f32 at any rate → mono f32 at `RATE` (averaging, a gentle low-pass).
pub struct Decimator {
    step: f64,
    phase: f64,
    acc: f32,
    count: u32,
}

impl Decimator {
    pub fn new(from_rate: u32) -> Self {
        Self { step: f64::from(from_rate) / f64::from(RATE), phase: 0.0, acc: 0.0, count: 0 }
    }

    pub fn push(&mut self, input: &[f32], out: &mut Vec<f32>) {
        for &s in input {
            self.acc += s;
            self.count += 1;
            self.phase += 1.0;
            while self.phase >= self.step {
                out.push(self.acc / self.count.max(1) as f32);
                self.phase -= self.step;
                if self.phase >= self.step {
                    // Slower source than RATE: the same sample again.
                    continue;
                }
                self.acc = 0.0;
                self.count = 0;
            }
        }
    }
}

/// Mixes the two sources (either may be silent or missing) into 16-bit samples.
pub fn mix(mic: &[f32], pc: &[f32], n: usize) -> Vec<i16> {
    (0..n)
        .map(|i| {
            let v = mic.get(i).copied().unwrap_or(0.0) + pc.get(i).copied().unwrap_or(0.0) * 0.9;
            (v.clamp(-1.0, 1.0) * 32767.0) as i16
        })
        .collect()
}

/// A 16 kHz mono 16-bit WAV being written.
struct WavPiece {
    file: std::fs::File,
    samples: u32,
}

impl WavPiece {
    fn create(path: &PathBuf) -> Result<Self, String> {
        let mut file = std::fs::File::create(path).map_err(|e| e.to_string())?;
        file.write_all(&wav_header(0)).map_err(|e| e.to_string())?;
        Ok(Self { file, samples: 0 })
    }

    fn write(&mut self, s: &[i16]) -> Result<(), String> {
        let bytes: Vec<u8> = s.iter().flat_map(|v| v.to_le_bytes()).collect();
        self.file.write_all(&bytes).map_err(|e| e.to_string())?;
        self.samples += s.len() as u32;
        Ok(())
    }

    fn finish(mut self) -> Result<u32, String> {
        self.file.seek(SeekFrom::Start(0)).map_err(|e| e.to_string())?;
        self.file.write_all(&wav_header(self.samples)).map_err(|e| e.to_string())?;
        Ok(self.samples)
    }
}

pub fn wav_header(samples: u32) -> [u8; 44] {
    let data = samples * 2;
    let mut h = [0u8; 44];
    h[0..4].copy_from_slice(b"RIFF");
    h[4..8].copy_from_slice(&(36 + data).to_le_bytes());
    h[8..12].copy_from_slice(b"WAVE");
    h[12..16].copy_from_slice(b"fmt ");
    h[16..20].copy_from_slice(&16u32.to_le_bytes());
    h[20..22].copy_from_slice(&1u16.to_le_bytes()); // PCM
    h[22..24].copy_from_slice(&1u16.to_le_bytes()); // mono
    h[24..28].copy_from_slice(&RATE.to_le_bytes());
    h[28..32].copy_from_slice(&(RATE * 2).to_le_bytes());
    h[32..34].copy_from_slice(&2u16.to_le_bytes());
    h[34..36].copy_from_slice(&16u16.to_le_bytes());
    h[36..40].copy_from_slice(b"data");
    h[40..44].copy_from_slice(&data.to_le_bytes());
    h
}

/// Loudness of a WAV piece (RMS of its 16-bit samples).
pub fn wav_rms(bytes: &[u8]) -> f64 {
    let pcm = bytes.get(44..).unwrap_or(&[]);
    let n = pcm.len() / 2;
    if n == 0 {
        return 0.0;
    }
    let sum: f64 = pcm.chunks_exact(2).map(|c| f64::from(i16::from_le_bytes([c[0], c[1]])).powi(2)).sum();
    (sum / n as f64).sqrt()
}

fn piece_path(id: &str, n: u32) -> PathBuf {
    dir_of(id).join(format!("parte-{n:03}.wav"))
}

type Shared = Arc<Mutex<Vec<f32>>>;

/// Opens a capture stream (a microphone, or an output device = loopback of
/// what the PC plays); mono 16 kHz samples are appended to `buf`.
fn open_capture(device: &cpal::Device, buf: Shared, output: bool) -> Result<cpal::Stream, String> {
    use cpal::traits::{DeviceTrait, StreamTrait};
    let supported = if output { device.default_output_config() } else { device.default_input_config() }.map_err(|e| e.to_string())?;
    let channels = supported.channels().max(1) as usize;
    let config: cpal::StreamConfig = supported.clone().into();
    let mut dec = Decimator::new(supported.sample_rate().0);
    let mut push = move |mono: Vec<f32>| {
        let mut out = Vec::with_capacity(mono.len() / 2 + 1);
        dec.push(&mono, &mut out);
        if let Ok(mut b) = buf.lock() {
            b.extend_from_slice(&out);
        }
    };
    let err = |e| crate::log::line(format!("reunião: captura: {e}"));
    let stream = match supported.sample_format() {
        cpal::SampleFormat::F32 => device.build_input_stream(
            &config,
            move |data: &[f32], _| push(data.chunks(channels).map(|f| f.iter().sum::<f32>() / channels as f32).collect()),
            err,
            None,
        ),
        cpal::SampleFormat::I16 => device.build_input_stream(
            &config,
            move |data: &[i16], _| push(data.chunks(channels).map(|f| f.iter().map(|s| *s as f32 / 32768.0).sum::<f32>() / channels as f32).collect()),
            err,
            None,
        ),
        other => return Err(format!("Formato de áudio não suportado: {other:?}")),
    }
    .map_err(|e| e.to_string())?;
    stream.play().map_err(|e| e.to_string())?;
    Ok(stream)
}

/// The recording thread: captures, mixes in real time and writes the pieces.
/// Returns how many pieces were written and what was recorded.
fn record(id: String, stop: Arc<AtomicBool>) -> Result<(u32, String), String> {
    use cpal::traits::HostTrait;
    let host = cpal::default_host();
    let mic_buf: Shared = Arc::new(Mutex::new(Vec::new()));
    let pc_buf: Shared = Arc::new(Mutex::new(Vec::new()));
    let mic = crate::wakeword::pick_device(&host).and_then(|d| open_capture(&d, mic_buf.clone(), false).map_err(|e| crate::log::line(format!("reunião: microfone: {e}"))).ok());
    let pc = host.default_output_device().and_then(|d| open_capture(&d, pc_buf.clone(), true).map_err(|e| crate::log::line(format!("reunião: som do PC: {e}"))).ok());
    let sources = match (mic.is_some(), pc.is_some()) {
        (true, true) => "microfone + som do PC",
        (true, false) => "só o microfone",
        (false, true) => "só o som do PC",
        (false, false) => return Err("Não consegui abrir o microfone nem o som do PC.".into()),
    }
    .to_string();

    let mut piece_no = 1;
    let mut piece = WavPiece::create(&piece_path(&id, piece_no))?;
    let start = Instant::now();
    let mut written: u64 = 0;
    // Samples received from (mic, PC) and the loudest one, for the log.
    let mut got: (u64, u64) = (0, 0);
    let mut peak: f32 = 0.0;
    loop {
        std::thread::sleep(Duration::from_millis(100));
        let stopping = stop.load(Ordering::SeqCst);
        // As many samples as real time asks for, from both sources.
        let want = ((start.elapsed().as_secs_f64() * f64::from(RATE)) as u64).saturating_sub(written) as usize;
        if want > 0 {
            let take = |b: &Shared| -> Vec<f32> {
                let mut g = b.lock().unwrap_or_else(|e| e.into_inner());
                // A source running ahead (or one that stalled): keep at most 1 s waiting.
                let max = want + RATE as usize;
                if g.len() > max {
                    let extra = g.len() - max;
                    g.drain(..extra);
                }
                let n = want.min(g.len());
                g.drain(..n).collect()
            };
            let a = take(&mic_buf);
            let b = take(&pc_buf);
            got.0 += a.len() as u64;
            got.1 += b.len() as u64;
            peak = a.iter().chain(b.iter()).fold(peak, |p, v| p.max(v.abs()));
            let mixed = mix(&a, &b, want);
            // Split across the piece boundary.
            let mut rest: &[i16] = &mixed;
            while !rest.is_empty() {
                let room = (PIECE_SECS * RATE - piece.samples) as usize;
                let n = room.min(rest.len());
                piece.write(&rest[..n])?;
                rest = &rest[n..];
                if piece.samples >= PIECE_SECS * RATE {
                    piece.finish()?;
                    piece_no += 1;
                    piece = WavPiece::create(&piece_path(&id, piece_no))?;
                }
            }
            written += want as u64;
        }
        if stopping {
            break;
        }
    }
    drop(mic);
    drop(pc);
    crate::log::line(format!("reunião: {sources}; amostras microfone {} / som do PC {}; pico {peak:.3}", got.0, got.1));
    #[cfg(test)]
    println!("amostras microfone {} / som do PC {}; pico {peak:.4}", got.0, got.1);
    let last = piece.finish()?;
    let pieces = if last == 0 {
        let _ = std::fs::remove_file(piece_path(&id, piece_no));
        piece_no - 1
    } else {
        piece_no
    };
    Ok((pieces, sources))
}

// ── Recording state ──────────────────────────────────────────────────────────

struct Active {
    id: String,
    title: String,
    stop: Arc<AtomicBool>,
    thread: std::thread::JoinHandle<Result<(u32, String), String>>,
    started: Instant,
}

static ACTIVE: Mutex<Option<Active>> = Mutex::new(None);

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Recording {
    pub id: String,
    pub title: String,
    pub elapsed_secs: u64,
}

pub fn recording() -> Option<Recording> {
    ACTIVE.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|a| Recording {
        id: a.id.clone(),
        title: a.title.clone(),
        elapsed_secs: a.started.elapsed().as_secs(),
    })
}

/// "Reunião de 30/11 14:05".
fn default_title() -> String {
    chrono::Local::now().format("Reunião de %d/%m %H:%M").to_string()
}

pub fn start(title: Option<&str>) -> Result<Meeting, String> {
    let mut active = ACTIVE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(a) = active.as_ref() {
        return Err(format!("Já estou gravando \"{}\".", a.title));
    }
    let now = chrono::Local::now();
    let id = now.format("%Y%m%d-%H%M%S").to_string();
    let title = title.map(str::trim).filter(|t| !t.is_empty()).map(str::to_string).unwrap_or_else(default_title);
    let m = Meeting {
        id: id.clone(),
        title: title.clone(),
        started: now.timestamp(),
        status: "recording".into(),
        ..Default::default()
    };
    save(&m)?;
    let stop = Arc::new(AtomicBool::new(false));
    let thread = {
        let (id, stop) = (id.clone(), stop.clone());
        std::thread::Builder::new()
            .name("jarvis-meeting".into())
            .spawn(move || record(id, stop))
            .map_err(|e| e.to_string())?
    };
    *active = Some(Active { id, title, stop, thread, started: Instant::now() });
    crate::log::line(format!("reunião: gravando {}", crate::log::private(&m.title)));
    emit(&m);
    Ok(m)
}

/// Ends the recording; transcription and summary carry on in the background.
pub async fn stop() -> Result<Meeting, String> {
    let a = ACTIVE.lock().unwrap_or_else(|e| e.into_inner()).take().ok_or("Não estou gravando nenhuma reunião.")?;
    a.stop.store(true, Ordering::SeqCst);
    let joined = tauri::async_runtime::spawn_blocking(move || a.thread.join()).await.map_err(|e| e.to_string())?;
    let mut m = load(&a.id).ok_or("Reunião não encontrada.")?;
    m.ended = chrono::Local::now().timestamp();
    m.duration_secs = a.started.elapsed().as_secs();
    match joined {
        Ok(Ok((pieces, sources))) => {
            m.pieces = pieces;
            m.sources = sources;
            m.status = "transcribing".into();
        }
        Ok(Err(e)) => {
            m.status = "error".into();
            m.error = e;
        }
        Err(_) => {
            m.status = "error".into();
            m.error = "A gravação parou de repente.".into();
        }
    }
    save(&m)?;
    emit(&m);
    if m.status == "transcribing" {
        let id = m.id.clone();
        tauri::async_runtime::spawn(async move {
            let _ = process(&id).await;
        });
    }
    Ok(m)
}

// ── After the meeting: transcript, summary, tasks, note ──────────────────────

/// What the summary step answers (the AI's JSON).
#[derive(Debug, Deserialize, Default)]
#[serde(default)]
pub struct SummaryJson {
    pub titulo: String,
    pub resumo: String,
    pub decisoes: Vec<String>,
    pub tarefas: Vec<TaskJson>,
}

#[derive(Debug, Deserialize, Default)]
#[serde(default)]
pub struct TaskJson {
    pub tarefa: String,
    pub responsavel: String,
    pub prazo: String,
}

/// The AI's answer as JSON (it may come inside ``` fences or with text around).
pub fn parse_summary(raw: &str) -> Option<SummaryJson> {
    let start = raw.find('{')?;
    let end = raw.rfind('}')?;
    serde_json::from_str(raw.get(start..=end)?).ok()
}

/// Things Whisper writes for silence or music.
pub fn is_noise(text: &str) -> bool {
    let t = text.trim().to_lowercase();
    t.is_empty()
        || t.len() < 3
        || ["legendas pela comunidade", "amara.org", "obrigado por assistir", "inscreva-se", "legenda adriana", "transcrição por"]
            .iter()
            .any(|w| t.contains(w))
}

/// "00:05:00 " for the piece starting at `piece_no` (1-based).
pub fn stamp(piece_no: u32) -> String {
    let secs = (piece_no.saturating_sub(1)) * PIECE_SECS;
    format!("[{:02}:{:02}]", secs / 3600, (secs % 3600) / 60)
}

const SUMMARY_SYSTEM: &str = "Você organiza reuniões. Responda SOMENTE com um JSON válido, sem texto fora dele, neste formato: \
{\"titulo\": \"título curto da reunião\", \"resumo\": \"resumo em 3 a 6 frases\", \"decisoes\": [\"decisão\"], \
\"tarefas\": [{\"tarefa\": \"o que fazer, começando com verbo\", \"responsavel\": \"nome ou vazio\", \"prazo\": \"AAAA-MM-DD ou vazio\"}]}. \
Use só o que foi dito. Datas relativas (\"sexta\", \"semana que vem\") viram datas a partir da data da reunião. Sem tarefas, use [].";

/// Transcribes the pieces not done yet, then summarises, makes the cards and the note.
pub async fn process(id: &str) -> Result<(), String> {
    let mut m = load(id).ok_or("Reunião não encontrada.")?;
    if m.status == "recording" {
        // Left over from a crash: whatever pieces are on disk.
        m.pieces = (1..).take_while(|n| piece_path(id, *n).exists()).count() as u32;
        m.status = "transcribing".into();
    }
    m.error.clear();

    // 1) Transcript, piece by piece (saved as it goes).
    if m.status == "transcribing" {
        let mut parts: Vec<String> = Vec::new();
        for n in 1..=m.pieces {
            m.progress = format!("Transcrevendo {n} de {}…", m.pieces.max(1));
            save(&m)?;
            emit(&m);
            let Ok(bytes) = std::fs::read(piece_path(id, n)) else { continue };
            if wav_rms(&bytes) < SILENT_RMS {
                continue;
            }
            match crate::jarvis_brain::transcribe_long(bytes).await {
                Ok(text) if !is_noise(&text) => parts.push(format!("{} {}", stamp(n), text.trim())),
                Ok(_) => {}
                Err(e) => return fail(m, e),
            }
        }
        m.transcript = parts.join("\n\n");
        m.status = "summarizing".into();
        save(&m)?;
    }

    // 2) Summary, decisions and tasks.
    if m.status == "summarizing" {
        if m.transcript.trim().is_empty() {
            m.summary = "Não houve fala na gravação.".into();
        } else {
            m.progress = "Resumindo…".into();
            emit(&m);
            let date = chrono::DateTime::from_timestamp(m.started, 0).map(|d| d.with_timezone(&chrono::Local).format("%Y-%m-%d (%A)").to_string()).unwrap_or_default();
            let transcript: String = m.transcript.chars().take(120_000).collect();
            let prompt = format!("Data da reunião: {date}\n\nTranscrição:\n{transcript}");
            let raw = match crate::jarvis_brain::complete_text(SUMMARY_SYSTEM, &prompt).await {
                Ok(r) => r,
                Err(e) => return fail(m, e),
            };
            let s = parse_summary(&raw).unwrap_or(SummaryJson { resumo: raw.trim().to_string(), ..Default::default() });
            if !s.titulo.trim().is_empty() && m.title.starts_with("Reunião de ") {
                m.title = s.titulo.trim().to_string();
            }
            m.summary = s.resumo.trim().to_string();
            m.decisions = s.decisoes.into_iter().map(|d| d.trim().to_string()).filter(|d| !d.is_empty()).collect();
            m.tasks = s
                .tarefas
                .into_iter()
                .filter(|t| !t.tarefa.trim().is_empty())
                .map(|t| MeetingTask { text: t.tarefa.trim().to_string(), owner: t.responsavel.trim().to_string(), due: t.prazo.trim().to_string(), card_url: String::new() })
                .collect();
        }

        // 3) The tasks become Trello cards.
        let cfg = crate::settings::load();
        let mut cards = 0;
        if cfg.jarvis_meeting_trello && crate::trello::connected() {
            for t in m.tasks.iter_mut().filter(|t| t.card_url.is_empty()) {
                let name = if t.owner.is_empty() { t.text.clone() } else { format!("{} ({})", t.text, t.owner) };
                let due = (!t.due.is_empty() && chrono::NaiveDate::parse_from_str(&t.due, "%Y-%m-%d").is_ok()).then(|| format!("{}T18:00", t.due));
                if let Ok(card) = crate::trello::create(&name, due.as_deref(), None).await {
                    t.card_url = card.url;
                    cards += 1;
                }
            }
        }

        // 4) The note in Obsidian.
        if cfg.jarvis_meeting_obsidian {
            if let Ok(rel) = write_note(&m) {
                m.note = rel;
            }
        }

        // 5) The audio goes, unless kept.
        if !cfg.jarvis_meeting_keep_audio {
            for n in 1..=m.pieces {
                let _ = std::fs::remove_file(piece_path(id, n));
            }
        }
        m.status = "done".into();
        m.progress.clear();
        save(&m)?;
        emit(&m);
        let tasks = m.tasks.len();
        let mut msg = format!("Reunião \"{}\" resumida", m.title);
        msg.push_str(&match tasks {
            0 => ", sem tarefas".to_string(),
            1 => ", com 1 tarefa".to_string(),
            n => format!(", com {n} tarefas"),
        });
        if cards > 0 {
            msg.push_str(&format!(" ({cards} no Trello)"));
        }
        msg.push_str(". Está na aba Reuniões.");
        say(&msg);
    }
    Ok(())
}

fn fail(mut m: Meeting, e: String) -> Result<(), String> {
    m.error = e.clone();
    m.progress.clear();
    let step = m.status.clone();
    m.status = "error".into();
    // Retrying starts again from the step that failed.
    m.progress = step;
    save(&m)?;
    emit(&m);
    say(&format!("Não consegui terminar a reunião \"{}\": {e}", m.title));
    Err(e)
}

/// The meeting as Markdown.
pub fn markdown(m: &Meeting) -> String {
    let when = chrono::DateTime::from_timestamp(m.started, 0)
        .map(|d| d.with_timezone(&chrono::Local).format("%d/%m/%Y %H:%M").to_string())
        .unwrap_or_default();
    let mut s = format!("# {}\n\n- Data: {when}\n- Duração: {} min\n\n## Resumo\n\n{}\n", m.title, m.duration_secs / 60, m.summary);
    if !m.decisions.is_empty() {
        s.push_str("\n## Decisões\n\n");
        for d in &m.decisions {
            s.push_str(&format!("- {d}\n"));
        }
    }
    if !m.tasks.is_empty() {
        s.push_str("\n## Tarefas\n\n");
        for t in &m.tasks {
            let mut line = format!("- [ ] {}", t.text);
            if !t.owner.is_empty() {
                line.push_str(&format!(" — {}", t.owner));
            }
            if !t.due.is_empty() {
                line.push_str(&format!(" (até {})", t.due));
            }
            if !t.card_url.is_empty() {
                line.push_str(&format!(" [Trello]({})", t.card_url));
            }
            s.push_str(&line);
            s.push('\n');
        }
    }
    if !m.transcript.is_empty() {
        s.push_str(&format!("\n## Transcrição\n\n{}\n", m.transcript));
    }
    s
}

fn write_note(m: &Meeting) -> Result<String, String> {
    let vault = crate::notes::vault();
    if !vault.is_dir() {
        return Err("sem vault".into());
    }
    let dir = vault.join("Reuniões");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let date = chrono::DateTime::from_timestamp(m.started, 0).map(|d| d.with_timezone(&chrono::Local).format("%Y-%m-%d").to_string()).unwrap_or_default();
    let name = format!("{} {}", date, crate::notes::file_name(&m.title));
    std::fs::write(dir.join(format!("{name}.md")), markdown(m)).map_err(|e| e.to_string())?;
    Ok(format!("Reuniões/{name}.md"))
}

// ── Voice ────────────────────────────────────────────────────────────────────

fn fold(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ã' => 'a',
            'é' | 'ê' => 'e',
            'í' => 'i',
            'ó' | 'ô' | 'õ' => 'o',
            'ú' => 'u',
            'ç' => 'c',
            c => c,
        })
        .collect()
}

/// What a sentence asks about meetings: Some(true) start, Some(false) stop.
pub fn intent(said: &str) -> Option<bool> {
    let f = fold(said);
    if !f.contains("reuniao") && !f.contains("reunioes") {
        return None;
    }
    let has = |ws: &[&str]| ws.iter().any(|w| f.contains(w));
    if has(&["para de gravar", "pare de gravar", "parar de gravar", "encerra", "encerrar", "termina", "terminar", "finaliza", "finalizar", "acabou", "desliga", "para a gravacao", "pare a gravacao"]) {
        return Some(false);
    }
    if has(&["grava", "gravar", "gravando", "comeca", "começa", "inicia", "iniciar"]) && !has(&["ultima reuniao", "o que", "resum"]) {
        return Some(true);
    }
    None
}

/// The quick path: "grava essa reunião" / "para de gravar a reunião".
pub async fn quick(said: &str) -> Option<String> {
    match intent(said)? {
        true => Some(match start(None) {
            Ok(_) => "Gravando a reunião: seu microfone e o som do PC. Avise os participantes. Quando acabar, diga \"para de gravar a reunião\".".into(),
            Err(e) => e,
        }),
        false => Some(match stop().await {
            Ok(m) if m.status == "error" => format!("A gravação falhou: {}", m.error),
            Ok(m) => format!("Parei de gravar ({} min). Vou transcrever e resumir; te aviso quando terminar.", (m.duration_secs + 30) / 60),
            Err(e) => e,
        }),
    }
}

/// For the brain: the last meeting (or one whose title has `query`), in words.
pub fn recall(query: Option<&str>) -> String {
    let all = list_all();
    let q = query.map(fold).filter(|q| !q.trim().is_empty());
    let m = match &q {
        Some(q) => all.iter().find(|m| fold(&m.title).contains(q.as_str())),
        None => all.iter().find(|m| m.status == "done"),
    };
    let Some(m) = m else { return "Ainda não tenho nenhuma reunião resumida.".into() };
    if m.status != "done" {
        return format!("A reunião \"{}\" ainda está sendo processada ({}).", m.title, m.progress);
    }
    let mut s = format!("Reunião \"{}\": {}", m.title, m.summary);
    if !m.decisions.is_empty() {
        s.push_str(&format!(" Decisões: {}.", m.decisions.join("; ")));
    }
    if !m.tasks.is_empty() {
        let t: Vec<String> = m.tasks.iter().map(|t| if t.owner.is_empty() { t.text.clone() } else { format!("{} ({})", t.text, t.owner) }).collect();
        s.push_str(&format!(" Tarefas: {}.", t.join("; ")));
    }
    s
}

// ── Commands ─────────────────────────────────────────────────────────────────

#[tauri::command]
pub fn meeting_start(title: Option<String>) -> Result<Meeting, String> {
    start(title.as_deref())
}

#[tauri::command]
pub async fn meeting_stop() -> Result<Meeting, String> {
    stop().await
}

#[tauri::command]
pub fn meeting_recording() -> Option<Recording> {
    recording()
}

#[tauri::command]
pub fn meeting_list() -> Vec<Meeting> {
    list_all()
}

/// Tries again a meeting that stopped with an error (from the step that failed).
#[tauri::command]
pub async fn meeting_retry(id: String) -> Result<(), String> {
    let mut m = load(&id).ok_or("Reunião não encontrada.")?;
    if m.status != "error" {
        return Ok(());
    }
    m.status = if m.progress == "summarizing" { "summarizing".into() } else { "transcribing".into() };
    m.error.clear();
    save(&m)?;
    emit(&m);
    tauri::async_runtime::spawn(async move {
        let _ = process(&id).await;
    });
    Ok(())
}

#[tauri::command]
pub fn meeting_delete(id: String) -> Result<(), String> {
    if !valid_id(&id) {
        return Err("Reunião inválida.".into());
    }
    if recording().is_some_and(|r| r.id == id) {
        return Err("Pare a gravação antes de apagar.".into());
    }
    let dir = dir_of(&id);
    if dir.exists() {
        std::fs::remove_dir_all(dir).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Opens the meeting's note in Obsidian.
#[tauri::command]
pub fn meeting_open_note(id: String) -> Result<String, String> {
    let m = load(&id).ok_or("Reunião não encontrada.")?;
    if m.note.is_empty() {
        return Err("Essa reunião não tem nota no Obsidian.".into());
    }
    crate::notes::notes_open(m.note)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn voice_asks_to_start_and_stop() {
        assert_eq!(intent("grava essa reunião"), Some(true));
        assert_eq!(intent("Jarvis, começa a gravar a reunião"), Some(true));
        assert_eq!(intent("inicia a gravação da reunião"), Some(true));
        assert_eq!(intent("para de gravar a reunião"), Some(false));
        assert_eq!(intent("encerra a reunião"), Some(false));
        assert_eq!(intent("a reunião acabou"), Some(false));
        assert_eq!(intent("começa a gravar"), None, "without \"reunião\" it is OBS");
        assert_eq!(intent("o que ficou decidido na última reunião?"), None);
    }

    #[test]
    fn audio_is_resampled_mixed_and_written_as_wav() {
        // 48 kHz → 16 kHz: a third of the samples.
        let mut d = Decimator::new(48_000);
        let mut out = Vec::new();
        d.push(&vec![0.5; 4800], &mut out);
        assert_eq!(out.len(), 1600);
        assert!((out[10] - 0.5).abs() < 1e-6);
        // 8 kHz → 16 kHz: twice as many.
        let mut d = Decimator::new(8_000);
        let mut out = Vec::new();
        d.push(&vec![0.25; 800], &mut out);
        assert_eq!(out.len(), 1600);
        // Mixing: a missing source is silence; too loud is clipped.
        let m = mix(&[0.5, 0.9], &[], 3);
        assert_eq!(m, vec![16383, 29490, 0]);
        assert_eq!(mix(&[0.8], &[0.8], 1), vec![32767]);
        let h = wav_header(16_000);
        assert_eq!(&h[0..4], b"RIFF");
        assert_eq!(u32::from_le_bytes([h[40], h[41], h[42], h[43]]), 32_000);
        let mut bytes = h.to_vec();
        bytes.extend(std::iter::repeat([0u8, 0u8]).take(100).flatten());
        assert_eq!(wav_rms(&bytes), 0.0);
    }

    #[test]
    fn the_summary_comes_out_of_the_ai_answer() {
        let raw = "Claro! ```json\n{\"titulo\": \"Planejamento\", \"resumo\": \"Falamos do app.\", \"decisoes\": [\"Lançar sexta\"], \"tarefas\": [{\"tarefa\": \"Revisar o login\", \"responsavel\": \"Bia\", \"prazo\": \"2026-12-04\"}]}\n```";
        let s = parse_summary(raw).unwrap();
        assert_eq!(s.titulo, "Planejamento");
        assert_eq!(s.decisoes, vec!["Lançar sexta"]);
        assert_eq!(s.tarefas[0].responsavel, "Bia");
        assert!(parse_summary("sem json").is_none());
        assert!(is_noise("Legendas pela comunidade Amara.org"));
        assert!(!is_noise("Vamos lançar na sexta."));
        assert_eq!(stamp(1), "[00:00]");
        assert_eq!(stamp(3), "[00:10]");
        assert_eq!(stamp(13), "[01:00]");
    }

    /// Live: records 3 s of the real microphone + PC sound and checks the WAV.
    /// `cargo test meetings::tests::records_for_real -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn records_for_real() {
        let id = "teste-gravacao";
        {
            use cpal::traits::{DeviceTrait, HostTrait};
            let host = cpal::default_host();
            let mic = crate::wakeword::pick_device(&host).and_then(|d| d.name().ok()).unwrap_or_default();
            let out = host.default_output_device().and_then(|d| d.name().ok()).unwrap_or_default();
            let st = crate::audio::state().map(|a| format!("mic mutado: {:?}, mic padrão: {}", a.mic_muted, a.mic_name)).unwrap_or_default();
            println!("microfone: {mic}; saída: {out}; {st}");
        }
        std::fs::create_dir_all(dir_of(id)).unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let s2 = stop.clone();
        let t = std::thread::spawn(move || record(id.to_string(), s2));
        std::thread::sleep(Duration::from_secs(3));
        stop.store(true, Ordering::SeqCst);
        let (pieces, sources) = t.join().unwrap().unwrap();
        let bytes = std::fs::read(piece_path(id, 1)).unwrap();
        let secs = (bytes.len() - 44) as f64 / f64::from(RATE * 2);
        println!("fontes: {sources}; partes: {pieces}; {secs:.2} s gravados; volume (RMS) {:.0}", wav_rms(&bytes));
        let _ = std::fs::remove_dir_all(dir_of(id));
        assert_eq!(pieces, 1);
        assert!((2.5..3.6).contains(&secs), "{secs} s");
    }

    #[test]
    fn the_note_has_summary_decisions_and_tasks() {
        let m = Meeting {
            title: "Planejamento".into(),
            duration_secs: 1800,
            summary: "Falamos do app.".into(),
            decisions: vec!["Lançar sexta".into()],
            tasks: vec![MeetingTask { text: "Revisar o login".into(), owner: "Bia".into(), due: "2026-12-04".into(), card_url: "https://trello.com/c/x".into() }],
            transcript: "[00:00] Oi.".into(),
            ..Default::default()
        };
        let md = markdown(&m);
        assert!(md.starts_with("# Planejamento"));
        assert!(md.contains("- Duração: 30 min"));
        assert!(md.contains("- [ ] Revisar o login — Bia (até 2026-12-04) [Trello](https://trello.com/c/x)"));
        assert!(md.contains("## Transcrição"));
    }
}
