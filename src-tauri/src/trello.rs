//! Trello: pendências, avisos de cards vencendo, resumo diário e criar/concluir
//! cards por voz. O usuário conecta com uma API key e um token (Ajustes →
//! Trello); os dois ficam no Cofre de Credenciais do Windows, nunca em arquivo.
//!
//! A API do Trello autentica por `key`+`token` na query, não por bearer.

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use chrono::{DateTime, Local, NaiveDateTime, Timelike};
use serde::Serialize;
use serde_json::Value;
use tauri::{AppHandle, Emitter};

use crate::island::WINDOW_LABEL;
use crate::secrets;

const API: &str = "https://api.trello.com/1";
const KEY: &str = "trello-key";
const TOKEN: &str = "trello-token";
const AUTH: &str = "https://trello.com/1/authorize";

fn client() -> reqwest::Client {
    reqwest::Client::builder().timeout(Duration::from_secs(10)).build().unwrap_or_default()
}

pub fn connected() -> bool {
    secrets::present(KEY) && secrets::present(TOKEN)
}

fn creds() -> Result<(String, String), String> {
    let k = secrets::get(KEY).filter(|s| !s.trim().is_empty());
    let t = secrets::get(TOKEN).filter(|s| !s.trim().is_empty());
    match (k, t) {
        (Some(k), Some(t)) => Ok((k, t)),
        _ => Err("Trello não conectado. Conecte em Ajustes → Trello.".into()),
    }
}

/// Call with `key`+`token` appended; `params` are extra query pairs.
async fn call(method: reqwest::Method, path: &str, params: &[(&str, &str)]) -> Result<Value, String> {
    let (key, token) = creds()?;
    let mut url = reqwest::Url::parse(&format!("{API}{path}")).map_err(|e| e.to_string())?;
    {
        let mut q = url.query_pairs_mut();
        q.append_pair("key", &key).append_pair("token", &token);
        for (k, v) in params {
            q.append_pair(k, v);
        }
    }
    let res = client()
        .request(method, url)
        .send()
        .await
        .map_err(|e| format!("Trello: falha de conexão ({e})"))?;
    let status = res.status().as_u16();
    let text = res.text().await.unwrap_or_default();
    if (200..300).contains(&status) {
        return Ok(if text.trim().is_empty() { Value::Null } else { serde_json::from_str(&text).unwrap_or(Value::Null) });
    }
    if status == 401 {
        return Err("O Trello recusou a chave ou o token (401). Gere um token novo em Ajustes → Trello.".into());
    }
    Err(format!("Trello ({status}): {}", text.chars().take(200).collect::<String>()))
}

// ── Status / conexão ───────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TrelloStatus {
    /// Uma API key está guardada (pré-requisito para gerar o token).
    pub configured: bool,
    pub connected: bool,
    /// @usuário, quando conectado.
    pub user: String,
}

async fn me() -> Result<String, String> {
    let v = call(reqwest::Method::GET, "/members/me", &[("fields", "username,fullName")]).await?;
    Ok(v["username"].as_str().unwrap_or("").to_string())
}

#[tauri::command]
pub async fn trello_status() -> TrelloStatus {
    let configured = secrets::present(KEY);
    if !connected() {
        return TrelloStatus { configured, connected: false, user: String::new() };
    }
    match me().await {
        Ok(user) => TrelloStatus { configured, connected: true, user },
        Err(_) => TrelloStatus { configured, connected: false, user: String::new() },
    }
}

/// Abre a página do Trello que gera o token (pede read,write, sem expirar),
/// montada com a API key que o usuário acabou de informar. A key é guardada já
/// aqui para o `trello_connect` seguinte só precisar do token.
#[tauri::command]
pub fn trello_authorize(key: String) -> Result<String, String> {
    let key = key.trim();
    if key.is_empty() {
        return Err("Informe a API key do Trello primeiro.".into());
    }
    secrets::set(KEY, key)?;
    let mut url = reqwest::Url::parse(AUTH).map_err(|e| e.to_string())?;
    url.query_pairs_mut()
        .append_pair("key", key)
        .append_pair("name", "Jarvis")
        .append_pair("scope", "read,write")
        .append_pair("expiration", "never")
        .append_pair("response_type", "token");
    crate::jarvis_pc::jarvis_open_target(url.to_string())
}

/// Guarda key+token (a key é opcional se já foi salva no authorize) e valida.
#[tauri::command]
pub async fn trello_connect(key: Option<String>, token: String) -> Result<TrelloStatus, String> {
    if let Some(k) = key.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        secrets::set(KEY, k)?;
    }
    let token = token.trim();
    if token.is_empty() {
        return Err("Cole o token do Trello.".into());
    }
    secrets::set(TOKEN, token)?;
    match me().await {
        Ok(user) => {
            crate::log::line("trello: conectado");
            Ok(TrelloStatus { configured: true, connected: true, user })
        }
        Err(e) => {
            let _ = secrets::clear(TOKEN);
            Err(e)
        }
    }
}

#[tauri::command]
pub fn trello_disconnect() -> Result<(), String> {
    let _ = secrets::clear(TOKEN);
    secrets::clear(KEY)
}

