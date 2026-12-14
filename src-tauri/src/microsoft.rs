//! Microsoft 365 for Jarvis — personal accounts (Outlook.com, Hotmail, Live)
//! and work or school accounts alike: Outlook mail, the calendar, To Do and
//! OneDrive, through Microsoft Graph.
//!
//! Login: the user's own app registration in Microsoft Entra (a public
//! client: no secret), "Accounts in any organizational directory and personal
//! Microsoft accounts", redirect `http://localhost` (Mobile and desktop). The
//! client id comes from Ajustes (`jarvisMsClientId`) or MICROSOFT_CLIENT_ID.
//! OAuth 2.0 with PKCE on the `common` endpoint, loopback redirect. The
//! refresh token lives in the OS keychain (`microsoft-refresh-token`).
//!
//! Sending mail always waits for Permitir (a draft first, like Gmail).

use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use chrono::{Local, NaiveDate, NaiveDateTime, TimeZone, Utc};
use serde::Serialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

use crate::secrets;

const AUTH_URL: &str = "https://login.microsoftonline.com/common/oauth2/v2.0/authorize";
const TOKEN_URL: &str = "https://login.microsoftonline.com/common/oauth2/v2.0/token";
const GRAPH: &str = "https://graph.microsoft.com/v1.0";
const REFRESH_KEY: &str = "microsoft-refresh-token";
const ACCOUNT_KEY: &str = "microsoft-account";
const SCOPES: &str = "offline_access openid profile email User.Read Mail.ReadWrite Mail.Send Calendars.ReadWrite Tasks.ReadWrite Files.Read";
/// The tenant id Microsoft gives every personal account.
const PERSONAL_TENANT: &str = "9188040d-6c67-4c5b-b112-36a304b66dad";
/// The kind of a pending action (Permitir) that sends an Outlook draft.
pub const SEND_KIND: &str = "outlook_send";

struct Token {
    access: String,
    expires: Instant,
}

static TOKEN: LazyLock<Mutex<Option<Token>>> = LazyLock::new(|| Mutex::new(None));

fn client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder().connect_timeout(Duration::from_secs(6)).timeout(Duration::from_secs(20)).build().map_err(|e| e.to_string())
}

/// The app registration's client id: Ajustes, else MICROSOFT_CLIENT_ID.
pub fn client_id() -> Option<String> {
    let own = crate::settings::load().jarvis_ms_client_id;
    let id = if own.trim().is_empty() { crate::jarvis_accounts::read_env_or_hkcu("MICROSOFT_CLIENT_ID").unwrap_or_default() } else { own };
    let id = id.trim().to_string();
    valid_client_id(&id).then_some(id)
}

/// A client id is a GUID ("00000000-0000-0000-0000-000000000000").
pub fn valid_client_id(id: &str) -> bool {
    let parts: Vec<&str> = id.split('-').collect();
    parts.len() == 5 && [8, 4, 4, 4, 12].iter().zip(&parts).all(|(n, p)| p.len() == *n && p.chars().all(|c| c.is_ascii_hexdigit()))
}

pub fn connected() -> bool {
    secrets::present(REFRESH_KEY)
}

#[derive(Debug, Clone, Serialize, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MsStatus {
    /// A client id is set (Ajustes or MICROSOFT_CLIENT_ID).
    pub configured: bool,
    pub connected: bool,
    pub name: String,
    pub email: String,
    /// "pessoal" | "trabalho" (work or school) | "".
    pub kind: String,
}

/// Off the UI thread: reading the account from the vault took ~1 s.
#[tauri::command]
pub async fn ms_status() -> Result<MsStatus, String> {
    tokio::task::spawn_blocking(ms_status_now).await.map_err(|e| e.to_string())
}

fn ms_status_now() -> MsStatus {
    let acc: Value = secrets::get(ACCOUNT_KEY).and_then(|s| serde_json::from_str(&s).ok()).unwrap_or(Value::Null);
    MsStatus {
        configured: client_id().is_some(),
        connected: connected(),
        name: acc["name"].as_str().unwrap_or("").to_string(),
        email: acc["email"].as_str().unwrap_or("").to_string(),
        kind: acc["kind"].as_str().unwrap_or("").to_string(),
    }
}

// ── Login ──────────────────────────────────────────────────────────────────────

fn b64url_decode(s: &str) -> Option<Vec<u8>> {
    let val = |c: u8| -> Option<u32> {
        Some(match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'-' | b'+' => 62,
            b'_' | b'/' => 63,
            _ => return None,
        } as u32)
    };
    let bytes: Vec<u8> = s.bytes().filter(|c| *c != b'=').collect();
    let mut out = Vec::with_capacity(bytes.len() * 3 / 4);
    for chunk in bytes.chunks(4) {
        let mut n = 0u32;
        for (i, c) in chunk.iter().enumerate() {
            n |= val(*c)? << (18 - 6 * i);
        }
        out.push((n >> 16) as u8);
        if chunk.len() > 2 {
            out.push((n >> 8) as u8);
        }
        if chunk.len() > 3 {
            out.push(n as u8);
        }
    }
    Some(out)
}

/// The claims of an id token (its middle part); the signature is not checked
/// (it came straight from Microsoft over TLS, and is only used to show who).
pub fn id_claims(id_token: &str) -> Value {
    id_token.split('.').nth(1).and_then(b64url_decode).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or(Value::Null)
}

/// Personal (Outlook.com, Hotmail) or work/school, from the token's tenant.
pub fn account_kind(claims: &Value) -> &'static str {
    match claims["tid"].as_str() {
        Some(PERSONAL_TENANT) => "pessoal",
        Some(_) => "trabalho",
        None => "",
    }
}

/// Microsoft's error codes, in words the user can act on.
pub fn explain_error(code: &str, desc: &str) -> String {
    let d = desc.to_string();
    if d.contains("AADSTS65001") || d.contains("AADSTS90094") || d.contains("admin") && d.contains("consent") {
        return "A sua empresa/escola exige que um administrador aprove o Jarvis. Peça ao TI para dar consentimento ao app (ou use uma conta pessoal).".into();
    }
    if d.contains("AADSTS700016") || d.contains("AADSTS50020") || d.contains("AADSTS50194") || d.contains("unauthorized_client") || code == "unauthorized_client" {
        return "O registro do app na Microsoft não aceita esse tipo de conta. No portal Entra, em Autenticação → Tipos de conta com suporte, escolha \"Contas em qualquer diretório organizacional e contas Microsoft pessoais\".".into();
    }
    if d.contains("AADSTS50011") {
        return "O endereço de retorno não está registrado. No portal Entra, em Autenticação, adicione a plataforma \"Aplicativos móveis e da área de trabalho\" com http://localhost.".into();
    }
    if d.contains("AADSTS7000218") {
        return "O app precisa permitir fluxos de cliente público. No portal Entra, em Autenticação → Configurações avançadas, ligue \"Permitir fluxos de clientes públicos\".".into();
    }
    if code == "invalid_grant" {
        return "A conexão com a Microsoft expirou ou foi revogada. Conecte de novo em Ajustes.".into();
    }
    if code == "access_denied" {
        return "Login cancelado na Microsoft.".into();
    }
    let first = d.lines().next().unwrap_or("").chars().take(200).collect::<String>();
    format!("Microsoft: {} {}", code, first).trim().to_string()
}

