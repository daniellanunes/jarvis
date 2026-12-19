//! WhatsApp inside Jarvis. WhatsApp Web runs in a hidden window of the app
//! itself (WebView2, with a data folder of its own), driven through WebView2's
//! DevTools protocol — no external browser. The notch's WhatsApp tab shows the
//! QR code, the chats and the messages; the brain can send (after Permitir),
//! read a chat and list the unread ones, only when the user asks.
//!
//! Nothing here talks to a server of its own: it is the user's WhatsApp Web,
//! driven like a person would (search, click, type, Enter).

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};

pub const URL: &str = "https://web.whatsapp.com/";

/// The error when the QR code must be scanned first.
pub const NEED_LOGIN: &str =
    "O WhatsApp ainda não está conectado ao Jarvis. Abra a aba WhatsApp do notch e escaneie o QR code (no celular: Aparelhos conectados → Conectar um aparelho).";

static APP: OnceLock<AppHandle> = OnceLock::new();
const LABEL: &str = "whatsapp";

/// One request at a time: the view has a single search box and chat pane.
static BUSY: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

// ── The hidden view ──────────────────────────────────────────────────────────

/// The hidden WhatsApp Web view, driven over WebView2's DevTools protocol.
struct Tab {
    win: tauri::WebviewWindow,
}

impl Tab {
    /// The view, created (hidden) on first use.
    async fn get() -> Result<Self, String> {
        let app = APP.get().ok_or("O Jarvis ainda está iniciando.")?;
        if let Some(win) = app.get_webview_window(LABEL) {
            return Ok(Self { win });
        }
        let url = WebviewUrl::External(URL.parse().map_err(|e| format!("{e}"))?);
        let dir = crate::platform::local_dir().join("whatsapp-web");
        let _ = std::fs::create_dir_all(&dir);
        let win = WebviewWindowBuilder::new(app, LABEL, url)
            .title("WhatsApp — Jarvis")
            .visible(false)
            .skip_taskbar(true)
            .inner_size(1100.0, 820.0)
            // Its own WebView2 data: the WhatsApp session lives here, apart
            // from the notch's (one folder with different options fails).
            .data_directory(dir)
            .build()
            .map_err(|e| format!("Não consegui iniciar o WhatsApp no Jarvis: {e}"))?;
        // Calls need the microphone (and the camera): with the window hidden
        // there is nowhere to show WebView2's permission prompt, the request
        // hangs and the call dies. Granted here, for this page only.
        #[cfg(windows)]
        allow_call_media(&win);
        #[cfg(windows)]
        keep_page_visible(&win);
        // Shown for a call; closing it only hides it again (the session stays).
        let hide = win.clone();
        win.on_window_event(move |e| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = e {
                api.prevent_close();
                let _ = hide.hide();
                let _ = hide.set_skip_taskbar(true);
                #[cfg(windows)]
                keep_page_visible(&hide);
            }
        });
        crate::log::line("whatsapp: WhatsApp Web iniciado dentro do Jarvis");
        Ok(Self { win })
    }

    /// One DevTools protocol call on the view.
    async fn cdp(&mut self, method: &str, params: Value) -> Result<Value, String> {
        let (tx, rx) = tokio::sync::oneshot::channel::<Result<String, String>>();
        let (m, p) = (method.to_string(), params.to_string());
        self.win
            .with_webview(move |wv| {
                #[cfg(windows)]
                unsafe {
                    use webview2_com::CallDevToolsProtocolMethodCompletedHandler;
                    use wv2_core::HSTRING;
                    let handler = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |res, json| {
                        let _ = tx.send(res.map(|_| json).map_err(|e| e.message().to_string()));
                        Ok(())
                    }));
                    if let Ok(core) = wv.controller().CoreWebView2() {
                        let _ = core.CallDevToolsProtocolMethod(&HSTRING::from(m), &HSTRING::from(p), &handler);
                    }
                }
                #[cfg(not(windows))]
                {
                    let _ = (wv, m, p);
                    let _ = tx.send(Err("Só no Windows.".into()));
                }
            })
            .map_err(|e| e.to_string())?;
        let json = tokio::time::timeout(Duration::from_secs(20), rx)
            .await
            .map_err(|_| format!("{method}: o WhatsApp demorou demais"))?
            .map_err(|_| format!("{method}: o WhatsApp não respondeu"))??;
        serde_json::from_str(&json).map_err(|e| e.to_string())
    }

    async fn eval(&mut self, js: &str) -> Result<Value, String> {
        let r = self
            .cdp("Runtime.evaluate", json!({ "expression": js, "returnByValue": true, "awaitPromise": true, "userGesture": true }))
            .await?;
        if let Some(ex) = r.get("exceptionDetails") {
            let msg = ex["exception"]["description"].as_str().or(ex["text"].as_str()).unwrap_or("erro de script");
            return Err(format!("Erro no WhatsApp: {msg}"));
        }
        Ok(r["result"]["value"].clone())
    }

    /// Types into the focused field, as a paste would (emoji and accents included).
    async fn insert_text(&mut self, text: &str) -> Result<(), String> {
        self.cdp("Input.insertText", json!({ "text": text })).await.map(|_| ())
    }

    /// Ctrl+A and Backspace in the focused field, as real keys.
    async fn select_all_and_delete(&mut self) -> Result<(), String> {
        for (key, code, vk, modifiers, commands) in [("a", "KeyA", 65, 2, json!(["selectAll"])), ("Backspace", "Backspace", 8, 0, json!([]))] {
            self.cdp(
                "Input.dispatchKeyEvent",
                json!({ "type": "rawKeyDown", "key": key, "code": code, "windowsVirtualKeyCode": vk, "modifiers": modifiers, "commands": commands }),
            )
            .await?;
            self.cdp("Input.dispatchKeyEvent", json!({ "type": "keyUp", "key": key, "code": code, "windowsVirtualKeyCode": vk, "modifiers": modifiers })).await?;
        }
        Ok(())
    }

    async fn enter(&mut self) -> Result<(), String> {
        let down = json!({ "type": "keyDown", "key": "Enter", "code": "Enter", "windowsVirtualKeyCode": 13, "text": "\r" });
        self.cdp("Input.dispatchKeyEvent", down).await?;
        self.cdp("Input.dispatchKeyEvent", json!({ "type": "keyUp", "key": "Enter", "code": "Enter", "windowsVirtualKeyCode": 13 }))
            .await?;
        Ok(())
    }

    async fn click_at(&mut self, x: f64, y: f64) -> Result<(), String> {
        self.cdp("Input.dispatchMouseEvent", json!({ "type": "mouseMoved", "x": x, "y": y })).await?;
        for kind in ["mousePressed", "mouseReleased"] {
            self.cdp("Input.dispatchMouseEvent", json!({ "type": kind, "x": x, "y": y, "button": "left", "clickCount": 1 })).await?;
        }
        Ok(())
    }

    async fn click(&mut self, at: &Value) -> Result<(), String> {
        self.click_at(at["x"].as_f64().unwrap_or(0.0), at["y"].as_f64().unwrap_or(0.0)).await
    }

    async fn navigate(&mut self, url: &str) -> Result<(), String> {
        // "Leave this page?" would wait for an answer nobody sees.
        let _ = self.eval("window.addEventListener('beforeunload', e => e.stopImmediatePropagation(), true)").await;
        self.cdp("Page.navigate", json!({ "url": url })).await.map(|_| ())
    }
}

/// The page counts as on screen even with its window hidden: WhatsApp's call
/// module breaks ("something went wrong") on a page it believes is invisible.
#[cfg(windows)]
fn keep_page_visible(win: &tauri::WebviewWindow) {
    let _ = win.with_webview(|wv| unsafe {
        let _ = wv.controller().SetIsVisible(true);
    });
}

/// Microphone and camera for WhatsApp Web's calls, without a prompt.
#[cfg(windows)]
fn allow_call_media(win: &tauri::WebviewWindow) {
    let result = win.with_webview(|wv| unsafe {
        use webview2_com::Microsoft::Web::WebView2::Win32::{
            COREWEBVIEW2_PERMISSION_KIND, COREWEBVIEW2_PERMISSION_KIND_CAMERA, COREWEBVIEW2_PERMISSION_KIND_MICROPHONE,
            COREWEBVIEW2_PERMISSION_STATE_ALLOW,
        };
        use webview2_com::PermissionRequestedEventHandler;
        let Ok(core) = wv.controller().CoreWebView2() else { return };
        let handler = PermissionRequestedEventHandler::create(Box::new(|_, args| {
            let Some(args) = args else { return Ok(()) };
            let mut uri = wv2_core::PWSTR::null();
            args.Uri(&mut uri)?;
            let from_whatsapp = webview2_com::take_pwstr(uri).starts_with(URL);
            let mut kind = COREWEBVIEW2_PERMISSION_KIND::default();
            args.PermissionKind(&mut kind)?;
            if from_whatsapp && (kind == COREWEBVIEW2_PERMISSION_KIND_MICROPHONE || kind == COREWEBVIEW2_PERMISSION_KIND_CAMERA) {
                args.SetState(COREWEBVIEW2_PERMISSION_STATE_ALLOW)?;
                crate::log::line("whatsapp: microfone/câmera liberados para a chamada");
            }
            Ok(())
        }));
        let mut token = 0i64;
        if let Err(e) = core.add_PermissionRequested(&handler, &mut token) {
            crate::log::line(format!("whatsapp: não consegui liberar o microfone: {e}"));
        }
    });
    if let Err(e) = result {
        crate::log::line(format!("whatsapp: permissões: {e}"));
    }
}

/// Called once at startup. If WhatsApp was linked before, it loads in the
/// background a little later, so the first request is quick.
pub fn init(app: &AppHandle) {
    let _ = APP.set(app.clone());
    spawn_call_watch();
    spawn_message_watch();
    // A linked account loads with Jarvis (a few seconds after start, so the
    // notch comes up first): calls, messages and the tab are ready when asked.
    if linked_marker().exists() {
        tauri::async_runtime::spawn(async {
            // Soon after start (the notch is up by then): WhatsApp Web is the slow part.
            tokio::time::sleep(Duration::from_millis(800)).await;
            let started = Instant::now();
            if let Ok(mut tab) = Tab::get().await {
                let state = wait_state(&mut tab, Duration::from_secs(90)).await;
                let vis = tab.eval("document.visibilityState").await.ok().and_then(|v| v.as_str().map(str::to_string)).unwrap_or_default();
                crate::log::line(format!(
                    "whatsapp: {} em {:.1} s (página: {vis})",
                    if state == "ready" { "pronto" } else { "ainda não conectado (abra a aba WhatsApp)" },
                    started.elapsed().as_secs_f32()
                ));
                // The chat list read now: the tab shows it the moment it opens.
                if state == "ready" {
                    if let Ok(v) = tab.eval(CHATS_JS).await {
                        let chats: Vec<WaChat> = serde_json::from_value(v).unwrap_or_default();
                        remember_chats(&chats, true);
                    }
                }
            }
        });
    }
}

fn linked_marker() -> std::path::PathBuf {
    crate::platform::local_dir().join("whatsapp-web").join("linked")
}

// ── Page state ───────────────────────────────────────────────────────────────

const STATE_JS: &str = r#"(() => {
  if (document.querySelector('#pane-side')) return 'ready';
  if (document.querySelector('canvas[aria-label], div[data-ref], [data-testid="qrcode"]')) return 'qr';
  const t = (document.body?.innerText || '').toLowerCase();
  if (/escaneie|scan the qr|conectar com n[uú]mero|link with phone|aparelhos conectados|linked devices/.test(t)) return 'qr';
  return 'loading';
})()"#;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WaState {
    /// "ready" | "qr" | "loading"
    state: String,
    /// The QR code to scan (a data: URL), while not linked.
    qr: Option<String>,
}

/// Linked? And the QR code when not (for the notch tab).
pub async fn state() -> Result<WaState, String> {
    let mut tab = Tab::get().await?;
    let state = tab.eval(STATE_JS).await.ok().and_then(|v| v.as_str().map(str::to_string)).unwrap_or_else(|| "loading".into());
    let qr = if state == "qr" {
        tab.eval(r#"(() => { const c = document.querySelector('canvas'); try { return c ? c.toDataURL('image/png') : null; } catch { return null; } })()"#)
            .await
            .ok()
            .and_then(|v| v.as_str().map(str::to_string))
    } else {
        None
    };
    if state == "ready" && !linked_marker().exists() {
        let _ = std::fs::write(linked_marker(), b"1");
        crate::log::line("whatsapp: conectado");
    }
    Ok(WaState { state, qr })
}

/// Waits until the page is linked (or clearly needs the QR code).
async fn wait_state(tab: &mut Tab, max: Duration) -> String {
    let start = Instant::now();
    loop {
        let s = tab.eval(STATE_JS).await.ok().and_then(|v| v.as_str().map(str::to_string)).unwrap_or_default();
        if s == "ready" || (s == "qr" && start.elapsed() > Duration::from_secs(3)) || start.elapsed() > max {
            return if s.is_empty() { "loading".into() } else { s };
        }
        tokio::time::sleep(Duration::from_millis(400)).await;
    }
}

/// The view, linked and loaded — or NEED_LOGIN.
async fn ready_tab() -> Result<Tab, String> {
    let mut tab = Tab::get().await?;
    match wait_state(&mut tab, Duration::from_secs(40)).await.as_str() {
        "ready" => Ok(tab),
        "qr" => Err(NEED_LOGIN.into()),
        _ => Err("O WhatsApp ainda está carregando. Tente de novo em instantes.".into()),
    }
}

/// Polls `js` until it returns something truthy.
async fn wait_for(tab: &mut Tab, js: &str, max_ms: u64) -> Option<Value> {
    let start = Instant::now();
    while start.elapsed() < Duration::from_millis(max_ms) {
        if let Ok(v) = tab.eval(js).await {
            let truthy = match &v {
                Value::Null => false,
                Value::Bool(b) => *b,
                Value::String(s) => !s.is_empty(),
                _ => true,
            };
            if truthy {
                return Some(v);
            }
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    None
}

// ── Opening a chat ───────────────────────────────────────────────────────────

fn fold(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
            'é' | 'ê' | 'è' => 'e',
            'í' | 'ì' => 'i',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
            'ú' | 'ù' | 'ü' => 'u',
            'ç' => 'c',
            c => c,
        })
        .collect::<String>()
        .trim()
        .to_string()
}

/// "eu", "mim", "pra mim"…: the user's own chat ("Você" / message yourself).
pub fn is_self(to: &str) -> bool {
    let t = fold(to);
    let t = t.trim_start_matches("para ").trim_start_matches("pra ").trim();
    matches!(t, "eu" | "mim" | "me" | "eu mesmo" | "eu mesma" | "comigo" | "meu numero" | "meu whatsapp" | "voce" | "voce mesmo" | "self")
}

/// A phone number in `to` (10+ digits), opened directly.
pub fn phone_digits(to: &str) -> Option<String> {
    let only_phone_chars = to.chars().all(|c| c.is_ascii_digit() || " +-().".contains(c));
    let digits: String = to.chars().filter(|c| c.is_ascii_digit()).collect();
    (only_phone_chars && digits.len() >= 10).then_some(digits)
}

const TITLE_JS: &str = r#"(() => {
  const h = document.querySelector('#main header');
  if (!h || !document.querySelector('#main footer [contenteditable="true"]')) return '';
  // The name as shown, not a tooltip ("clique para mostrar os dados do contato")
  // nor the status line ("online", "digitando…").
  const skip = /clique|click|dados d|contact info|online|digitando|typing|visto por|last seen|gravando/i;
  for (const e of h.querySelectorAll('span[dir="auto"], span[title], div[dir="auto"]')) {
    const t = (e.innerText || '').trim();
    if (t && !skip.test(t)) return t;
  }
  return 'conversa';
})()"#;

/// Is this message the user's own? WhatsApp has used several markers over
/// time; any of them counts.
const MINE_JS: &str = r#"(e => {
  const id = e.closest('[data-id]')?.getAttribute('data-id') || '';
  if (id.startsWith('true_')) return true;
  if (id.startsWith('false_')) return false;
  if (e.closest('.message-out')) return true;
  if (e.closest('.message-in')) return false;
  const row = e.closest('[role="row"], .focusable-list-item') || e.parentElement;
  if (row?.querySelector('[data-icon^="msg-check"], [data-icon^="msg-dblcheck"], [data-icon="msg-time"], [data-icon^="tail-out"]')) return true;
  // Markup-free: the user's own bubbles sit on the right half of the chat.
  const main = document.querySelector('#main')?.getBoundingClientRect();
  const b = e.getBoundingClientRect();
  return !!main && b.width > 0 && (b.left + b.right) / 2 > (main.left + main.right) / 2;
})"#;

const SEARCH_BOX_JS: &str = r#"(() => {
  const side = document.querySelector('#side');
  const b = side && (side.querySelector('[contenteditable="true"]') || side.querySelector('input'));
  if (!b) return null;
  const r = b.getBoundingClientRect();
  return { x: r.left + r.width / 2, y: r.top + r.height / 2 };
})()"#;

const SIDE_BOX: &str = r#"#side [contenteditable="true"], #side input"#;
const MESSAGE_BOX: &str = r#"#main footer [contenteditable="true"]"#;

/// What a box holds (emoji, images there, included); null when it is missing.
fn box_text_js(selector: &str) -> String {
    format!(
        r#"(() => {{
  const b = document.querySelector({sel});
  if (!b) return null;
  const text = e => [...e.childNodes].map(n => n.nodeType === 3 ? n.data : n.nodeName === 'IMG' ? (n.alt || '') : n.nodeType === 1 ? text(n) : '').join('');
  return ('value' in b ? b.value : text(b)).replace(/[\u200b\ufeff]/g, '').trim();
}})()"#,
        sel = serde_json::to_string(selector).unwrap_or_default()
    )
}

async fn box_text(tab: &mut Tab, selector: &str) -> Option<String> {
    tab.eval(&box_text_js(selector)).await.ok().and_then(|v| v.as_str().map(str::to_string))
}