// ── Quadros e cards ────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BoardRef {
    pub id: String,
    pub name: String,
    /// Está na lista de quadros acompanhados (ou a lista está vazia = todos).
    pub watched: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Card {
    pub id: String,
    pub name: String,
    /// RFC 3339, ou vazio quando o card não tem prazo.
    pub due: String,
    pub due_complete: bool,
    pub board: String,
    pub board_id: String,
    pub url: String,
}

/// id → nome dos quadros abertos do usuário.
async fn board_names() -> Result<HashMap<String, String>, String> {
    let v = call(reqwest::Method::GET, "/members/me/boards", &[("fields", "name"), ("filter", "open")]).await?;
    Ok(v.as_array()
        .map(|a| {
            a.iter()
                .filter_map(|b| Some((b["id"].as_str()?.to_string(), b["name"].as_str().unwrap_or("").to_string())))
                .collect()
        })
        .unwrap_or_default())
}

#[tauri::command]
pub async fn trello_boards() -> Result<Vec<BoardRef>, String> {
    let watch = crate::settings::load().jarvis_trello_watch;
    let all_watched = watch.is_empty();
    let names = board_names().await?;
    let mut out: Vec<BoardRef> = names
        .into_iter()
        .map(|(id, name)| {
            let watched = all_watched || watch.iter().any(|w| w == &id);
            BoardRef { id, name, watched }
        })
        .collect();
    out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    Ok(out)
}

/// Só os quadros acompanhados devem passar? (lista vazia = todos.)
fn is_watched(board_id: &str, watch: &[String]) -> bool {
    watch.is_empty() || watch.iter().any(|w| w == board_id)
}

/// Os cards abertos atribuídos ao usuário, nos quadros acompanhados — as
/// pendências. Ordenados: com prazo primeiro (mais cedo antes), depois o resto.
pub async fn open_cards() -> Result<Vec<Card>, String> {
    let watch = crate::settings::load().jarvis_trello_watch;
    let names = board_names().await.unwrap_or_default();
    let v = call(
        reqwest::Method::GET,
        "/members/me/cards",
        &[("fields", "name,due,dueComplete,idBoard,url")],
    )
    .await?;
    let mut cards: Vec<Card> = v
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|c| {
                    let board_id = c["idBoard"].as_str()?.to_string();
                    if !is_watched(&board_id, &watch) {
                        return None;
                    }
                    Some(Card {
                        id: c["id"].as_str()?.to_string(),
                        name: c["name"].as_str().unwrap_or("(sem título)").to_string(),
                        due: c["due"].as_str().unwrap_or("").to_string(),
                        due_complete: c["dueComplete"].as_bool().unwrap_or(false),
                        board: names.get(&board_id).cloned().unwrap_or_default(),
                        board_id,
                        url: c["url"].as_str().unwrap_or("").to_string(),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    cards.sort_by(|a, b| sort_key(a).cmp(&sort_key(b)));
    Ok(cards)
}

/// Ordena: card com prazo (data) antes de card sem prazo.
fn sort_key(c: &Card) -> (u8, String) {
    if c.due.is_empty() {
        (1, c.name.to_lowercase())
    } else {
        (0, c.due.clone())
    }
}

#[tauri::command]
pub async fn trello_pending() -> Result<Vec<Card>, String> {
    open_cards().await
}

/// A primeira lista de um quadro, preferindo uma de entrada ("a fazer", "to
/// do", "backlog", "pendente"); id da lista.
async fn entry_list(board_id: &str) -> Result<String, String> {
    let v = call(reqwest::Method::GET, &format!("/boards/{board_id}/lists"), &[("fields", "name")]).await?;
    let lists = v.as_array().cloned().unwrap_or_default();
    if lists.is_empty() {
        return Err("O quadro não tem listas para criar o card.".into());
    }
    const WANT: [&str; 6] = ["a fazer", "to do", "todo", "backlog", "pendente", "pendências"];
    for l in &lists {
        let name = l["name"].as_str().unwrap_or("").to_lowercase();
        if WANT.iter().any(|w| name.contains(w)) {
            if let Some(id) = l["id"].as_str() {
                return Ok(id.to_string());
            }
        }
    }
    lists[0]["id"].as_str().map(str::to_string).ok_or_else(|| "Lista inválida.".into())
}

/// Qual quadro recebe um card novo: o pedido, senão o padrão das Ajustes,
/// senão o primeiro acompanhado, senão o primeiro quadro.
async fn target_board(board_id: Option<&str>) -> Result<String, String> {
    if let Some(b) = board_id.filter(|b| !b.is_empty()) {
        return Ok(b.to_string());
    }
    let cfg = crate::settings::load();
    if !cfg.jarvis_trello_default_board.trim().is_empty() {
        return Ok(cfg.jarvis_trello_default_board);
    }
    let names = board_names().await?;
    if let Some(first_watched) = cfg.jarvis_trello_watch.iter().find(|w| names.contains_key(*w)) {
        return Ok(first_watched.clone());
    }
    names.into_keys().next().ok_or_else(|| "Nenhum quadro no Trello.".into())
}

/// Cria um card. `due` é horário local "AAAA-MM-DDTHH:MM" (ou vazio).
pub async fn create(name: &str, due: Option<&str>, board_id: Option<&str>) -> Result<Card, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Diga o que anotar no card.".into());
    }
    let board = target_board(board_id).await?;
    let list = entry_list(&board).await?;
    let mut params: Vec<(&str, &str)> = vec![("idList", list.as_str()), ("name", name)];
    let due_rfc;
    if let Some(d) = due.map(str::trim).filter(|d| !d.is_empty()) {
        due_rfc = crate::google_calendar::local_to_rfc3339(d)?;
        params.push(("due", due_rfc.as_str()));
    }
    let v = call(reqwest::Method::POST, "/cards", &params).await?;
    let names = board_names().await.unwrap_or_default();
    let board_id = v["idBoard"].as_str().unwrap_or(&board).to_string();
    Ok(Card {
        id: v["id"].as_str().unwrap_or("").to_string(),
        name: v["name"].as_str().unwrap_or(name).to_string(),
        due: v["due"].as_str().unwrap_or("").to_string(),
        due_complete: false,
        board: names.get(&board_id).cloned().unwrap_or_default(),
        board_id,
        url: v["url"].as_str().unwrap_or("").to_string(),
    })
}

/// Acha o card aberto cujo nome mais combina com `query` (contém a busca; o
/// mais curto ganha, por ser o mais específico).
pub async fn find_card(query: &str) -> Result<Card, String> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return Err("Diga qual card concluir.".into());
    }
    let cards = open_cards().await?;
    cards
        .into_iter()
        .filter(|c| c.name.to_lowercase().contains(&q))
        .min_by_key(|c| c.name.len())
        .ok_or_else(|| format!("Não achei um card com \"{query}\" nas suas pendências."))
}

