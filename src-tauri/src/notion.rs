//! Notion: procurar, ler, criar e anotar páginas por voz; tarefas de um banco
//! do Notion; o resumo das reuniões numa página; a aba Notion.
//!
//! Conexão: uma integração interna (notion.so/profile/integrations) — o token
//! fica no Cofre de Credenciais do Windows. O Notion só mostra à integração o
//! que o usuário compartilhar com ela (página → ••• → Conexões → Jarvis).
//!
//! API versão 2026-12-01: o conteúdo das páginas é lido e escrito em Markdown
//! (`/pages/{id}/markdown`); busca e consulta de banco devolvem só o título
//! das páginas a menos que se peçam as outras propriedades (`filter_properties`).

use std::time::Duration;

use serde::Serialize;
use serde_json::{json, Value};

use crate::secrets;

const API: &str = "https://api.notion.com/v1";
const VERSION: &str = "2026-12-01";
const TOKEN: &str = "notion-token";

fn client() -> reqwest::Client {
    reqwest::Client::builder().timeout(Duration::from_secs(20)).build().unwrap_or_default()
}

pub fn connected() -> bool {
    secrets::present(TOKEN)
}

fn token() -> Result<String, String> {
    secrets::get(TOKEN).filter(|t| !t.trim().is_empty()).ok_or_else(|| "Notion não conectado. Conecte em Ajustes → Pastas e integrações → Notion.".to_string())
}

/// The error the Notion API sent, in words the user can act on.
pub fn explain(status: u16, code: &str, message: &str) -> String {
    match (status, code) {
        (401, _) | (_, "unauthorized") => "O Notion recusou o token (401). Confira o token da integração em Ajustes → Notion.".into(),
        (404, _) | (_, "object_not_found") => {
            "Não achei no Notion — ou não existe, ou a página não foi compartilhada com a integração do Jarvis (na página: ••• → Conexões → escolha a integração).".into()
        }
        (403, _) | (_, "restricted_resource") => "A integração do Jarvis não tem permissão para isso no Notion (confira as permissões da integração: ler, inserir e atualizar conteúdo).".into(),
        (429, _) | (_, "rate_limited") => "O Notion pediu para ir mais devagar. Tente de novo em alguns segundos.".into(),
        (400, _) => format!("O Notion não aceitou o pedido: {message}"),
        _ => format!("Notion ({status}): {}", message.chars().take(200).collect::<String>()),
    }
}

async fn send(method: reqwest::Method, path: &str, query: &[(String, String)], body: Option<&Value>, token: &str) -> Result<Value, String> {
    for attempt in 0..2 {
        let mut req = client()
            .request(method.clone(), format!("{API}{path}"))
            .bearer_auth(token)
            .header("Notion-Version", VERSION)
            .query(query);
        if let Some(b) = body {
            req = req.json(b);
        }
        let res = req.send().await.map_err(|e| format!("Notion: falha de conexão ({e})"))?;
        let status = res.status().as_u16();
        let wait = res.headers().get("retry-after").and_then(|v| v.to_str().ok()).and_then(|v| v.parse::<u64>().ok()).unwrap_or(1);
        let text = res.text().await.unwrap_or_default();
        if (200..300).contains(&status) {
            return Ok(serde_json::from_str(&text).unwrap_or(Value::Null));
        }
        // One quiet retry when the Notion asks to slow down (a few seconds at most).
        if (status == 429 || status == 529) && attempt == 0 && wait <= 5 {
            tokio::time::sleep(Duration::from_secs(wait)).await;
            continue;
        }
        let v: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
        return Err(explain(status, v["code"].as_str().unwrap_or(""), v["message"].as_str().unwrap_or(&text)));
    }
    Err("O Notion está ocupado. Tente de novo em instantes.".into())
}

async fn call(method: reqwest::Method, path: &str, query: &[(String, String)], body: Option<&Value>) -> Result<Value, String> {
    send(method, path, query, body, &token()?).await
}

// ── Itens (páginas e bancos) ─────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct NotionItem {
    pub id: String,
    /// "page" | "data_source" (um banco de dados).
    pub kind: String,
    pub title: String,
    pub url: String,
    /// Última edição (RFC 3339).
    pub edited: String,
    /// Emoji da página, se tiver.
    pub icon: String,
}

fn plain(rich: &Value) -> String {
    rich.as_array().map(|a| a.iter().filter_map(|t| t["plain_text"].as_str()).collect::<String>()).unwrap_or_default()
}