/// Puts the cursor in that box and nowhere else. The text goes to whatever has
/// the focus, so a click that missed would write a search in a conversation.
async fn focus_box(tab: &mut Tab, selector: &str) -> bool {
    let js = format!(
        "(() => {{ const b = document.querySelector({sel}); if (!b) return false; if (!b.contains(document.activeElement)) b.focus(); return b.contains(document.activeElement); }})()",
        sel = serde_json::to_string(selector).unwrap_or_default()
    );
    matches!(tab.eval(&js).await, Ok(Value::Bool(true)))
}

/// Empties a box and makes sure it is empty (WhatsApp's editor keeps its own
/// copy of the text and may ignore or undo a script's delete).
async fn empty_box(tab: &mut Tab, selector: &str) -> bool {
    for _ in 0..4 {
        match box_text(tab, selector).await {
            None => return false,
            Some(t) if t.is_empty() => return true,
            _ => {}
        }
        if !focus_box(tab, selector).await || tab.select_all_and_delete().await.is_err() {
            return false;
        }
        tokio::time::sleep(Duration::from_millis(150)).await;
    }
    box_text(tab, selector).await.is_some_and(|t| t.is_empty())
}

/// The same text, spacing and punctuation aside? Emoji may read differently in
/// the page, so letters and digits decide whenever there are any.
fn same_text(a: &str, b: &str) -> bool {
    let letters = |s: &str| s.chars().filter(|c| c.is_alphanumeric()).collect::<String>();
    let (x, y) = (letters(a), letters(b));
    if x.is_empty() && y.is_empty() {
        return a.trim().is_empty() == b.trim().is_empty();
    }
    x == y
}

/// Writes `text` in a box: only that text, in that box. False = it did not work
/// out, and the box was left empty.
async fn write_in(tab: &mut Tab, selector: &str, text: &str) -> bool {
    for _ in 0..2 {
        if !empty_box(tab, selector).await || !focus_box(tab, selector).await || tab.insert_text(text).await.is_err() {
            return false;
        }
        for _ in 0..6 {
            tokio::time::sleep(Duration::from_millis(100)).await;
            if box_text(tab, selector).await.is_some_and(|t| same_text(&t, text)) {
                return true;
            }
        }
    }
    empty_box(tab, selector).await;
    false
}

/// Leaves the chat list as it was (no search text left behind).
async fn clear_search(tab: &mut Tab) {
    let _ = tab
        .eval(
            r#"(() => {
  const side = document.querySelector('#side');
  const b = side && (side.querySelector('[contenteditable="true"]') || side.querySelector('input'));
  if (!b || !(b.innerText || b.value || '').trim()) return false;
  b.focus();
  if (b.isContentEditable) { document.execCommand('selectAll', false); document.execCommand('delete', false); }
  else { Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(b, ''); b.dispatchEvent(new Event('input', { bubbles: true })); }
  return true;
})()"#,
        )
        .await;
}

/// Is the open chat the one called `title`? Reads the header itself, emoji
/// (images there) included; only letters and digits count when there are any.
fn header_is_js(title: &str) -> String {
    format!(
        r#"(() => {{
  const text = e => [...e.childNodes].map(n => n.nodeType === 3 ? n.data : n.nodeName === 'IMG' ? (n.alt || '') : n.nodeType === 1 ? text(n) : '').join('');
  const fold = s => {{ const x = (s || '').normalize('NFD').replace(/[\u0300-\u036f]/g, '').toLowerCase().trim(); return x.replace(/[^\p{{L}}\p{{N}}]+/gu, '') || x; }};
  const want = fold({want});
  const h = document.querySelector('#main header');
  if (!h || !want) return false;
  return [...h.querySelectorAll('span, h1, h2, div[dir]')].some(e => fold(text(e)) === want);
}})()"#,
        want = serde_json::to_string(title.trim()).unwrap_or_default()
    )
}

async fn header_is(tab: &mut Tab, title: &str) -> bool {
    matches!(tab.eval(&header_is_js(title)).await, Ok(Value::Bool(true)))
}

/// Which of the rows on screen is `want`: the exact name, or the only one that
/// has every word said ("Marina" → "Marina Lopes"). Never a guess: several,
/// or only something alike, is an error the user hears.
fn choose_title(want: &str, titles: &[String]) -> Result<usize, String> {
    if let Some(i) = titles.iter().position(|t| fold(t) == fold(want)) {
        return Ok(i);
    }
    let said = title_words(want);
    let hits: Vec<usize> = titles
        .iter()
        .enumerate()
        .filter(|(_, t)| {
            let words = title_words(t);
            !said.is_empty() && said.iter().all(|w| words.iter().any(|x| x.starts_with(w.as_str())))
        })
        .map(|(i, _)| i)
        .collect();
    match hits.as_slice() {
        [one] => Ok(*one),
        [] => Err(format!("Não achei \"{want}\" nas conversas nem nos contatos do WhatsApp.")),
        many => Err(format!(
            "Há mais de uma conversa com o nome \"{want}\": {}. Diga o nome completo.",
            many.iter().take(5).map(|&i| titles[i].as_str()).collect::<Vec<_>>().join(", ")
        )),
    }
}

/// The rows of the chat list (or of the search), with where to click.
const ROWS_JS: &str = r#"(() => {
  const items = [];
  const pane = document.querySelector('#pane-side');
  const top = pane ? pane.getBoundingClientRect().top : 0;
  for (const r of document.querySelectorAll('#pane-side [role="listitem"], #pane-side [role="row"]')) {
    const t = r.querySelector('span[title]');
    const b = r.getBoundingClientRect();
    if (!t || b.height < 20 || b.top < top - 2 || b.bottom > innerHeight + 2) continue;
    const title = t.getAttribute('title');
    if (items.some(i => i.title === title)) continue;
    items.push({ title, x: Math.round(b.left + b.width / 2), y: Math.round(b.top + b.height / 2) });
  }
  return items;
})()"#;

/// Where to click to open a chat: the first row that passes `is` (a JS function
/// of its title and element; `fold` drops accents and case). Scrolls the list to find it.
fn row_js(is: &str) -> String {
    format!(
        r#"(async () => {{
  const fold = s => (s || '').normalize('NFD').replace(/[\u0300-\u036f]/g, '').toLowerCase().trim();
  const is = {is};
  const sleep = ms => new Promise(r => setTimeout(r, ms));
  const pane = document.querySelector('#pane-side');
  if (!pane) return null;
  const find = () => {{
    const top = pane.getBoundingClientRect().top;
    for (const r of pane.querySelectorAll('[role="listitem"], [role="row"]')) {{
      const t = r.querySelector('span[title]');
      const b = r.getBoundingClientRect();
      if (t && is(t.getAttribute('title') || '', r) && b.height > 20 && b.top >= top - 2 && b.bottom <= innerHeight + 2) return {{ x: Math.round(b.left + b.width / 2), y: Math.round(b.top + b.height / 2) }};
    }}
    return null;
  }};
  for (let i = 0; i < 9; i++) {{
    const at = find();
    if (at) {{
      // Only once it stopped moving.
      await sleep(i ? 120 : 40);
      const now = find();
      if (now && now.x === at.x && now.y === at.y) return now;
      continue;
    }}
    if (i === 0 && pane.scrollTop > 0) pane.scrollTop = 0;
    else {{
      const was = pane.scrollTop;
      pane.scrollTop += pane.clientHeight * 0.8;
      if (pane.scrollTop === was) break;
    }}
    await sleep(160);
  }}
  return null;
}})()"#
    )
}

/// The user's own chat: WhatsApp writes "(você)" after their name, in an element
/// of its own.
const SELF_ROW: &str = r"(t, r) => [t, ...r.innerText.split('\n').slice(0, 2)].some(x => /\((voc[eê]|you)\)\s*$/i.test(x))";
const SELF_OPEN_JS: &str = r#"[...document.querySelectorAll('#main header span, #main header h1, #main header h2, #main header div[dir]')].some(e => /\((voc[eê]|you)\)\s*$/i.test(e.textContent || ''))"#;

/// Opens it from the list or the search (by address the whole page reloads).
async fn open_self(tab: &mut Tab) -> bool {
    if matches!(tab.eval(SELF_OPEN_JS).await, Ok(Value::Bool(true))) {
        return true;
    }
    let row = row_js(SELF_ROW);
    for search in [None, Some("você")] {
        if let Some(text) = search {
            let Some(at) = wait_for(tab, SEARCH_BOX_JS, 3_000).await else { return false };
            if tab.click(&at).await.is_err() || !write_in(tab, SIDE_BOX, text).await {
                return false;
            }
            tokio::time::sleep(Duration::from_millis(1200)).await;
        }
        let at = point(tab, &row).await;
        let opened = match at {
            Some(at) => tab.click(&at).await.is_ok() && wait_for(tab, SELF_OPEN_JS, 4_000).await.is_some(),
            None => false,
        };
        if search.is_some() {
            clear_search(tab).await;
        }
        if opened {
            return true;
        }
    }
    false
}

/// Opens the chat with `to` (a contact or group name, a number, or the user).
/// Returns the chat's title as WhatsApp shows it.
async fn open_chat(tab: &mut Tab, to: &str) -> Result<String, String> {
    let to = resolve_contact(to);
    let to = to.as_str();
    // Already open?
    if !is_self(to) && header_is(tab, to).await {
        return Ok(to.trim().to_string());
    }
    // In the chat list (the usual case from the notch): a click. The rows out
    // of view are not in the page, so the list is scrolled a little to find it.
    clear_search(tab).await;
    let direct = row_js(&format!("t => fold(t) === fold({})", serde_json::to_string(to.trim()).unwrap_or_default()));
    // A number said or typed is not how the list writes it ("+55 …").
    let listed = !is_self(to) && (phone_digits(to).is_none() || to.trim().starts_with('+'));
    if let Some(at) = if listed { point(tab, &direct).await } else { None } {
        tab.click(&at).await?;
        if wait_for(tab, &header_is_js(to), 4_000).await.is_some() {
            return Ok(to.trim().to_string());
        }
    }

    if is_self(to) && open_self(tab).await {
        return Ok("você mesmo".into());
    }
    let number = if is_self(to) {
        // The linked account's own number, as WhatsApp Web stores it.
        let wid = tab
            .eval(r#"(() => { const v = localStorage.getItem('last-wid-md') || localStorage.getItem('last-wid') || ''; return v.replace(/[^0-9:@]/g, '').split(/[:@]/)[0]; })()"#)
            .await
            .ok()
            .and_then(|v| v.as_str().map(str::to_string))
            .unwrap_or_default();
        Some(wid).filter(|d| d.len() >= 10)
    } else {
        phone_digits(to)
    };

    if let Some(d) = number {
        tab.navigate(&format!("{URL}send?phone={d}")).await?;
        tokio::time::sleep(Duration::from_millis(1500)).await;
        let title = wait_for(tab, TITLE_JS, 25_000).await.ok_or("Não consegui abrir essa conversa no WhatsApp (o número tem WhatsApp?).")?;
        return Ok(if is_self(to) { "você mesmo".into() } else { title.as_str().unwrap_or(to).to_string() });
    }

    // By name: the search box of the chat list. The results arrive late and
    // slide into place, so a row is clicked only once it has stopped moving,
    // and the chat counts as open only when its own header says so.
    let mut problem = String::new();
    for _ in 0..2 {
        let at = wait_for(tab, SEARCH_BOX_JS, 5_000).await.ok_or("Não achei a busca de conversas do WhatsApp.")?;
        tab.click(&at).await?;
        if !write_in(tab, SIDE_BOX, to.trim()).await {
            return Err("Não consegui usar a busca do WhatsApp agora. Tente de novo.".into());
        }
        tokio::time::sleep(Duration::from_millis(700)).await;
        let mut last = Value::Null;
        let mut row = None;
        for _ in 0..16 {
            let rows = tab.eval(ROWS_JS).await?;
            let list = rows.as_array().cloned().unwrap_or_default();
            let titles: Vec<String> = list.iter().map(|r| r["title"].as_str().unwrap_or("").to_string()).collect();
            let now = match choose_title(to, &titles) {
                Ok(i) => list[i].clone(),
                Err(e) => {
                    problem = e;
                    Value::Null
                }
            };
            if !now.is_null() && now == last {
                row = Some(now);
                break;
            }
            last = now;
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
        let Some(row) = row else {
            clear_search(tab).await;
            continue;
        };
        let title = row["title"].as_str().unwrap_or(to).to_string();
        tab.click(&row).await?;
        let opened = wait_for(tab, &header_is_js(&title), 6_000).await.is_some();
        clear_search(tab).await;
        if opened {
            return Ok(title);
        }
        crate::log::line("whatsapp: a conversa aberta não é a pedida; tentando de novo");
        problem = format!("Não consegui abrir a conversa de {title} com certeza, então não fiz nada.");
    }
    clear_search(tab).await;
    Err(if problem.is_empty() { format!("Não achei \"{to}\" no WhatsApp.") } else { problem })
}

// ── What the notch and the brain use ─────────────────────────────────────────

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct WaChat {
    title: String,
    last: String,
    time: String,
    unread: u32,
    /// The contact's or group's photo (an https URL), when it has one.
    avatar: String,
}

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct WaMessage {
    /// WhatsApp's own id of the message: the same on every reading.
    id: String,
    /// "text" | "audio" | "image" | "video" | "document" | "sticker" | "call" | "system"
    kind: String,
    when: String,
    from: String,
    text: String,
    mine: bool,
    /// Voice notes: "0:12".
    duration: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WaThread {
    title: String,
    messages: Vec<WaMessage>,
    /// The chat's photo, from its header.
    avatar: String,
    /// Nothing older is left to load.
    start: bool,
    /// … because the rest is only on the phone.
    phone: bool,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct WaChatPage {
    chats: Vec<WaChat>,
    /// More chats exist below the ones returned.
    more: bool,
}

/// WhatsApp only renders the chats in view: the list is scrolled page by page
/// and collected until `__LIMIT__` chats (or the end), then put back on top.
const CHATS_SCROLL_JS: &str = r#"(async () => {
  const LIMIT = __LIMIT__;
  const pane = document.querySelector('#pane-side');
  const sleep = ms => new Promise(r => setTimeout(r, ms));
  const seen = new Map();
  const grab = () => {
    for (const c of (__ROWS__)) if (!seen.has(c.title)) seen.set(c.title, c);
  };
  if (!pane) return { chats: (__ROWS__).slice(0, LIMIT), more: false };
  pane.scrollTop = 0;
  await sleep(120);
  grab();
  let stall = 0, atEnd = false;
  while (seen.size < LIMIT + 1 && stall < 4) {
    const before = seen.size;
    pane.scrollTop += Math.max(200, pane.clientHeight * 0.85);
    await sleep(260);
    grab();
    atEnd = pane.scrollTop + pane.clientHeight >= pane.scrollHeight - 4;
    stall = seen.size === before ? stall + 1 : 0;
    if (atEnd && seen.size === before) break;
  }
  pane.scrollTop = 0;
  const all = [...seen.values()];
  return { chats: all.slice(0, LIMIT), more: all.length > LIMIT || !atEnd };
})()"#;

const CHATS_JS: &str = r#"(() => {
  const out = [];
  for (const r of document.querySelectorAll('#pane-side [role="listitem"], #pane-side [role="row"]')) {
    const titles = [...r.querySelectorAll('span[title]')].map(s => s.getAttribute('title'));
    const title = titles[0];
    if (!title || out.some(o => o.title === title)) continue;
    const lines = (r.innerText || '').split('\n').map(s => s.trim()).filter(Boolean);
    const time = lines.find(l => /^(\d{1,2}:\d{2}|ontem|anteontem|yesterday|\d{1,2}\/\d{1,2}\/\d{2,4}|segunda|terça|quarta|quinta|sexta|sábado|domingo)/i.test(l)) || '';
    const badge = [...r.querySelectorAll('span[aria-label]')].find(s => /n[aã]o lida|unread/i.test(s.getAttribute('aria-label')));
    const unread = badge ? parseInt((badge.innerText || badge.getAttribute('aria-label')).replace(/\D/g, '') || '1', 10) : 0;
    const last = titles.length > 1 ? titles[titles.length - 1] : (lines.filter(l => l !== title && l !== time && !/^\d+$/.test(l)).pop() || '');
    const rect = r.getBoundingClientRect();
    const img = [...r.querySelectorAll('img')].find(im => /^https:/.test(im.src) && im.getBoundingClientRect().width >= 24);
    out.push({ title, last, time, unread, avatar: img ? img.src : '', top: rect.top });
  }
  return out.sort((a, b) => a.top - b.top).map(({ top, ...c }) => c);
})()"#;