/// Conclui um card: marca o prazo como cumprido e arquiva (sai das pendências).
pub async fn complete(query: &str) -> Result<String, String> {
    let card = find_card(query).await?;
    call(
        reqwest::Method::PUT,
        &format!("/cards/{}", card.id),
        &[("dueComplete", "true"), ("closed", "true")],
    )
    .await?;
    Ok(card.name)
}

// ── Tarefas de reunião (organizadas) ───────────────────────────────────────────

/// Uma tarefa de reunião a virar card (ou item de checklist).
#[derive(Debug, Clone, Default)]
pub struct MeetingTaskIn {
    pub name: String,
    pub owner: String,
    /// "AAAA-MM-DD" ou vazio.
    pub due: String,
    /// O trecho da conversa de onde a tarefa saiu.
    pub quote: String,
}

/// A reunião de onde as tarefas vieram (vai na descrição dos cards).
#[derive(Debug, Clone, Default)]
pub struct MeetingCtx {
    pub title: String,
    /// "dd/mm/aaaa".
    pub date: String,
    pub summary: String,
    pub decisions: Vec<String>,
    /// O card da reunião (modo checklist), se já criado antes.
    pub card_id: String,
}

/// O que foi criado: a URL de cada tarefa (na ordem) e o card da reunião.
#[derive(Debug, Clone, Default)]
pub struct MeetingCardsOut {
    pub urls: Vec<String>,
    pub card_id: String,
    pub card_url: String,
    /// Quantos cards novos (os repetidos só ganham o link do que já existia).
    pub created: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ListRef {
    pub id: String,
    pub name: String,
}

/// As listas abertas de um quadro (para escolher onde as tarefas entram).
#[tauri::command]
pub async fn trello_lists(board_id: String) -> Result<Vec<ListRef>, String> {
    let board = target_board(Some(&board_id)).await?;
    let v = call(reqwest::Method::GET, &format!("/boards/{board}/lists"), &[("fields", "name"), ("filter", "open")]).await?;
    Ok(v.as_array()
        .map(|a| a.iter().filter_map(|l| Some(ListRef { id: l["id"].as_str()?.to_string(), name: l["name"].as_str().unwrap_or("").to_string() })).collect())
        .unwrap_or_default())
}

/// Minúsculas, sem acentos nem pontuação, espaços simples (para comparar nomes).
pub fn fold_name(s: &str) -> String {
    let mapped: String = s
        .to_lowercase()
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            c if c.is_alphanumeric() => c,
            _ => ' ',
        })
        .collect();
    mapped.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Um membro do quadro: (id, nome completo, usuário).
pub type Member = (String, String, String);

/// Quem do quadro é o responsável dito na reunião. "Você"/"eu" é o próprio
/// usuário (`me`); senão o nome completo, o primeiro nome ou o @usuário.
pub fn match_member(owner: &str, members: &[Member], me: Option<&str>) -> Option<String> {
    let o = fold_name(owner);
    if o.is_empty() {
        return None;
    }
    if ["voce", "eu", "eu mesmo", "eu mesma", "comigo"].contains(&o.as_str()) {
        return me.map(str::to_string);
    }
    let first = o.split(' ').next().unwrap_or("");
    // Exato primeiro (nome completo ou usuário), depois o primeiro nome, se só um bate.
    if let Some(m) = members.iter().find(|(_, full, user)| fold_name(full) == o || fold_name(user) == o) {
        return Some(m.0.clone());
    }
    let by_first: Vec<&Member> = members.iter().filter(|(_, full, _)| fold_name(full).split(' ').next() == Some(first)).collect();
    (by_first.len() == 1).then(|| by_first[0].0.clone())
}