/// The title of a page (its property of type "title") or of a data source.
pub fn title_of(v: &Value) -> String {
    let t = if v["object"] == "data_source" || v["object"] == "database" {
        plain(&v["title"])
    } else {
        v["properties"]
            .as_object()
            .and_then(|p| p.values().find(|x| x["type"] == "title"))
            .map(|x| plain(&x["title"]))
            .unwrap_or_default()
    };
    let t = t.trim().to_string();
    if t.is_empty() { "Sem título".into() } else { t }
}

pub fn item_from(v: &Value) -> Option<NotionItem> {
    let kind = v["object"].as_str()?;
    if kind != "page" && kind != "data_source" {
        return None;
    }
    Some(NotionItem {
        id: v["id"].as_str()?.to_string(),
        kind: kind.to_string(),
        title: title_of(v),
        url: v["url"].as_str().unwrap_or("").to_string(),
        edited: v["last_edited_time"].as_str().unwrap_or("").to_string(),
        icon: if v["icon"]["type"] == "emoji" { v["icon"]["emoji"].as_str().unwrap_or("").to_string() } else { String::new() },
    })
}

/// Search by title (the Notion searches titles, not the text inside).
/// `kind`: Some("page") / Some("data_source") / None for both. Empty query =
/// the most recently edited.
pub async fn search(query: &str, kind: Option<&str>, limit: u32) -> Result<Vec<NotionItem>, String> {
    let mut body = json!({ "page_size": limit.clamp(1, 100) });
    if !query.trim().is_empty() {
        body["query"] = json!(query.trim());
    } else {
        body["sort"] = json!({ "timestamp": "last_edited_time", "direction": "descending" });
    }
    if let Some(k) = kind {
        body["filter"] = json!({ "property": "object", "value": k });
    }
    let v = call(reqwest::Method::POST, "/search", &[], Some(&body)).await?;
    Ok(v["results"].as_array().map(|a| a.iter().filter(|r| r["in_trash"] != true).filter_map(item_from).collect()).unwrap_or_default())
}

/// A Notion id said or pasted: 32 hex digits, with or without dashes (also
/// at the end of a notion.so link). Returned with dashes.
pub fn parse_id(s: &str) -> Option<String> {
    let s = s.trim().split(['?', '#']).next().unwrap_or("");
    let hex: String = s.chars().rev().filter(|c| *c != '-').take_while(|c| c.is_ascii_hexdigit()).collect::<Vec<_>>().into_iter().rev().collect();
    if hex.len() < 32 {
        return None;
    }
    let h = &hex[hex.len() - 32..];
    Some(format!("{}-{}-{}-{}-{}", &h[0..8], &h[8..12], &h[12..16], &h[16..20], &h[20..32]).to_lowercase())
}

fn fold(s: &str) -> String {
    crate::file_search::fold(s)
}

/// The page meant by a name said aloud (or an id/link): an exact title first,
/// then one that contains the words, then the search's first.
pub async fn find_page(query: &str) -> Result<NotionItem, String> {
    if let Some(id) = parse_id(query) {
        let v = call(reqwest::Method::GET, &format!("/pages/{id}"), &[], None).await?;
        return item_from(&v).ok_or_else(|| "Isso não é uma página do Notion.".to_string());
    }
    let found = search(query, Some("page"), 20).await?;
    pick(query, found).ok_or_else(|| format!("Não achei uma página \"{query}\" no Notion (o Jarvis só vê as páginas compartilhadas com a integração)."))
}

pub fn pick(query: &str, items: Vec<NotionItem>) -> Option<NotionItem> {
    let q = fold(query);
    if let Some(i) = items.iter().position(|p| fold(&p.title) == q) {
        return items.into_iter().nth(i);
    }
    if let Some(i) = items.iter().position(|p| fold(&p.title).contains(&q)) {
        return items.into_iter().nth(i);
    }
    items.into_iter().next()
}

/// A page's content in Markdown.
pub async fn read(id: &str) -> Result<String, String> {
    let v = call(reqwest::Method::GET, &format!("/pages/{id}/markdown"), &[], None).await?;
    let mut md = v["markdown"].as_str().unwrap_or("").trim().to_string();
    if v["truncated"] == true {
        md.push_str("\n\n(… a página é maior; o resto foi cortado)");
    }
    Ok(md)
}

/// Adds Markdown at the end of a page.
pub async fn append(id: &str, markdown: &str) -> Result<(), String> {
    let body = json!({ "type": "insert_content", "insert_content": { "content": markdown } });
    call(reqwest::Method::PATCH, &format!("/pages/{id}/markdown"), &[], Some(&body)).await.map(|_| ())
}

/// Where new things go: under a page or as an entry of a database.
#[derive(Debug, Clone, PartialEq)]
pub enum Target {
    Page(String),
    DataSource(String),
}