/// Reads the open chat. WhatsApp keeps at most ~100 rows in the page and fills
/// only those near the screen (the others are empty boxes with an id), so the
/// rows not read yet (`__KNOWN__` = the ids already read) are brought into view
/// one screen at a time. `__OLDER__`: also scroll up for about 30 older ones;
/// otherwise the newest are read, from the bottom.
/// Returns { order: ids on the page, msgs, start }.
const THREAD_JS: &str = r#"(async () => {
  const KNOWN = new Set(__KNOWN__), OLDER = __OLDER__;
  const isMine = __MINE__;
  const t0 = performance.now(), late = ms => performance.now() - t0 > ms;
  const sleep = ms => new Promise(r => setTimeout(r, ms));
  const main = document.querySelector('#main');
  if (!main) return null;
  const rows = () => [...main.querySelectorAll('[role="row"]')].filter(r => idOf(r));
  const idOf = r => (r.closest('[data-id]') || r.querySelector('[data-id]'))?.getAttribute('data-id') || '';
  const full = r => !!((r.innerText || '').trim() || r.querySelector('img, svg'));
  // The text as shown, emoji (images there) and line breaks included.
  const textOf = e => [...e.childNodes].map(n => n.nodeType === 3 ? n.data
    : n.nodeType !== 1 ? ''
    : n.nodeName === 'IMG' ? (n.alt || '')
    : n.nodeName === 'BR' ? '\n'
    : /read-more/.test(n.getAttribute('data-testid') || '') ? ''
    : textOf(n)).join('');
  const parse = r => {
    const has = re => [...r.querySelectorAll('[data-testid]')].some(e => re.test(e.getAttribute('data-testid')));
    const label = re => [...r.querySelectorAll('[aria-label]')].some(e => re.test(e.getAttribute('aria-label')));
    const glyph = re => [...r.querySelectorAll('svg title')].some(e => re.test(e.textContent)) || [...r.querySelectorAll('[data-icon]')].some(e => re.test(e.getAttribute('data-icon')));
    const pre = r.querySelector('[data-pre-plain-text]');
    const meta = pre ? (pre.getAttribute('data-pre-plain-text') || '').match(/^\[(.*?)\]\s*(.*?):\s*$/) : null;
    const bubble = r.querySelector('[data-testid="msg-container"]');
    const lines = (r.innerText || '').split('\n').map(x => x.trim()).filter(Boolean);
    const times = lines.filter(x => /^\d{1,2}:\d{2}$/.test(x));
    const bigImg = [...r.querySelectorAll('img')].some(im => { const b = im.getBoundingClientRect(); return b.width > 70 && b.height > 70; });
    let kind = 'text';
    if (has(/^call-log|_call$/)) kind = 'call';
    else if (!bubble && (has(/notification|system/) || !pre)) kind = 'system';
    else if (has(/^ptt|audio/) || label(/mensagem de voz|voice message|reproduzir áudio|play audio/i)) kind = 'audio';
    else if (has(/^sticker-container/)) kind = 'sticker';
    else if (has(/video|gif/) || glyph(/media-play|videocam|video|gif/i)) kind = 'video';
    else if (has(/^image-thumb|^media-url/) || label(/^abrir (imagem|foto)|^open (picture|image|photo)/i)) kind = 'image';
    else if (has(/document/) || glyph(/document|doc-/i) || label(/documento|document/i)) kind = 'document';
    else if (!pre && bigImg) kind = 'image';
    let text = '';
    const quoted = e => !!e.closest('[data-testid*="quoted"]');
    if (kind === 'system') text = lines.join(' ');
    else if (kind === 'call') text = lines.filter(x => !times.includes(x)).join(' · ');
    else {
      const parts = [...(pre || r).querySelectorAll('[data-testid="selectable-text"], .selectable-text')].filter(e => !quoted(e) && !e.parentElement.closest('[data-testid="selectable-text"], .selectable-text'));
      text = parts.map(textOf).filter(Boolean).join('\n').trim();
      if (!text && kind === 'text') {
        const author = r.querySelector('[data-testid="author"]')?.innerText.trim();
        text = lines.filter(x => !times.includes(x) && x !== author).join('\n');
      }
    }
    const mine = kind !== 'system' && isMine(bubble || pre || r);
    const author = (r.querySelector('[data-testid="author"]') && textOf(r.querySelector('[data-testid="author"]')).trim()) || '';
    return { id: idOf(r), kind, when: meta ? meta[1] : (times[times.length - 1] || ''), from: mine ? 'Você' : kind === 'system' ? '' : (meta ? meta[2] : author), text, mine, duration: kind === 'audio' ? (times.length > 1 ? times[0] : '') : '' };
  };
  const msgs = new Map();
  let order = [];
  const merge = now => {
    const at = now.length ? order.indexOf(now[0]) : -1, end = now.length ? order.indexOf(now[now.length - 1]) : -1;
    if (!order.length || (at < 0 && end < 0 && !now.some(i => order.includes(i)))) { order = OLDER ? [...now, ...order] : now; return; }
    const set = new Set(now);
    const first = order.findIndex(i => set.has(i)), last = order.length - 1 - [...order].reverse().findIndex(i => set.has(i));
    order = [...order.slice(0, first), ...now, ...order.slice(last + 1)];
  };
  const collect = () => {
    const rs = rows();
    for (const r of rs) if (full(r)) {
      const more = r.querySelector('[data-testid*="read-more"]');
      if (more && !more.dataset.jv) { more.dataset.jv = '1'; more.click(); }
      try { msgs.set(idOf(r), parse(r)); } catch {}
    }
    merge(rs.map(idOf));
  };
  // Rows come in a burst right after the chat opens.
  for (let n = -1, calm = 0; calm < 3 && !late(3000); await sleep(120)) { const k = rows().length; calm = k && k === n ? calm + 1 : 0; n = k; }
  const all = rows();
  if (!all.length) return { order: [], msgs: [], start: OLDER };
  const scroller = () => { let b = rows()[0]; while (b && !(b.scrollHeight > b.clientHeight + 10 && /(auto|scroll)/.test(getComputedStyle(b).overflowY))) b = b.parentElement; return b; };
  let box = scroller();
  if (!box && OLDER) { await sleep(600); box = scroller(); }
  const tried = new Set();
  const fill = async limit => {
    while (!late(limit)) {
      const r = rows().reverse().find(x => !full(x) && !KNOWN.has(idOf(x)) && !msgs.has(idOf(x)) && !tried.has(idOf(x)));
      if (!r) break;
      tried.add(idOf(r));
      r.scrollIntoView({ block: 'center' });
      for (let i = 0; i < 12 && r.isConnected && !full(r); i++) await sleep(40);
      collect();
    }
  };
  const lastId = () => { const r = rows(); return r.length ? idOf(r[r.length - 1]) : ''; };
  const bottom = async () => {
    if (!box) return;
    const at = () => box.scrollHeight - box.clientHeight - box.scrollTop < 5;
    if (at() && !main.dataset.jvUp) return;
    let same = 0;
    for (let i = 0; i < 40 && same < 3 && !late(9000); i++) {
      const before = lastId();
      box.scrollTop = box.scrollHeight;
      await sleep(150);
      same = lastId() === before && at() ? same + 1 : 0;
    }
    delete main.dataset.jvUp;
  };
  let start = false, phone = false;
  if (!OLDER) {
    await bottom();
    collect();
    await fill(6000);
    await bottom();
    if (box) box.scrollTop = box.scrollHeight;
    collect();
  } else {
    const fresh = () => order.filter(i => !KNOWN.has(i)).length;
    collect();
    await fill(10000);
    let stuck = 0;
    while (box && fresh() < 30 && !late(10000)) {
      main.dataset.jvUp = '1';
      const first = idOf(rows()[0]);
      box.scrollTop = 0;
      for (let i = 0; i < 12 && idOf(rows()[0]) === first; i++) await sleep(80);
      if (idOf(rows()[0]) === first) {
        if (++stuck < 2) continue;
        // What is left may be only on the phone. WhatsApp offers to fetch it,
        // but that needs the phone at hand and holds the page: not from here.
        start = true;
        phone = [...main.querySelectorAll('button, [role="button"]')].some(b => /mais antigas|older messages/i.test(b.innerText || ''));
        break;
      }
      stuck = 0;
      collect();
      await fill(10000);
    }
    if (!box) start = true;
  }
  await sleep(60);
  collect();
  return { order, msgs: [...msgs.values()], start, phone };
})()"#;

/// The messages of a chat read so far, oldest first. In memory only.
#[derive(Default, Clone)]
struct Kept {
    messages: Vec<WaMessage>,
    start: bool,
    phone: bool,
    used: Option<Instant>,
}

static KEPT: std::sync::Mutex<std::collections::BTreeMap<String, Kept>> = std::sync::Mutex::new(std::collections::BTreeMap::new());
/// Chats remembered, and messages of each.
const KEPT_CHATS: usize = 30;
const KEPT_MESSAGES: usize = 2000;

/// Joins what is on the page now (`order`, with the `fresh` ones read) to what
/// was known. The page is a window of the chat: what is before and after stays,
/// and what is gone from inside it was deleted.
fn merge_messages(known: &[WaMessage], order: &[String], fresh: Vec<WaMessage>) -> Vec<WaMessage> {
    if order.is_empty() {
        return known.to_vec();
    }
    let on_page: std::collections::HashSet<&str> = order.iter().map(String::as_str).collect();
    let mut by_id: std::collections::HashMap<String, WaMessage> = known.iter().filter(|m| on_page.contains(m.id.as_str())).map(|m| (m.id.clone(), m.clone())).collect();
    by_id.extend(fresh.into_iter().map(|m| (m.id.clone(), m)));
    let first = known.iter().position(|m| on_page.contains(m.id.as_str()));
    let last = known.iter().rposition(|m| on_page.contains(m.id.as_str()));
    let window = order.iter().filter_map(|id| by_id.get(id).cloned());
    let mut out: Vec<WaMessage> = match (first, last) {
        (Some(a), Some(b)) => known[..a].iter().cloned().chain(window).chain(known[b + 1..].iter().cloned()).collect(),
        // Nothing in common: a gap nobody read. Only what is on the page is sure.
        _ => window.collect(),
    };
    let extra = out.len().saturating_sub(KEPT_MESSAGES);
    out.drain(..extra);
    out
}

/// The chat list, top first (what WhatsApp has loaded, ~20 chats).
pub async fn chats() -> Result<Vec<WaChat>, String> {
    let _busy = BUSY.lock().await;
    let mut tab = ready_tab().await?;
    clear_search(&mut tab).await;
    let v = tab.eval(CHATS_JS).await?;
    Ok(serde_json::from_value(v).unwrap_or_default())
}

/// The last chat list read (filter "Tudo"): shown at once when the tab opens,
/// then refreshed. In memory only.
static LAST_CHATS: std::sync::Mutex<Option<WaChatPage>> = std::sync::Mutex::new(None);

/// Keeps the list for the next time the tab opens. `top` = only the chats on
/// screen were read: the older ones already known stay below.
fn remember_chats(chats: &[WaChat], top: bool) {
    if chats.is_empty() {
        return;
    }
    let mut last = LAST_CHATS.lock().unwrap_or_else(|e| e.into_inner());
    let mut list = chats.to_vec();
    if top {
        if let Some(prev) = last.as_ref() {
            list.extend(prev.chats.iter().filter(|c| !chats.iter().any(|n| n.title == c.title)).cloned());
        }
    }
    *last = Some(WaChatPage { chats: list, more: true });
}

/// Selects one of WhatsApp's own list filters: "all" | "unread" | "favorites" | "groups".
async fn set_filter(tab: &mut Tab, filter: &str) {
    let re = match filter {
        "unread" => "^(n[aã]o lidas|unread)$",
        "favorites" => "^(favoritas|favorites)$",
        "groups" => "^(grupos|groups)$",
        _ => "^(tudo|todas|all)$",
    };
    let js = format!(
        r#"(() => {{
  const chips = [...document.querySelectorAll('#side button, #side [role="tab"]')].filter(b => b.getBoundingClientRect().width > 0);
  const c = chips.find(b => new RegExp({re:?}, 'i').test((b.innerText || '').trim().split('\n')[0].trim()));
  if (!c) return null;
  if (c.getAttribute('aria-pressed') === 'true' || c.getAttribute('aria-selected') === 'true') return {{ already: true }};
  const r = c.getBoundingClientRect();
  return {{ x: r.left + r.width / 2, y: r.top + r.height / 2 }};
}})()"#
    );
    if let Some(at) = point(tab, &js).await {
        let _ = tab.click(&at).await;
        tokio::time::sleep(Duration::from_millis(600)).await;
    }
}

/// Chats and contacts matching `query` (WhatsApp's own search).
pub async fn search_chats(query: &str) -> Result<Vec<WaChat>, String> {
    let _busy = BUSY.lock().await;
    let mut tab = ready_tab().await?;
    let at = wait_for(&mut tab, SEARCH_BOX_JS, 5_000).await.ok_or("Não achei a busca de conversas do WhatsApp.")?;
    tab.click(&at).await?;
    if !write_in(&mut tab, SIDE_BOX, query.trim()).await {
        return Err("Não consegui usar a busca do WhatsApp agora. Tente de novo.".into());
    }
    tokio::time::sleep(Duration::from_millis(1300)).await;
    let v = tab.eval(CHATS_JS).await?;
    clear_search(&mut tab).await;
    Ok(serde_json::from_value(v).unwrap_or_default())
}

/// The first `limit` chats (of a filter), scrolling WhatsApp's list to reach them.
pub async fn chat_page_filtered(limit: usize, filter: &str) -> Result<WaChatPage, String> {
    let _busy = BUSY.lock().await;
    let mut tab = ready_tab().await?;
    clear_search(&mut tab).await;
    set_filter(&mut tab, filter).await;
    // A quick look (the periodic refresh): only the chats on screen, no scrolling.
    if limit <= 20 {
        let v = tab.eval(CHATS_JS).await?;
        let chats: Vec<WaChat> = serde_json::from_value(v).unwrap_or_default();
        if filter == "all" || filter.is_empty() {
            remember_chats(&chats, true);
        }
        return Ok(WaChatPage { more: true, chats });
    }
    let rows = CHATS_JS.trim_end_matches("()").trim_end();
    let js = CHATS_SCROLL_JS.replace("__LIMIT__", &limit.clamp(10, 1000).to_string()).replace("__ROWS__", &format!("{rows}()"));
    let v = tab.eval(&js).await?;
    let chats: Vec<WaChat> = serde_json::from_value(v["chats"].clone()).unwrap_or_default();
    crate::log::line(format!("whatsapp: {} conversas carregadas", chats.len()));
    if filter == "all" || filter.is_empty() {
        remember_chats(&chats, false);
    }
    Ok(WaChatPage { chats, more: v["more"].as_bool().unwrap_or(false) })
}

/// A point to click on, from a script returning {x, y} (or null).
async fn point(tab: &mut Tab, js: &str) -> Option<Value> {
    tab.eval(js).await.ok().filter(|v| v.get("x").is_some())
}

/// `inner` run on the row (`r`) of a message.
fn in_msg(id: &str, inner: &str) -> String {
    format!(
        r#"(() => {{
  const e = document.querySelector('#main [data-id="{id}"]');
  if (!e) return null;
  const r = e.closest('[role="row"]') || e;
  {inner}
}})()"#,
        id = clean_id(id)
    )
}

fn clean_id(id: &str) -> String {
    id.replace(['"', '\'', '\\'], "")
}

/// Brings a message of the open chat into view, filled in (scrolling up when
/// it already left the page).
async fn reveal(tab: &mut Tab, id: &str) -> bool {
    let js = format!(
        r#"(async () => {{
  const sleep = ms => new Promise(r => setTimeout(r, ms));
  const main = document.querySelector('#main');
  const find = () => main?.querySelector('[data-id="{id}"]');
  let e = find();
  if (!e && main) {{
    let box = main.querySelector('[role="row"]');
    while (box && !(box.scrollHeight > box.clientHeight + 10 && /(auto|scroll)/.test(getComputedStyle(box).overflowY))) box = box.parentElement;
    for (let i = 0; box && !e && i < 14; i++) {{ main.dataset.jvUp = '1'; box.scrollTop = 0; await sleep(450); e = find(); }}
  }}
  if (!e) return false;
  const r = e.closest('[role="row"]') || e;
  r.scrollIntoView({{ block: 'center' }});
  for (let i = 0; i < 30 && !((r.innerText || '').trim() || r.querySelector('img, svg')); i++) await sleep(50);
  await sleep(80);
  return true;
}})()"#,
        id = clean_id(id)
    );
    matches!(tab.eval(&js).await, Ok(Value::Bool(true)))
}

/// In a message row: is its voice note playing?
const PLAYING_JS: &str = r#"return (r.querySelector('[data-icon*="audio-pause"], button[aria-label*="ausar" i], button[aria-label^="pause" i]') || [...r.querySelectorAll('svg title')].some(t => /pause/i.test(t.textContent))) ? 'playing' : 'paused';"#;

const CENTER: &str = "const b = el.getBoundingClientRect(); return { x: b.left + b.width / 2, y: b.top + b.height / 2 };";

/// Plays (or pauses) a voice note in the open chat: WhatsApp plays it on the
/// PC's speakers. Returns "playing" or "paused".
pub async fn play_audio(chat: &str, id: &str) -> Result<String, String> {
    let _busy = BUSY.lock().await;
    let mut tab = ready_tab().await?;
    open_chat(&mut tab, chat).await?;
    if !reveal(&mut tab, id).await {
        return Err("Não achei esse áudio na conversa.".into());
    }
    let js = in_msg(
        id,
        &format!(
            r#"const el = r.querySelector('[data-icon*="audio-play"], [data-icon*="audio-pause"]')?.closest('button,[role="button"]')
    || r.querySelector('button[aria-label*="eproduzir" i], button[aria-label*="lay" i], button[aria-label*="ausar" i], button[aria-label*="ause" i]');
  if (!el) return null;
  el.scrollIntoView({{ block: 'center' }});
  {CENTER}"#
        ),
    );
    let at = point(&mut tab, &js).await.ok_or("Não achei o áudio nessa conversa (recarregue a conversa).")?;
    tab.click(&at).await?;
    tokio::time::sleep(Duration::from_millis(400)).await;
    let state = tab
        .eval(&in_msg(id, PLAYING_JS))
        .await
        .ok()
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_else(|| "playing".into());
    Ok(state)
}