/// "2026-12-04" → "04/12/2026" (ou vazio).
fn br_date(d: &str) -> String {
    chrono::NaiveDate::parse_from_str(d.trim(), "%Y-%m-%d").map(|d| d.format("%d/%m/%Y").to_string()).unwrap_or_default()
}

/// A descrição de um card de tarefa: de qual reunião veio, responsável, prazo e o trecho.
pub fn task_desc(t: &MeetingTaskIn, ctx: &MeetingCtx) -> String {
    let mut s = format!("**Reunião:** {}", ctx.title);
    if !ctx.date.is_empty() {
        s.push_str(&format!(" — {}", ctx.date));
    }
    s.push('\n');
    if !t.owner.trim().is_empty() {
        s.push_str(&format!("**Responsável:** {}\n", t.owner.trim()));
    }
    let due = br_date(&t.due);
    if !due.is_empty() {
        s.push_str(&format!("**Prazo:** {due}\n"));
    }
    let q = t.quote.trim();
    if !q.is_empty() {
        let q: String = q.chars().take(400).collect();
        s.push_str(&format!("\n> {q}\n"));
    }
    s.push_str("\n_Criado pelo Jarvis a partir da reunião._");
    s
}

/// A descrição do card da reunião (modo checklist): resumo e decisões.
pub fn meeting_desc(ctx: &MeetingCtx) -> String {
    let mut s = String::new();
    if !ctx.date.is_empty() {
        s.push_str(&format!("**Data:** {}\n\n", ctx.date));
    }
    if !ctx.summary.trim().is_empty() {
        s.push_str(&format!("**Resumo**\n{}\n", ctx.summary.trim().chars().take(1500).collect::<String>()));
    }
    if !ctx.decisions.is_empty() {
        s.push_str("\n**Decisões**\n");
        for d in ctx.decisions.iter().take(15) {
            s.push_str(&format!("- {d}\n"));
        }
    }
    s.push_str("\n_Criado pelo Jarvis a partir da reunião._");
    s
}

/// Item de checklist: "Revisar o login — Bia (até 04/12)".
pub fn check_item(t: &MeetingTaskIn) -> String {
    let mut s = t.name.trim().to_string();
    if !t.owner.trim().is_empty() {
        s.push_str(&format!(" — {}", t.owner.trim()));
    }
    let due = br_date(&t.due);
    if !due.is_empty() {
        s.push_str(&format!(" (até {})", &due[..5]));
    }
    s
}

/// O id da etiqueta `name` no quadro, criando-a se não existir.
async fn ensure_label(board: &str, name: &str, color: &str) -> Option<String> {
    let v = call(reqwest::Method::GET, &format!("/boards/{board}/labels"), &[("fields", "name,color"), ("limit", "200")]).await.ok()?;
    let want = fold_name(name);
    if let Some(id) = v.as_array().and_then(|a| a.iter().find(|l| fold_name(l["name"].as_str().unwrap_or("")) == want)).and_then(|l| l["id"].as_str()) {
        return Some(id.to_string());
    }
    let v = call(reqwest::Method::POST, "/labels", &[("name", name), ("color", color), ("idBoard", board)]).await.ok()?;
    v["id"].as_str().map(str::to_string)
}

async fn board_members(board: &str) -> Vec<Member> {
    let Ok(v) = call(reqwest::Method::GET, &format!("/boards/{board}/members"), &[("fields", "fullName,username")]).await else { return Vec::new() };
    v.as_array()
        .map(|a| {
            a.iter()
                .filter_map(|m| Some((m["id"].as_str()?.to_string(), m["fullName"].as_str().unwrap_or("").to_string(), m["username"].as_str().unwrap_or("").to_string())))
                .collect()
        })
        .unwrap_or_default()
}

async fn my_id() -> Option<String> {
    let v = call(reqwest::Method::GET, "/members/me", &[("fields", "id")]).await.ok()?;
    v["id"].as_str().map(str::to_string)
}

/// Cards abertos da lista: nome normalizado → URL (para não repetir).
async fn list_cards(list: &str) -> HashMap<String, String> {
    let Ok(v) = call(reqwest::Method::GET, &format!("/lists/{list}/cards"), &[("fields", "name,url")]).await else { return HashMap::new() };
    v.as_array()
        .map(|a| a.iter().filter_map(|c| Some((fold_name(c["name"].as_str()?), c["url"].as_str().unwrap_or("").to_string()))).collect())
        .unwrap_or_default()
}

fn due_param(due: &str) -> Option<String> {
    let d = due.trim();
    chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d").ok()?;
    crate::google_calendar::local_to_rfc3339(&format!("{d}T18:00")).ok()
}