async fn token_request(form: &[(&str, &str)]) -> Result<Value, String> {
    let res = client()?.post(TOKEN_URL).form(form).send().await.map_err(|e| format!("Microsoft: falha de conexão ({e})"))?;
    let status = res.status();
    let body: Value = res.json().await.map_err(|e| format!("Microsoft: resposta inválida ({e})"))?;
    if !status.is_success() {
        let code = body["error"].as_str().unwrap_or("");
        if code == "invalid_grant" {
            let _ = secrets::clear(REFRESH_KEY);
            *TOKEN.lock().unwrap_or_else(|e| e.into_inner()) = None;
        }
        return Err(explain_error(code, body["error_description"].as_str().unwrap_or("")));
    }
    Ok(body)
}

fn keep(body: &Value) -> Result<String, String> {
    let access = body["access_token"].as_str().ok_or("A Microsoft não devolveu o token de acesso.")?.to_string();
    // Microsoft may rotate the refresh token: keep the newest.
    if let Some(r) = body["refresh_token"].as_str() {
        secrets::set(REFRESH_KEY, r)?;
    }
    let secs = body["expires_in"].as_u64().unwrap_or(3600);
    *TOKEN.lock().unwrap_or_else(|e| e.into_inner()) = Some(Token { access: access.clone(), expires: Instant::now() + Duration::from_secs(secs.saturating_sub(120)) });
    Ok(access)
}

fn query_param(path: &str, key: &str) -> Option<String> {
    let url = reqwest::Url::parse(&format!("http://x{path}")).ok()?;
    url.query_pairs().find(|(k, _)| k == key).map(|(_, v)| v.to_string())
}

fn page(title: &str, msg: &str) -> String {
    format!(
        "<!doctype html><meta charset=utf-8><title>{title}</title>\
<body style=\"font:15px system-ui;background:#141416;color:#ececee;display:grid;place-items:center;height:100vh;margin:0\">\
<div style=\"max-width:460px;text-align:center\"><h2 style=\"font-weight:600\">{title}</h2><p style=\"color:#a8a8b0\">{msg}</p></div>"
    )
}

/// The browser may reach `localhost` over IPv4 or IPv6: listen on both.
async fn accept_any(v4: &TcpListener, v6: Option<&TcpListener>) -> std::io::Result<TcpStream> {
    use futures_util::future::{select, Either};
    match v6 {
        Some(v6) => match select(Box::pin(v4.accept()), Box::pin(v6.accept())).await {
            Either::Left((r, _)) | Either::Right((r, _)) => r.map(|(s, _)| s),
        },
        None => v4.accept().await.map(|(s, _)| s),
    }
}

/// Opens Microsoft's sign-in page and waits (up to 4 min) for the redirect.
#[tauri::command]
pub async fn ms_login() -> Result<MsStatus, String> {
    let cid = client_id().ok_or("Informe o ID do aplicativo (cliente) da Microsoft em Ajustes — veja os passos no cartão Microsoft 365.")?;
    let v4 = TcpListener::bind("127.0.0.1:0").await.map_err(|e| e.to_string())?;
    let port = v4.local_addr().map_err(|e| e.to_string())?.port();
    let v6 = TcpListener::bind(("::1", port)).await.ok();
    let redirect = format!("http://localhost:{port}");

    let mut verifier = [0u8; 48];
    let mut state = [0u8; 16];
    getrandom::getrandom(&mut verifier).and_then(|_| getrandom::getrandom(&mut state)).map_err(|e| format!("RNG indisponível: {e}"))?;
    let verifier = crate::google_calendar::b64url(&verifier);
    let state = hex::encode(state);
    let challenge = crate::google_calendar::b64url(&Sha256::digest(verifier.as_bytes()));

    let mut url = reqwest::Url::parse(AUTH_URL).map_err(|e| e.to_string())?;
    url.query_pairs_mut()
        .append_pair("client_id", &cid)
        .append_pair("response_type", "code")
        .append_pair("redirect_uri", &redirect)
        .append_pair("response_mode", "query")
        .append_pair("scope", SCOPES)
        .append_pair("code_challenge_method", "S256")
        .append_pair("code_challenge", &challenge)
        .append_pair("state", &state)
        .append_pair("prompt", "select_account");
    crate::jarvis_pc::jarvis_open_target(url.to_string())?;

    let deadline = Instant::now() + Duration::from_secs(240);
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        let mut stream = tokio::time::timeout(remaining, accept_any(&v4, v6.as_ref()))
            .await
            .map_err(|_| "Tempo esgotado esperando o login da Microsoft.".to_string())?
            .map_err(|e| e.to_string())?;
        let mut buf = vec![0u8; 16384];
        let n = stream.read(&mut buf).await.unwrap_or(0);
        let req = String::from_utf8_lossy(&buf[..n]).to_string();
        let path = req.split_whitespace().nth(1).unwrap_or("/").to_string();
        if !path.contains("state=") {
            let _ = stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").await;
            continue;
        }
        let reply = |ok: bool, msg: &str| {
            let html = page(if ok { "Microsoft 365 conectado" } else { "Login não concluído" }, msg);
            format!("HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{html}", html.len())
        };
        if query_param(&path, "state").as_deref() != Some(state.as_str()) {
            let _ = stream.write_all(reply(false, "State inválido. Tente de novo.").as_bytes()).await;
            return Err("Login da Microsoft recusado (state inválido).".into());
        }
        if let Some(err) = query_param(&path, "error") {
            let msg = explain_error(&err, &query_param(&path, "error_description").unwrap_or_default());
            let _ = stream.write_all(reply(false, &msg).as_bytes()).await;
            return Err(msg);
        }
        let code = query_param(&path, "code").ok_or("A Microsoft não devolveu o código.")?;
        let form = [
            ("grant_type", "authorization_code"),
            ("client_id", cid.as_str()),
            ("code", code.as_str()),
            ("redirect_uri", redirect.as_str()),
            ("code_verifier", verifier.as_str()),
            ("scope", SCOPES),
        ];
        let result = async {
            let body = token_request(&form).await?;
            if body["refresh_token"].as_str().is_none() {
                return Err("A Microsoft não devolveu um refresh token (falta a permissão offline_access).".to_string());
            }
            let access = keep(&body)?;
            let claims = id_claims(body["id_token"].as_str().unwrap_or(""));
            let me = graph_with(&access, reqwest::Method::GET, "/me?$select=displayName,mail,userPrincipalName", None).await.unwrap_or(Value::Null);
            let email = me["mail"].as_str().filter(|s| !s.is_empty()).or(me["userPrincipalName"].as_str()).or(claims["email"].as_str()).or(claims["preferred_username"].as_str()).unwrap_or("");
            let name = me["displayName"].as_str().or(claims["name"].as_str()).unwrap_or("");
            let acc = json!({ "name": name, "email": email, "kind": account_kind(&claims) });
            secrets::set(ACCOUNT_KEY, &acc.to_string())?;
            Ok::<(), String>(())
        }
        .await;
        return match result {
            Ok(()) => {
                let _ = stream.write_all(reply(true, "Pode fechar esta aba e voltar para o Jarvis.").as_bytes()).await;
                Ok(ms_status_now())
            }
            Err(e) => {
                let _ = stream.write_all(reply(false, &e).as_bytes()).await;
                Err(e)
            }
        };
    }
}