/// An image from the open chat, as a data: URL (downloading it first when
/// WhatsApp only shows the blurred preview).
pub async fn image(chat: &str, id: &str) -> Result<String, String> {
    let _busy = BUSY.lock().await;
    let mut tab = ready_tab().await?;
    open_chat(&mut tab, chat).await?;
    if !reveal(&mut tab, id).await {
        return Err("Não achei essa imagem na conversa.".into());
    }
    // The picture itself is a blob:; a data: one is only its blurred preview.
    let grab = in_msg(
        id,
        r#"const im = [...r.querySelectorAll('img')].filter(im => /^blob:/.test(im.src) && im.getBoundingClientRect().width > 70).sort((a, b) => (b.naturalWidth || 0) - (a.naturalWidth || 0))[0];
  if (!im) return null;
  return fetch(im.src).then(res => res.blob()).then(b => new Promise(ok => { const fr = new FileReader(); fr.onload = () => ok(fr.result); fr.readAsDataURL(b); }));"#,
    );
    // Not downloaded yet: its download button.
    let dl = in_msg(
        id,
        &format!(
            r#"const el = r.querySelector('[data-icon*="download"], button[aria-label*="baixar" i], button[aria-label*="download" i], [role="button"][aria-label*="baixar" i]')?.closest('button,[role="button"],span');
  if (!el) return null;
  {CENTER}"#
        ),
    );
    for i in 0..10 {
        if let Ok(Value::String(url)) = tab.eval(&grab).await {
            if url.starts_with("data:image") && url.len() > 2000 {
                return Ok(url);
            }
        }
        if i == 1 {
            if let Some(at) = point(&mut tab, &dl).await {
                tab.click(&at).await?;
            }
        }
        tokio::time::sleep(Duration::from_millis(400)).await;
    }
    Err("Não consegui carregar essa imagem.".into())
}

/// Saves a data: URL image in Downloads\WhatsApp (Jarvis). Returns the path.
pub fn save_image(data_url: &str, name_hint: &str) -> Result<String, String> {
    let (head, b64) = data_url.split_once(',').ok_or("Imagem inválida.")?;
    let ext = if head.contains("png") { "png" } else if head.contains("webp") { "webp" } else { "jpg" };
    let bytes = crate::jarvis_brain::decode_base64_pub(b64)?;
    let downloads = std::env::var_os("USERPROFILE").map(std::path::PathBuf::from).unwrap_or_default().join("Downloads").join("WhatsApp (Jarvis)");
    std::fs::create_dir_all(&downloads).map_err(|e| e.to_string())?;
    let safe: String = name_hint.chars().map(|c| if c.is_alphanumeric() || c == ' ' || c == '-' { c } else { '_' }).collect();
    let stamp = chrono::Local::now().format("%Y-%m-%d %H-%M-%S");
    let path = downloads.join(format!("{} {stamp}.{ext}", safe.trim()));
    std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
    Ok(path.to_string_lossy().to_string())
}

/// Voice note with WhatsApp's own recorder: "start" presses the microphone in
/// the open chat, "send" sends it, "cancel" throws it away.
pub async fn voice_note(chat: &str, action: &str) -> Result<String, String> {
    let _busy = BUSY.lock().await;
    let mut tab = ready_tab().await?;
    open_chat(&mut tab, chat).await?;
    let find = |sel: &str| {
        format!(
            r#"(() => {{
  const foot = document.querySelector('#main footer');
  const el = foot && [...foot.querySelectorAll('{sel}')].map(e => e.closest('button,[role="button"]') || e).find(e => e.getBoundingClientRect().width > 0);
  if (!el) return null;
  {CENTER}
}})()"#
        )
    };
    match action {
        "start" => {
            // The page may record without a prompt (it is hidden: nobody could answer one).
            let _ = tab
                .cdp("Browser.grantPermissions", json!({ "origin": "https://web.whatsapp.com", "permissions": ["audioCapture"] }))
                .await;
            let at = point(&mut tab, &find(r#"[data-icon*="ptt"], [data-icon*="mic"], button[aria-label*="voz" i], button[aria-label*="voice" i]"#))
                .await
                .ok_or("Não achei o botão de gravar áudio nessa conversa.")?;
            tab.click(&at).await?;
            tokio::time::sleep(Duration::from_millis(700)).await;
            let recording = tab
                .eval(r#"(() => !!document.querySelector('#main footer [data-icon*="delete"], #main footer [data-icon*="trash"], #main footer button[aria-label*="excluir" i], #main footer button[aria-label*="cancelar" i], #main footer button[aria-label*="descartar" i], #main footer button[aria-label*="delete" i], #main footer button[aria-label*="discard" i]'))()"#)
                .await
                .ok()
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            if recording {
                crate::log::line("whatsapp: gravando áudio");
                Ok("recording".into())
            } else {
                Err("O WhatsApp não começou a gravar (sem acesso ao microfone?).".into())
            }
        }
        "send" => {
            let at = point(&mut tab, &find(r#"[data-icon*="send"], #main footer button[aria-label*="enviar" i], #main footer button[aria-label="send" i]"#)).await.ok_or("Não achei o botão de enviar o áudio.")?;
            tab.click(&at).await?;
            crate::log::line("whatsapp: áudio enviado");
            Ok("sent".into())
        }
        _ => {
            if let Some(at) = point(&mut tab, &find(r#"[data-icon*="delete"], #main footer [data-icon*="trash"], #main footer button[aria-label*="excluir" i], #main footer button[aria-label*="cancelar" i], #main footer button[aria-label*="descartar" i], #main footer button[aria-label*="delete" i], #main footer button[aria-label*="discard" i]"#)).await {
                tab.click(&at).await?;
            }
            Ok("cancelled".into())
        }
    }
}

/// Opens a chat and returns its last `count` messages, oldest first (fewer only
/// when the chat has fewer).
pub async fn thread(chat: &str, count: usize) -> Result<WaThread, String> {
    let mut t = thread_page(chat, false).await?;
    for _ in 0..3 {
        if t.messages.len() >= count || t.start {
            break;
        }
        t = thread_page(chat, true).await?;
    }
    let extra = t.messages.len().saturating_sub(count);
    t.messages.drain(..extra);
    Ok(t)
}

/// Opens a chat and returns everything read of it so far, the newest messages
/// checked now. `older`: with about 30 more from before.
pub async fn thread_page(chat: &str, older: bool) -> Result<WaThread, String> {
    let _busy = BUSY.lock().await;
    let started = Instant::now();
    let mut tab = ready_tab().await?;
    let title = open_chat(&mut tab, chat).await?;
    let opened = started.elapsed().as_millis();
    let key = fold(&title);
    let mut kept = KEPT.lock().unwrap_or_else(|e| e.into_inner()).get(&key).cloned().unwrap_or_default();
    let known: Vec<&str> = kept.messages.iter().map(|m| m.id.as_str()).collect();
    let js = THREAD_JS
        .replace("__KNOWN__", &serde_json::to_string(&known).unwrap_or_else(|_| "[]".into()))
        .replace("__OLDER__", if older { "true" } else { "false" })
        .replace("__MINE__", MINE_JS);
    let v = tab.eval(&js).await?;
    // Another chat came up meanwhile (a call, a click in the window): not its messages.
    if !is_self(chat) && !header_is(&mut tab, &title).await {
        return Err("A conversa mudou enquanto eu lia. Abra de novo.".into());
    }
    let order: Vec<String> = serde_json::from_value(v["order"].clone()).unwrap_or_default();
    let fresh: Vec<WaMessage> = serde_json::from_value(v["msgs"].clone()).unwrap_or_default();
    let before = kept.messages.len();
    kept.messages = merge_messages(&kept.messages, &order, fresh);
    kept.start = v["start"].as_bool().unwrap_or(false) || (kept.start && kept.messages.len() >= before);
    kept.phone = v["phone"].as_bool().unwrap_or(false) || (kept.start && kept.phone);
    kept.used = Some(Instant::now());
    let avatar = tab
        .eval(r#"(() => { const im = document.querySelector('#main header img'); return im && /^https:/.test(im.src) ? im.src : ''; })()"#)
        .await
        .ok()
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_default();
    {
        let mut all = KEPT.lock().unwrap_or_else(|e| e.into_inner());
        all.insert(key, kept.clone());
        while all.len() > KEPT_CHATS {
            let Some(oldest) = all.iter().min_by_key(|(_, k)| k.used).map(|(k, _)| k.clone()) else { break };
            all.remove(&oldest);
        }
    }
    let ms = started.elapsed().as_millis();
    if ms > 1500 || older {
        crate::log::line(format!("whatsapp: conversa lida em {ms} ms (aberta em {opened}; {} mensagens, {} na página{})", kept.messages.len(), order.len(), if older { ", buscando antigas" } else { "" }));
    }
    Ok(WaThread { title, messages: kept.messages, avatar, start: kept.start, phone: kept.phone })
}

/// Calls `chat` (voice or video) from WhatsApp Web. The call screen is
/// WhatsApp's own, so its window comes up for the call; closing it hides it.
pub async fn call(chat: &str, video: bool) -> Result<String, String> {
    let _busy = BUSY.lock().await;
    let mut tab = ready_tab().await?;
    let title = open_chat(&mut tab, chat).await?;
    // Microphone (and camera) without a prompt nobody could answer.
    let _ = tab
        .cdp("Browser.grantPermissions", json!({ "origin": "https://web.whatsapp.com", "permissions": ["audioCapture", "videoCapture"] }))
        .await;
    let want = if video { "video" } else { "voice" };
    let header_btn = format!(
        r#"(() => {{
  const btns = [...document.querySelectorAll('#main header button, #main header [role="button"]')];
  const label = b => ((b.getAttribute('aria-label') || '') + ' ' + (b.getAttribute('title') || '') + ' ' + [...b.querySelectorAll('[data-icon]')].map(i => i.getAttribute('data-icon')).join(' ')).toLowerCase();
  const isVideo = b => /v[ií]deo|video/.test(label(b));
  const isCall = b => /liga[cç]|chamada|call|phone|telefon|voice|voz/.test(label(b)) || isVideo(b);
  const pick = '{want}' === 'video' ? btns.find(isVideo) : (btns.find(b => isCall(b) && !isVideo(b)) || btns.find(isCall));
  if (!pick) return {{ labels: btns.map(label).filter(Boolean).slice(0, 12) }};
  const b = pick.getBoundingClientRect();
  return {{ x: b.left + b.width / 2, y: b.top + b.height / 2 }};
}})()"#
    );
    // The call buttons come a moment after the chat opens: wait for them.
    let mut found = tab.eval(&header_btn).await?;
    for _ in 0..24 {
        if found.get("x").is_some() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
        found = tab.eval(&header_btn).await?;
    }
    // WhatsApp's call buttons crashed ("something went wrong, refresh"): a
    // reload of the page brings them back.
    let broken = found["labels"].as_array().is_some_and(|l| l.iter().any(|x| x.as_str().is_some_and(|s| s.contains("went wrong") || s.contains("deu errado"))));
    let found = if broken {
        crate::log::line("whatsapp: botões de chamada com erro; recarregando o WhatsApp");
        tab.cdp("Page.reload", json!({})).await?;
        tokio::time::sleep(Duration::from_secs(2)).await;
        if wait_state(&mut tab, Duration::from_secs(45)).await != "ready" {
            return Err("O WhatsApp está recarregando; tente ligar de novo em alguns segundos.".into());
        }
        open_chat(&mut tab, &title).await?;
        let mut f = tab.eval(&header_btn).await?;
        for _ in 0..24 {
            if f.get("x").is_some() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
            f = tab.eval(&header_btn).await?;
        }
        f
    } else {
        found
    };
    if found.get("x").is_none() {
        crate::log::line(format!("whatsapp: sem botão de chamada; cabeçalho: {}", crate::log::private(&found["labels"].to_string())));
        return Err("O WhatsApp Web desta conta não mostrou o botão de ligar nessa conversa (as chamadas no navegador ainda estão chegando aos poucos). Ligue pelo celular ou pelo app do WhatsApp.".into());
    }
    // Voice calls stay hidden (the notch has the controls); a video call needs
    // its picture, so WhatsApp's window comes up.
    if video {
        show_window(&tab.win);
    }
    // In case a hide marked the page invisible again.
    #[cfg(windows)]
    keep_page_visible(&tab.win);
    tab.click(&found).await?;
    tokio::time::sleep(Duration::from_millis(900)).await;
    // WhatsApp asks which kind: "Ligar para X — Cancelar / Ligação de voz /
    // Ligação de vídeo". The dialog comes a moment after the click.
    let choose = format!(
        r#"(() => {{
  const dialogs = [...document.querySelectorAll('[role="dialog"], [role="alertdialog"], [data-animate-modal-popup]')].filter(d => d.getBoundingClientRect().width > 0);
  const want = '{want}' === 'video' ? /liga[cç][aã]o de v[ií]deo|chamada de v[ií]deo|video call/i : /liga[cç][aã]o de voz|chamada de voz|voice call/i;
  for (const d of (dialogs.length ? dialogs : [document])) {{
    const it = [...d.querySelectorAll('button, [role="button"], [role="menuitem"], [role="option"]')]
      .filter(e => e.getBoundingClientRect().width > 0)
      .find(e => want.test(((e.innerText || '') + ' ' + (e.getAttribute('aria-label') || '')).trim()));
    if (it) {{ const b = it.getBoundingClientRect(); return {{ x: b.left + b.width / 2, y: b.top + b.height / 2 }}; }}
  }}
  return null;
}})()"#
    );
    let mut chose = false;
    for _ in 0..16 {
        tokio::time::sleep(Duration::from_millis(250)).await;
        if let Some(at) = point(&mut tab, &choose).await {
            tab.click(&at).await?;
            chose = true;
            break;
        }
    }
    if !chose {
        crate::log::line("whatsapp: o WhatsApp não mostrou a escolha voz/vídeo; seguindo");
    }
    crate::log::line(format!("whatsapp: chamada de {} para {}", if video { "vídeo" } else { "voz" }, crate::log::private(&title)));
    // What WhatsApp says right after (errors, "no microphone"…): only its
    // notices and the call box, never the messages.
    let probe = r#"(() => {
  const bits = [];
  for (const e of document.querySelectorAll('[role="dialog"], [role="alert"], [role="alertdialog"], [data-animate-modal-popup]')) {
    const t = (e.innerText || '').replace(/\s+/g, ' ').trim();
    if (t) bits.push('aviso: ' + t.slice(0, 160));
  }
  const hang = [...document.querySelectorAll('button,[role="button"]')].find(b => /encerrar|desligar|end[- ]?call|call-end|hang ?up/i.test((b.getAttribute('aria-label') || '') + ' ' + [...b.querySelectorAll('[data-icon]')].map(i => i.getAttribute('data-icon')).join(' ')));
  if (hang) {
    let box = hang;
    for (let i = 0; i < 6 && box.parentElement; i++) box = box.parentElement;
    bits.push('chamada: ' + (box.innerText || '').replace(/\s+/g, ' ').trim().slice(0, 120));
  }
  bits.push('mic: ' + (navigator.mediaDevices ? 'api ok' : 'sem api') + ', visível: ' + document.visibilityState + ', foco: ' + document.hasFocus());
  return bits.join(' | ');
})()"#;
    // In the background: the reply must not wait for it.
    tauri::async_runtime::spawn(async move {
        for _ in 0..4 {
            tokio::time::sleep(Duration::from_secs(2)).await;
            let _busy = BUSY.lock().await;
            if let Ok(mut tab) = Tab::get().await {
                if let Ok(Value::String(s)) = tab.eval(probe).await {
                    crate::log::line(format!("whatsapp: diagnóstico da chamada: {s}"));
                }
            }
        }
    });
    Ok(if video {
        format!("Chamada de vídeo para {title}: a janela do WhatsApp abriu para o vídeo.")
    } else {
        format!("Ligando para {title}… os controles estão na aba WhatsApp do notch.")
    })
}

fn show_window(win: &tauri::WebviewWindow) {
    let _ = win.set_skip_taskbar(false);
    let _ = win.show();
    let _ = win.center();
    let _ = win.set_focus();
}

// ── Calls in the notch ───────────────────────────────────────────────────────

#[derive(Serialize, Deserialize, Clone, Default, PartialEq, Debug)]
#[serde(rename_all = "camelCase", default)]
pub struct WaCall {
    /// "none" | "incoming" | "active"
    pub state: String,
    name: String,
    /// "0:33" while connected.
    time: String,
    /// "Chamando…" before the other side answers.
    status: String,
    pub mic_off: bool,
    cam_off: bool,
}

/// WhatsApp's call bar (or incoming-call box): who, how long, mic and camera.
/// Found by its buttons' labels and icons, not by class names.
const CALL_JS: &str = r#"(() => {
  const lab = e => ((e.getAttribute('aria-label') || '') + ' ' + (e.getAttribute('title') || '') + ' ' + (e.getAttribute('data-icon') || '') + ' '
    + [...e.querySelectorAll('[data-icon]')].map(i => i.getAttribute('data-icon')).join(' ')).toLowerCase();
  const visible = b => b.getBoundingClientRect().width > 0;
  const all = [...document.querySelectorAll('button,[role="button"]')].filter(visible);
  const hang = all.find(b => /encerrar|desligar|end[- ]?call|call-end|hang ?up|sair da chamada|leave call/.test(lab(b)));
  const accept = all.find(b => /aceitar|atender|accept|answer/.test(lab(b)));
  const decline = all.find(b => /recusar|rejeitar|decline|reject/.test(lab(b)));
  const anchor = hang || (accept && decline ? accept : null);
  if (!anchor) return { state: 'none' };
  let box = anchor;
  for (let i = 0; i < 8 && box.parentElement; i++) {
    box = box.parentElement;
    if (box.getBoundingClientRect().height > 70) break;
  }
  const texts = [...box.querySelectorAll('span,div')].filter(e => !e.children.length).map(e => (e.innerText || '').trim()).filter(Boolean);
  const time = texts.find(t => /^\d{1,2}:\d{2}(:\d{2})?$/.test(t)) || '';
  const status = texts.find(t => /chamando|tocando|ringing|calling|conectando|connecting|ligando/i.test(t)) || '';
  const name = texts.find(t => t !== time && t !== status && t.length > 1 && t.length < 60) || '';
  const inBox = [...box.querySelectorAll('button,[role="button"]')].filter(visible);
  const mic = inBox.find(b => /microfone|silenciar|mudo|mute|\bmic/.test(lab(b)));
  const cam = inBox.find(b => /c[aâ]mera|camera|v[ií]deo|video/.test(lab(b)));
  return {
    state: hang ? 'active' : 'incoming', name, time, status,
    micOff: mic ? /\bativar (o )?microfone|unmute|ativar som|mic-off|muted|reativar/.test(lab(mic)) : false,
    camOff: cam ? /\bativar (a )?c[aâ]mera|turn on|video-off|camera-off|ligar (a )?c[aâ]mera/.test(lab(cam)) : true,
  };
})()"#;