/// Cria as tarefas de uma reunião no Trello, organizadas.
/// - `mode` "cards": um card por tarefa, com descrição (reunião, responsável,
///   prazo, trecho), etiqueta "Reunião", membro responsável quando achado e
///   prazo; uma tarefa que já tem card igual na lista não é repetida.
/// - `mode` "checklist": um card da reunião (resumo e decisões) com as
///   tarefas numa checklist "Tarefas".
pub async fn meeting_cards(tasks: &[MeetingTaskIn], ctx: &MeetingCtx, mode: &str, board_id: &str, list_id: &str) -> Result<MeetingCardsOut, String> {
    let board = target_board(Some(board_id)).await?;
    let list = if list_id.trim().is_empty() { entry_list(&board).await? } else { list_id.trim().to_string() };
    let label = ensure_label(&board, "Reunião", "blue").await;
    let mut out = MeetingCardsOut::default();

    if mode == "checklist" {
        let (card_id, card_url) = if ctx.card_id.is_empty() {
            let name = if ctx.date.len() >= 5 { format!("Reunião: {} ({})", ctx.title, &ctx.date[..5]) } else { format!("Reunião: {}", ctx.title) };
            let desc = meeting_desc(ctx);
            let mut p: Vec<(&str, &str)> = vec![("idList", list.as_str()), ("name", name.as_str()), ("desc", desc.as_str()), ("pos", "top")];
            if let Some(l) = &label {
                p.push(("idLabels", l.as_str()));
            }
            let v = call(reqwest::Method::POST, "/cards", &p).await?;
            out.created = 1;
            (v["id"].as_str().unwrap_or("").to_string(), v["url"].as_str().unwrap_or("").to_string())
        } else {
            let v = call(reqwest::Method::GET, &format!("/cards/{}", ctx.card_id), &[("fields", "url")]).await?;
            (ctx.card_id.clone(), v["url"].as_str().unwrap_or("").to_string())
        };
        if card_id.is_empty() {
            return Err("O Trello não devolveu o card da reunião.".into());
        }
        // A checklist "Tarefas" do card (a que existe, ou uma nova).
        let lists = call(reqwest::Method::GET, &format!("/cards/{card_id}/checklists"), &[("fields", "name")]).await.unwrap_or(Value::Null);
        let existing = lists.as_array().and_then(|a| a.iter().find(|c| c["name"].as_str() == Some("Tarefas"))).and_then(|c| c["id"].as_str()).map(str::to_string);
        let checklist = match existing {
            Some(id) => id,
            None => call(reqwest::Method::POST, &format!("/cards/{card_id}/checklists"), &[("name", "Tarefas")]).await?["id"].as_str().unwrap_or("").to_string(),
        };
        for t in tasks {
            let item = check_item(t);
            call(reqwest::Method::POST, &format!("/checklists/{checklist}/checkItems"), &[("name", item.as_str())]).await?;
            out.urls.push(card_url.clone());
        }
        out.card_id = card_id;
        out.card_url = card_url;
        return Ok(out);
    }

    let members = board_members(&board).await;
    let me = my_id().await;
    let mut have = list_cards(&list).await;
    for t in tasks {
        let key = fold_name(&t.name);
        if let Some(url) = have.get(&key) {
            out.urls.push(url.clone());
            continue;
        }
        let desc = task_desc(t, ctx);
        let due = due_param(&t.due);
        let member = match_member(&t.owner, &members, me.as_deref());
        let mut p: Vec<(&str, &str)> = vec![("idList", list.as_str()), ("name", t.name.trim()), ("desc", desc.as_str()), ("pos", "bottom")];
        if let Some(l) = &label {
            p.push(("idLabels", l.as_str()));
        }
        if let Some(d) = &due {
            p.push(("due", d.as_str()));
        }
        if let Some(m) = &member {
            p.push(("idMembers", m.as_str()));
        }
        let v = call(reqwest::Method::POST, "/cards", &p).await?;
        let url = v["url"].as_str().unwrap_or("").to_string();
        have.insert(key, url.clone());
        out.urls.push(url);
        out.created += 1;
    }
    Ok(out)
}