/// Ajustes keep a target as "page:<id>" or "data_source:<id>".
pub fn parse_target(s: &str) -> Option<Target> {
    let (kind, id) = s.split_once(':')?;
    let id = id.trim();
    if id.is_empty() {
        return None;
    }
    match kind {
        "page" => Some(Target::Page(id.to_string())),
        "data_source" => Some(Target::DataSource(id.to_string())),
        _ => None,
    }
}

fn text(content: &str) -> Value {
    // A rich text piece holds at most 2000 characters.
    json!([{ "type": "text", "text": { "content": content.chars().take(2000).collect::<String>() } }])
}

/// A new page with a title and Markdown content.
pub async fn create_page(target: &Target, title: &str, markdown: &str) -> Result<NotionItem, String> {
    let (parent, title_prop) = match target {
        Target::Page(id) => (json!({ "type": "page_id", "page_id": id }), "title".to_string()),
        Target::DataSource(id) => {
            let schema = schema(id).await?;
            (json!({ "type": "data_source_id", "data_source_id": id }), schema.title.name)
        }
    };
    let mut body = json!({ "parent": parent, "properties": { title_prop: { "title": text(title) } } });
    if !markdown.trim().is_empty() {
        body["markdown"] = json!(markdown);
    }
    let v = call(reqwest::Method::POST, "/pages", &[], Some(&body)).await?;
    item_from(&v).ok_or_else(|| "O Notion não devolveu a página criada.".to_string())
}

// ── Tarefas (um banco do Notion) ─────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Prop {
    pub name: String,
    pub id: String,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct StatusProp {
    pub prop: Prop,
    /// Options that mean "done" (the "Complete" group, or named so).
    pub done: Vec<String>,
    /// The option set when completing / reopening.
    pub set_done: String,
    pub set_open: String,
}

/// What a tasks database looks like: its title, and how "done" and the due
/// date are kept (a checkbox or a status; a date property).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Schema {
    pub title: Prop,
    pub checkbox: Option<Prop>,
    pub status: Option<StatusProp>,
    pub date: Option<Prop>,
}

const DONE_WORDS: &[&str] = &["concluido", "concluida", "concluidos", "feito", "feita", "feitos", "done", "complete", "completo", "completa", "finalizado", "pronto", "check"];
const DATE_WORDS: &[&str] = &["prazo", "data", "due", "vencimento", "date", "quando", "entrega", "deadline"];

pub fn schema_from(v: &Value) -> Schema {
    let mut s = Schema::default();
    let Some(props) = v["properties"].as_object() else { return s };
    let prop = |name: &str, p: &Value| Prop { name: name.to_string(), id: p["id"].as_str().unwrap_or(name).to_string() };
    let named = |name: &str, words: &[&str]| words.iter().any(|w| fold(name).split_whitespace().any(|x| x == *w));
    let mut checkboxes = Vec::new();
    let mut dates = Vec::new();
    for (name, p) in props {
        match p["type"].as_str().unwrap_or("") {
            "title" => s.title = prop(name, p),
            "checkbox" => checkboxes.push(prop(name, p)),
            "date" => dates.push(prop(name, p)),
            "status" if s.status.is_none() => {
                let opts = p["status"]["options"].as_array().cloned().unwrap_or_default();
                let groups = p["status"]["groups"].as_array().cloned().unwrap_or_default();
                let name_of = |id: &Value| opts.iter().find(|o| o["id"] == *id).and_then(|o| o["name"].as_str()).map(String::from);
                // The "Complete" group (Notion's default), else options named "done".
                let done_group = groups.iter().find(|g| named(g["name"].as_str().unwrap_or(""), DONE_WORDS));
                let mut done: Vec<String> = done_group
                    .map(|g| g["option_ids"].as_array().cloned().unwrap_or_default().iter().filter_map(name_of).collect())
                    .unwrap_or_default();
                if done.is_empty() {
                    done = opts.iter().filter_map(|o| o["name"].as_str()).filter(|n| named(n, DONE_WORDS)).map(String::from).collect();
                }
                let first_group_first = groups.first().and_then(|g| g["option_ids"].as_array().and_then(|a| a.first()).and_then(name_of));
                let set_open = p["status"]["default_option"].as_str().map(String::from).or(first_group_first).or_else(|| opts.first().and_then(|o| o["name"].as_str()).map(String::from)).unwrap_or_default();
                if let Some(set_done) = done.first().cloned() {
                    s.status = Some(StatusProp { prop: prop(name, p), done, set_done, set_open });
                }
            }
            _ => {}
        }
    }
    s.checkbox = checkboxes.iter().find(|c| named(&c.name, DONE_WORDS)).or(checkboxes.first()).cloned();
    s.date = dates.iter().find(|d| named(&d.name, DATE_WORDS)).or(dates.first()).cloned();
    s
}