/// Presses one of the call's buttons: "hangup" | "mute" | "camera" | "accept" | "decline" | "show".
pub async fn call_action(action: &str) -> Result<WaCall, String> {
    let _busy = BUSY.lock().await;
    let mut tab = Tab::get().await?;
    if action == "show" {
        show_window(&tab.win);
        return call_state(&mut tab).await;
    }
    let re = match action {
        "hangup" => r"encerrar|desligar|end[- ]?call|call-end|hang ?up|sair da chamada|leave call",
        "accept" => r"aceitar|atender|accept|answer",
        "decline" => r"recusar|rejeitar|decline|reject",
        "mute" => r"microfone|silenciar|mudo|mute|\bmic",
        "camera" => r"c[aâ]mera|camera|v[ií]deo|video",
        _ => return Err("Ação de chamada desconhecida.".into()),
    };
    let js = format!(
        r#"(() => {{
  const lab = e => ((e.getAttribute('aria-label') || '') + ' ' + (e.getAttribute('title') || '') + ' ' + (e.getAttribute('data-icon') || '') + ' '
    + [...e.querySelectorAll('[data-icon]')].map(i => i.getAttribute('data-icon')).join(' ')).toLowerCase();
  const all = [...document.querySelectorAll('button,[role="button"]')].filter(b => b.getBoundingClientRect().width > 0);
  // Mute / camera: the call's own buttons, near the hang-up one (not the chat's mic).
  const hang = all.find(b => /encerrar|desligar|end[- ]?call|call-end|hang ?up|sair da chamada|leave call/.test(lab(b)));
  let pool = all;
  if (hang && ['mute', 'camera'].includes('{action}')) {{
    let box = hang;
    for (let i = 0; i < 8 && box.parentElement; i++) {{ box = box.parentElement; if (box.getBoundingClientRect().height > 70) break; }}
    pool = [...box.querySelectorAll('button,[role="button"]')];
  }}
  const el = pool.find(b => new RegExp({re:?}).test(lab(b)));
  if (!el) return null;
  const b = el.getBoundingClientRect();
  return {{ x: b.left + b.width / 2, y: b.top + b.height / 2 }};
}})()"#
    );
    let at = point(&mut tab, &js).await.ok_or("Não achei esse botão na chamada.")?;
    tab.click(&at).await?;
    tokio::time::sleep(Duration::from_millis(500)).await;
    if action == "accept" {
        crate::log::line("whatsapp: chamada atendida");
    }
    call_state(&mut tab).await
}

async fn call_state(tab: &mut Tab) -> Result<WaCall, String> {
    let v = tab.eval(CALL_JS).await?;
    Ok(serde_json::from_value(v).unwrap_or_default())
}

/// The call as the watcher last saw it (state "none" when there is none).
static CALL_NOW: std::sync::Mutex<WaCall> =
    std::sync::Mutex::new(WaCall { state: String::new(), name: String::new(), time: String::new(), status: String::new(), mic_off: false, cam_off: false });

/// What the user wants done to the call, from what they said. None = not a call command.
fn call_command(said: &str, state: &str) -> Option<&'static str> {
    let t: String = fold(said).chars().map(|c| if c.is_alphanumeric() || c == ' ' { c } else { ' ' }).collect();
    let mut t = t.split_whitespace().collect::<Vec<_>>().join(" ");
    for pre in ["jarvis ", "por favor ", "pode "] {
        if let Some(rest) = t.strip_prefix(pre) {
            t = rest.to_string();
        }
    }
    if t.split(' ').any(|w| w == "obs") {
        return None;
    }
    let about_call = ["chamada", "ligacao", "telefone", "whatsapp"].iter().any(|w| t.contains(w));
    let has = |words: &[&str]| words.iter().any(|w| t.starts_with(w) || t.contains(&format!(" {w}")));
    let in_call = state == "active";
    let ringing = state == "incoming";
    // Mute first: "desliga o microfone" is not hanging up.
    if t.contains("microfone") || t.contains("mudo") || has(&["muta", "mutar", "silencia", "silenciar", "desmuta", "desmutar"]) {
        return (in_call || about_call).then_some("mute");
    }
    if has(&["atende", "atender", "atenda", "aceita", "aceitar"]) && (ringing || about_call) {
        return Some("accept");
    }
    if has(&["recusa", "recusar", "recuse", "rejeita", "rejeitar", "nao atende", "nao atender", "ignora"]) && (ringing || about_call) {
        return Some("decline");
    }
    if has(&["desliga", "desligar", "desligue", "encerra", "encerrar", "encerre", "termina", "terminar", "finaliza", "finalizar", "sai da", "sair da", "corta"]) {
        // "Desliga o PC" / "desliga a luz": not the call.
        if about_call || ((in_call || ringing) && matches!(t.as_str(), "desliga" | "desligar" | "desliga ai" | "encerra" | "pode desligar")) {
            return Some(if ringing { "decline" } else { "hangup" });
        }
    }
    None
}

/// "Desliga a ligação", "atende", "recusa", "muta o microfone" — said to
/// Jarvis about a WhatsApp call: done at once on the call's own buttons.
pub async fn quick_call_control(said: &str) -> Option<String> {
    let now = CALL_NOW.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let action = call_command(said, &now.state)?;
    if now.state.is_empty() || now.state == "none" {
        return Some("Não tem nenhuma ligação do WhatsApp agora.".into());
    }
    Some(match call_action(action).await {
        Ok(after) => match action {
            "hangup" => "Ligação encerrada.".into(),
            "decline" => "Ligação recusada.".into(),
            "accept" => format!("Atendi{}.", if now.name.is_empty() { String::new() } else { format!(" {}", now.name) }),
            _ => if after.mic_off { "Microfone da ligação desligado.".into() } else { "Microfone da ligação ligado.".into() },
        },
        Err(e) => format!("Não consegui: {e}"),
    })
}

/// Watches for calls while WhatsApp is loaded; tells the notch when one
/// starts, rings in, ticks or ends.
fn spawn_call_watch() {
    static STARTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if STARTED.swap(true, std::sync::atomic::Ordering::SeqCst) {
        return;
    }
    tauri::async_runtime::spawn(async {
        let mut last = WaCall { state: "none".into(), ..Default::default() };
        loop {
            tokio::time::sleep(Duration::from_millis(2500)).await;
            let Some(app) = APP.get() else { continue };
            if app.get_webview_window(LABEL).is_none() {
                continue;
            }
            // Never in the way of a request (it holds the page for a moment).
            let Ok(_busy) = BUSY.try_lock() else { continue };
            let Ok(mut tab) = Tab::get().await else { continue };
            let Ok(now) = call_state(&mut tab).await else { continue };
            drop(_busy);
            *CALL_NOW.lock().unwrap_or_else(|e| e.into_inner()) = now.clone();
            if now != last {
                if now.state != last.state {
                    crate::log::line(format!("whatsapp: chamada {} {}", now.state, crate::log::private(&now.name)));
                }
                let _ = tauri::Emitter::emit_to(app, crate::island::WINDOW_LABEL, "whatsapp-call", &now);
                last = now;
            }
        }
    });
}

// ── Watched contacts: "a Carol te mandou mensagem, quer que eu leia?" ─────────

/// Where the conversation about a watched contact's message stands.
#[derive(Debug, Clone, PartialEq)]
enum Incoming {
    /// "X te mandou mensagem. Quer que eu leia?" (how many new ones)
    AskRead(String, u32),
    /// Read out; "Quer responder?"
    AskReply(String),
    /// "O que você quer responder?"
    Dictate(String),
}

static INCOMING: std::sync::Mutex<Option<(Incoming, Instant)>> = std::sync::Mutex::new(None);

fn set_incoming(step: Option<Incoming>) {
    *INCOMING.lock().unwrap_or_else(|e| e.into_inner()) = step.map(|s| (s, Instant::now()));
}

/// The last message the contact sent in the open chat (its time and text), to
/// notice new ones while that chat is open (they never count as unread).
fn last_incoming_js() -> String {
    format!(
        r#"(() => {{
  const isMine = {MINE_JS};
  const rows = [...document.querySelectorAll('#main [data-pre-plain-text]')].filter(r => !isMine(r));
  const r = rows[rows.length - 1];
  return r ? (r.getAttribute('data-pre-plain-text') || '') + (r.innerText || '').slice(0, 200) : '';
}})()"#
    )
}

/// A run of messages from one watched contact, waiting to be told at once.
#[derive(Debug, Clone)]
struct Burst {
    title: String,
    count: u32,
    /// `count` is the chat's unread total (else: messages counted one by one).
    total: bool,
    first: Instant,
    last: Instant,
}

/// Quiet this long after the last message: the run is over, tell it.
const BURST_SETTLE: Duration = Duration::from_secs(10);
/// A run that never stops is told after this long anyway.
const BURST_MAX_WAIT: Duration = Duration::from_secs(30);
/// After telling about a contact, the next announcement about them waits this long.
const TELL_COOLDOWN: Duration = Duration::from_secs(180);

/// Adds new messages to a contact's run.
fn add_to_burst(bursts: &mut std::collections::HashMap<String, Burst>, title: &str, count: u32, total: bool, now: Instant) {
    let b = bursts.entry(fold(title)).or_insert_with(|| Burst { title: title.to_string(), count: 0, total, first: now, last: now });
    b.count = if total { b.count.max(count) } else { b.count + count };
    b.total |= total;
    b.last = now;
}

/// The runs ready to be told: quiet for BURST_SETTLE, or waiting BURST_MAX_WAIT.
fn ready_bursts(bursts: &std::collections::HashMap<String, Burst>, now: Instant) -> Vec<String> {
    let mut keys: Vec<String> = bursts
        .iter()
        .filter(|(_, b)| now.duration_since(b.last) >= BURST_SETTLE || now.duration_since(b.first) >= BURST_MAX_WAIT)
        .map(|(k, _)| k.clone())
        .collect();
    keys.sort();
    keys
}

/// What to say about a run.
fn burst_text(title: &str, count: u32) -> String {
    if count > 1 {
        format!("{title} te mandou {count} mensagens no WhatsApp. Quer que eu leia?")
    } else {
        format!("{title} te mandou uma mensagem no WhatsApp. Quer que eu leia?")
    }
}

/// Every few seconds: new messages from a watched contact → once the run of
/// messages is over, the notch says so a single time and asks before reading
/// (nothing is read on its own).
fn spawn_message_watch() {
    static STARTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if STARTED.swap(true, std::sync::atomic::Ordering::SeqCst) {
        return;
    }
    tauri::async_runtime::spawn(async {
        // What was last seen per contact; the first look only notes it down.
        let mut seen: std::collections::HashMap<String, String> = std::collections::HashMap::new();
        let mut open_seen: Option<(String, String)> = None;
        let mut bursts: std::collections::HashMap<String, Burst> = std::collections::HashMap::new();
        let mut told: std::collections::HashMap<String, Instant> = std::collections::HashMap::new();
        let lastin_js = last_incoming_js();
        loop {
            tokio::time::sleep(Duration::from_secs(6)).await;
            let Some(app) = APP.get() else { continue };
            if app.get_webview_window(LABEL).is_none() {
                continue;
            }
            let watched: Vec<String> = crate::jarvis_store::load_data().whatsapp_watch.iter().map(|w| resolve_contact(w)).collect();
            if watched.is_empty() {
                continue;
            }
            let Ok(_busy) = BUSY.try_lock() else { continue };
            let Ok(mut tab) = Tab::get().await else { continue };
            let Ok(v) = tab.eval(CHATS_JS).await else { continue };
            let chats: Vec<WaChat> = serde_json::from_value(v).unwrap_or_default();
            remember_chats(&chats, true);
            let open = match tab.eval(TITLE_JS).await {
                Ok(Value::String(t)) => t,
                _ => String::new(),
            };
            let last_in = if open.is_empty() { String::new() } else { tab.eval(&lastin_js).await.ok().and_then(|v| v.as_str().map(str::to_string)).unwrap_or_default() };
            drop(_busy);

            let mut news: Vec<(String, u32, bool)> = Vec::new();
            for w in &watched {
                let key = fold(w);
                if let Some(c) = chats.iter().find(|c| fold(&c.title) == key) {
                    let sig = format!("{}|{}|{}", c.last, c.time, c.unread);
                    let before = seen.insert(key.clone(), sig.clone());
                    if c.unread > 0 && before.is_some_and(|b| b != sig) {
                        news.push((c.title.clone(), c.unread, true));
                    }
                }
                // That chat is the one open in the page: its messages are read
                // at once, so a new one is told by the last message itself.
                if fold(&open) == key && !last_in.is_empty() {
                    let before = open_seen.replace((key.clone(), last_in.clone()));
                    if before.is_some_and(|(k, b)| k == key && b != last_in) && !news.iter().any(|(t, _, _)| fold(t) == key) {
                        news.push((open.clone(), 1, false));
                    }
                }
            }
            let now = Instant::now();
            for (title, count, total) in news {
                add_to_burst(&mut bursts, &title, count, total, now);
            }
            for key in ready_bursts(&bursts, now) {
                let Some(b) = bursts.remove(&key) else { continue };
                // A conversation about this contact is going on: fold into it.
                let pending = INCOMING.lock().unwrap_or_else(|e| e.into_inner()).clone();
                if let Some((step, at)) = pending.filter(|(_, at)| at.elapsed() < HOLD_FOR) {
                    match step {
                        // Still asking "quer que eu leia?": only the count grows.
                        Incoming::AskRead(t, n) if fold(&t) == key => {
                            let n = if b.total { n.max(b.count) } else { n + b.count };
                            *INCOMING.lock().unwrap_or_else(|e| e.into_inner()) = Some((Incoming::AskRead(t, n), at));
                            continue;
                        }
                        // Reading or replying to them right now: told once that is over.
                        Incoming::AskReply(t) | Incoming::Dictate(t) if fold(&t) == key => {
                            bursts.insert(key, Burst { last: now, first: now, ..b });
                            continue;
                        }
                        _ => {}
                    }
                }
                // Told about them a moment ago: one more announcement only after a while.
                if told.get(&key).is_some_and(|t| t.elapsed() < TELL_COOLDOWN) {
                    bursts.insert(key, b);
                    continue;
                }
                // Full screen / OBS on air: told when it is over.
                if let Some(why) = crate::dnd::quiet().await {
                    crate::dnd::hold_whatsapp(&b.title, b.count, why);
                    continue;
                }
                told.insert(key, now);
                let text = burst_text(&b.title, b.count);
                crate::log::line(format!("whatsapp: {} mensagem(ns) nova(s) de {} (avisando uma vez)", b.count, crate::log::private(&b.title)));
                set_incoming(Some(Incoming::AskRead(b.title.clone(), b.count)));
                let _ = tauri::Emitter::emit_to(app, crate::island::WINDOW_LABEL, "whatsapp-incoming", json!({ "contact": b.title, "text": text }));
            }
        }
    });
}

/// After "não perturbe": "Quer que eu leia?" about this contact's messages.
pub fn offer_reading(contact: &str, count: u32) {
    set_incoming(Some(Incoming::AskRead(contact.to_string(), count)));
}

/// What the contact sent, said in a few words ("mandou um áudio").
fn spoken_message(m: &WaMessage) -> String {
    let text = m.text.trim();
    match m.kind.as_str() {
        "audio" => format!("mandou um áudio{}", if m.duration.is_empty() { String::new() } else { format!(" de {}", m.duration) }),
        "image" if text.is_empty() => "mandou uma foto".into(),
        "image" => format!("mandou uma foto: {text}"),
        "video" => "mandou um vídeo".into(),
        "document" => format!("mandou um documento{}", if text.is_empty() { String::new() } else { format!(": {text}") }),
        "sticker" => "mandou uma figurinha".into(),
        _ if text.is_empty() => "mandou uma mensagem".into(),
        _ => format!("disse: {text}"),
    }
}

/// How many of the newest messages are read out at most.
const READ_MAX: usize = 10;

/// One step of reading messages out: something to say, or a voice note to play.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ReadStep {
    Say { text: String },
    Play { id: String, secs: u32 },
}

/// The reading the notch performs in order (speech, then the voice notes in
/// place, then "Quer responder?").
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReadPlan {
    pub chat: String,
    pub steps: Vec<ReadStep>,
}

static READ_PLAN: std::sync::Mutex<Option<ReadPlan>> = std::sync::Mutex::new(None);

/// "1:05" → 65.
fn duration_secs(d: &str) -> u32 {
    let parts: Vec<u32> = d.trim().split(':').filter_map(|p| p.trim().parse().ok()).collect();
    match parts.as_slice() {
        [m, s] => m * 60 + s,
        [h, m, s] => h * 3600 + m * 60 + s,
        [s] => *s,
        _ => 0,
    }
}

/// "12 segundos" / "1 minuto e 5 segundos".
fn spoken_duration(secs: u32) -> String {
    let (m, s) = (secs / 60, secs % 60);
    let mins = match m {
        0 => String::new(),
        1 => "1 minuto".into(),
        m => format!("{m} minutos"),
    };
    let secs_s = match s {
        0 => String::new(),
        1 => "1 segundo".into(),
        s => format!("{s} segundos"),
    };
    match (mins.is_empty(), secs_s.is_empty()) {
        (true, true) => String::new(),
        (false, true) => mins,
        (true, false) => secs_s,
        (false, false) => format!("{mins} e {secs_s}"),
    }
}