#[tauri::command]
pub fn ms_logout() -> Result<(), String> {
    *TOKEN.lock().unwrap_or_else(|e| e.into_inner()) = None;
    let _ = secrets::clear(ACCOUNT_KEY);
    secrets::clear(REFRESH_KEY)
}

async fn access_token(force: bool) -> Result<String, String> {
    if !force {
        if let Some(t) = TOKEN.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
            if Instant::now() < t.expires {
                return Ok(t.access.clone());
            }
        }
    }
    let refresh = secrets::get(REFRESH_KEY).ok_or("Microsoft 365 não conectado. Conecte em Ajustes → IA & Voz → Pastas e integrações.")?;
    let cid = client_id().ok_or("ID do aplicativo da Microsoft não configurado.")?;
    let body = token_request(&[("grant_type", "refresh_token"), ("client_id", cid.as_str()), ("refresh_token", refresh.as_str()), ("scope", SCOPES)]).await?;
    keep(&body)
}

async fn graph_with(token: &str, method: reqwest::Method, path: &str, body: Option<&Value>) -> Result<Value, String> {
    let url = if path.starts_with("https://") { path.to_string() } else { format!("{GRAPH}{path}") };
    let mut req = client()?.request(method, url).bearer_auth(token).header("Prefer", "outlook.body-content-type=\"text\"");
    if let Some(b) = body {
        req = req.json(b);
    }
    let res = req.send().await.map_err(|e| format!("Microsoft: falha de conexão ({e})"))?;
    let status = res.status().as_u16();
    let text = res.text().await.unwrap_or_default();
    if (200..300).contains(&status) {
        return Ok(if text.trim().is_empty() { Value::Null } else { serde_json::from_str(&text).unwrap_or(Value::Null) });
    }
    let v: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
    let code = v["error"]["code"].as_str().unwrap_or("");
    let msg = v["error"]["message"].as_str().unwrap_or(text.as_str());
    Err(match (status, code) {
        (401, _) => "401".into(),
        (403, _) => format!("A Microsoft negou o acesso ({msg}). Conecte de novo para dar as permissões, ou peça ao TI se for conta de empresa."),
        (404, _) => "Não encontrado na Microsoft (404).".into(),
        (_, "MailboxNotEnabledForRESTAPI") => "Esta conta não tem caixa de e-mail do Outlook/Exchange.".into(),
        _ => format!("Microsoft ({status}): {}", msg.chars().take(200).collect::<String>()),
    })
}

/// A Graph call with the stored login (a stale token is refreshed once).
async fn graph(method: reqwest::Method, path: &str, body: Option<&Value>) -> Result<Value, String> {
    let token = access_token(false).await?;
    match graph_with(&token, method.clone(), path, body).await {
        Err(e) if e == "401" => {
            let token = access_token(true).await?;
            graph_with(&token, method, path, body).await.map_err(|e| if e == "401" { "A Microsoft recusou o login. Conecte de novo em Ajustes.".into() } else { e })
        }
        other => other,
    }
}

fn enc(s: &str) -> String {
    let mut u = reqwest::Url::parse("http://x/").unwrap();
    u.path_segments_mut().unwrap().push(s);
    u.path().trim_start_matches('/').to_string()
}

fn qenc(s: &str) -> String {
    reqwest::Url::parse_with_params("http://x/", &[("q", s)]).map(|u| u.query().unwrap_or("").trim_start_matches("q=").to_string()).unwrap_or_default()
}

// ── Time ───────────────────────────────────────────────────────────────────────

/// Local wall clock ("2026-12-04T15:30") → UTC for Graph ("2026-12-04T18:30:00").
pub fn local_to_utc(s: &str) -> Result<String, String> {
    let t = s.trim().replace(' ', "T");
    let naive = NaiveDateTime::parse_from_str(&t, "%Y-%m-%dT%H:%M:%S")
        .or_else(|_| NaiveDateTime::parse_from_str(&t, "%Y-%m-%dT%H:%M"))
        .or_else(|_| NaiveDate::parse_from_str(&t, "%Y-%m-%d").map(|d| d.and_hms_opt(9, 0, 0).unwrap_or_default()))
        .map_err(|_| format!("Data/hora inválida: \"{s}\" (use AAAA-MM-DDTHH:MM)."))?;
    let local = Local.from_local_datetime(&naive).earliest().ok_or("Horário inexistente (mudança de horário de verão).")?;
    Ok(local.with_timezone(&Utc).format("%Y-%m-%dT%H:%M:%S").to_string())
}

/// Graph's UTC "2026-12-04T18:30:00.0000000" → local NaiveDateTime.
pub fn utc_to_local(s: &str) -> Option<NaiveDateTime> {
    let naive = NaiveDateTime::parse_from_str(s.get(..19)?, "%Y-%m-%dT%H:%M:%S").ok()?;
    Some(Utc.from_utc_datetime(&naive).with_timezone(&Local).naive_local())
}

// ── Mail (Outlook) ─────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MailItem {
    pub id: String,
    pub from: String,
    pub subject: String,
    pub date: String,
    pub preview: String,
    pub unread: bool,
    /// Opens the message in Outlook on the web.
    pub web_link: String,
}

fn who(v: &Value) -> String {
    let name = v["emailAddress"]["name"].as_str().unwrap_or("");
    let addr = v["emailAddress"]["address"].as_str().unwrap_or("");
    match (name.is_empty(), addr.is_empty()) {
        (false, false) if name != addr => format!("{name} <{addr}>"),
        (false, _) => name.to_string(),
        _ => addr.to_string(),
    }
}

fn mail_item(m: &Value) -> MailItem {
    MailItem {
        id: m["id"].as_str().unwrap_or("").to_string(),
        from: who(&m["from"]),
        subject: m["subject"].as_str().unwrap_or("(sem assunto)").to_string(),
        date: m["receivedDateTime"].as_str().and_then(utc_to_local).map(|d| d.format("%d/%m %H:%M").to_string()).unwrap_or_default(),
        preview: m["bodyPreview"].as_str().unwrap_or("").chars().take(160).collect(),
        unread: m["isRead"].as_bool() == Some(false),
        web_link: m["webLink"].as_str().unwrap_or("").to_string(),
    }
}