// ── O quadro inteiro (aba Trello) ──────────────────────────────────────────────

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BoardLabel {
    pub name: String,
    /// Cor do Trello ("green", "red_dark", "sky_light"…), ou vazio.
    pub color: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BoardCard {
    pub id: String,
    pub name: String,
    pub due: String,
    pub due_complete: bool,
    pub pos: f64,
    pub url: String,
    pub labels: Vec<BoardLabel>,
    /// Iniciais dos membros do card.
    pub members: Vec<String>,
    pub has_desc: bool,
    pub comments: u64,
    pub check_items: u64,
    pub check_done: u64,
    pub attachments: u64,
    /// Capa colorida do card ("" = sem capa).
    pub cover: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BoardList {
    pub id: String,
    pub name: String,
    pub cards: Vec<BoardCard>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BoardView {
    pub id: String,
    pub name: String,
    pub url: String,
    /// Cor de fundo do quadro (#hex) ou vazio.
    pub bg_color: String,
    /// Imagem de fundo (a menor versão boa), ou vazio.
    pub bg_image: String,
    pub lists: Vec<BoardList>,
}

/// A imagem de fundo numa largura boa para a aba (≈1280px), senão a original.
fn bg_image(prefs: &Value) -> String {
    if let Some(scaled) = prefs["backgroundImageScaled"].as_array() {
        if let Some(best) = scaled
            .iter()
            .filter(|s| s["width"].as_u64().unwrap_or(0) >= 960)
            .min_by_key(|s| s["width"].as_u64().unwrap_or(u64::MAX))
            .or_else(|| scaled.last())
        {
            if let Some(u) = best["url"].as_str() {
                return u.to_string();
            }
        }
    }
    prefs["backgroundImage"].as_str().unwrap_or("").to_string()
}

fn board_card(c: &Value, initials: &HashMap<String, String>) -> Option<BoardCard> {
    let b = &c["badges"];
    Some(BoardCard {
        id: c["id"].as_str()?.to_string(),
        name: c["name"].as_str().unwrap_or("").to_string(),
        due: c["due"].as_str().unwrap_or("").to_string(),
        due_complete: c["dueComplete"].as_bool().unwrap_or(false),
        pos: c["pos"].as_f64().unwrap_or(0.0),
        url: c["url"].as_str().unwrap_or("").to_string(),
        labels: c["labels"]
            .as_array()
            .map(|a| {
                a.iter()
                    .map(|l| BoardLabel {
                        name: l["name"].as_str().unwrap_or("").to_string(),
                        color: l["color"].as_str().unwrap_or("").to_string(),
                    })
                    .collect()
            })
            .unwrap_or_default(),
        members: c["idMembers"]
            .as_array()
            .map(|a| a.iter().filter_map(|m| initials.get(m.as_str()?).cloned()).collect())
            .unwrap_or_default(),
        has_desc: b["description"].as_bool().unwrap_or(false),
        comments: b["comments"].as_u64().unwrap_or(0),
        check_items: b["checkItems"].as_u64().unwrap_or(0),
        check_done: b["checkItemsChecked"].as_u64().unwrap_or(0),
        attachments: b["attachments"].as_u64().unwrap_or(0),
        cover: c["cover"]["color"].as_str().unwrap_or("").to_string(),
    })
}

/// O quadro pedido (ou o padrão / o primeiro acompanhado), com listas e cards.
#[tauri::command]
pub async fn trello_board(board_id: Option<String>) -> Result<BoardView, String> {
    let id = target_board(board_id.as_deref()).await?;
    let board = call(reqwest::Method::GET, &format!("/boards/{id}"), &[("fields", "name,url,prefs")]).await?;
    let members = call(reqwest::Method::GET, &format!("/boards/{id}/members"), &[("fields", "initials")]).await.unwrap_or(Value::Null);
    let initials: HashMap<String, String> = members
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|m| Some((m["id"].as_str()?.to_string(), m["initials"].as_str().unwrap_or("?").to_string())))
                .collect()
        })
        .unwrap_or_default();
    let lists = call(
        reqwest::Method::GET,
        &format!("/boards/{id}/lists"),
        &[
            ("filter", "open"),
            ("fields", "name,pos"),
            ("cards", "open"),
            ("card_fields", "name,due,dueComplete,pos,url,labels,idMembers,badges,cover"),
        ],
    )
    .await?;
    let lists = lists
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|l| {
                    let mut cards: Vec<BoardCard> = l["cards"]
                        .as_array()
                        .map(|cs| cs.iter().filter_map(|c| board_card(c, &initials)).collect())
                        .unwrap_or_default();
                    cards.sort_by(|a, b| a.pos.partial_cmp(&b.pos).unwrap_or(std::cmp::Ordering::Equal));
                    Some(BoardList { id: l["id"].as_str()?.to_string(), name: l["name"].as_str().unwrap_or("").to_string(), cards })
                })
                .collect()
        })
        .unwrap_or_default();
    let prefs = &board["prefs"];
    Ok(BoardView {
        id,
        name: board["name"].as_str().unwrap_or("").to_string(),
        url: board["url"].as_str().unwrap_or("").to_string(),
        bg_color: prefs["backgroundColor"].as_str().unwrap_or("").to_string(),
        bg_image: bg_image(prefs),
        lists,
    })
}

/// Move um card para outra lista (ou outra posição). `pos` é "top", "bottom"
/// ou um número do Trello.
#[tauri::command]
pub async fn trello_move(card_id: String, list_id: String, pos: String) -> Result<(), String> {
    call(reqwest::Method::PUT, &format!("/cards/{card_id}"), &[("idList", list_id.as_str()), ("pos", pos.as_str())]).await?;
    Ok(())
}

/// Adiciona um card no fim de uma lista.
#[tauri::command]
pub async fn trello_add_card(list_id: String, name: String) -> Result<(), String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Escreva o título do cartão.".into());
    }
    call(reqwest::Method::POST, "/cards", &[("idList", list_id.as_str()), ("name", name), ("pos", "bottom")]).await?;
    Ok(())
}