/// The steps for reading `msgs` (the contact's newest), voice notes played in place.
fn read_steps(title: &str, msgs: &[&WaMessage], skipped: usize) -> Vec<ReadStep> {
    let mut steps: Vec<ReadStep> = Vec::new();
    let mut said: Vec<String> = Vec::new();
    let flush = |said: &mut Vec<String>, steps: &mut Vec<ReadStep>| {
        if !said.is_empty() {
            steps.push(ReadStep::Say { text: format!("{}.", said.join(". Depois, ")) });
            said.clear();
        }
    };
    if skipped > 0 {
        said.push(format!("{title} mandou {} mensagens; vou ler as últimas {}", skipped + msgs.len(), msgs.len()));
    }
    for (i, m) in msgs.iter().enumerate() {
        let lead = if i == 0 && skipped == 0 { format!("{title} ") } else { String::new() };
        if m.kind == "audio" {
            let secs = duration_secs(&m.duration);
            let long = spoken_duration(secs);
            said.push(format!("{lead}mandou um áudio{}", if long.is_empty() { String::new() } else { format!(" de {long}") }));
            flush(&mut said, &mut steps);
            steps.push(ReadStep::Play { id: m.id.clone(), secs });
        } else {
            said.push(format!("{lead}{}", spoken_message(m)));
        }
    }
    flush(&mut said, &mut steps);
    steps.push(ReadStep::Say { text: "Quer responder?".into() });
    steps
}

/// Reads the contact's newest messages (the `count` last ones they sent). With
/// voice notes among them, the notch performs the reading step by step
/// (`whatsapp_take_read_plan`) and plays each note where it came.
async fn read_new(contact: &str, count: u32) -> Result<String, String> {
    let t = thread(contact, 40).await?;
    let theirs: Vec<&WaMessage> = t.messages.iter().filter(|m| !m.mine && m.kind != "system" && m.kind != "call").collect();
    let want = (count.max(1) as usize).min(theirs.len());
    if want == 0 {
        return Ok(format!("Abri a conversa com {}, mas não achei a mensagem.", t.title));
    }
    let n = want.min(READ_MAX);
    let msgs = &theirs[theirs.len() - n..];
    let steps = read_steps(&t.title, msgs, want - n);
    let text = steps
        .iter()
        .map(|s| match s {
            ReadStep::Say { text } => text.clone(),
            ReadStep::Play { .. } => "(tocando o áudio)".into(),
        })
        .collect::<Vec<_>>()
        .join(" ");
    let has_audio = steps.iter().any(|s| matches!(s, ReadStep::Play { .. }));
    *READ_PLAN.lock().unwrap_or_else(|e| e.into_inner()) = has_audio.then(|| ReadPlan { chat: t.title.clone(), steps });
    Ok(text)
}

/// Whether a voice note is still playing in the open chat.
async fn audio_playing(id: &str) -> bool {
    let _busy = BUSY.lock().await;
    let Ok(mut tab) = ready_tab().await else { return false };
    matches!(
        tab.eval(&in_msg(id, PLAYING_JS)).await,
        Ok(Value::String(s)) if s == "playing"
    )
}

/// Plays a voice note and returns once it is over (or after its length plus a margin).
pub async fn play_audio_to_end(chat: &str, id: &str, secs: u32) -> Result<(), String> {
    let state = play_audio(chat, id).await?;
    if state != "playing" {
        // It was playing already (a click paused it): start it again.
        play_audio(chat, id).await?;
    }
    let limit = Duration::from_secs(u64::from(secs.clamp(3, 600)) + 4);
    let start = Instant::now();
    tokio::time::sleep(Duration::from_millis(1200)).await;
    while start.elapsed() < limit {
        if !audio_playing(id).await {
            break;
        }
        tokio::time::sleep(Duration::from_millis(700)).await;
    }
    Ok(())
}

/// "Responde que já tô chegando" → "já tô chegando".
fn reply_text(said: &str) -> String {
    let mut s = said.trim().to_string();
    for _ in 0..2 {
        let f = fold(&s);
        for pre in [
            "jarvis ", "jarvis, ", "responde que ", "responda que ", "responder que ", "fala que ", "fale que ", "diz que ", "diga que ", "manda que ",
            "mande que ", "escreve que ", "escreva que ", "responde ", "responda ", "manda ", "mande ", "fala ", "diz ",
        ] {
            if f.starts_with(pre) {
                s = s.chars().skip(pre.chars().count()).collect::<String>().trim().to_string();
                break;
            }
        }
    }
    s
}

/// The answers in the watched-contact conversation. None = not part of it.
async fn answer_incoming(said: &str) -> Option<String> {
    let (step, at) = INCOMING.lock().unwrap_or_else(|e| e.into_inner()).clone()?;
    if at.elapsed() > HOLD_FOR {
        set_incoming(None);
        return None;
    }
    let kind = answer_kind(said);
    match step {
        Incoming::AskRead(contact, count) => match kind {
            Answer::Yes => Some(match read_new(&contact, count).await {
                Ok(text) => {
                    set_incoming(Some(Incoming::AskReply(contact)));
                    text
                }
                Err(e) => {
                    set_incoming(None);
                    e
                }
            }),
            Answer::No => {
                set_incoming(None);
                Some("Ok, deixo para depois.".into())
            }
            Answer::Other => {
                set_incoming(None);
                None
            }
        },
        Incoming::AskReply(contact) | Incoming::Dictate(contact) if kind == Answer::No => {
            let _ = contact;
            set_incoming(None);
            Some("Ok, sem resposta.".into())
        }
        Incoming::AskReply(contact) if kind == Answer::Yes => {
            set_incoming(Some(Incoming::Dictate(contact)));
            Some("O que você quer responder?".into())
        }
        Incoming::AskReply(contact) | Incoming::Dictate(contact) => {
            let text = reply_text(said);
            if text.is_empty() {
                return Some("O que você quer responder?".into());
            }
            set_incoming(None);
            // The usual check before anything is sent: "Posso enviar?".
            let _ = prepare(&contact, &text);
            Some(format!("Vou mandar para {}: \"{}\". Posso enviar?", who(&contact), text))
        }
    }
}

/// A routine's `whatsapp:` step: holds the message and asks out loud
/// "Posso enviar?" (the answer is heard like any other).
pub fn ask_to_send(app: &tauri::AppHandle, to: &str, msg: &str) -> String {
    let name = resolve_contact(to);
    let _ = prepare(&name, msg);
    let text = format!("Vou mandar para {}: \"{}\". Posso enviar?", who(&name), msg.trim());
    let _ = tauri::Emitter::emit_to(app, crate::island::WINDOW_LABEL, "whatsapp-incoming", json!({ "contact": name, "text": text }));
    text
}

/// "Avisa quando a Carol mandar mensagem" (or stop): the brain's tool.
pub fn watch(contact: &str, on: bool) -> Result<String, String> {
    let name = resolve_contact(contact);
    crate::jarvis_store::set_watch(&name, on)?;
    Ok(if on {
        format!("Combinado: quando {name} mandar mensagem no WhatsApp, eu aviso e pergunto se posso ler.")
    } else {
        format!("Ok, não aviso mais das mensagens de {name}.")
    })
}

/// Sends `message` to `to`. From the notch (the user typed it) or after
/// Permitir (the brain).
pub async fn send(to: &str, message: &str) -> Result<String, String> {
    let text: String = message.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.is_empty() {
        return Err("A mensagem está vazia.".into());
    }
    let _busy = BUSY.lock().await;
    let mut tab = ready_tab().await?;
    let chat = open_chat(&mut tab, to).await?;
    let compose = tab
        .eval(
            r#"(() => {
  const b = document.querySelector('#main footer [contenteditable="true"]');
  if (!b) return null;
  b.focus();
  const r = b.getBoundingClientRect();
  return { x: r.left + r.width / 2, y: r.top + r.height / 2 };
})()"#,
        )
        .await?;
    if compose.is_null() {
        return Err("Não achei a caixa de mensagem da conversa.".into());
    }
    tab.click(&compose).await?;
    // Only the message, with nothing left over from before in the box.
    if !write_in(&mut tab, MESSAGE_BOX, &text).await {
        crate::log::line("whatsapp: envio cancelado: a caixa de mensagem não ficou só com o texto pedido");
        return Err(format!("Não consegui escrever a mensagem para {chat} direito, então não enviei nada."));
    }
    // Last look before Enter: still that person's chat? (The user's own chat
    // is opened by number; its header shows their name.)
    if !is_self(to) && !header_is(&mut tab, &chat).await {
        empty_box(&mut tab, MESSAGE_BOX).await;
        crate::log::line("whatsapp: envio cancelado: a conversa aberta mudou");
        return Err(format!("A conversa aberta não era a de {chat}, então não enviei nada."));
    }
    tab.enter().await?;

    // Sent = the box emptied and the text is now at the end of the chat. Not
    // tied to WhatsApp's class names (they change); letters and digits only,
    // since emoji render as images.
    let check = format!(
        r#"(() => {{
  const norm = s => (s || '').normalize('NFD').replace(/[̀-ͯ]/g, '').toLowerCase().replace(/[^a-z0-9]+/g, '');
  const probe = norm({text}).slice(0, 30);
  const box = document.querySelector('#main footer [contenteditable="true"]');
  if (!box || (box.innerText || '').trim()) return false;
  const tail = norm(document.querySelector('#main')?.innerText || '').slice(-4000);
  return !probe || tail.includes(probe);
}})()"#,
        text = serde_json::to_string(&text).unwrap_or_default()
    );
    let ok = wait_for(&mut tab, &check, 8_000).await.is_some();
    log_structure(&mut tab).await;
    if ok {
        crate::log::line(format!("whatsapp: mensagem enviada para {chat}"));
        Ok(format!("Mensagem enviada no WhatsApp para {chat}."))
    } else {
        Err(format!("Digitei a mensagem para {chat}, mas não consegui confirmar o envio. Confira no WhatsApp."))
    }
}

/// Once per run: how WhatsApp marks the messages today (class names and
/// counts only, never their text), to keep the selectors right.
async fn log_structure(tab: &mut Tab) {
    static DONE: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);
    // A couple of times per run is enough.
    if DONE.fetch_add(1, std::sync::atomic::Ordering::Relaxed) >= 2 {
        return;
    }
    let js = r#"(() => {
  const msgs = document.querySelectorAll('#main [data-pre-plain-text]');
  const last = msgs[msgs.length - 1];
  const chain = [];
  for (let e = last, i = 0; e && i < 7; e = e.parentElement, i++) {
    chain.push((e.className && typeof e.className === 'string' ? e.className.split(/\s+/).filter(c => /message|in|out|focus|row/i.test(c)).slice(0, 3).join('.') : '') || e.tagName.toLowerCase());
  }
  const ids = [...document.querySelectorAll('#main [data-id]')].map(e => e.getAttribute('data-id') || '');
  return { prePlain: msgs.length, out: document.querySelectorAll('#main .message-out').length, in: document.querySelectorAll('#main .message-in').length,
    idTrue: ids.filter(i => i.startsWith('true_')).length, idFalse: ids.filter(i => i.startsWith('false_')).length,
    checkIcons: document.querySelectorAll('#main [data-icon^="msg-check"], #main [data-icon^="msg-dblcheck"]').length,
    roleRows: document.querySelectorAll('#main [role="row"]').length, chain: chain.join(' < '),
    // Which side each of the last messages sits on (no text).
    sides: (() => { const m = document.querySelector('#main').getBoundingClientRect();
      return [...msgs].slice(-6).map(x => { const b = x.getBoundingClientRect(); return b.width ? ((b.left + b.right) / 2 > (m.left + m.right) / 2 ? 'R' : 'L') : '?'; }).join(''); })() };
})()"#;
    if let Ok(v) = tab.eval(js).await {
        crate::log::line(format!("whatsapp: estrutura da conversa {v}"));
    }
}

/// For the brain: the last messages of a chat as text.
pub async fn read(chat: &str, count: usize) -> Result<String, String> {
    let t = thread(chat, count.clamp(1, 40)).await?;
    if t.messages.is_empty() {
        return Ok(format!("Conversa \"{}\" aberta, mas não há mensagens de texto carregadas.", t.title));
    }
    let mut out = format!("Últimas mensagens de \"{}\":\n", t.title);
    for m in t.messages {
        let body = match m.kind.as_str() {
            "audio" => format!("[áudio {}]", m.duration),
            "image" => format!("[imagem]{}", if m.text.is_empty() { String::new() } else { format!(" {}", m.text) }),
            "video" => "[vídeo]".into(),
            "document" => "[documento]".into(),
            "sticker" => "[figurinha]".into(),
            _ => m.text.clone(),
        };
        out.push_str(&format!("[{}] {}: {}\n", m.when, m.from, body));
    }
    Ok(out)
}

/// For the brain: chats with unread messages.
pub async fn unread() -> Result<String, String> {
    let list: Vec<WaChat> = chats().await?.into_iter().filter(|c| c.unread > 0).collect();
    if list.is_empty() {
        return Ok("Nenhuma conversa com mensagens não lidas (entre as mais recentes).".into());
    }
    let mut out = format!("{} conversa(s) com mensagens não lidas:\n", list.len());
    for c in list {
        let last = if c.last.is_empty() { String::new() } else { format!(" — \"{}\"", c.last) };
        out.push_str(&format!("- {} ({}){last}\n", c.title, c.unread));
    }
    Ok(out)
}

// ── Confirming in the conversation ───────────────────────────────────────────
//
// A message the brain wants to send is held here, Jarvis reads back who and
// what and asks "Posso enviar?". The user's next words decide: "sim" sends it,
// "não" drops it (answered in jarvis_ask before the AI), anything else goes to
// the AI as usual (which may prepare a corrected message).

struct Held {
    to: String,
    message: String,
    at: Instant,
}

static HELD: std::sync::Mutex<Option<Held>> = std::sync::Mutex::new(None);
/// After this the question is stale: "sim" no longer sends anything.
const HOLD_FOR: Duration = Duration::from_secs(180);

fn who(to: &str) -> String {
    if is_self(to) {
        "você mesmo".into()
    } else {
        to.trim().to_string()
    }
}

/// "Mari" → "Marina Lopes" when the user gave that nickname (Organizar →
/// Apelidos, or by voice); anything else as it is.
pub fn resolve_contact(name: &str) -> String {
    let n = name.trim();
    let key = fold(n);
    let key = key.trim_start_matches("a ").trim_start_matches("o ").trim();
    let list = crate::jarvis_store::load_data().contact_nicknames;
    // Exact, else one letter off at the end ("Caro" heard for "Carol").
    list.iter()
        .find(|c| fold(&c.nick) == key)
        .or_else(|| {
            list.iter().find(|c| {
                let nk = fold(&c.nick);
                key.chars().count() >= 3 && (nk.starts_with(key) || key.starts_with(nk.as_str())) && nk.chars().count().abs_diff(key.chars().count()) == 1
            })
        })
        .map(|c| c.contact.clone())
        .unwrap_or_else(|| n.to_string())
}

/// Saves a nickname, with the contact's name as WhatsApp shows it when the
/// search finds it.
pub async fn add_nickname(nick: &str, contact: &str) -> Result<String, String> {
    let mut name = contact.trim().to_string();
    let found = tokio::time::timeout(Duration::from_secs(10), search_chats(contact)).await;
    if let Ok(Ok(list)) = found {
        if let Some(c) = list.iter().find(|c| fold(&c.title) == fold(contact)).or(if list.len() == 1 { list.first() } else { None }) {
            name = c.title.clone();
        }
    }
    crate::jarvis_store::set_nickname(nick, &name)?;
    Ok(format!("Pronto: quando você disser \"{}\", vou entender {} no WhatsApp.", nick.trim(), name))
}

/// The brain's `whatsapp_send`. The first call holds the message and returns
/// what Jarvis must ask; the same message again, in a later turn, is the
/// user's yes (when it reached the AI instead of the quick answer below).
pub enum Prepared {
    /// Ask the user (the text tells the AI what to say).
    Ask(String),
    /// Confirmed: send it now.
    Send(String, String),
}

pub fn prepare(to: &str, message: &str) -> Prepared {
    close_pick();
    let to = resolve_contact(to);
    let to = to.as_str();
    let mut held = HELD.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(h) = held.as_ref() {
        let same = fold(&h.to) == fold(to) && h.message.trim() == message.trim();
        let later_turn = h.at.elapsed() > Duration::from_secs(3) && h.at.elapsed() < HOLD_FOR;
        // The AI calling again is not a yes by itself: the user's words are.
        if same && later_turn && clear_yes(&LAST_SAID.lock().unwrap_or_else(|e| e.into_inner())) {
            let h = held.take().unwrap();
            return Prepared::Send(h.to, h.message);
        }
    }
    *held = Some(Held { to: to.trim().to_string(), message: message.trim().to_string(), at: Instant::now() });
    Prepared::Ask(format!(
        "Mensagem PREPARADA, ainda NÃO enviada. Responda ao usuário exatamente assim e nada mais: Vou mandar para {}: \"{}\". Posso enviar?",
        who(to),
        message.trim()
    ))
}

#[derive(Debug, PartialEq)]
pub enum Answer {
    Yes,
    No,
    /// Not an answer to the question (a correction, another request…).
    Other,
}

/// A yes inside a longer sentence ("pode sim mandar essa mensagem para ela").
fn clear_yes(said: &str) -> bool {
    let words = title_words(said);
    let has = |list: &[&str]| words.iter().any(|w| list.contains(&w.as_str()));
    has(&["sim", "pode", "confirmo", "confirma", "confirmado", "isso", "ok", "claro", "beleza", "certo", "perfeito"])
        && !has(&["nao", "cancela", "cancelar", "cancele", "esquece", "deixa", "espera", "errado", "errada"])
}

