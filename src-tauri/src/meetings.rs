//! Meetings: "grava essa reunião" records the microphone (the user) and the
//! PC's sound (the other people in Meet / Zoom / Teams) as two tracks, in
//! 5-minute WAV pieces; "para de gravar a reunião" ends it, and then each piece is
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
    /// What was said that makes it a task (shown for review, goes on the card).
    pub quote: String,
    /// Who said it: "Você" (the microphone) | "Outros" (the PC's sound) | "".
    pub from: String,
    /// Left out by the user when reviewing (not sent to Trello).
    pub skip: bool,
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
    /// The transcript before the AI fixed misheard words ("" = not fixed).
    pub transcript_raw: String,
    pub summary: String,
    pub decisions: Vec<String>,
    pub tasks: Vec<MeetingTask>,
    /// The note written in the Obsidian vault (path inside it), if any.
    pub note: String,
    /// What was recorded: "microfone + som do PC" or one of them.
    pub sources: String,
    /// The tasks wait for the user's review before going to Trello.
    pub trello_pending: bool,
    /// The meeting's own Trello card (the "checklist" format), its id.
    pub trello_card: String,
    /// The meeting's page in the Notion (link), when Ajustes send it there.
    pub notion_url: String,
}

/// The two tracks of a piece and how the transcript names who spoke.
const MIC: &str = "voce";
const PC: &str = "outros";
pub const SPEAKER_ME: &str = "Você";
pub const SPEAKER_OTHERS: &str = "Outros";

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

/// One source as `n` 16-bit samples (missing ones are silence; too loud is clipped).
pub fn pcm(src: &[f32], n: usize) -> Vec<i16> {
    (0..n).map(|i| (src.get(i).copied().unwrap_or(0.0).clamp(-1.0, 1.0) * 32767.0) as i16).collect()
}

/// Brings a quiet WAV up so speech recognition hears it well: the loudest
/// part (ignoring the top 0.1 %, clicks) goes to ~90 %, at most 8× louder.
pub fn normalize(bytes: &[u8]) -> Vec<u8> {
    let Some(pcm) = bytes.get(44..) else { return bytes.to_vec() };
    let samples: Vec<i16> = pcm.chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]])).collect();
    if samples.is_empty() {
        return bytes.to_vec();
    }
    let mut mags: Vec<u16> = samples.iter().map(|v| v.unsigned_abs()).collect();
    let k = (mags.len() * 999 / 1000).min(mags.len() - 1);
    let (_, peak, _) = mags.select_nth_unstable(k);
    let peak = f64::from((*peak).max(1));
    let gain = (0.9 * 32767.0 / peak).clamp(1.0, 8.0);
    if gain < 1.05 {
        return bytes.to_vec();
    }
    let mut out = bytes[..44].to_vec();
    out.extend(samples.iter().flat_map(|v| ((f64::from(*v) * gain).clamp(-32767.0, 32767.0) as i16).to_le_bytes()));
    out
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

/// A piece recorded before the two tracks (microphone and PC mixed).
fn piece_path(id: &str, n: u32) -> PathBuf {
    dir_of(id).join(format!("parte-{n:03}.wav"))
}

/// One track of a piece: `MIC` or `PC`.
fn track_path(id: &str, n: u32, track: &str) -> PathBuf {
    dir_of(id).join(format!("parte-{n:03}-{track}.wav"))
}

/// Does piece `n` exist on disk (either format)?
fn piece_exists(id: &str, n: u32) -> bool {
    piece_path(id, n).exists() || track_path(id, n, MIC).exists() || track_path(id, n, PC).exists()
}