/// Marca/desmarca o prazo como concluído.
#[tauri::command]
pub async fn trello_set_done(card_id: String, done: bool) -> Result<(), String> {
    call(reqwest::Method::PUT, &format!("/cards/{card_id}"), &[("dueComplete", if done { "true" } else { "false" })]).await?;
    Ok(())
}

/// Arquiva um card (sai do quadro).
#[tauri::command]
pub async fn trello_archive(card_id: String) -> Result<(), String> {
    call(reqwest::Method::PUT, &format!("/cards/{card_id}"), &[("closed", "true")]).await?;
    Ok(())
}

// ── Texto para a voz ────────────────────────────────────────────────────────────

/// "venceu", "vence hoje às 14:00", "vence amanhã", "vence em 20/11".
fn due_phrase(due: &str, now: NaiveDateTime) -> String {
    let Some(dt) = parse_due(due) else { return String::new() };
    if dt < now {
        return "venceu".into();
    }
    let today = now.date();
    if dt.date() == today {
        format!("vence hoje às {}", dt.format("%H:%M"))
    } else if dt.date() == today.succ_opt().unwrap_or(today) {
        format!("vence amanhã às {}", dt.format("%H:%M"))
    } else {
        format!("vence em {}", dt.format("%d/%m"))
    }
}

/// Resumo falado das pendências (as 3 mais urgentes com prazo).
pub fn summary(cards: &[Card], now: NaiveDateTime) -> String {
    let open: Vec<&Card> = cards.iter().filter(|c| !c.due_complete).collect();
    if open.is_empty() {
        return "Sem pendências no Trello.".into();
    }
    let with_due: Vec<&&Card> = open.iter().filter(|c| !c.due.is_empty()).collect();
    let n = open.len();
    let head = if n == 1 { "Você tem 1 pendência no Trello".to_string() } else { format!("Você tem {n} pendências no Trello") };
    if with_due.is_empty() {
        return format!("{head}.");
    }
    let urgent: Vec<String> = with_due
        .iter()
        .take(3)
        .map(|c| format!("{} ({})", c.name, due_phrase(&c.due, now)))
        .collect();
    format!("{head}. As mais urgentes: {}.", urgent.join("; "))
}

fn parse_due(due: &str) -> Option<NaiveDateTime> {
    DateTime::parse_from_rfc3339(due).ok().map(|d| d.with_timezone(&Local).naive_local())
}

// ── Avisos (poller) ─────────────────────────────────────────────────────────────

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct SayEvent {
    title: String,
    body: String,
    alarm: bool,
}

/// Avisa no notch: cards vencendo, resumo diário e card novo atribuído a você.
pub fn spawn(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        use std::time::Instant;
        let mut fired: HashSet<String> = HashSet::new();
        let mut seen: Option<HashSet<String>> = None; // None = ainda não semeado
        let mut summarized = String::new(); // data do último resumo
        let mut cards: Vec<Card> = Vec::new();
        let mut fetched: Option<Instant> = None;
        loop {
            tokio::time::sleep(Duration::from_secs(90)).await;
            if !connected() || crate::integrations::PAUSED.load(std::sync::atomic::Ordering::Relaxed) {
                continue;
            }
            let now = Local::now().naive_local();
            // Recarrega os cards no máximo a cada 5 min.
            if fetched.is_none_or(|t| t.elapsed() > Duration::from_secs(300)) {
                match open_cards().await {
                    Ok(list) => cards = list,
                    Err(_) => continue,
                }
                fetched = Some(Instant::now());
            }

            let quiet = crate::dnd::quiet().await;
            let cfg = crate::settings::load();

            // 1) Cards vencendo (prazo chegou e ainda não concluído).
            for c in &cards {
                if c.due_complete || c.due.is_empty() {
                    continue;
                }
                let Some(due) = parse_due(&c.due) else { continue };
                let key = format!("due|{}|{}", c.id, c.due);
                if !fired.contains(&key) && crate::alerts::due(due, now) {
                    fired.insert(key);
                    let body = format!("Trello · {}", due_phrase(&c.due, now));
                    emit_or_hold(&app, &quiet, &c.name, &body);
                }
            }

            // 2) Card novo atribuído a você (depois da primeira leitura).
            let ids: HashSet<String> = cards.iter().map(|c| c.id.clone()).collect();
            match &seen {
                None => seen = Some(ids),
                Some(prev) => {
                    let news: Vec<&Card> = cards.iter().filter(|c| !prev.contains(&c.id)).collect();
                    if !news.is_empty() && quiet.is_none() {
                        for c in &news {
                            say(&app, &format!("Novo card no Trello: {}.", c.name));
                        }
                        seen = Some(ids);
                    } else if news.is_empty() {
                        seen = Some(ids);
                    }
                    // Em silêncio com cards novos: não marca como visto; tenta de novo depois.
                }
            }

            // 3) Resumo diário de manhã (depois das 8h), uma vez por dia.
            let today = now.format("%Y-%m-%d").to_string();
            if cfg.jarvis_trello_summary && now.hour() >= 8 && summarized != today && quiet.is_none() {
                let text = summary(&cards, now);
                if !text.starts_with("Sem pendências") {
                    say(&app, &text);
                }
                summarized = today;
            }

            if fired.len() > 2000 {
                fired.clear();
            }
        }
    });
}