/// "sim", "pode mandar", "manda aí" / "não", "cancela", "deixa pra lá".
pub fn answer_kind(said: &str) -> Answer {
    let t: String = fold(said).chars().map(|c| if c.is_alphanumeric() || c == ' ' { c } else { ' ' }).collect();
    let mut words: Vec<&str> = t.split_whitespace().collect();
    // "Jarvis, sim" — the name said again out of habit.
    if words.first().is_some_and(|w| w.starts_with("jarv") || *w == "javis") {
        words.remove(0);
    }
    if words.is_empty() || words.len() > 8 {
        return Answer::Other;
    }
    let has = |list: &[&str]| words.iter().any(|w| list.contains(w));
    let changes = ["muda", "mude", "troca", "troque", "altera", "altere", "corrige", "acrescenta", "coloca", "escreve", "vez", "mas"];
    if has(&changes) {
        return Answer::Other;
    }
    let no = ["nao", "cancela", "cancelar", "cancele", "esquece", "deixa", "negativo", "nunca"];
    if has(&no) {
        return Answer::No;
    }
    let yes = [
        "sim", "pode", "manda", "mande", "envia", "envie", "enviar", "mandar", "confirmo", "confirma", "confirmado", "isso", "ok", "okay",
        "claro", "beleza", "positivo", "certo", "perfeito", "bora", "vai", "s", "aham", "uhum", "exato",
        // "Sim" as the transcription sometimes writes it.
        "si", "yes",
    ];
    if has(&yes) {
        Answer::Yes
    } else {
        Answer::Other
    }
}

/// Answers the held question when `said` is a yes or a no. None = nothing
/// held (or not an answer): the request goes to the AI as usual.
/// A call waiting for "Posso ligar?": (who, video, when asked).
static HELD_CALL: std::sync::Mutex<Option<(String, bool, Instant)>> = std::sync::Mutex::new(None);

/// "Liga para a Carolina (no WhatsApp)", "faz uma chamada de vídeo com o Pedro":
/// the person and whether it is video. None = not a call request.
pub fn parse_call(said: &str) -> Option<(String, bool)> {
    let t: String = fold(said).chars().map(|c| if c.is_alphanumeric() || c == ' ' { c } else { ' ' }).collect();
    let mut t = t.split_whitespace().collect::<Vec<_>>().join(" ");
    for pre in ["jarvis ", "por favor ", "jarvis por favor "] {
        if let Some(rest) = t.strip_prefix(pre) {
            t = rest.to_string();
        }
    }
    let video = t.contains("video");
    let starts = [
        "me liga para ", "liga para ", "liga pra ", "liga pro ", "ligar para ", "ligar pra ", "ligar pro ", "ligue para ", "ligue pra ",
        "faz uma ligacao para ", "faz uma ligacao pra ", "faca uma ligacao para ", "fazer uma ligacao para ", "faz uma chamada para ",
        "faz uma chamada pra ", "faz uma chamada com ", "faca uma chamada para ", "faz uma chamada de video para ", "faz uma chamada de video pra ",
        "faz uma chamada de video com ", "faca uma chamada de video para ", "chamada de video para ", "chamada de video com ", "ligacao de video para ",
        "liga por video para ", "liga em video para ",
    ];
    let rest = starts.iter().find_map(|p| t.strip_prefix(p))?;
    let mut name = rest.to_string();
    for tail in [" no whatsapp", " pelo whatsapp", " por favor", " agora", " de video", " por video", " em video"] {
        if let Some(i) = name.find(tail) {
            name.truncate(i);
        }
    }
    let name = name.trim().trim_start_matches("a ").trim_start_matches("o ").trim().to_string();
    // "Liga pra mim amanhã", "liga pro João às 15h": a reminder or a
    // scheduled call — the brain decides, not an instant call.
    let words: Vec<&str> = name.split(' ').collect();
    let when = ["mim", "amanha", "hoje", "depois", "daqui", "mais", "tarde", "noite", "manha", "as", "horas", "hora", "minutos", "segunda", "terca", "quarta", "quinta", "sexta", "sabado", "domingo"];
    if words.iter().any(|w| when.contains(w) || w.chars().next().is_some_and(|c| c.is_ascii_digit())) {
        return None;
    }
    if name.is_empty() || name.split(' ').count() > 5 {
        return None;
    }
    // Back to how it was said (accents, capitals) for the search.
    let words = name.split(' ').count();
    let original: Vec<&str> = said.split_whitespace().collect();
    let pretty = original
        .windows(words)
        .find(|w| fold(&w.join(" ")).replace(|c: char| !c.is_alphanumeric() && c != ' ', "") == name)
        .map(|w| w.join(" "))
        .unwrap_or(name);
    Some((pretty, video))
}

/// Holds a call and returns what Jarvis asks ("Posso ligar?").
pub fn prepare_call(to: &str, video: bool) -> String {
    close_pick();
    let to = resolve_contact(to);
    let to = to.as_str();
    *HELD_CALL.lock().unwrap_or_else(|e| e.into_inner()) = Some((to.trim().to_string(), video, Instant::now()));
    format!("Vou fazer uma {} para {} no WhatsApp. Posso ligar?", if video { "chamada de vídeo" } else { "ligação" }, who(to))
}

/// A call request said straight to Jarvis: asked back at once, no AI needed
/// (or "Qual deles?" when several people have that name).
pub async fn quick_call(said: &str) -> Option<String> {
    let (to, video) = parse_call(said)?;
    Some(prepare_call_checked(&to, video).await)
}

// ── Which one? ───────────────────────────────────────────────────────────────
//
// "Manda mensagem para o Gabriel" with three Gabriels in WhatsApp: Jarvis asks
// which, the notch shows them (photo and name) and the answer — "o terceiro",
// "o Venturim", or a click — carries on to the usual "Posso enviar?".

#[derive(Clone)]
enum PickThen {
    Send(String),
    Call(bool),
}

struct Pick {
    options: Vec<WaChat>,
    then: PickThen,
    at: Instant,
}

static HELD_PICK: std::sync::Mutex<Option<Pick>> = std::sync::Mutex::new(None);

enum Found {
    /// Use this name: a nickname, the user, a number, or the only match.
    One(String),
    Many(Vec<WaChat>),
    /// WhatsApp answered and nobody has that name.
    Nobody,
}

/// Who `name` is in WhatsApp, so the question says the real chat's name
/// ("Marina" → "Marina Lopes"). When WhatsApp does not answer in time the
/// name stays as said (open_chat is strict anyway).
async fn find_person(name: &str) -> Found {
    let resolved = resolve_contact(name);
    if fold(&resolved) != fold(name) || is_self(name) || phone_digits(name).is_some() {
        return Found::One(resolved);
    }
    // Twice: the results of the first search may not have arrived yet.
    for _ in 0..2 {
        let Ok(Ok(list)) = tokio::time::timeout(Duration::from_secs(8), search_chats(name)).await else {
            return Found::One(resolved);
        };
        let hits = matching_chats(name, list);
        match hits.len() {
            0 => continue,
            1 => return Found::One(hits[0].title.clone()),
            _ => return Found::Many(hits),
        }
    }
    Found::Nobody
}

fn nobody_text(name: &str) -> String {
    format!("Não encontrei {} no WhatsApp. Qual é o nome do contato?", name.trim())
}

fn title_words(title: &str) -> Vec<String> {
    fold(title).split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_string).collect()
}

fn matching_chats(name: &str, list: Vec<WaChat>) -> Vec<WaChat> {
    let said: Vec<String> = title_words(name);
    if said.is_empty() {
        return Vec::new();
    }
    let mut out: Vec<WaChat> = Vec::new();
    for c in list {
        let words = title_words(&c.title);
        let all = said.iter().all(|w| words.iter().any(|t| t.starts_with(w.as_str())));
        if all && !out.iter().any(|o| fold(&o.title) == fold(&c.title)) {
            out.push(c);
        }
    }
    out.truncate(5);
    out
}

fn pick_question(name: &str, options: &[WaChat]) -> String {
    let names: Vec<&str> = options.iter().map(|o| o.title.as_str()).collect();
    let list = match names.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} e {}", rest.join(", "), last),
        _ => names.join(""),
    };
    format!("Encontrei {} contatos com o nome {}: {}. Qual deles?", options.len(), name.trim(), list)
}

/// Shows (or, with no options, takes away) the "Qual deles?" card on the notch.
fn show_pick(question: Option<&str>, options: &[WaChat], call: bool) {
    let Some(app) = APP.get() else { return };
    let payload = match question {
        Some(q) => json!({
            "question": q,
            "call": call,
            "options": options.iter().map(|o| json!({ "title": o.title, "avatar": o.avatar })).collect::<Vec<_>>(),
        }),
        None => Value::Null,
    };
    let _ = tauri::Emitter::emit_to(app, crate::island::WINDOW_LABEL, "whatsapp-pick", payload);
}

/// The person is chosen (here or by the AI): the list leaves the notch.
fn close_pick() {
    if HELD_PICK.lock().unwrap_or_else(|e| e.into_inner()).take().is_some() {
        show_pick(None, &[], false);
    }
}

fn hold_pick(name: &str, options: Vec<WaChat>, then: PickThen) -> String {
    let q = pick_question(name, &options);
    show_pick(Some(&q), &options, matches!(then, PickThen::Call(_)));
    *HELD_PICK.lock().unwrap_or_else(|e| e.into_inner()) = Some(Pick { options, then, at: Instant::now() });
    q
}

/// `whatsapp_send` from the brain: "Qual deles?" first when the name is
/// shared by several people, else the usual hold and "Posso enviar?".
pub async fn prepare_checked(to: &str, message: &str) -> Prepared {
    let already = {
        let held = HELD.lock().unwrap_or_else(|e| e.into_inner());
        held.as_ref().is_some_and(|h| fold(&h.to) == fold(&resolve_contact(to)) && h.message.trim() == message.trim())
    };
    let message = if no_message(message) { "" } else { message.trim() };
    let mut to = to.to_string();
    if !already {
        match find_person(&to).await {
            Found::One(title) => to = title,
            Found::Many(options) => {
                let q = hold_pick(&to, options, PickThen::Send(message.to_string()));
                return Prepared::Ask(format!("Contato com mais de uma pessoa, nada preparado ainda. Responda ao usuário exatamente assim e nada mais: {q}"));
            }
            Found::Nobody => {
                return Prepared::Ask(format!("Nada preparado. Responda ao usuário exatamente assim e nada mais: {}", nobody_text(&to)));
            }
        }
    }
    let to = to.as_str();
    if message.is_empty() {
        let q = ask_what_to_send(to);
        return Prepared::Ask(format!("Nenhuma mensagem preparada ainda. Responda ao usuário exatamente assim e nada mais: {q}"));
    }
    prepare(to, message)
}

/// A WhatsApp call: "Qual deles?" first when needed, else "Posso ligar?".
pub async fn prepare_call_checked(to: &str, video: bool) -> String {
    match find_person(to).await {
        Found::One(title) => prepare_call(&title, video),
        Found::Many(options) => hold_pick(to, options, PickThen::Call(video)),
        Found::Nobody => nobody_text(to),
    }
}

/// Which option the user meant: a distinguishing word of its name ("o
/// Venturim"), the whole name, or its place ("o terceiro", "o último").
fn parse_choice(said: &str, options: &[WaChat]) -> Option<usize> {
    let s = fold(said);
    const STOP: &[&str] = &[
        "o", "a", "os", "as", "esse", "essa", "este", "esta", "ai", "aí", "pro", "pra", "para", "manda", "mande", "liga", "ligue", "quero", "jarvis",
        "e", "do", "da", "de", "dos", "das", "com", "no", "na", "um", "uma", "ele", "ela", "mesmo", "isso", "sim", "pode", "favor", "por",
    ];
    // The whole name, as said ("Daniel Levi." — the transcription's dot aside).
    let named: Vec<String> = title_words(said).into_iter().filter(|w| !STOP.contains(&w.as_str())).collect();
    if let Some(i) = options.iter().position(|o| !named.is_empty() && title_words(&o.title) == named) {
        return Some(i);
    }
    let said_words: Vec<String> = title_words(said).into_iter().filter(|w| w.chars().count() >= 3 && !STOP.contains(&w.as_str())).collect();
    // Words in every option's name ("Gabriel") tell nothing apart.
    let common = |w: &str| options.iter().all(|o| title_words(&o.title).iter().any(|t| t.starts_with(w)));
    let scores: Vec<usize> = options
        .iter()
        .map(|o| {
            let words = title_words(&o.title);
            said_words.iter().filter(|w| !common(w) && words.iter().any(|t| t.starts_with(w.as_str()))).count()
        })
        .collect();
    let best = *scores.iter().max().unwrap_or(&0);
    if best > 0 && scores.iter().filter(|&&x| x == best).count() == 1 {
        return scores.iter().position(|&x| x == best);
    }
    let words: Vec<&str> = s.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    let has = |list: &[&str]| words.iter().any(|w| list.iter().any(|l| w.starts_with(l)));
    let n = options.len();
    let at = if has(&["ultim"]) {
        n.checked_sub(1)
    } else if has(&["primeir", "1"]) {
        Some(0)
    } else if has(&["segund", "2", "dois"]) {
        Some(1)
    } else if has(&["terceir", "3", "tres"]) {
        Some(2)
    } else if has(&["quart", "4", "quatro"]) {
        Some(3)
    } else if has(&["quint", "5", "cinco"]) {
        Some(4)
    } else {
        None
    };
    at.filter(|&i| i < n)
}

/// The answer to "Qual deles?". None = no question pending, or the words do
/// not name one of them (the request goes on as usual).
fn answer_pick(said: &str) -> Option<String> {
    let mut held = HELD_PICK.lock().unwrap_or_else(|e| e.into_inner());
    let pick = held.as_ref()?;
    if pick.at.elapsed() > HOLD_FOR {
        *held = None;
        return None;
    }
    let choice = parse_choice(said, &pick.options);
    if choice.is_none() {
        if answer_kind(said) == Answer::No {
            *held = None;
            drop(held);
            show_pick(None, &[], false);
            return Some("Ok, deixei pra lá.".into());
        }
        crate::log::line(format!("whatsapp: resposta ao \"Qual deles?\" não reconhecida ({} opções)", pick.options.len()));
        return None;
    }
    let pick = held.take()?;
    drop(held);
    show_pick(None, &[], false);
    let title = pick.options[choice?].title.clone();
    Some(match pick.then {
        PickThen::Send(message) if message.trim().is_empty() => ask_what_to_send(&title),
        PickThen::Send(message) => {
            let _ = prepare(&title, &message);
            format!("Vou mandar para {}: \"{}\". Posso enviar?", who(&title), message)
        }
        PickThen::Call(video) => prepare_call(&title, video),
    })
}

// ── "O que deseja enviar?" ───────────────────────────────────────────────────
// "Manda mensagem para o Daniel" with no message: Jarvis asks for it and the
// next thing said is the message (then the usual "Posso enviar?").

static HELD_DICTATE: std::sync::Mutex<Option<(String, Instant)>> = std::sync::Mutex::new(None);

fn ask_what_to_send(to: &str) -> String {
    close_pick();
    let to = resolve_contact(to);
    *HELD_DICTATE.lock().unwrap_or_else(|e| e.into_inner()) = Some((to.trim().to_string(), Instant::now()));
    format!("Tudo bem, vou enviar para {}. O que deseja enviar?", who(&to))
}

/// What the user said last (for `no_message`).
static LAST_SAID: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());

pub fn set_last_said(said: &str) {
    *LAST_SAID.lock().unwrap_or_else(|e| e.into_inner()) = fold(said);
}

/// No message, or a greeting the AI filled in by itself ("olá" when the user
/// only said "manda mensagem para o Daniel").
fn no_message(message: &str) -> bool {
    let m = fold(message);
    let m = m.trim().trim_matches(|c: char| !c.is_alphanumeric());
    if m.is_empty() {
        return true;
    }
    if !matches!(m, "ola" | "oi" | "mensagem") {
        return false;
    }
    let said = LAST_SAID.lock().unwrap_or_else(|e| e.into_inner()).clone();
    !title_words(&said).iter().any(|w| w == m)
}

fn answer_dictation(said: &str) -> Option<String> {
    let (to, at) = HELD_DICTATE.lock().unwrap_or_else(|e| e.into_inner()).take()?;
    if at.elapsed() > HOLD_FOR {
        return None;
    }
    let mut text = said.trim();
    for lead in ["jarvis,", "jarvis", "fala que", "diz que"] {
        if fold(text).starts_with(lead) {
            text = text[text.char_indices().nth(lead.chars().count()).map(|(i, _)| i).unwrap_or(text.len())..].trim_start_matches([',', ' ', ':']);
        }
    }
    if text.is_empty() {
        return None;
    }
    if answer_kind(text) == Answer::No && text.split_whitespace().count() <= 4 {
        return Some("Ok, deixei pra lá.".into());
    }
    let _ = prepare(&to, text);
    Some(format!("Vou mandar para {}: \"{}\". Posso enviar?", who(&to), text))
}

pub async fn answer_held(said: &str) -> Option<String> {
    // "Qual deles?" — the person, among several with that name.
    if let Some(text) = answer_pick(said) {
        return Some(text);
    }
    // "O que deseja enviar?" — the message itself.
    if let Some(text) = answer_dictation(said) {
        return Some(text);
    }
    // "X te mandou mensagem, quer que eu leia?" and what follows.
    if let Some(text) = answer_incoming(said).await {
        return Some(text);
    }
    // A call asked about first.
    let call_kind = {
        let held = HELD_CALL.lock().unwrap_or_else(|e| e.into_inner());
        match held.as_ref() {
            Some((_, _, at)) if at.elapsed() < HOLD_FOR => Some(answer_kind(said)),
            _ => None,
        }
    };
    if let Some(kind) = call_kind.filter(|k| *k != Answer::Other) {
        let (to, video, _) = HELD_CALL.lock().unwrap_or_else(|e| e.into_inner()).take()?;
        return Some(match kind {
            Answer::Yes => match call(&to, video).await {
                Ok(msg) => msg,
                Err(e) => e,
            },
            _ => "Ok, não liguei.".into(),
        });
    }
    let kind = {
        let held = HELD.lock().unwrap_or_else(|e| e.into_inner());
        match held.as_ref() {
            Some(h) if h.at.elapsed() < HOLD_FOR => answer_kind(said),
            _ => return None,
        }
    };
    let taken = match kind {
        Answer::Other => return None,
        _ => HELD.lock().unwrap_or_else(|e| e.into_inner()).take()?,
    };
    Some(match kind {
        Answer::Yes => match send(&taken.to, &taken.message).await {
            Ok(_) => format!("Pronto, mandei para {}.", who(&taken.to)),
            Err(e) => e,
        },
        _ => "Ok, não enviei.".into(),
    })
}