pub fn describe_mail(list: &[MailItem]) -> String {
    if list.is_empty() {
        return "Nenhum e-mail encontrado no Outlook.".into();
    }
    list.iter()
        .map(|m| format!("[{}] {}{} — {} ({}): {}", m.id, if m.unread { "(não lido) " } else { "" }, m.subject, m.from, m.date, m.preview))
        .collect::<Vec<_>>()
        .join("\n")
}

pub async fn mail_search(query: &str, max: u32) -> Result<Vec<MailItem>, String> {
    let top = max.clamp(1, 25);
    let sel = "$select=id,subject,from,receivedDateTime,bodyPreview,isRead,webLink";
    let path = if query.trim().is_empty() {
        format!("/me/mailFolders/inbox/messages?$top={top}&$orderby=receivedDateTime%20desc&{sel}")
    } else {
        // $search does not combine with $orderby; Graph returns by relevance/date.
        format!("/me/messages?$top={top}&{sel}&$search=%22{}%22", qenc(&query.replace('"', "")))
    };
    let v = graph(reqwest::Method::GET, &path, None).await?;
    Ok(v["value"].as_array().map(|a| a.iter().map(mail_item).collect()).unwrap_or_default())
}

pub async fn mail_read(id: &str) -> Result<String, String> {
    let v = graph(reqwest::Method::GET, &format!("/me/messages/{}?$select=subject,from,toRecipients,receivedDateTime,body", enc(id)), None).await?;
    let to: Vec<String> = v["toRecipients"].as_array().map(|a| a.iter().map(who).collect()).unwrap_or_default();
    let body: String = v["body"]["content"].as_str().unwrap_or("").chars().take(12_000).collect();
    Ok(format!(
        "De: {}\nPara: {}\nAssunto: {}\nData: {}\n\n{}",
        who(&v["from"]),
        to.join(", "),
        v["subject"].as_str().unwrap_or(""),
        v["receivedDateTime"].as_str().and_then(utc_to_local).map(|d| d.format("%d/%m/%Y %H:%M").to_string()).unwrap_or_default(),
        body.trim()
    ))
}

/// "a@x.com, Bia <b@y.com>" → Graph recipients.
pub fn recipients(to: &str) -> Vec<Value> {
    to.split([',', ';'])
        .filter_map(|r| {
            let r = r.trim();
            let addr = match (r.find('<'), r.find('>')) {
                (Some(a), Some(b)) if b > a => &r[a + 1..b],
                _ => r,
            };
            addr.contains('@').then(|| json!({ "emailAddress": { "address": addr.trim() } }))
        })
        .collect()
}

/// A draft (new, or a reply to `reply_to`): (id, to, subject).
pub async fn mail_draft(to: Option<&str>, subject: Option<&str>, body: &str, reply_to: Option<&str>) -> Result<(String, String, String), String> {
    let draft = if let Some(orig) = reply_to {
        let d = graph(reqwest::Method::POST, &format!("/me/messages/{}/createReply", enc(orig)), Some(&json!({}))).await?;
        let id = d["id"].as_str().ok_or("A Microsoft não criou a resposta.")?.to_string();
        let mut patch = json!({ "body": { "contentType": "Text", "content": body } });
        if let Some(t) = to.filter(|t| !t.trim().is_empty()) {
            patch["toRecipients"] = Value::Array(recipients(t));
        }
        graph(reqwest::Method::PATCH, &format!("/me/messages/{}", enc(&id)), Some(&patch)).await?
    } else {
        let to = to.map(str::trim).filter(|t| !t.is_empty()).ok_or("Para quem é o e-mail?")?;
        let rec = recipients(to);
        if rec.is_empty() {
            return Err(format!("\"{to}\" não é um endereço de e-mail."));
        }
        let msg = json!({ "subject": subject.unwrap_or(""), "body": { "contentType": "Text", "content": body }, "toRecipients": rec });
        graph(reqwest::Method::POST, "/me/messages", Some(&msg)).await?
    };
    let id = draft["id"].as_str().ok_or("A Microsoft não devolveu o rascunho.")?.to_string();
    let to: Vec<String> = draft["toRecipients"].as_array().map(|a| a.iter().map(who).collect()).unwrap_or_default();
    Ok((id, to.join(", "), draft["subject"].as_str().unwrap_or("").to_string()))
}

/// Sends a draft the user allowed (Permitir).
pub async fn send_draft(id: &str) -> Result<String, String> {
    graph(reqwest::Method::POST, &format!("/me/messages/{}/send", enc(id)), None).await?;
    Ok("E-mail enviado pelo Outlook.".into())
}

// ── Calendar ───────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Default, PartialEq)]
pub struct MsEvent {
    pub id: String,
    pub title: String,
    pub start: Option<NaiveDateTime>,
    pub end: Option<NaiveDateTime>,
    pub all_day: bool,
    pub location: String,
    /// The other people invited (names).
    pub attendees: Vec<String>,
    pub online: bool,
}

pub fn event_from(v: &Value) -> MsEvent {
    let all_day = v["isAllDay"].as_bool().unwrap_or(false);
    let when = |k: &str| {
        let s = v[k]["dateTime"].as_str().unwrap_or("");
        if all_day {
            // All-day events come as midnight of the day, in their own zone.
            NaiveDate::parse_from_str(s.get(..10).unwrap_or(""), "%Y-%m-%d").ok().and_then(|d| d.and_hms_opt(0, 0, 0))
        } else {
            utc_to_local(s)
        }
    };
    MsEvent {
        id: v["id"].as_str().unwrap_or("").to_string(),
        title: v["subject"].as_str().unwrap_or("(sem título)").to_string(),
        start: when("start"),
        end: when("end"),
        all_day,
        location: v["location"]["displayName"].as_str().unwrap_or("").to_string(),
        attendees: v["attendees"].as_array().map(|a| a.iter().filter_map(|x| x["emailAddress"]["name"].as_str().map(str::to_string)).filter(|n| !n.is_empty()).collect()).unwrap_or_default(),
        online: v["isOnlineMeeting"].as_bool().unwrap_or(false),
    }
}