fn emit_or_hold(app: &AppHandle, quiet: &Option<&'static str>, title: &str, body: &str) {
    crate::log::line(format!("trello: {} ({})", crate::log::private(title), crate::log::private(body)));
    if let Some(why) = quiet {
        crate::dnd::hold_alert(&format!("{title}, {body}"), why);
        return;
    }
    let _ = app.emit_to(WINDOW_LABEL, "jarvis-alert", SayEvent { title: title.into(), body: body.into(), alarm: false });
}

fn say(app: &AppHandle, msg: &str) {
    crate::log::line(format!("trello: {}", crate::log::private(msg)));
    let _ = app.emit_to(WINDOW_LABEL, "jarvis-say", msg.to_string());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(s: &str) -> NaiveDateTime {
        NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M").unwrap()
    }
    fn card(name: &str, due: &str) -> Card {
        Card {
            id: name.into(),
            name: name.into(),
            due: due.into(),
            due_complete: false,
            board: "Projetos".into(),
            board_id: "b".into(),
            url: String::new(),
        }
    }

    #[test]
    fn summary_counts_and_lists_the_urgent_ones() {
        let now = at("2026-11-29 09:00");
        assert_eq!(super::summary(&[], now), "Sem pendências no Trello.");
        let one = vec![card("Pagar conta", "")];
        assert_eq!(super::summary(&one, now), "Você tem 1 pendência no Trello.");
        let many = vec![
            card("Entregar relatório", "2026-11-29T14:00:00-03:00"),
            card("Revisar PR", "2026-11-30T10:00:00-03:00"),
            card("Comprar café", ""),
        ];
        let s = super::summary(&many, now);
        assert!(s.starts_with("Você tem 3 pendências no Trello."), "{s}");
        assert!(s.contains("Entregar relatório (vence hoje às 14:00)"), "{s}");
    }

    #[test]
    fn due_phrases_read_naturally() {
        let now = at("2026-11-29 09:00");
        assert_eq!(super::due_phrase("2026-11-29T08:00:00-03:00", now), "venceu");
        assert_eq!(super::due_phrase("2026-11-29T14:00:00-03:00", now), "vence hoje às 14:00");
        assert_eq!(super::due_phrase("2026-11-30T10:00:00-03:00", now), "vence amanhã às 10:00");
        assert_eq!(super::due_phrase("2026-12-05T10:00:00-03:00", now), "vence em 05/12");
    }

    #[test]
    fn meeting_owners_match_board_members() {
        let members: Vec<Member> = vec![
            ("1".into(), "Beatriz Souza".into(), "biasouza".into()),
            ("2".into(), "João Lima".into(), "jlima".into()),
            ("3".into(), "João Pedro".into(), "jp".into()),
        ];
        assert_eq!(match_member("Bia Souza", &members, None), None);
        assert_eq!(match_member("beatriz", &members, None), Some("1".into()));
        assert_eq!(match_member("Beatriz Souza", &members, None), Some("1".into()));
        assert_eq!(match_member("jlima", &members, None), Some("2".into()));
        assert_eq!(match_member("João", &members, None), None, "two Joãos: no guess");
        assert_eq!(match_member("Você", &members, Some("me")), Some("me".into()));
        assert_eq!(match_member("", &members, Some("me")), None);
    }

    #[test]
    fn meeting_cards_say_where_they_came_from() {
        let ctx = MeetingCtx { title: "Planejamento".into(), date: "03/12/2026".into(), summary: "Falamos do app.".into(), decisions: vec!["Lançar sexta".into()], ..Default::default() };
        let t = MeetingTaskIn { name: "Revisar o login".into(), owner: "Bia".into(), due: "2026-12-04".into(), quote: "Bia, revisa o login até quinta".into() };
        let d = task_desc(&t, &ctx);
        assert!(d.starts_with("**Reunião:** Planejamento — 03/12/2026
"), "{d}");
        assert!(d.contains("**Responsável:** Bia
**Prazo:** 04/12/2026
"), "{d}");
        assert!(d.contains("> Bia, revisa o login até quinta"), "{d}");
        assert_eq!(check_item(&t), "Revisar o login — Bia (até 04/12)");
        let md = meeting_desc(&ctx);
        assert!(md.contains("**Resumo**
Falamos do app.") && md.contains("- Lançar sexta"), "{md}");
        assert_eq!(fold_name("  Revisar o LOGIN! "), "revisar o login");
        assert_eq!(due_param("sexta"), None);
    }

    #[test]
    fn pending_sorts_dated_before_undated() {
        let mut v = vec![card("sem prazo", ""), card("com prazo", "2026-12-01T10:00:00-03:00")];
        v.sort_by(|a, b| super::sort_key(a).cmp(&super::sort_key(b)));
        assert_eq!(v[0].name, "com prazo");
    }
}