// ── Commands for the notch tab ───────────────────────────────────────────────

#[tauri::command]
pub async fn whatsapp_state() -> Result<WaState, String> {
    state().await
}

#[tauri::command]
pub async fn whatsapp_chats(limit: Option<usize>, filter: Option<String>) -> Result<WaChatPage, String> {
    chat_page_filtered(limit.unwrap_or(30), filter.as_deref().unwrap_or("all")).await
}

/// The chat list as last read: instant, for the tab to show while it refreshes.
#[tauri::command]
pub fn whatsapp_chats_cached() -> Option<WaChatPage> {
    LAST_CHATS.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

#[tauri::command]
pub async fn whatsapp_search(query: String) -> Result<Vec<WaChat>, String> {
    search_chats(&query).await
}

#[tauri::command]
pub async fn whatsapp_play(chat: String, id: String) -> Result<String, String> {
    play_audio(&chat, &id).await
}

/// The reading just prepared with voice notes in it (taken once), for the notch to perform.
#[tauri::command]
pub fn whatsapp_take_read_plan() -> Option<ReadPlan> {
    READ_PLAN.lock().unwrap_or_else(|e| e.into_inner()).take()
}

/// Plays a voice note of the reading and waits until it is over.
#[tauri::command]
pub async fn whatsapp_play_wait(chat: String, id: String, secs: u32) -> Result<(), String> {
    play_audio_to_end(&chat, &id, secs).await
}

#[tauri::command]
pub async fn whatsapp_image(chat: String, id: String) -> Result<String, String> {
    image(&chat, &id).await
}

#[tauri::command]
pub fn whatsapp_save_image(data_url: String, name: String) -> Result<String, String> {
    save_image(&data_url, &name)
}

#[tauri::command]
pub async fn whatsapp_voice(chat: String, action: String) -> Result<String, String> {
    voice_note(&chat, &action).await
}

#[tauri::command]
pub async fn whatsapp_thread(chat: String, older: Option<bool>) -> Result<WaThread, String> {
    thread_page(&chat, older.unwrap_or(false)).await
}

#[tauri::command]
pub async fn whatsapp_call(chat: String, video: bool) -> Result<String, String> {
    call(&chat, video).await
}

#[tauri::command]
pub async fn whatsapp_call_action(action: String) -> Result<WaCall, String> {
    call_action(&action).await
}

/// The user typed it in the notch: sent right away.
#[tauri::command]
pub async fn whatsapp_send(chat: String, text: String) -> Result<String, String> {
    send(&chat, &text).await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chat(t: &str) -> WaChat {
        WaChat { title: t.into(), ..Default::default() }
    }

    #[test]
    fn several_people_with_the_name_are_found_and_told_apart() {
        let list = vec![chat("Gabriel"), chat("Gabriel Lucas Mercado Livre"), chat("Ana"), chat("Gabriel Venturim"), chat("Grupo da Gabi")];
        let hits = matching_chats("Gabriel", list);
        assert_eq!(hits.iter().map(|c| c.title.as_str()).collect::<Vec<_>>(), ["Gabriel", "Gabriel Lucas Mercado Livre", "Gabriel Venturim"]);
        assert_eq!(parse_choice("esse terceiro aí", &hits), Some(2));
        assert_eq!(parse_choice("o Venturim", &hits), Some(2));
        assert_eq!(parse_choice("manda pro Gabriel Lucas", &hits), Some(1));
        assert_eq!(parse_choice("o primeiro", &hits), Some(0));
        assert_eq!(parse_choice("Gabriel", &hits), Some(0));
        assert_eq!(parse_choice("o último", &hits), Some(2));
        assert_eq!(parse_choice("qual é a previsão do tempo", &hits), None);
        assert!(pick_question("Gabriel", &hits).ends_with("Gabriel, Gabriel Lucas Mercado Livre e Gabriel Venturim. Qual deles?"));
        // The whole name, with the transcription's dot, even when a word is shared.
        let levis = vec![chat("Daniel Levi"), chat("Daniel Levi Trabalho"), chat("Daniel Souza")];
        assert_eq!(parse_choice("Daniel Levi.", &levis), Some(0));
    }

    #[test]
    fn only_the_person_asked_for_is_opened() {
        let t = |l: &[&str]| l.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let list = t(&["Grupo do Clube", "Marina Lopes", "Pedro do Clube"]);
        assert_eq!(choose_title("Marina", &list), Ok(1));
        assert_eq!(choose_title("marina lopes", &list), Ok(1));
        assert_eq!(choose_title("grupo do", &list), Ok(0));
        assert!(choose_title("clube", &list).unwrap_err().contains("mais de uma"));
        // Alike, or only part of a word inside: not a match.
        assert!(choose_title("Ana", &t(&["Mariana", "Banana"])).is_err());
        assert!(choose_title("Marina Souza", &list).is_err());
        assert!(choose_title("", &list).is_err());
        assert_eq!(choose_title("Gabriel", &t(&["Gabriel Lucas", "Gabriel"])), Ok(1));
    }

    #[test]
    fn the_page_is_a_window_of_the_chat() {
        let m = |id: &str| WaMessage { id: id.into(), text: id.into(), ..Default::default() };
        let ids = |v: &[WaMessage]| v.iter().map(|m| m.id.as_str()).collect::<Vec<_>>().join("");
        let o = |s: &str| s.chars().map(|c| c.to_string()).collect::<Vec<_>>();
        let known: Vec<_> = ["c", "d", "e", "f"].map(m).into();
        // New ones at the end; the others, not filled in now, stay.
        assert_eq!(ids(&merge_messages(&known, &o("efg"), vec![m("g")])), "cdefg");
        // Older ones, with the newest already out of the page.
        assert_eq!(ids(&merge_messages(&known, &o("abcd"), vec![m("a"), m("b")])), "abcdef");
        // Deleted from the middle; a box that did not fill in is left out.
        assert_eq!(ids(&merge_messages(&known, &o("cef"), vec![])), "cef");
        assert_eq!(ids(&merge_messages(&known, &o("fgh"), vec![m("h")])), "cdefh");
        // Nothing in common: no invented order.
        assert_eq!(ids(&merge_messages(&known, &o("xy"), vec![m("x"), m("y")])), "xy");
        assert_eq!(ids(&merge_messages(&known, &[], vec![])), "cdef");
        // Edited: the newest reading wins.
        let edited = merge_messages(&known, &o("ef"), vec![WaMessage { text: "novo".into(), ..m("e") }]);
        assert_eq!(edited[2].text, "novo");
    }

    #[test]
    fn leftover_text_in_the_box_is_noticed() {
        assert!(same_text("Boa noite.", "Boa noite."));
        assert!(same_text("Boa  noite 😀", "Boa noite"));
        assert!(!same_text("Grupo do ClubeBoa noite.", "Boa noite."));
        assert!(!same_text("", "Boa noite."));
        assert!(!same_text("", "😀"));
    }

    #[test]
    fn only_a_clear_yes_sends() {
        assert!(clear_yes("pode sim mandar essa mensagem para ela por favor"));
        for said in ["quê", "boa", "para a marina", "não pode", "espera, isso está errado", ""] {
            assert!(!clear_yes(&fold(said)), "{said}");
        }
        assert_eq!(answer_kind("Si."), Answer::Yes);
    }

    #[test]
    fn with_no_message_jarvis_asks_what_to_send() {
        let _turn = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        set_last_said("manda mensagem para o Daniel");
        assert!(no_message(""));
        assert!(no_message("Olá!"), "the AI's own greeting");
        assert!(!no_message("chego às 8"));
        set_last_said("manda um oi pro Daniel");
        assert!(!no_message("Oi"), "the user's own greeting");
        assert!(ask_what_to_send("Daniel Levi").ends_with("O que deseja enviar?"));
        let reply = answer_dictation("Jarvis, fala que eu chego às 8").unwrap();
        assert!(reply.contains("\"eu chego às 8\". Posso enviar?"), "{reply}");
        HELD.lock().unwrap().take();
    }

    #[test]
    fn a_run_of_messages_is_told_once_when_it_settles() {
        let mut b = std::collections::HashMap::new();
        let t0 = Instant::now();
        // Unread totals from the list: the biggest one counts.
        add_to_burst(&mut b, "Bia Souza", 1, true, t0);
        add_to_burst(&mut b, "Bia Souza", 3, true, t0 + Duration::from_secs(4));
        add_to_burst(&mut b, "Bia Souza", 5, true, t0 + Duration::from_secs(8));
        assert!(ready_bursts(&b, t0 + Duration::from_secs(12)).is_empty(), "still arriving");
        assert_eq!(ready_bursts(&b, t0 + Duration::from_secs(19)), vec![fold("Bia Souza")]);
        assert_eq!(b[&fold("Bia Souza")].count, 5);
        // Messages that never stop are told after the longest wait anyway.
        let mut c = std::collections::HashMap::new();
        for i in 0..8 {
            add_to_burst(&mut c, "Ana", 1, false, t0 + Duration::from_secs(i * 5));
        }
        assert_eq!(c[&fold("Ana")].count, 8, "open chat: counted one by one");
        assert_eq!(ready_bursts(&c, t0 + Duration::from_secs(36)).len(), 1);
        assert_eq!(burst_text("Ana", 8), "Ana te mandou 8 mensagens no WhatsApp. Quer que eu leia?");
        assert_eq!(burst_text("Ana", 1), "Ana te mandou uma mensagem no WhatsApp. Quer que eu leia?");
    }

    #[test]
    fn voice_notes_are_played_where_they_came() {
        let msg = |id: &str, kind: &str, text: &str, duration: &str| WaMessage {
            id: id.into(),
            kind: kind.into(),
            text: text.into(),
            duration: duration.into(),
            ..Default::default()
        };
        let a = msg("m1", "text", "oi", "");
        let b = msg("m2", "audio", "", "0:12");
        let c = msg("m3", "text", "me liga", "");
        let steps = read_steps("Bia", &[&a, &b, &c], 0);
        assert_eq!(
            steps,
            vec![
                ReadStep::Say { text: "Bia disse: oi. Depois, mandou um áudio de 12 segundos.".into() },
                ReadStep::Play { id: "m2".into(), secs: 12 },
                ReadStep::Say { text: "disse: me liga.".into() },
                ReadStep::Say { text: "Quer responder?".into() },
            ]
        );
        assert_eq!(duration_secs("1:05"), 65);
        assert_eq!(spoken_duration(65), "1 minuto e 5 segundos");
        assert_eq!(spoken_duration(0), "");
        // More than what is read out: said so first.
        let steps = read_steps("Bia", &[&a], 4);
        assert_eq!(steps[0], ReadStep::Say { text: "Bia mandou 5 mensagens; vou ler as últimas 1. Depois, disse: oi.".into() });
    }

    #[test]
    fn the_user_themself_by_many_names() {
        for s in ["eu", "Mim", "pra mim", "para mim", "Eu mesmo", "meu número", "comigo"] {
            assert!(is_self(s), "{s}");
        }
        for s in ["Ana", "Mãe", "Eugênio", "Daniel Levy"] {
            assert!(!is_self(s), "{s}");
        }
    }

    #[test]
    fn yes_and_no_to_send_or_not() {
        for s in ["Sim", "sim, pode mandar", "Pode enviar.", "manda aí", "Jarvis, sim", "isso mesmo", "ok", "confirmo", "sim, manda para ele"] {
            assert_eq!(answer_kind(s), Answer::Yes, "{s}");
        }
        for s in ["Não", "não manda não", "cancela", "deixa pra lá", "esquece"] {
            assert_eq!(answer_kind(s), Answer::No, "{s}");
        }
        for s in ["muda para oi tudo bem", "sim, mas troca o texto", "que horas são em Tóquio agora meu amigo querido", "toca uma música"] {
            assert_eq!(answer_kind(s), Answer::Other, "{s}");
        }
    }

    /// The tests that use the held message take turns.
    static SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[test]
    fn a_watched_contact_conversation_goes_read_reply_confirm() {
        let _turn = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        assert_eq!(reply_text("Responde que já tô chegando"), "já tô chegando");
        assert_eq!(reply_text("Jarvis, diz que te ligo depois"), "te ligo depois");
        assert_eq!(reply_text("Beleza, às 8"), "Beleza, às 8");
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        rt.block_on(async {
            // "Quer que eu leia?" → "não".
            set_incoming(Some(Incoming::AskRead("Ana Teste".into(), 1)));
            assert_eq!(answer_incoming("não").await.as_deref(), Some("Ok, deixo para depois."));
            assert!(INCOMING.lock().unwrap().is_none());
            // After reading: "Quer responder?" → "sim" → what to say → the usual "Posso enviar?".
            set_incoming(Some(Incoming::AskReply("Ana Teste".into())));
            assert_eq!(answer_incoming("sim").await.as_deref(), Some("O que você quer responder?"));
            let said = answer_incoming("Diz que te ligo depois").await.unwrap();
            assert_eq!(said, "Vou mandar para Ana Teste: \"te ligo depois\". Posso enviar?");
            assert!(HELD.lock().unwrap().as_ref().is_some_and(|h| h.to == "Ana Teste" && h.message == "te ligo depois"));
            *HELD.lock().unwrap() = None;
            // Straight away: "Quer responder?" → "responde que chego às 8".
            set_incoming(Some(Incoming::AskReply("Ana Teste".into())));
            assert!(answer_incoming("responde que chego às 8").await.unwrap().contains("\"chego às 8\""));
            *HELD.lock().unwrap() = None;
            // Something else entirely while asked to read: not this conversation.
            set_incoming(Some(Incoming::AskRead("Ana Teste".into(), 1)));
            assert_eq!(answer_incoming("que horas são em Tóquio agora meu amigo querido").await, None);
            assert!(answer_incoming("sim").await.is_none());
        });
    }

    #[test]
    fn the_same_message_again_later_is_the_yes() {
        let _turn = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        *HELD.lock().unwrap() = None;
        assert!(matches!(prepare("Ana", "oi"), Prepared::Ask(_)));
        // Same turn (a double call): still only asking.
        assert!(matches!(prepare("Ana", "oi"), Prepared::Ask(_)));
        // Pretend the question was asked a while ago.
        HELD.lock().unwrap().as_mut().unwrap().at = Instant::now() - Duration::from_secs(10);
        // The AI calls again, but what the user said was no yes: ask again.
        set_last_said("quê");
        assert!(matches!(prepare("ana", "oi"), Prepared::Ask(_)));
        HELD.lock().unwrap().as_mut().unwrap().at = Instant::now() - Duration::from_secs(10);
        set_last_said("pode sim mandar essa mensagem agora para a Ana");
        assert!(matches!(prepare("ana", "oi"), Prepared::Send(..)));
        assert!(HELD.lock().unwrap().is_none());
    }

    #[test]
    fn call_commands_are_understood() {
        assert_eq!(call_command("Desliga a chamada.", "active"), Some("hangup"));
        assert_eq!(call_command("Jarvis, encerra a ligação", "active"), Some("hangup"));
        assert_eq!(call_command("pode desligar", "active"), Some("hangup"));
        assert_eq!(call_command("termina a ligação do WhatsApp", "none"), Some("hangup"));
        assert_eq!(call_command("desliga o microfone", "active"), Some("mute"));
        assert_eq!(call_command("atende", "incoming"), Some("accept"));
        assert_eq!(call_command("recusa a ligação", "incoming"), Some("decline"));
        assert_eq!(call_command("desliga", "incoming"), Some("decline"));
        // Not about a call.
        assert_eq!(call_command("Desligar PC.", "active"), None);
        assert_eq!(call_command("desliga a luz da sala", "none"), None);
        assert_eq!(call_command("desliga", "none"), None);
        assert_eq!(call_command("desliga o microfone", "none"), None);
        assert_eq!(call_command("toca uma música", "active"), None);
    }

    #[test]
    fn call_requests_are_understood() {
        assert_eq!(parse_call("Ligar para Marina Lopes no WhatsApp."), Some(("Marina Lopes".into(), false)));
        assert_eq!(parse_call("Jarvis, liga pra Ana"), Some(("Ana".into(), false)));
        assert_eq!(parse_call("faz uma chamada de vídeo com o Pedro"), Some(("Pedro".into(), true)));
        // A time or "me" is a reminder/scheduled call: the brain decides.
        assert_eq!(parse_call("liga pra mim amanhã às 9"), None);
        assert_eq!(parse_call("liga para o João às 15h"), None);
        assert_eq!(parse_call("liga pra Ana depois do almoço"), None);
        assert_eq!(parse_call("Liga para a mãe por favor"), Some(("mãe".into(), false)));
        assert_eq!(parse_call("toca uma música"), None);
        assert_eq!(parse_call("liga a luz da sala"), None);
    }

    #[test]
    fn numbers_open_directly_names_do_not() {
        assert_eq!(phone_digits("+55 (71) 99999-0000").as_deref(), Some("5571999990000"));
        assert_eq!(phone_digits("71 99999 0000").as_deref(), Some("71999990000"));
        assert_eq!(phone_digits("Ana 2"), None);
        assert_eq!(phone_digits("12345"), None);
    }
}

#[cfg(test)]
mod nick_probe {
    /// Writes and removes a test nickname in this PC's data.
    /// `cargo test --lib whatsapp::nick_probe -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn a_nickname_becomes_the_contact() {
        crate::jarvis_store::set_nickname("Zezinho Teste", "José Teste da Silva").unwrap();
        println!("{:?}", super::resolve_contact("zezinho teste"));
        println!("{:?}", super::prepare_call("o Zezinho Teste", false));
        *super::HELD_CALL.lock().unwrap() = None;
        println!("removido: {:?}", crate::jarvis_store::remove_nickname("Zezinho Teste"));
        println!("{:?}", super::resolve_contact("Zezinho Teste"));
    }
}