pub fn describe_events(list: &[MsEvent]) -> String {
    if list.is_empty() {
        return "Nenhum compromisso no calendário da Microsoft nesse período.".into();
    }
    list.iter()
        .map(|e| {
            let when = match (e.start, e.all_day) {
                (Some(s), true) => format!("{} (dia todo)", s.format("%d/%m")),
                (Some(s), false) => format!("{}{}", s.format("%d/%m %H:%M"), e.end.map(|x| x.format("–%H:%M").to_string()).unwrap_or_default()),
                _ => String::new(),
            };
            let mut line = format!("[{}] {when} {}", e.id, e.title);
            if !e.location.is_empty() {
                line.push_str(&format!(" — {}", e.location));
            }
            if e.online {
                line.push_str(" (online)");
            }
            line
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// An event for the tab: local times as "AAAA-MM-DDTHH:MM".
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct EventOut {
    pub id: String,
    pub title: String,
    pub start: String,
    pub end: String,
    pub all_day: bool,
    pub location: String,
    pub online: bool,
}

pub fn event_out(e: &MsEvent) -> EventOut {
    let f = |d: Option<NaiveDateTime>| d.map(|d| d.format("%Y-%m-%dT%H:%M").to_string()).unwrap_or_default();
    EventOut { id: e.id.clone(), title: e.title.clone(), start: f(e.start), end: f(e.end), all_day: e.all_day, location: e.location.clone(), online: e.online }
}

/// Events between two local times ("AAAA-MM-DDTHH:MM").
pub async fn events(from: &str, to: &str) -> Result<Vec<MsEvent>, String> {
    let (a, b) = (local_to_utc(from)?, local_to_utc(to)?);
    let path = format!(
        "/me/calendarView?startDateTime={a}Z&endDateTime={b}Z&$top=60&$orderby=start/dateTime&$select=id,subject,start,end,isAllDay,location,attendees,isOnlineMeeting"
    );
    let v = graph(reqwest::Method::GET, &path, None).await?;
    Ok(v["value"].as_array().map(|a| a.iter().map(event_from).collect()).unwrap_or_default())
}

pub async fn today_events() -> Result<Vec<MsEvent>, String> {
    let d = Local::now().date_naive();
    events(&format!("{d}T00:00"), &format!("{}T00:00", d + chrono::Duration::days(1))).await
}

/// The event happening at `at` (a meeting being recorded), if any.
pub async fn event_at(at: NaiveDateTime) -> Option<MsEvent> {
    let from = (at - chrono::Duration::minutes(15)).format("%Y-%m-%dT%H:%M").to_string();
    let to = (at + chrono::Duration::minutes(15)).format("%Y-%m-%dT%H:%M").to_string();
    let list = events(&from, &to).await.ok()?;
    list.into_iter().filter(|e| !e.all_day).find(|e| e.start.is_some_and(|s| s <= at + chrono::Duration::minutes(15)) && e.end.is_none_or(|x| x >= at))
}

pub async fn event_create(title: &str, start: &str, end: Option<&str>, location: Option<&str>, remind: Option<i64>) -> Result<String, String> {
    let s = local_to_utc(start)?;
    let e = match end.filter(|e| !e.trim().is_empty()) {
        Some(e) => local_to_utc(e)?,
        None => {
            let st = NaiveDateTime::parse_from_str(&s, "%Y-%m-%dT%H:%M:%S").map_err(|e| e.to_string())?;
            (st + chrono::Duration::hours(1)).format("%Y-%m-%dT%H:%M:%S").to_string()
        }
    };
    let mut body = json!({
        "subject": title,
        "start": { "dateTime": s, "timeZone": "UTC" },
        "end": { "dateTime": e, "timeZone": "UTC" },
    });
    if let Some(l) = location.filter(|l| !l.trim().is_empty()) {
        body["location"] = json!({ "displayName": l });
    }
    if let Some(m) = remind {
        body["isReminderOn"] = json!(true);
        body["reminderMinutesBeforeStart"] = json!(m.max(0));
    }
    let v = graph(reqwest::Method::POST, "/me/events", Some(&body)).await?;
    let ev = event_from(&v);
    Ok(format!("Evento criado no calendário da Microsoft: {}", describe_events(&[ev])))
}

pub async fn event_delete(id: &str) -> Result<String, String> {
    graph(reqwest::Method::DELETE, &format!("/me/events/{}", enc(id)), None).await?;
    Ok("Evento apagado do calendário da Microsoft.".into())
}

// ── To Do ──────────────────────────────────────────────────────────────────────

async fn todo_list_id(name: Option<&str>) -> Result<(String, String), String> {
    let v = graph(reqwest::Method::GET, "/me/todo/lists?$select=id,displayName,wellknownListName", None).await?;
    let lists = v["value"].as_array().cloned().unwrap_or_default();
    let pick = match name.map(crate::trello::fold_name).filter(|n| !n.is_empty()) {
        Some(n) => lists.iter().find(|l| crate::trello::fold_name(l["displayName"].as_str().unwrap_or("")).contains(&n)),
        None => lists.iter().find(|l| l["wellknownListName"].as_str() == Some("defaultList")).or(lists.first()),
    };
    let l = pick.ok_or_else(|| match name {
        Some(n) => format!("Não achei a lista \"{n}\" no Microsoft To Do."),
        None => "Nenhuma lista no Microsoft To Do.".into(),
    })?;
    Ok((l["id"].as_str().unwrap_or("").to_string(), l["displayName"].as_str().unwrap_or("").to_string()))
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TodoTask {
    pub id: String,
    pub title: String,
    /// "AAAA-MM-DD" or "".
    pub due: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TodoView {
    pub list_id: String,
    pub list_name: String,
    pub tasks: Vec<TodoTask>,
}

pub fn todo_task(t: &Value) -> TodoTask {
    TodoTask {
        id: t["id"].as_str().unwrap_or("").to_string(),
        title: t["title"].as_str().unwrap_or("").to_string(),
        due: t["dueDateTime"]["dateTime"].as_str().and_then(|d| d.get(..10)).filter(|d| NaiveDate::parse_from_str(d, "%Y-%m-%d").is_ok()).unwrap_or("").to_string(),
    }
}

/// The open tasks of a list (the default one when none is named).
pub async fn todo_view(list: Option<&str>) -> Result<TodoView, String> {
    let (id, name) = todo_list_id(list).await?;
    let v = graph(reqwest::Method::GET, &format!("/me/todo/lists/{}/tasks?$filter=status%20ne%20'completed'&$top=100", enc(&id)), None).await?;
    let tasks = v["value"].as_array().map(|a| a.iter().map(todo_task).collect()).unwrap_or_default();
    Ok(TodoView { list_id: id, list_name: name, tasks })
}

pub fn describe_todo(v: &TodoView) -> String {
    if v.tasks.is_empty() {
        return format!("Nenhuma tarefa aberta em \"{}\" (Microsoft To Do).", v.list_name);
    }
    let lines: Vec<String> = v
        .tasks
        .iter()
        .map(|t| {
            let due = NaiveDate::parse_from_str(&t.due, "%Y-%m-%d").map(|d| format!(" (até {})", d.format("%d/%m"))).unwrap_or_default();
            format!("- {}{due}", t.title)
        })
        .collect();
    format!("Microsoft To Do — {} ({}):\n{}", v.list_name, v.tasks.len(), lines.join("\n"))
}

pub async fn todo_list(list: Option<&str>) -> Result<String, String> {
    todo_view(list).await.map(|v| describe_todo(&v))
}

pub async fn todo_create(title: &str, due: Option<&str>, list: Option<&str>) -> Result<String, String> {
    let (id, name) = todo_list_id(list).await?;
    let mut body = json!({ "title": title });
    if let Some(d) = due.map(str::trim).filter(|d| !d.is_empty()) {
        let day = d.get(..10).unwrap_or(d);
        NaiveDate::parse_from_str(day, "%Y-%m-%d").map_err(|_| format!("Prazo inválido: \"{d}\" (use AAAA-MM-DD)."))?;
        body["dueDateTime"] = json!({ "dateTime": format!("{day}T00:00:00"), "timeZone": "UTC" });
    }
    graph(reqwest::Method::POST, &format!("/me/todo/lists/{}/tasks", enc(&id)), Some(&body)).await?;
    Ok(format!("Tarefa \"{title}\" criada em {name} (Microsoft To Do)."))
}

pub async fn todo_complete(query: &str, list: Option<&str>) -> Result<String, String> {
    let (id, _) = todo_list_id(list).await?;
    let v = graph(reqwest::Method::GET, &format!("/me/todo/lists/{}/tasks?$filter=status%20ne%20'completed'&$top=100", enc(&id)), None).await?;
    let q = crate::trello::fold_name(query);
    let task = v["value"]
        .as_array()
        .and_then(|a| a.iter().filter(|t| crate::trello::fold_name(t["title"].as_str().unwrap_or("")).contains(&q)).min_by_key(|t| t["title"].as_str().unwrap_or("").len()))
        .ok_or_else(|| format!("Não achei uma tarefa aberta com \"{query}\" no Microsoft To Do."))?;
    let tid = task["id"].as_str().unwrap_or("");
    graph(reqwest::Method::PATCH, &format!("/me/todo/lists/{}/tasks/{}", enc(&id), enc(tid)), Some(&json!({ "status": "completed" }))).await?;
    Ok(format!("Concluída: {}.", task["title"].as_str().unwrap_or(query)))
}

// ── OneDrive ───────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DriveItem {
    pub name: String,
    pub url: String,
    /// "dd/mm/aaaa".
    pub modified: String,
    pub folder: bool,
    pub size: u64,
}

pub fn drive_item(f: &Value) -> DriveItem {
    DriveItem {
        name: f["name"].as_str().unwrap_or("").to_string(),
        url: f["webUrl"].as_str().unwrap_or("").to_string(),
        modified: f["lastModifiedDateTime"].as_str().and_then(utc_to_local).map(|d| d.format("%d/%m/%Y").to_string()).unwrap_or_default(),
        folder: f["folder"].is_object(),
        size: f["size"].as_u64().unwrap_or(0),
    }
}

/// Files and folders matching `query` (empty = the most recent files).
pub async fn drive_items(query: &str) -> Result<Vec<DriveItem>, String> {
    let path = if query.trim().is_empty() {
        "/me/drive/recent?$top=20".to_string()
    } else {
        let q = query.replace('\'', "''");
        format!("/me/drive/root/search(q='{}')?$top=25&$select=name,webUrl,lastModifiedDateTime,folder,size", enc(&q))
    };
    let v = graph(reqwest::Method::GET, &path, None).await?;
    Ok(v["value"].as_array().map(|a| a.iter().map(drive_item).collect()).unwrap_or_default())
}

pub async fn drive_search(query: &str) -> Result<String, String> {
    let items = drive_items(query).await?;
    if items.is_empty() {
        return Ok(format!("Nada com \"{query}\" no OneDrive."));
    }
    Ok(items.iter().map(|f| format!("- {} ({}, {}) {}", f.name, if f.folder { "pasta" } else { "arquivo" }, f.modified, f.url)).collect::<Vec<_>>().join("\n"))
}

// ── Commands for the Microsoft 365 tab ─────────────────────────────────────────

#[tauri::command]
pub async fn ms_mail(query: String) -> Result<Vec<MailItem>, String> {
    mail_search(&query, 25).await
}

#[tauri::command]
pub async fn ms_mail_read(id: String) -> Result<String, String> {
    mail_read(&id).await
}

/// Today and the next `days` days.
#[tauri::command]
pub async fn ms_events(days: u32) -> Result<Vec<EventOut>, String> {
    let d = Local::now().date_naive();
    let end = d + chrono::Duration::days(i64::from(days.clamp(1, 31)));
    let list = events(&format!("{d}T00:00"), &format!("{end}T00:00")).await?;
    Ok(list.iter().map(event_out).collect())
}

#[tauri::command]
pub async fn ms_todo() -> Result<TodoView, String> {
    todo_view(None).await
}

#[tauri::command]
pub async fn ms_todo_add(title: String, due: Option<String>) -> Result<TodoView, String> {
    let title = title.trim();
    if title.is_empty() {
        return Err("Escreva a tarefa.".into());
    }
    todo_create(title, due.as_deref(), None).await?;
    todo_view(None).await
}

#[tauri::command]
pub async fn ms_todo_done(list_id: String, task_id: String) -> Result<(), String> {
    graph(reqwest::Method::PATCH, &format!("/me/todo/lists/{}/tasks/{}", enc(&list_id), enc(&task_id)), Some(&json!({ "status": "completed" }))).await?;
    Ok(())
}

#[tauri::command]
pub async fn ms_drive(query: String) -> Result<Vec<DriveItem>, String> {
    drive_items(&query).await
}

// ── Brain: tools ───────────────────────────────────────────────────────────────

pub fn declarations() -> Vec<Value> {
    if !connected() {
        return Vec::new();
    }
    vec![
        json!({
            "name": "outlook_search",
            "description": "Lista/busca e-mails do Outlook (conta Microsoft). Sem query = os mais recentes da caixa de entrada.",
            "parameters": {"type": "OBJECT", "properties": {
                "query": {"type": "STRING", "description": "Palavras, remetente ou assunto."},
                "max": {"type": "INTEGER", "description": "Quantos (padrão 10)."}
            }}
        }),
        json!({
            "name": "outlook_read",
            "description": "Lê um e-mail do Outlook pelo id (do outlook_search).",
            "parameters": {"type": "OBJECT", "properties": {"id": {"type": "STRING"}}, "required": ["id"]}
        }),
        json!({
            "name": "outlook_draft",
            "description": "Cria um rascunho no Outlook (novo ou resposta com reply_to_id). send=true deixa o envio AGUARDANDO Permitir.",
            "parameters": {"type": "OBJECT", "properties": {
                "to": {"type": "STRING", "description": "E-mail(s) do destinatário, separados por vírgula."},
                "subject": {"type": "STRING"},
                "body": {"type": "STRING"},
                "reply_to_id": {"type": "STRING", "description": "Id do e-mail a responder."},
                "send": {"type": "BOOLEAN"}
            }, "required": ["body"]}
        }),
        json!({
            "name": "ms_agenda_listar",
            "description": "Compromissos do calendário da Microsoft (Outlook/Teams) entre duas datas locais.",
            "parameters": {"type": "OBJECT", "properties": {
                "inicio": {"type": "STRING", "description": "AAAA-MM-DDTHH:MM local."},
                "fim": {"type": "STRING", "description": "AAAA-MM-DDTHH:MM local."}
            }, "required": ["inicio", "fim"]}
        }),
        json!({
            "name": "ms_agenda_criar",
            "description": "Cria um evento no calendário da Microsoft. Sem fim = 1 hora.",
            "parameters": {"type": "OBJECT", "properties": {
                "titulo": {"type": "STRING"},
                "inicio": {"type": "STRING", "description": "AAAA-MM-DDTHH:MM local."},
                "fim": {"type": "STRING", "description": "AAAA-MM-DDTHH:MM local (opcional)."},
                "local": {"type": "STRING"},
                "lembrete_min": {"type": "INTEGER", "description": "Minutos antes para avisar."}
            }, "required": ["titulo", "inicio"]}
        }),
        json!({
            "name": "ms_agenda_apagar",
            "description": "Apaga um evento do calendário da Microsoft (id do ms_agenda_listar). Só quando o usuário pedir claramente.",
            "parameters": {"type": "OBJECT", "properties": {"id": {"type": "STRING"}}, "required": ["id"]}
        }),
        json!({
            "name": "todo_listar",
            "description": "Tarefas abertas do Microsoft To Do (lista padrão, ou a lista dita).",
            "parameters": {"type": "OBJECT", "properties": {"lista": {"type": "STRING"}}}
        }),
        json!({
            "name": "todo_criar",
            "description": "Cria uma tarefa no Microsoft To Do.",
            "parameters": {"type": "OBJECT", "properties": {
                "titulo": {"type": "STRING"},
                "prazo": {"type": "STRING", "description": "AAAA-MM-DD (opcional)."},
                "lista": {"type": "STRING", "description": "Nome da lista (opcional)."}
            }, "required": ["titulo"]}
        }),
        json!({
            "name": "todo_concluir",
            "description": "Marca como concluída a tarefa do Microsoft To Do que tem esse nome.",
            "parameters": {"type": "OBJECT", "properties": {
                "titulo": {"type": "STRING", "description": "Nome (ou parte) da tarefa."},
                "lista": {"type": "STRING"}
            }, "required": ["titulo"]}
        }),
        json!({
            "name": "onedrive_buscar",
            "description": "Procura arquivos e pastas no OneDrive (devolve nome, data e link).",
            "parameters": {"type": "OBJECT", "properties": {"consulta": {"type": "STRING"}}, "required": ["consulta"]}
        }),
    ]
}

pub const PROMPT_RULE: &str = "\nMicrosoft 365 conectado: e-mail do Outlook (`outlook_search`/`outlook_read`/`outlook_draft`), calendário da Microsoft (`ms_agenda_listar`/`ms_agenda_criar`/`ms_agenda_apagar`), Microsoft To Do (`todo_listar`/`todo_criar`/`todo_concluir`) e OneDrive (`onedrive_buscar`). Mesmas regras do Gmail: e-mail SÓ quando o usuário pedir; enviar fica aguardando Permitir. Se o usuário também tem Google conectado e não disse qual, para e-mail e agenda consulte os dois e diga de onde veio cada coisa; para CRIAR algo sem ele dizer onde, pergunte (\"no Google ou na Microsoft?\").";

pub fn status_line(name: &str, args: &Value) -> Option<(String, String)> {
    let s = |k: &str| args[k].as_str().unwrap_or("").to_string();
    Some(match name {
        "outlook_search" => ("Lendo o Outlook…".into(), s("query")),
        "outlook_read" => ("Abrindo o e-mail…".into(), String::new()),
        "outlook_draft" => ("Escrevendo no Outlook…".into(), s("subject")),
        "ms_agenda_listar" => ("Lendo o calendário da Microsoft…".into(), String::new()),
        "ms_agenda_criar" => ("Criando evento…".into(), s("titulo")),
        "ms_agenda_apagar" => ("Apagando evento…".into(), String::new()),
        "todo_listar" => ("Lendo o To Do…".into(), s("lista")),
        "todo_criar" => ("Criando tarefa no To Do…".into(), s("titulo")),
        "todo_concluir" => ("Concluindo no To Do…".into(), s("titulo")),
        "onedrive_buscar" => ("Procurando no OneDrive…".into(), s("consulta")),
        _ => return None,
    })
}

pub async fn run_tool(name: &str, args: &Value, queue: &mut (dyn FnMut(&str, &str, &str) -> crate::jarvis_brain::PendingAction + Send)) -> Option<Result<String, String>> {
    let s = |k: &str| args[k].as_str().map(str::trim).filter(|v| !v.is_empty()).map(String::from);
    Some(match name {
        "outlook_search" => mail_search(&s("query").unwrap_or_default(), args["max"].as_u64().unwrap_or(10) as u32).await.map(|l| describe_mail(&l)),
        "outlook_read" => match s("id") {
            Some(id) => mail_read(&id).await,
            None => Err("Falta o id do e-mail.".into()),
        },
        "outlook_draft" => {
            let body = s("body").unwrap_or_default();
            match mail_draft(s("to").as_deref(), s("subject").as_deref(), &body, s("reply_to_id").as_deref()).await {
                Ok((id, to, subject)) if args["send"].as_bool().unwrap_or(false) => {
                    queue(SEND_KIND, &id, &format!("Enviar e-mail (Outlook) para {to} — {subject}"));
                    Ok(format!("Rascunho criado no Outlook e AGUARDANDO o usuário tocar em Permitir para enviar a {to} (assunto: {subject}). Não diga que já enviou."))
                }
                Ok((_, to, subject)) => Ok(format!("Rascunho salvo no Outlook para {to} (assunto: {subject}). Não foi enviado.")),
                Err(e) => Err(e),
            }
        }
        "ms_agenda_listar" => match (s("inicio"), s("fim")) {
            (Some(a), Some(b)) => events(&a, &b).await.map(|l| describe_events(&l)),
            _ => Err("Falta o período (inicio e fim).".into()),
        },
        "ms_agenda_criar" => match (s("titulo"), s("inicio")) {
            (Some(t), Some(i)) => event_create(&t, &i, s("fim").as_deref(), s("local").as_deref(), args["lembrete_min"].as_i64()).await,
            _ => Err("Falta o título ou o início.".into()),
        },
        "ms_agenda_apagar" => match s("id") {
            Some(id) => event_delete(&id).await,
            None => Err("Falta o id do evento.".into()),
        },
        "todo_listar" => todo_list(s("lista").as_deref()).await,
        "todo_criar" => match s("titulo") {
            Some(t) => todo_create(&t, s("prazo").as_deref(), s("lista").as_deref()).await,
            None => Err("Qual tarefa?".into()),
        },
        "todo_concluir" => match s("titulo") {
            Some(t) => todo_complete(&t, s("lista").as_deref()).await,
            None => Err("Qual tarefa?".into()),
        },
        "onedrive_buscar" => match s("consulta") {
            Some(q) => drive_search(&q).await,
            None => Err("O que procurar?".into()),
        },
        _ => return None,
    })
}

/// For the "bom dia": today's Microsoft calendar and the To Do count.
pub async fn briefing_lines() -> Vec<String> {
    if !connected() {
        return Vec::new();
    }
    let mut out = Vec::new();
    match today_events().await {
        Ok(l) if l.is_empty() => out.push("Calendário da Microsoft hoje: nenhum compromisso.".into()),
        Ok(l) => out.push(format!("Calendário da Microsoft hoje:\n{}", describe_events(&l))),
        Err(e) => out.push(format!("Calendário da Microsoft indisponível: {e}")),
    }
    if let Ok(t) = todo_list(None).await {
        if !t.starts_with("Nenhuma") {
            out.push(t);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn client_ids_are_guids() {
        assert!(valid_client_id("1b9a2c3d-4e5f-6789-abcd-ef0123456789"));
        assert!(!valid_client_id("1b9a2c3d-4e5f-6789-abcd-ef012345678"));
        assert!(!valid_client_id("meu-app"));
        assert!(!valid_client_id(""));
    }

    #[test]
    fn the_account_kind_comes_from_the_token() {
        // {"tid":"9188040d-6c67-4c5b-b112-36a304b66dad","name":"Ana"}
        let personal = format!("x.{}.y", crate::google_calendar::b64url(br#"{"tid":"9188040d-6c67-4c5b-b112-36a304b66dad","name":"Ana"}"#));
        let claims = id_claims(&personal);
        assert_eq!(claims["name"], "Ana");
        assert_eq!(account_kind(&claims), "pessoal");
        let work = format!("x.{}.y", crate::google_calendar::b64url(br#"{"tid":"72f988bf-86f1-41af-91ab-2d7cd011db47"}"#));
        assert_eq!(account_kind(&id_claims(&work)), "trabalho");
        assert_eq!(account_kind(&id_claims("nada")), "");
        assert_eq!(b64url_decode("TWFu").unwrap(), b"Man");
        assert_eq!(b64url_decode("TWE").unwrap(), b"Ma");
    }

    #[test]
    fn microsoft_errors_say_what_to_do() {
        assert!(explain_error("invalid_request", "AADSTS65001: The user or administrator has not consented").contains("administrador"));
        assert!(explain_error("unauthorized_client", "").contains("Tipos de conta"));
        assert!(explain_error("invalid_request", "AADSTS50011: The redirect URI").contains("http://localhost"));
        assert!(explain_error("invalid_grant", "").contains("Conecte de novo"));
    }

    #[test]
    fn times_go_to_utc_and_back() {
        let utc = local_to_utc("2026-12-04T15:30").unwrap();
        let back = utc_to_local(&format!("{utc}.0000000")).unwrap();
        assert_eq!(back.format("%Y-%m-%dT%H:%M").to_string(), "2026-12-04T15:30");
        assert!(local_to_utc("amanhã").is_err());
        assert_eq!(local_to_utc("2026-12-04").map(|s| utc_to_local(&s).unwrap().format("%H:%M").to_string()).unwrap(), "09:00");
    }

    #[test]
    fn recipients_are_parsed() {
        let r = recipients("ana@x.com; Bia Souza <bia@y.com>, sem-arroba");
        assert_eq!(r.len(), 2);
        assert_eq!(r[1]["emailAddress"]["address"], "bia@y.com");
    }

    #[test]
    fn events_read_from_graph() {
        let v = json!({
            "id": "E1", "subject": "Daily", "isAllDay": false, "isOnlineMeeting": true,
            "start": {"dateTime": "2026-12-04T12:00:00.0000000", "timeZone": "UTC"},
            "end": {"dateTime": "2026-12-04T12:30:00.0000000", "timeZone": "UTC"},
            "location": {"displayName": "Teams"},
            "attendees": [{"emailAddress": {"name": "Bia Souza", "address": "bia@x.com"}}, {"emailAddress": {"name": "", "address": "x@y.com"}}]
        });
        let e = event_from(&v);
        assert_eq!(e.attendees, vec!["Bia Souza"]);
        assert!(e.online && !e.all_day);
        assert_eq!(e.start.map(|s| Utc.from_local_datetime(&s).single().is_some()), Some(true));
        let d = describe_events(&[e]);
        assert!(d.starts_with("[E1] 04/12 ") && d.contains("Daily — Teams (online)"), "{d}");
        let all = event_from(&json!({"id": "E2", "subject": "Feriado", "isAllDay": true, "start": {"dateTime": "2026-12-25T00:00:00.0000000"}}));
        assert_eq!(describe_events(&[all]), "[E2] 25/12 (dia todo) Feriado");
        assert!(describe_events(&[]).starts_with("Nenhum"));
    }

    #[test]
    fn the_tab_gets_plain_data() {
        let t = todo_task(&json!({"id": "T1", "title": "Pagar boleto", "dueDateTime": {"dateTime": "2026-12-05T00:00:00.0000000", "timeZone": "UTC"}}));
        assert_eq!(t, TodoTask { id: "T1".into(), title: "Pagar boleto".into(), due: "2026-12-05".into() });
        assert_eq!(todo_task(&json!({"id": "T2", "title": "x"})).due, "");
        let v = TodoView { list_id: "L".into(), list_name: "Tarefas".into(), tasks: vec![t] };
        assert_eq!(describe_todo(&v), "Microsoft To Do — Tarefas (1):\n- Pagar boleto (até 05/12)");
        let f = drive_item(&json!({"name": "Custos.xlsx", "webUrl": "https://x", "size": 2048, "lastModifiedDateTime": "2026-12-01T12:00:00Z"}));
        assert!(!f.folder && f.modified == "01/12/2026" && f.size == 2048);
        assert!(drive_item(&json!({"name": "Docs", "folder": {}})).folder);
        let e = event_out(&event_from(&json!({"id": "E", "subject": "Feriado", "isAllDay": true, "start": {"dateTime": "2026-12-25T00:00:00.0000000"}})));
        assert_eq!((e.start.as_str(), e.all_day), ("2026-12-25T00:00", true));
    }

    #[test]
    fn mail_lines_show_what_matters() {
        let m = mail_item(&json!({"id": "M1", "subject": "Proposta", "isRead": false, "bodyPreview": "Segue a proposta", "from": {"emailAddress": {"name": "Bia", "address": "bia@x.com"}}}));
        assert_eq!(describe_mail(&[m]), "[M1] (não lido) Proposta — Bia <bia@x.com> (): Segue a proposta");
    }
}