fn remove_piece(id: &str, n: u32) {
    for p in [piece_path(id, n), track_path(id, n, MIC), track_path(id, n, PC)] {
        let _ = std::fs::remove_file(p);
    }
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
    let mut mic_w = WavPiece::create(&track_path(&id, piece_no, MIC))?;
    let mut pc_w = WavPiece::create(&track_path(&id, piece_no, PC))?;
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
            // Each source on its own track (same length), split across the piece boundary.
            let (a, b) = (pcm(&a, want), pcm(&b, want));
            let mut off = 0;
            while off < want {
                let room = (PIECE_SECS * RATE - mic_w.samples) as usize;
                let n = room.min(want - off);
                mic_w.write(&a[off..off + n])?;
                pc_w.write(&b[off..off + n])?;
                off += n;
                if mic_w.samples >= PIECE_SECS * RATE {
                    mic_w.finish()?;
                    pc_w.finish()?;
                    piece_no += 1;
                    mic_w = WavPiece::create(&track_path(&id, piece_no, MIC))?;
                    pc_w = WavPiece::create(&track_path(&id, piece_no, PC))?;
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
    let last = mic_w.finish()?;
    pc_w.finish()?;
    let pieces = if last == 0 {
        remove_piece(&id, piece_no);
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
    /// The words from the transcript that make it a task.
    pub trecho: String,
    /// Who said it: "Você" | "Outros".
    pub quem: String,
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
        || t.chars().filter(|c| c.is_alphanumeric()).count() < 2
        || ["legendas pela comunidade", "amara.org", "obrigado por assistir", "inscreva-se", "legenda adriana", "transcrição por", "legendado por"]
            .iter()
            .any(|w| t.contains(w))
}

/// "[12:34]" (or "[1:02:03]") for `secs` from the start of the meeting.
pub fn stamp(secs: u32) -> String {
    if secs >= 3600 {
        format!("[{}:{:02}:{:02}]", secs / 3600, (secs % 3600) / 60, secs % 60)
    } else {
        format!("[{:02}:{:02}]", secs / 60, secs % 60)
    }
}

/// A stretch of speech in the meeting: when, who ("Você", "Outros" or "") and what.
#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub secs: f64,
    pub who: String,
    pub text: String,
}

fn words(s: &str) -> Vec<String> {
    crate::trello::fold_name(s).split(' ').filter(|w| w.len() > 2).map(str::to_string).collect()
}

/// Without headphones the microphone also hears the call: a microphone line
/// that repeats (in time and words) what came through the PC is dropped.
pub fn drop_echo(mine: Vec<Line>, others: &[Line]) -> Vec<Line> {
    mine.into_iter()
        .filter(|m| {
            let mw = words(&m.text);
            if mw.is_empty() {
                return true;
            }
            !others.iter().any(|o| {
                if (o.secs - m.secs).abs() > 6.0 {
                    return false;
                }
                let ow = words(&o.text);
                let same = mw.iter().filter(|w| ow.contains(w)).count();
                same as f64 / mw.len() as f64 >= 0.6
            })
        })
        .collect()
}

/// The transcript: lines in time order, one paragraph per turn of speech
/// ("[03:12] Você: …"), consecutive lines of the same speaker joined.
pub fn merge_lines(lines: &[Line]) -> String {
    let mut sorted: Vec<&Line> = lines.iter().collect();
    sorted.sort_by(|a, b| a.secs.partial_cmp(&b.secs).unwrap_or(std::cmp::Ordering::Equal));
    let mut out: Vec<(u32, String, String)> = Vec::new();
    for l in sorted {
        match out.last_mut() {
            Some((_, who, text)) if *who == l.who && text.len() < 700 => {
                text.push(' ');
                text.push_str(l.text.trim());
            }
            _ => out.push((l.secs.max(0.0) as u32, l.who.clone(), l.text.trim().to_string())),
        }
    }
    out.into_iter()
        .map(|(secs, who, text)| if who.is_empty() { format!("{} {text}", stamp(secs)) } else { format!("{} {who}: {text}", stamp(secs)) })
        .collect::<Vec<_>>()
        .join("\n\n")
}

/// The words the meeting may have (the user's meeting list first, then the
/// voice vocabulary), for the transcription and the fixing pass.
fn meeting_vocab() -> String {
    let own = crate::settings::load().jarvis_meeting_vocab;
    let mut v: Vec<String> = Vec::new();
    for w in own.split([',', ';', '\n']).map(str::to_string).chain(crate::jarvis_brain::stt_vocabulary().split(", ").map(str::to_string)) {
        let w = w.trim().to_string();
        if !w.is_empty() && !v.iter().any(|x| x.eq_ignore_ascii_case(&w)) {
            v.push(w);
        }
    }
    v.join(", ")
}

/// Whisper's context for one piece: the meeting, its words and the end of
/// what was said just before (so a sentence cut by the piece flows on).
/// Whisper reads only ~224 tokens, so it is kept short, the last part kept.
pub fn context_prompt(title: &str, vocab: &str, before: &str) -> String {
    let vocab: String = vocab.chars().take(380).collect();
    let vocab = match vocab.rfind(", ") {
        Some(i) if vocab.chars().count() >= 380 => vocab[..i].to_string(),
        _ => vocab,
    };
    let mut s = format!("Reunião em português do Brasil: {title}.");
    if !vocab.is_empty() {
        s.push_str(&format!(" Nomes e termos: {vocab}."));
    }
    let before = before.trim();
    if !before.is_empty() {
        let n = before.chars().count();
        let tail: String = before.chars().skip(n.saturating_sub(220)).collect();
        s.push(' ');
        s.push_str(tail.trim());
    }
    s
}

const FIX_SYSTEM: &str = "Você revisa transcrições automáticas de reuniões em português do Brasil. \
Corrija SOMENTE palavras que o reconhecimento de voz ouviu errado (trocadas por outra de som parecido), nomes próprios e termos técnicos \
(use a lista de nomes e termos) e pontuação. Não resuma, não reescreva frases, não mude o sentido, não remova nem acrescente falas, não traduza. \
Mantenha EXATAMENTE o mesmo número de parágrafos, cada um começando com a mesma marcação de tempo e o mesmo nome de quem falou \
(ex.: \"[03:12] Você:\"). Em dúvida, mantenha a palavra original. Responda só com o texto corrigido, sem comentários.";

/// The tag that starts a paragraph: "[03:12] Você:" (or "[03:12]").
fn para_tag(p: &str) -> String {
    let p = p.trim();
    let Some(end) = p.find(']') else { return String::new() };
    let rest = &p[end + 1..];
    for who in [SPEAKER_ME, SPEAKER_OTHERS] {
        if rest.trim_start().starts_with(&format!("{who}:")) {
            return format!("{} {who}:", &p[..=end]);
        }
    }
    p[..=end].to_string()
}

/// Is the AI's fixed chunk safe to use? Same paragraphs with the same tags,
/// and about the same length (it fixed words, it did not rewrite).
pub fn fix_ok(orig: &str, fixed: &str) -> bool {
    let a: Vec<&str> = orig.split("\n\n").filter(|p| !p.trim().is_empty()).collect();
    let b: Vec<&str> = fixed.split("\n\n").filter(|p| !p.trim().is_empty()).collect();
    if a.len() != b.len() || a.is_empty() {
        return false;
    }
    let ratio = fixed.chars().count() as f64 / orig.chars().count().max(1) as f64;
    (0.8..=1.2).contains(&ratio) && a.iter().zip(&b).all(|(x, y)| para_tag(x) == para_tag(y))
}

/// The transcript split in chunks of whole paragraphs (≈ `max` characters).
pub fn chunks(text: &str, max: usize) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut cur = String::new();
    for p in text.split("\n\n").filter(|p| !p.trim().is_empty()) {
        if !cur.is_empty() && cur.len() + p.len() > max {
            out.push(std::mem::take(&mut cur));
        }
        if !cur.is_empty() {
            cur.push_str("\n\n");
        }
        cur.push_str(p);
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// The AI fixes misheard words, chunk by chunk; a chunk it changed too much
/// (or that failed) stays as it was.
async fn fix_transcript(text: &str, title: &str, vocab: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut fixed_any = 0;
    for chunk in chunks(text, 6000) {
        let prompt = format!("Reunião: {title}\nNomes e termos que podem aparecer: {vocab}\n\nTranscrição:\n{chunk}");
        let fixed = match crate::jarvis_brain::complete_text(FIX_SYSTEM, &prompt).await {
            Ok(f) => f.trim().trim_start_matches("```text").trim_start_matches("```").trim_end_matches("```").trim().to_string(),
            Err(e) => {
                crate::log::line(format!("reunião: revisão da transcrição falhou: {e}"));
                String::new()
            }
        };
        if fix_ok(&chunk, &fixed) {
            fixed_any += 1;
            out.push(fixed);
        } else {
            out.push(chunk);
        }
    }
    crate::log::line(format!("reunião: transcrição revisada ({fixed_any}/{} partes)", out.len()));
    out.join("\n\n")
}

const SUMMARY_SYSTEM: &str = "Você organiza reuniões. Responda SOMENTE com um JSON válido, sem texto fora dele, neste formato: \
{\"titulo\": \"título curto da reunião\", \"resumo\": \"resumo em 3 a 6 frases\", \"decisoes\": [\"decisão\"], \
\"tarefas\": [{\"tarefa\": \"o que fazer, começando com verbo no infinitivo, curta (até 12 palavras)\", \"responsavel\": \"nome ou vazio\", \
\"prazo\": \"AAAA-MM-DD ou vazio\", \"trecho\": \"a frase da transcrição que gerou a tarefa, copiada\", \"quem\": \"Você ou Outros: quem disse o trecho\"}]}. \
Na transcrição, \"Você:\" é o usuário (o microfone dele) e \"Outros:\" são os demais participantes (o som da chamada). \
Use só o que foi dito. Datas relativas (\"sexta\", \"semana que vem\") viram datas a partir da data da reunião. \
Confira cada tarefa antes de incluir: só ações concretas que alguém assumiu ou recebeu (não ideias soltas, opiniões, hipóteses ou coisas já feitas), \
sem repetir a mesma tarefa com outras palavras. Quando o usuário assume a tarefa (\"eu faço\", \"deixa comigo\"), o responsável é \"Você\". \
Escreva nomes próprios e termos como na lista de nomes e termos. Sem tarefas, use [].";

/// Only the user's tasks: rule added to the summary prompt.
const ONLY_MINE: &str = " IMPORTANTE: inclua em tarefas SOMENTE o que vem das falas \"Você:\" (o que o usuário disse no microfone: \
o que ele assumiu, pediu ou definiu). Ignore tarefas que só aparecem nas falas \"Outros:\".";

/// The tasks out of the AI's answer, checked: empty ones go, and with
/// `only_mine` (and a transcript that knows who spoke) only the user's stay.
pub fn tasks_from(s: Vec<TaskJson>, only_mine: bool, has_speakers: bool) -> Vec<MeetingTask> {
    let mut seen: Vec<String> = Vec::new();
    s.into_iter()
        .filter(|t| !t.tarefa.trim().is_empty())
        .filter(|t| !(only_mine && has_speakers && crate::trello::fold_name(&t.quem) == "outros"))
        .filter(|t| {
            let k = crate::trello::fold_name(&t.tarefa);
            let dup = seen.contains(&k);
            seen.push(k);
            !dup
        })
        .map(|t| MeetingTask {
            text: t.tarefa.trim().to_string(),
            owner: t.responsavel.trim().to_string(),
            due: t.prazo.trim().to_string(),
            quote: t.trecho.trim().to_string(),
            from: t.quem.trim().to_string(),
            ..Default::default()
        })
        .collect()
}

/// Sends the meeting's tasks (not skipped, not sent yet) to Trello, as the
/// Ajustes ask (board, list, one card per task or a checklist). How many went.
async fn send_to_trello(m: &mut Meeting) -> Result<usize, String> {
    let cfg = crate::settings::load();
    let todo: Vec<usize> = m.tasks.iter().enumerate().filter(|(_, t)| !t.skip && t.card_url.is_empty()).map(|(i, _)| i).collect();
    if todo.is_empty() {
        return Ok(0);
    }
    let input: Vec<crate::trello::MeetingTaskIn> = todo
        .iter()
        .map(|&i| {
            let t = &m.tasks[i];
            crate::trello::MeetingTaskIn { name: t.text.clone(), owner: t.owner.clone(), due: t.due.clone(), quote: t.quote.clone() }
        })
        .collect();
    let date = chrono::DateTime::from_timestamp(m.started, 0).map(|d| d.with_timezone(&chrono::Local).format("%d/%m/%Y").to_string()).unwrap_or_default();
    let ctx = crate::trello::MeetingCtx { title: m.title.clone(), date, summary: m.summary.clone(), decisions: m.decisions.clone(), card_id: m.trello_card.clone() };
    let mode = if cfg.jarvis_meeting_trello_mode == "checklist" { "checklist" } else { "cards" };
    let out = crate::trello::meeting_cards(&input, &ctx, mode, &cfg.jarvis_meeting_trello_board, &cfg.jarvis_meeting_trello_list).await?;
    for (&i, url) in todo.iter().zip(&out.urls) {
        m.tasks[i].card_url = url.clone();
    }
    if !out.card_id.is_empty() {
        m.trello_card = out.card_id;
    }
    Ok(todo.len())
}

/// Transcribes the pieces not done yet, then summarises, makes the cards and the note.
pub async fn process(id: &str) -> Result<(), String> {
    let mut m = load(id).ok_or("Reunião não encontrada.")?;
    if m.status == "recording" {
        // Left over from a crash: whatever pieces are on disk.
        m.pieces = (1..).take_while(|n| piece_exists(id, *n)).count() as u32;
        m.status = "transcribing".into();
    }
    m.error.clear();
    let cfg = crate::settings::load();
    let mut vocab = meeting_vocab();
    // Recorded during a Microsoft calendar event: its title, and the people
    // invited as words the transcription must know.
    if m.status == "transcribing" && crate::microsoft::connected() {
        let at = chrono::DateTime::from_timestamp(m.started, 0).map(|d| d.with_timezone(&chrono::Local).naive_local());
        if let Some(ev) = match at {
            Some(at) => crate::microsoft::event_at(at).await,
            None => None,
        } {
            if m.title.starts_with("Reunião de ") && !ev.title.trim().is_empty() {
                m.title = ev.title.trim().to_string();
            }
            if !ev.attendees.is_empty() {
                vocab = format!("{}, {vocab}", ev.attendees.join(", "));
            }
        }
    }

    // 1) Transcript, piece by piece, each track on its own (who spoke is known).
    if m.status == "transcribing" {
        let mut lines: Vec<Line> = Vec::new();
        // The end of what each track said last, as context for the next piece.
        let mut before: [String; 3] = Default::default();
        for n in 1..=m.pieces {
            m.progress = format!("Transcrevendo {n} de {}…", m.pieces.max(1));
            save(&m)?;
            emit(&m);
            let offset = f64::from((n - 1) * PIECE_SECS);
            let tracks: Vec<(usize, &str, PathBuf)> = if piece_path(id, n).exists() {
                vec![(2, "", piece_path(id, n))]
            } else {
                vec![(0, SPEAKER_ME, track_path(id, n, MIC)), (1, SPEAKER_OTHERS, track_path(id, n, PC))]
            };
            let mut mine: Vec<Line> = Vec::new();
            let mut others: Vec<Line> = Vec::new();
            for (slot, who, path) in tracks {
                let Ok(bytes) = std::fs::read(&path) else { continue };
                if wav_rms(&bytes) < SILENT_RMS {
                    continue;
                }
                let ctx = context_prompt(&m.title, &vocab, &before[slot]);
                let segs = match crate::jarvis_brain::transcribe_long(normalize(&bytes), &ctx).await {
                    Ok(s) => s,
                    Err(e) => return fail(m, e),
                };
                let got: Vec<Line> = segs
                    .into_iter()
                    .filter(|s| !is_noise(&s.text))
                    .map(|s| Line { secs: offset + s.start, who: who.to_string(), text: s.text })
                    .collect();
                if !got.is_empty() {
                    before[slot] = got.iter().map(|l| l.text.as_str()).collect::<Vec<_>>().join(" ");
                }
                if slot == 0 {
                    mine = got;
                } else {
                    others.extend(got);
                }
            }
            lines.extend(drop_echo(mine, &others));
            lines.extend(others);
        }
        m.transcript = merge_lines(&lines);
        m.transcript_raw.clear();
        if cfg.jarvis_meeting_fix && !m.transcript.trim().is_empty() {
            m.progress = "Revisando a transcrição…".into();
            save(&m)?;
            emit(&m);
            let fixed = fix_transcript(&m.transcript, &m.title, &vocab).await;
            if fixed != m.transcript {
                m.transcript_raw = std::mem::replace(&mut m.transcript, fixed);
            }
        }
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
            let only_mine = cfg.jarvis_meeting_tasks_from == "mine";
            let has_speakers = m.transcript.contains(&format!("] {SPEAKER_ME}:")) || m.transcript.contains(&format!("] {SPEAKER_OTHERS}:"));
            let date = chrono::DateTime::from_timestamp(m.started, 0).map(|d| d.with_timezone(&chrono::Local).format("%Y-%m-%d (%A)").to_string()).unwrap_or_default();
            let transcript: String = m.transcript.chars().take(120_000).collect();
            let prompt = format!("Data da reunião: {date}\nNomes e termos: {vocab}\n\nTranscrição:\n{transcript}");
            let system = if only_mine && has_speakers { format!("{SUMMARY_SYSTEM}{ONLY_MINE}") } else { SUMMARY_SYSTEM.to_string() };
            let raw = match crate::jarvis_brain::complete_text(&system, &prompt).await {
                Ok(r) => r,
                Err(e) => return fail(m, e),
            };
            let s = parse_summary(&raw).unwrap_or(SummaryJson { resumo: raw.trim().to_string(), ..Default::default() });
            if !s.titulo.trim().is_empty() && m.title.starts_with("Reunião de ") {
                m.title = s.titulo.trim().to_string();
            }
            m.summary = s.resumo.trim().to_string();
            m.decisions = s.decisoes.into_iter().map(|d| d.trim().to_string()).filter(|d| !d.is_empty()).collect();
            m.tasks = tasks_from(s.tarefas, only_mine, has_speakers);
        }

        // 3) The tasks become Trello cards: now, or after the user reviews them.
        let mut cards = 0;
        m.trello_pending = false;
        if cfg.jarvis_meeting_trello && crate::trello::connected() && !m.tasks.is_empty() {
            if cfg.jarvis_meeting_review {
                m.trello_pending = true;
            } else {
                match send_to_trello(&mut m).await {
                    Ok(n) => cards = n,
                    Err(e) => crate::log::line(format!("reunião: Trello: {e}")),
                }
            }
        }

        // 3b) The meeting's page in the Notion (summary, decisions, tasks as to-dos).
        if crate::notion::connected() && m.notion_url.is_empty() && !m.summary.is_empty() {
            let date = chrono::DateTime::from_timestamp(m.started, 0).map(|d| d.with_timezone(&chrono::Local).format("%d/%m/%Y").to_string()).unwrap_or_default();
            let tasks: Vec<crate::notion::MeetingTask> = m
                .tasks
                .iter()
                .filter(|t| !t.skip)
                .map(|t| crate::notion::MeetingTask { text: t.text.clone(), owner: t.owner.clone(), due: t.due.clone() })
                .collect();
            match crate::notion::meeting_page(&m.title, &date, &m.summary, &m.decisions, &tasks).await {
                Ok(Some(url)) => m.notion_url = url,
                Ok(None) => {}
                Err(e) => crate::log::line(format!("reunião: Notion: {e}")),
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
                remove_piece(id, n);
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
        if m.trello_pending {
            msg.push_str(". Revise as tarefas na aba Reuniões para mandar ao Trello.");
        } else {
            msg.push_str(". Está na aba Reuniões.");
        }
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
    if m.tasks.iter().any(|t| !t.skip) {
        s.push_str("\n## Tarefas\n\n");
        for t in m.tasks.iter().filter(|t| !t.skip) {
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
/// `recording`: a meeting is being recorded now (only then do vague words
/// like "acabou" / "encerra a reunião" mean "stop recording").
pub fn intent(said: &str, recording: bool) -> Option<bool> {
    let f = fold(said);
    if !f.contains("reuniao") && !f.contains("reunioes") {
        return None;
    }
    let f = f.trim_start_matches("jarvis").trim_start_matches([',', ' ']).to_string();
    let has = |ws: &[&str]| ws.iter().any(|w| f.contains(w));
    // Questions and agenda talk: "a que horas começa a reunião?", "remarca a
    // reunião que começa às 3", "o que ficou decidido na última reunião?".
    let other = f.contains('?')
        || has(&[
            "que horas", "quando", "qual ", "quais", "quanto", "sera que", "o que", "ultima reuniao", "resum", "agenda", "marca", "cancela",
            "adia", "passa ", "joga ", "move ", "muda ", "convite", "link", "amanha", "semana que vem", "proxima reuniao",
        ]);
    // Always about the recording.
    if has(&["para de gravar", "pare de gravar", "parar de gravar", "para a gravacao", "pare a gravacao", "desliga a gravacao", "encerra a gravacao", "termina a gravacao", "finaliza a gravacao"]) {
        return Some(false);
    }
    if has(&["grava", "gravar", "gravando", "gravacao"]) && !other {
        return Some(true);
    }
    if other {
        return None;
    }
    // "Encerra a reunião", "a reunião acabou": only while recording one.
    if recording && has(&["encerra", "encerrar", "termina", "terminar", "finaliza", "finalizar", "acabou", "terminou"]) {
        return Some(false);
    }
    // "Começa a reunião" said as an order (not "a reunião começa às…").
    if !recording && ["comeca", "inicia", "iniciar", "bora comecar"].iter().any(|w| f.starts_with(w)) {
        return Some(true);
    }
    None
}

/// The quick path: "grava essa reunião" / "para de gravar a reunião".
pub async fn quick(said: &str) -> Option<String> {
    match intent(said, recording().is_some())? {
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

/// The user reviewed the tasks (edited, left some out): saves them and, with
/// `send`, makes the Trello cards for the ones not left out.
#[tauri::command]
pub async fn meeting_save_tasks(id: String, tasks: Vec<MeetingTask>, send: bool) -> Result<Meeting, String> {
    let mut m = load(&id).ok_or("Reunião não encontrada.")?;
    if m.status != "done" {
        return Err("A reunião ainda está sendo processada.".into());
    }
    m.tasks = tasks
        .into_iter()
        .map(|mut t| {
            t.text = t.text.trim().to_string();
            t.owner = t.owner.trim().to_string();
            t.due = t.due.trim().to_string();
            t
        })
        .filter(|t| !t.text.is_empty())
        .collect();
    let mut sent = 0;
    if send {
        if !crate::trello::connected() {
            return Err("Conecte o Trello em Ajustes → Trello.".into());
        }
        sent = send_to_trello(&mut m).await?;
    }
    m.trello_pending = !send && m.trello_pending && m.tasks.iter().any(|t| !t.skip && t.card_url.is_empty());
    if !m.note.is_empty() {
        if let Ok(rel) = write_note(&m) {
            m.note = rel;
        }
    }
    save(&m)?;
    emit(&m);
    if sent > 0 {
        crate::log::line(format!("reunião: {sent} tarefa(s) enviada(s) ao Trello"));
    }
    Ok(m)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn voice_asks_to_start_and_stop() {
        assert_eq!(intent("grava essa reunião", false), Some(true));
        assert_eq!(intent("Jarvis, começa a gravar a reunião", false), Some(true));
        assert_eq!(intent("inicia a gravação da reunião", false), Some(true));
        assert_eq!(intent("começa a reunião", false), Some(true));
        assert_eq!(intent("para de gravar a reunião", true), Some(false));
        assert_eq!(intent("encerra a reunião", true), Some(false));
        assert_eq!(intent("a reunião acabou", true), Some(false));
        assert_eq!(intent("começa a gravar", false), None, "without \"reunião\" it is OBS");
        assert_eq!(intent("o que ficou decidido na última reunião?", false), None);
        // Agenda talk never starts or stops a recording.
        assert_eq!(intent("a que horas começa a reunião de amanhã?", false), None);
        assert_eq!(intent("que horas começa a reunião", false), None);
        assert_eq!(intent("remarca a reunião que começa às 3", false), None);
        assert_eq!(intent("a reunião de amanhã termina às 5", true), None);
        assert_eq!(intent("encerra a reunião", false), None, "nothing being recorded");
        assert_eq!(intent("desliga a luz da sala de reunião", false), None);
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
        // A track: a missing sample is silence; too loud is clipped.
        assert_eq!(pcm(&[0.5, 0.9], 3), vec![16383, 29490, 0]);
        assert_eq!(pcm(&[1.6], 1), vec![32767]);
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
        assert_eq!(stamp(0), "[00:00]");
        assert_eq!(stamp(754), "[12:34]");
        assert_eq!(stamp(3723), "[1:02:03]");
    }

    #[test]
    fn a_quiet_track_is_brought_up() {
        let mut bytes = wav_header(1000).to_vec();
        bytes.extend((0..1000).flat_map(|i| (if i % 2 == 0 { 1000i16 } else { -1000 }).to_le_bytes()));
        let out = normalize(&bytes);
        assert_eq!(out.len(), bytes.len());
        assert_eq!(&out[..44], &bytes[..44]);
        assert_eq!(i16::from_le_bytes([out[44], out[45]]), 8000, "at most 8x");
        // Already loud: untouched.
        let mut loud = wav_header(2).to_vec();
        loud.extend([30000i16, -30000].iter().flat_map(|v| v.to_le_bytes()));
        assert_eq!(normalize(&loud), loud);
    }

    fn line(secs: f64, who: &str, text: &str) -> Line {
        Line { secs, who: who.into(), text: text.into() }
    }

    #[test]
    fn the_transcript_knows_who_spoke() {
        // The microphone heard the call too (no headphones): that echo goes.
        let others = vec![line(10.0, SPEAKER_OTHERS, "Precisamos entregar o relatório até sexta.")];
        let mine = vec![
            line(11.0, SPEAKER_ME, "precisamos entregar o relatório até sexta"),
            line(14.0, SPEAKER_ME, "Deixa comigo, eu faço o relatório."),
        ];
        let mine = drop_echo(mine, &others);
        assert_eq!(mine.len(), 1);
        let mut all = mine;
        all.extend(others);
        all.push(line(15.5, SPEAKER_ME, "Mando amanhã."));
        assert_eq!(
            merge_lines(&all),
            "[00:10] Outros: Precisamos entregar o relatório até sexta.\n\n[00:14] Você: Deixa comigo, eu faço o relatório. Mando amanhã."
        );
        assert_eq!(merge_lines(&[line(65.0, "", "Oi.")]), "[01:05] Oi.");
    }

    #[test]
    fn whisper_gets_the_meeting_as_context() {
        let p = context_prompt("Sprint 12", "Bia, Kubernetes, Supabase", "e aí a gente sobe pro Supabase depois");
        assert_eq!(p, "Reunião em português do Brasil: Sprint 12. Nomes e termos: Bia, Kubernetes, Supabase. e aí a gente sobe pro Supabase depois");
        let long = "x".repeat(1000);
        let p = context_prompt("A", "", &long);
        assert!(p.chars().count() < 300, "{}", p.len());
        assert!(!context_prompt("A", "", "").contains("Nomes"));
    }

    #[test]
    fn the_fixing_pass_cannot_rewrite_the_meeting() {
        let orig = "[00:10] Outros: Vamos subir no cubernetes.\n\n[00:14] Você: Deixa comigo.";
        assert!(fix_ok(orig, "[00:10] Outros: Vamos subir no Kubernetes.\n\n[00:14] Você: Deixa comigo."));
        assert!(!fix_ok(orig, "[00:10] Outros: Vamos subir no Kubernetes."), "a paragraph went missing");
        assert!(!fix_ok(orig, "[00:10] Você: Vamos subir no Kubernetes.\n\n[00:14] Você: Deixa comigo."), "speaker changed");
        assert!(!fix_ok(orig, "[00:10] Outros: Ok.\n\n[00:14] Você: Ok."), "too short: rewritten");
        let text = (0..10).map(|i| format!("[00:{i:02}] Você: {}", "a".repeat(100))).collect::<Vec<_>>().join("\n\n");
        let parts = chunks(&text, 350);
        assert_eq!(parts.len(), 4);
        assert_eq!(parts.join("\n\n"), text);
    }

    #[test]
    fn only_my_tasks_when_asked() {
        let t = |tarefa: &str, quem: &str| TaskJson { tarefa: tarefa.into(), quem: quem.into(), trecho: "...".into(), ..Default::default() };
        let raw = || vec![t("Enviar o relatório", "Você"), t("Revisar o login", "Outros"), t("enviar o relatório!", "Você"), t(" ", "Você")];
        let all = tasks_from(raw(), false, true);
        assert_eq!(all.iter().map(|t| t.text.as_str()).collect::<Vec<_>>(), vec!["Enviar o relatório", "Revisar o login"], "duplicates and empty ones go");
        let mine = tasks_from(raw(), true, true);
        assert_eq!(mine.len(), 1);
        assert_eq!(mine[0].from, "Você");
        // An old meeting without speakers: nothing can be told apart, all stay.
        assert_eq!(tasks_from(raw(), true, false).len(), 2);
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
        let bytes = std::fs::read(track_path(id, 1, MIC)).unwrap();
        assert!(track_path(id, 1, PC).exists());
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
            tasks: vec![
                MeetingTask { text: "Revisar o login".into(), owner: "Bia".into(), due: "2026-12-04".into(), card_url: "https://trello.com/c/x".into(), ..Default::default() },
                MeetingTask { text: "Ideia solta".into(), skip: true, ..Default::default() },
            ],
            transcript: "[00:00] Oi.".into(),
            ..Default::default()
        };
        let md = markdown(&m);
        assert!(md.starts_with("# Planejamento"));
        assert!(md.contains("- Duração: 30 min"));
        assert!(md.contains("- [ ] Revisar o login — Bia (até 2026-12-04) [Trello](https://trello.com/c/x)"));
        assert!(md.contains("## Transcrição"));
        assert!(!md.contains("Ideia solta"), "left out in the review");
    }
}