async fn schema(data_source: &str) -> Result<Schema, String> {
    let v = call(reqwest::Method::GET, &format!("/data_sources/{data_source}"), &[], None).await?;
    let s = schema_from(&v);
    if s.title.name.is_empty() {
        return Err("Esse banco do Notion não tem uma coluna de título.".into());
    }
    Ok(s)
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct NotionTask {
    pub id: String,
    pub title: String,
    pub done: bool,
    /// "AAAA-MM-DD" ou vazio.
    pub due: String,
    pub url: String,
}

pub fn task_from(v: &Value, s: &Schema) -> NotionTask {
    let p = &v["properties"];
    let by = |prop: &Prop| -> Value { p.get(&prop.name).cloned().unwrap_or(Value::Null) };
    let done = match (&s.checkbox, &s.status) {
        (Some(c), _) => by(c)["checkbox"] == true,
        (None, Some(st)) => by(&st.prop)["status"]["name"].as_str().is_some_and(|n| st.done.iter().any(|d| d == n)),
        _ => false,
    };
    let due = s.date.as_ref().and_then(|d| by(d)["date"]["start"].as_str().map(|x| x.chars().take(10).collect())).unwrap_or_default();
    NotionTask {
        id: v["id"].as_str().unwrap_or("").to_string(),
        title: title_of(v),
        done,
        due,
        url: v["url"].as_str().unwrap_or("").to_string(),
    }
}

fn tasks_source() -> Result<String, String> {
    let id = crate::settings::load().jarvis_notion_tasks;
    if id.trim().is_empty() {
        return Err("Escolha o banco de tarefas do Notion em Ajustes → Pastas e integrações → Notion.".into());
    }
    Ok(id)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NotionTaskList {
    pub name: String,
    pub url: String,
    pub tasks: Vec<NotionTask>,
}

/// The open tasks (no prazo last), at most 100.
pub async fn tasks() -> Result<NotionTaskList, String> {
    let ds = tasks_source()?;
    let meta = call(reqwest::Method::GET, &format!("/data_sources/{ds}"), &[], None).await?;
    let s = schema_from(&meta);
    // 2026-12-01: only the title comes back unless the others are asked for.
    let mut q: Vec<(String, String)> = vec![("filter_properties".into(), s.title.id.clone())];
    for p in [s.checkbox.as_ref(), s.status.as_ref().map(|x| &x.prop), s.date.as_ref()].into_iter().flatten() {
        q.push(("filter_properties".into(), p.id.clone()));
    }
    let body = json!({ "page_size": 100, "sorts": [{ "timestamp": "last_edited_time", "direction": "descending" }] });
    let v = call(reqwest::Method::POST, &format!("/data_sources/{ds}/query"), &q, Some(&body)).await?;
    let mut list: Vec<NotionTask> = v["results"].as_array().map(|a| a.iter().filter(|r| r["object"] == "page").map(|r| task_from(r, &s)).filter(|t| !t.done).collect()).unwrap_or_default();
    list.sort_by(|a, b| match (a.due.is_empty(), b.due.is_empty()) {
        (false, true) => std::cmp::Ordering::Less,
        (true, false) => std::cmp::Ordering::Greater,
        _ => a.due.cmp(&b.due),
    });
    Ok(NotionTaskList { name: title_of(&meta), url: meta["url"].as_str().unwrap_or("").to_string(), tasks: list })
}

/// The properties that mark a task done or open.
pub fn done_props(s: &Schema, done: bool) -> Option<Value> {
    if let Some(c) = &s.checkbox {
        return Some(json!({ c.name.clone(): { "checkbox": done } }));
    }
    s.status.as_ref().map(|st| json!({ st.prop.name.clone(): { "status": { "name": if done { &st.set_done } else { &st.set_open } } } }))
}

pub async fn task_add(title: &str, due: Option<&str>) -> Result<NotionTask, String> {
    let ds = tasks_source()?;
    let s = schema(&ds).await?;
    let mut props = json!({ s.title.name.clone(): { "title": text(title) } });
    if let (Some(d), Some(due)) = (&s.date, due.filter(|d| d.len() >= 10)) {
        props[&d.name] = json!({ "date": { "start": &due[..10] } });
    }
    let body = json!({ "parent": { "type": "data_source_id", "data_source_id": ds }, "properties": props });
    let v = call(reqwest::Method::POST, "/pages", &[], Some(&body)).await?;
    Ok(task_from(&v, &s))
}

pub async fn task_set_done(id: &str, done: bool) -> Result<(), String> {
    let s = schema(&tasks_source()?).await?;
    let props = done_props(&s, done).ok_or("Esse banco não tem uma caixa de seleção nem um status de concluído — marque no próprio Notion.")?;
    call(reqwest::Method::PATCH, &format!("/pages/{id}"), &[], Some(&json!({ "properties": props }))).await.map(|_| ())
}

// ── Reuniões ─────────────────────────────────────────────────────────────────

pub struct MeetingTask {
    pub text: String,
    pub owner: String,
    /// "AAAA-MM-DD" ou vazio.
    pub due: String,
}

/// The meeting page: summary, decisions and the tasks as to-dos.
pub fn meeting_markdown(summary: &str, decisions: &[String], tasks: &[MeetingTask]) -> String {
    let mut md = String::new();
    if !summary.trim().is_empty() {
        md.push_str(&format!("## Resumo\n\n{}\n\n", summary.trim()));
    }
    if !decisions.is_empty() {
        md.push_str("## Decisões\n\n");
        for d in decisions {
            md.push_str(&format!("- {}\n", d.trim()));
        }
        md.push('\n');
    }
    if !tasks.is_empty() {
        md.push_str("## Tarefas\n\n");
        for t in tasks {
            let mut line = format!("- [ ] {}", t.text.trim());
            if !t.owner.trim().is_empty() {
                line.push_str(&format!(" — {}", t.owner.trim()));
            }
            if t.due.len() >= 10 {
                let d = &t.due[..10];
                line.push_str(&format!(" (até {}/{})", &d[8..10], &d[5..7]));
            }
            md.push_str(&line);
            md.push('\n');
        }
    }
    md.trim_end().to_string()
}

/// Writes the meeting in the Notion (when Ajustes chose where). The page's link.
pub async fn meeting_page(title: &str, date: &str, summary: &str, decisions: &[String], tasks: &[MeetingTask]) -> Result<Option<String>, String> {
    let Some(target) = parse_target(&crate::settings::load().jarvis_notion_meetings) else { return Ok(None) };
    let name = if date.is_empty() { title.to_string() } else { format!("{title} — {date}") };
    let page = create_page(&target, &name, &meeting_markdown(summary, decisions, tasks)).await?;
    Ok(Some(page.url))
}

// ── Comandos (aba e Ajustes) ─────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct NotionStatus {
    pub connected: bool,
    /// O espaço de trabalho ("Notion de Ana").
    pub workspace: String,
    pub error: String,
}

async fn whoami(token: &str) -> Result<String, String> {
    let v = send(reqwest::Method::GET, "/users/me", &[], None, token).await?;
    Ok(v["bot"]["workspace_name"].as_str().or(v["name"].as_str()).unwrap_or("").to_string())
}

#[tauri::command]
pub async fn notion_status() -> NotionStatus {
    let Ok(t) = token() else { return NotionStatus::default() };
    match whoami(&t).await {
        Ok(workspace) => NotionStatus { connected: true, workspace, error: String::new() },
        Err(error) => NotionStatus { connected: true, workspace: String::new(), error },
    }
}

#[tauri::command]
pub async fn notion_connect(token: String) -> Result<NotionStatus, String> {
    let t = token.trim().to_string();
    if t.len() < 20 {
        return Err("Cole o token da integração (começa com \"ntn_\" ou \"secret_\").".into());
    }
    let workspace = whoami(&t).await?;
    secrets::set(TOKEN, &t)?;
    crate::log::line("notion: conectado");
    Ok(NotionStatus { connected: true, workspace, error: String::new() })
}

#[tauri::command]
pub fn notion_disconnect() -> Result<(), String> {
    secrets::clear(TOKEN)
}

/// `kind`: "page", "data_source" or "" for both.
#[tauri::command]
pub async fn notion_search(query: String, kind: String) -> Result<Vec<NotionItem>, String> {
    search(&query, (!kind.is_empty()).then_some(kind.as_str()), 30).await
}

#[tauri::command]
pub async fn notion_read(id: String) -> Result<String, String> {
    read(&id).await
}

#[tauri::command]
pub async fn notion_tasks() -> Result<NotionTaskList, String> {
    tasks().await
}

#[tauri::command]
pub async fn notion_task_add(title: String, due: Option<String>) -> Result<NotionTask, String> {
    task_add(title.trim(), due.as_deref()).await
}

#[tauri::command]
pub async fn notion_task_done(id: String, done: bool) -> Result<(), String> {
    task_set_done(&id, done).await
}

/// A quick note from the tab: where Ajustes said notes go.
#[tauri::command]
pub async fn notion_note(title: String, markdown: String) -> Result<NotionItem, String> {
    let target = notes_target()?;
    create_page(&target, title.trim(), &markdown).await
}

fn notes_target() -> Result<Target, String> {
    parse_target(&crate::settings::load().jarvis_notion_notes).ok_or_else(|| "Escolha onde ficam as anotações do Notion em Ajustes → Pastas e integrações → Notion.".to_string())
}

// ── Ferramentas da IA ────────────────────────────────────────────────────────

pub fn declarations() -> Vec<Value> {
    if !connected() {
        return Vec::new();
    }
    vec![
        json!({
            "name": "notion_buscar",
            "description": "Procura páginas e bancos no Notion pelo TÍTULO (o Notion não busca o texto de dentro). Vazio = as editadas mais recentemente.",
            "parameters": {"type": "OBJECT", "properties": {"consulta": {"type": "STRING"}}}
        }),
        json!({
            "name": "notion_ler",
            "description": "Lê o conteúdo de uma página do Notion (pelo nome, link ou id). Use para \"o que tem na minha página X\", \"resume a página Y\".",
            "parameters": {"type": "OBJECT", "properties": {"pagina": {"type": "STRING"}}, "required": ["pagina"]}
        }),
        json!({
            "name": "notion_criar",
            "description": "Cria uma página nova no Notion (onde o usuário guarda as anotações, ou dentro da página \"dentro_de\"). Conteúdo em Markdown (títulos ##, listas -, tarefas - [ ]).",
            "parameters": {"type": "OBJECT", "properties": {
                "titulo": {"type": "STRING"},
                "conteudo": {"type": "STRING", "description": "Markdown."},
                "dentro_de": {"type": "STRING", "description": "Nome da página onde criar (opcional)."}
            }, "required": ["titulo"]}
        }),
        json!({
            "name": "notion_anotar",
            "description": "Acrescenta texto no fim de uma página que já existe (\"anota na minha página de ideias…\"). Markdown.",
            "parameters": {"type": "OBJECT", "properties": {"pagina": {"type": "STRING"}, "conteudo": {"type": "STRING"}}, "required": ["pagina", "conteudo"]}
        }),
        json!({
            "name": "notion_tarefas",
            "description": "Lista as tarefas abertas do banco de tarefas do Notion.",
            "parameters": {"type": "OBJECT", "properties": {}}
        }),
        json!({
            "name": "notion_tarefa_criar",
            "description": "Cria uma tarefa no banco de tarefas do Notion.",
            "parameters": {"type": "OBJECT", "properties": {
                "titulo": {"type": "STRING"},
                "prazo": {"type": "STRING", "description": "AAAA-MM-DD, só se o usuário disser."}
            }, "required": ["titulo"]}
        }),
        json!({
            "name": "notion_tarefa_concluir",
            "description": "Marca como feita uma tarefa do Notion (pelo nome).",
            "parameters": {"type": "OBJECT", "properties": {"titulo": {"type": "STRING"}}, "required": ["titulo"]}
        }),
    ]
}

pub const PROMPT_RULE: &str = "\nNotion conectado: procurar (`notion_buscar`, só por título), ler (`notion_ler`), criar página (`notion_criar`), acrescentar numa página (`notion_anotar`) e tarefas (`notion_tarefas`/`notion_tarefa_criar`/`notion_tarefa_concluir`). Use o Notion quando o usuário falar \"Notion\" ou o nome de uma página dele; \"anota\" sem dizer onde continua indo para as notas/Obsidian. Se uma página não aparecer, explique que ela precisa ser compartilhada com a integração do Jarvis.";

pub fn status_line(name: &str, args: &Value) -> Option<(String, String)> {
    let s = |k: &str| args[k].as_str().unwrap_or("").to_string();
    Some(match name {
        "notion_buscar" => ("Procurando no Notion…".into(), s("consulta")),
        "notion_ler" => ("Lendo o Notion…".into(), s("pagina")),
        "notion_criar" => ("Criando página no Notion…".into(), s("titulo")),
        "notion_anotar" => ("Anotando no Notion…".into(), s("pagina")),
        "notion_tarefas" => ("Vendo as tarefas do Notion…".into(), String::new()),
        "notion_tarefa_criar" => ("Criando tarefa no Notion…".into(), s("titulo")),
        "notion_tarefa_concluir" => ("Concluindo no Notion…".into(), s("titulo")),
        _ => return None,
    })
}

pub fn describe_items(items: &[NotionItem]) -> String {
    if items.is_empty() {
        return "Nada encontrado no Notion (só aparecem as páginas compartilhadas com a integração do Jarvis).".into();
    }
    items
        .iter()
        .take(10)
        .map(|i| format!("- {}{} [{}] (id: {})", if i.icon.is_empty() { String::new() } else { format!("{} ", i.icon) }, i.title, if i.kind == "page" { "página" } else { "banco" }, i.id))
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn describe_tasks(list: &NotionTaskList) -> String {
    if list.tasks.is_empty() {
        return format!("Nenhuma tarefa aberta em \"{}\".", list.name);
    }
    let lines: Vec<String> = list.tasks.iter().take(25).map(|t| if t.due.is_empty() { format!("- {}", t.title) } else { format!("- {} (prazo {})", t.title, t.due) }).collect();
    format!("Tarefas abertas em \"{}\" ({}):\n{}", list.name, list.tasks.len(), lines.join("\n"))
}

pub async fn run_tool(name: &str, args: &Value) -> Option<Result<String, String>> {
    if !name.starts_with("notion_") {
        return None;
    }
    let s = |k: &str| args[k].as_str().map(str::trim).filter(|v| !v.is_empty()).map(String::from);
    Some(match name {
        "notion_buscar" => search(&s("consulta").unwrap_or_default(), None, 15).await.map(|l| describe_items(&l)),
        "notion_ler" => match s("pagina") {
            Some(p) => match find_page(&p).await {
                Ok(page) => read(&page.id).await.map(|md| {
                    let body: String = md.chars().take(12_000).collect();
                    format!("Página \"{}\":\n{}", page.title, if body.is_empty() { "(vazia)".into() } else { body })
                }),
                Err(e) => Err(e),
            },
            None => Err("Diga qual página ler.".into()),
        },
        "notion_criar" => match s("titulo") {
            Some(t) => {
                let target = match s("dentro_de") {
                    Some(p) => find_page(&p).await.map(|pg| Target::Page(pg.id)),
                    None => notes_target(),
                };
                match target {
                    Ok(target) => create_page(&target, &t, &s("conteudo").unwrap_or_default()).await.map(|p| format!("Criei a página \"{}\" no Notion.", p.title)),
                    Err(e) => Err(e),
                }
            }
            None => Err("Falta o título da página.".into()),
        },
        "notion_anotar" => match (s("pagina"), s("conteudo")) {
            (Some(p), Some(c)) => match find_page(&p).await {
                Ok(page) => append(&page.id, &c).await.map(|_| format!("Anotei em \"{}\" no Notion.", page.title)),
                Err(e) => Err(e),
            },
            _ => Err("Falta a página ou o texto.".into()),
        },
        "notion_tarefas" => tasks().await.map(|l| describe_tasks(&l)),
        "notion_tarefa_criar" => match s("titulo") {
            Some(t) => task_add(&t, s("prazo").as_deref()).await.map(|t| format!("Tarefa \"{}\" criada no Notion.", t.title)),
            None => Err("Falta o título da tarefa.".into()),
        },
        "notion_tarefa_concluir" => match s("titulo") {
            Some(t) => complete_by_name(&t).await,
            None => Err("Diga qual tarefa concluir.".into()),
        },
        _ => return None,
    })
}

async fn complete_by_name(query: &str) -> Result<String, String> {
    let list = tasks().await?;
    let q = fold(query);
    let found = list
        .tasks
        .iter()
        .find(|t| fold(&t.title) == q)
        .or_else(|| list.tasks.iter().find(|t| fold(&t.title).contains(&q) || q.contains(&fold(&t.title))))
        .ok_or_else(|| format!("Não achei uma tarefa aberta \"{query}\" no Notion."))?;
    task_set_done(&found.id, true).await?;
    Ok(format!("Marquei \"{}\" como feita no Notion.", found.title))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_from_links_and_text() {
        assert_eq!(parse_id("https://www.notion.so/Ideias-1a2b3c4d5e6f47a8b9c0d1e2f3a4b5c6?pvs=4").as_deref(), Some("1a2b3c4d-5e6f-47a8-b9c0-d1e2f3a4b5c6"));
        assert_eq!(parse_id("1a2b3c4d-5e6f-47a8-b9c0-d1e2f3a4b5c6").as_deref(), Some("1a2b3c4d-5e6f-47a8-b9c0-d1e2f3a4b5c6"));
        assert_eq!(parse_id("minha página de ideias"), None);
    }

    #[test]
    fn titles_and_items() {
        let page = json!({"object": "page", "id": "p1", "url": "https://notion.so/p1", "last_edited_time": "2026-12-05T10:00:00.000Z",
            "icon": {"type": "emoji", "emoji": "💡"},
            "properties": {"Nome": {"id": "title", "type": "title", "title": [{"plain_text": "Ideias "}, {"plain_text": "do Jarvis"}]}}});
        let it = item_from(&page).unwrap();
        assert_eq!((it.title.as_str(), it.kind.as_str(), it.icon.as_str()), ("Ideias do Jarvis", "page", "💡"));
        let ds = json!({"object": "data_source", "id": "d1", "title": [{"plain_text": "Tarefas"}]});
        assert_eq!(item_from(&ds).unwrap().title, "Tarefas");
        assert_eq!(title_of(&json!({"object": "page", "properties": {}})), "Sem título");
        assert!(item_from(&json!({"object": "block", "id": "b"})).is_none());
    }

    #[test]
    fn picks_the_page_meant() {
        let mk = |t: &str| NotionItem { id: t.into(), kind: "page".into(), title: t.into(), url: String::new(), edited: String::new(), icon: String::new() };
        let items = vec![mk("Ideias antigas"), mk("Ideias"), mk("Viagem")];
        assert_eq!(pick("ideias", items.clone()).unwrap().title, "Ideias");
        assert_eq!(pick("viag", items.clone()).unwrap().title, "Viagem");
        assert_eq!(pick("nada", items).unwrap().title, "Ideias antigas");
    }

    #[test]
    fn targets() {
        assert_eq!(parse_target("page:abc"), Some(Target::Page("abc".into())));
        assert_eq!(parse_target("data_source:x1"), Some(Target::DataSource("x1".into())));
        assert_eq!(parse_target(""), None);
        assert_eq!(parse_target("page:"), None);
    }

    fn status_db() -> Value {
        json!({"object": "data_source", "title": [{"plain_text": "Tarefas"}], "properties": {
            "Tarefa": {"id": "title", "type": "title", "title": {}},
            "Status": {"id": "st", "type": "status", "status": {
                "default_option": "Não iniciada",
                "options": [{"id": "o1", "name": "Não iniciada"}, {"id": "o2", "name": "Em andamento"}, {"id": "o3", "name": "Concluída"}],
                "groups": [{"name": "To-do", "option_ids": ["o1"]}, {"name": "In progress", "option_ids": ["o2"]}, {"name": "Complete", "option_ids": ["o3"]}]
            }},
            "Prazo": {"id": "dt", "type": "date", "date": {}},
            "Criado": {"id": "c2", "type": "created_time", "created_time": {}}
        }})
    }

    #[test]
    fn tasks_with_a_status_column() {
        let s = schema_from(&status_db());
        assert_eq!(s.title.name, "Tarefa");
        assert!(s.checkbox.is_none());
        let st = s.status.clone().unwrap();
        assert_eq!((st.done, st.set_done.as_str(), st.set_open.as_str()), (vec!["Concluída".to_string()], "Concluída", "Não iniciada"));
        assert_eq!(s.date.as_ref().unwrap().id, "dt");
        assert_eq!(done_props(&s, true), Some(json!({"Status": {"status": {"name": "Concluída"}}})));
        let page = json!({"object": "page", "id": "t1", "properties": {
            "Tarefa": {"type": "title", "title": [{"plain_text": "Pagar boleto"}]},
            "Status": {"type": "status", "status": {"name": "Concluída"}},
            "Prazo": {"type": "date", "date": {"start": "2026-12-10T09:00:00.000-03:00"}}}});
        let t = task_from(&page, &s);
        assert_eq!((t.title.as_str(), t.done, t.due.as_str()), ("Pagar boleto", true, "2026-12-10"));
    }

    #[test]
    fn tasks_with_a_checkbox() {
        let db = json!({"properties": {
            "Name": {"id": "title", "type": "title"},
            "Urgente": {"id": "u", "type": "checkbox"},
            "Feito": {"id": "f", "type": "checkbox"},
            "Data": {"id": "d", "type": "date"}
        }});
        let s = schema_from(&db);
        assert_eq!(s.checkbox.as_ref().unwrap().name, "Feito", "the one named as done, not the first");
        assert_eq!(done_props(&s, false), Some(json!({"Feito": {"checkbox": false}})));
        assert_eq!(done_props(&Schema::default(), true), None);
    }

    #[test]
    fn meeting_page_text() {
        let md = meeting_markdown(
            "Falamos do lançamento.",
            &["Lançar dia 10".into()],
            &[MeetingTask { text: "Gravar o vídeo".into(), owner: "Ana".into(), due: "2026-12-09".into() }, MeetingTask { text: "Revisar".into(), owner: String::new(), due: String::new() }],
        );
        assert_eq!(md, "## Resumo\n\nFalamos do lançamento.\n\n## Decisões\n\n- Lançar dia 10\n\n## Tarefas\n\n- [ ] Gravar o vídeo — Ana (até 09/12)\n- [ ] Revisar");
    }

    #[test]
    fn errors_say_what_to_do() {
        assert!(explain(404, "object_not_found", "").contains("Conexões"));
        assert!(explain(401, "unauthorized", "").contains("token"));
        assert!(explain(400, "validation_error", "bad").contains("bad"));
    }
}
