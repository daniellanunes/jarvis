//! Home Assistant: the user's smart home by voice and in the panel.
//!
//! The user gives the address of their Home Assistant (local, e.g.
//! http://homeassistant.local:8123, or remote, e.g. Nabu Casa) and a
//! long-lived access token (Profile → Security in Home Assistant). The token
//! lives in the OS keychain (`home-assistant-token`), the address in settings.
//!
//! - Tools for the brain: `casa_estado` (what is on, temperatures…),
//!   `casa_controlar` (turn on/off, brightness, temperature, open/close,
//!   lock…) and `casa_assist` (a sentence for Home Assistant's own Assist).
//! - Instant commands without AI: "liga a luz da sala", "apaga a luz do quarto".
//! - Locks, alarms and garage/gate doors always wait for Permitir.
//! - Notch alerts (WebSocket): a door or window opening, smoke, gas, a leak,
//!   the alarm going off.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use futures_util::{SinkExt, StreamExt};
use serde::Serialize;
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter};
use tokio_tungstenite::tungstenite::Message;

use crate::secrets;

const TOKEN_KEY: &str = "home-assistant-token";
/// The kind of a pending action (Permitir) that calls a Home Assistant service.
pub const CONFIRM_KIND: &str = "home_assistant";

// ── Connection ─────────────────────────────────────────────────────────────────

fn client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(5))
        .timeout(Duration::from_secs(12))
        .build()
        .map_err(|e| e.to_string())
}

/// "homeassistant.local:8123/" → "http://homeassistant.local:8123".
pub fn normalize_url(raw: &str) -> Result<String, String> {
    let t = raw.trim().trim_end_matches('/');
    if t.is_empty() {
        return Err("Informe o endereço do Home Assistant (ex.: http://homeassistant.local:8123).".into());
    }
    let with_scheme = if t.starts_with("http://") || t.starts_with("https://") { t.to_string() } else { format!("http://{t}") };
    let url = reqwest::Url::parse(&with_scheme).map_err(|_| "Endereço do Home Assistant inválido.".to_string())?;
    if url.host_str().is_none_or(str::is_empty) {
        return Err("Endereço do Home Assistant inválido.".into());
    }
    // Only the origin (the API lives under /api).
    let mut out = format!("{}://{}", url.scheme(), url.host_str().unwrap_or(""));
    if let Some(p) = url.port() {
        out.push_str(&format!(":{p}"));
    }
    Ok(out)
}

/// The WebSocket address for an HTTP base ("http" → "ws", "https" → "wss").
pub fn ws_url(base: &str) -> String {
    let rest = base.strip_prefix("https://").map(|r| format!("wss://{r}")).or_else(|| base.strip_prefix("http://").map(|r| format!("ws://{r}")));
    format!("{}/api/websocket", rest.unwrap_or_else(|| base.to_string()))
}

fn base() -> Option<String> {
    normalize_url(&crate::settings::load().jarvis_ha_url).ok()
}

/// Home Assistant itself is connected.
pub fn connected() -> bool {
    base().is_some() && secrets::present(TOKEN_KEY)
}

/// Any smart home is connected: Home Assistant and/or Smart Life / Tuya.
pub fn any_connected() -> bool {
    connected() || crate::tuya::connected()
}

async fn call(method: reqwest::Method, path: &str, body: Option<&Value>) -> Result<Value, String> {
    let base = base().ok_or("Home Assistant não conectado. Conecte em Ajustes → IA & Voz → Pastas e integrações.")?;
    let token = secrets::get(TOKEN_KEY).ok_or("Home Assistant não conectado (falta o token).")?;
    call_with(&base, &token, method, path, body).await
}

async fn call_with(base: &str, token: &str, method: reqwest::Method, path: &str, body: Option<&Value>) -> Result<Value, String> {
    let mut req = client()?.request(method, format!("{base}{path}")).bearer_auth(token);
    if let Some(b) = body {
        req = req.json(b);
    }
    let res = req.send().await.map_err(|e| {
        if e.is_timeout() || e.is_connect() {
            format!("Não consegui alcançar o Home Assistant em {base}. Ele está ligado e na mesma rede?")
        } else {
            format!("Home Assistant: falha de conexão ({e})")
        }
    })?;
    let status = res.status().as_u16();
    let text = res.text().await.unwrap_or_default();
    match status {
        200..=299 => Ok(if text.trim().is_empty() { Value::Null } else { serde_json::from_str(&text).unwrap_or(Value::String(text)) }),
        401 | 403 => Err("O Home Assistant recusou o token (401). Crie um token novo em Perfil → Segurança → Tokens de acesso de longa duração.".into()),
        404 => Err("O Home Assistant não achou isso (404). Confira o endereço.".into()),
        _ => Err(format!("Home Assistant ({status}): {}", text.chars().take(200).collect::<String>())),
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HaStatus {
    pub connected: bool,
    pub url: String,
    /// The Home Assistant's name ("Casa"), when reached.
    pub name: String,
    pub version: String,
    pub error: String,
}

#[tauri::command]
pub async fn ha_status() -> HaStatus {
    let url = base().unwrap_or_default();
    if !connected() {
        return HaStatus { connected: false, url, name: String::new(), version: String::new(), error: String::new() };
    }
    match call(reqwest::Method::GET, "/api/config", None).await {
        Ok(v) => HaStatus {
            connected: true,
            url,
            name: v["location_name"].as_str().unwrap_or("Home Assistant").to_string(),
            version: v["version"].as_str().unwrap_or("").to_string(),
            error: String::new(),
        },
        Err(e) => HaStatus { connected: true, url, name: String::new(), version: String::new(), error: e },
    }
}

/// Checks the address and token, then saves them.
#[tauri::command]
pub async fn ha_connect(url: String, token: String) -> Result<HaStatus, String> {
    let base = normalize_url(&url)?;
    let token = token.trim().to_string();
    if token.len() < 20 {
        return Err("Cole o token de acesso de longa duração do Home Assistant.".into());
    }
    let v = call_with(&base, &token, reqwest::Method::GET, "/api/", None).await?;
    if !v["message"].as_str().is_some_and(|m| m.contains("API running")) {
        return Err("Esse endereço não parece um Home Assistant.".into());
    }
    secrets::set(TOKEN_KEY, &token)?;
    let mut cfg = crate::settings::load();
    cfg.jarvis_ha_url = base;
    crate::settings::save(&cfg).map_err(|e| e.to_string())?;
    invalidate();
    Ok(ha_status().await)
}

#[tauri::command]
pub fn ha_disconnect() -> Result<(), String> {
    invalidate();
    secrets::clear(TOKEN_KEY)
}

// ── Entities ───────────────────────────────────────────────────────────────────

/// A device or helper the Jarvis can show or control.
#[derive(Debug, Clone, Serialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct Entity {
    /// "light.sala_teto".
    pub id: String,
    /// "Luz do teto da sala" (friendly name).
    pub name: String,
    /// "light".
    pub domain: String,
    /// "on", "off", "23.5", "open"…
    pub state: String,
    /// The area ("Sala"), when Home Assistant knows it.
    pub area: String,
    /// "door", "temperature", "garage"…
    pub device_class: String,
    pub unit: String,
    /// Brightness 0-100 (lights that are on).
    pub brightness: Option<u32>,
    /// Climate: the set temperature and the current one.
    pub target_temp: Option<f64>,
    pub current_temp: Option<f64>,
    /// What a smart plug is drawing now, in watts (Smart Life / Tuya).
    pub power_w: Option<f64>,
}

/// The domains worth showing or controlling (not the internal ones).
const DOMAINS: &[&str] = &[
    "light", "switch", "fan", "climate", "cover", "lock", "media_player", "scene", "script", "sensor", "binary_sensor", "alarm_control_panel", "vacuum",
    "input_boolean", "humidifier", "water_heater", "button", "valve", "siren",
];

/// What the controllable ones are (the tab and "todas as luzes").
pub const CONTROLLABLE: &[&str] = &["light", "switch", "fan", "climate", "cover", "lock", "media_player", "scene", "script", "vacuum", "input_boolean", "humidifier", "water_heater", "button", "valve", "siren", "alarm_control_panel"];

pub fn entity_from(v: &Value, areas: &HashMap<String, String>) -> Option<Entity> {
    let id = v["entity_id"].as_str()?.to_string();
    let domain = id.split('.').next()?.to_string();
    if !DOMAINS.contains(&domain.as_str()) {
        return None;
    }
    let a = &v["attributes"];
    if a["hidden"].as_bool() == Some(true) {
        return None;
    }
    let state = v["state"].as_str().unwrap_or("").to_string();
    let name = a["friendly_name"].as_str().map(str::to_string).unwrap_or_else(|| id.split('.').nth(1).unwrap_or("").replace('_', " "));
    Some(Entity {
        brightness: a["brightness"].as_f64().filter(|_| state == "on").map(|b| ((b / 255.0) * 100.0).round() as u32),
        target_temp: a["temperature"].as_f64(),
        power_w: None,
        current_temp: a["current_temperature"].as_f64(),
        device_class: a["device_class"].as_str().unwrap_or("").to_string(),
        unit: a["unit_of_measurement"].as_str().unwrap_or("").to_string(),
        area: areas.get(&id).cloned().unwrap_or_default(),
        id,
        name,
        domain,
        state,
    })
}

struct Cache {
    at: Instant,
    entities: Vec<Entity>,
    areas: HashMap<String, String>,
    areas_at: Option<Instant>,
}

static CACHE: LazyLock<Mutex<Option<Cache>>> = LazyLock::new(|| Mutex::new(None));

fn invalidate() {
    *CACHE.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// "entity_id=Área" lines from a template (areas are not in /api/states).
const AREAS_TEMPLATE: &str = "{% for s in states %}{% set a = area_name(s.entity_id) %}{% if a %}{{ s.entity_id }}={{ a }}\n{% endif %}{% endfor %}";

pub fn parse_areas(text: &str) -> HashMap<String, String> {
    text.lines()
        .filter_map(|l| {
            let (id, area) = l.split_once('=')?;
            let (id, area) = (id.trim(), area.trim());
            (!id.is_empty() && !area.is_empty()).then(|| (id.to_string(), area.to_string()))
        })
        .collect()
}

/// Every device of the connected homes: Home Assistant's and Smart Life's
/// (Tuya ids start with "tuya:"). One failing does not hide the other.
pub async fn entities() -> Result<Vec<Entity>, String> {
    let mut list = Vec::new();
    let mut errors = Vec::new();
    if connected() {
        match ha_list().await {
            Ok(v) => list.extend(v),
            Err(e) => errors.push(e),
        }
    }
    if crate::tuya::connected() {
        match crate::tuya::entities().await {
            Ok(v) => list.extend(v),
            Err(e) => errors.push(e),
        }
    }
    if list.is_empty() && !errors.is_empty() {
        return Err(errors.join(" · "));
    }
    for e in &errors {
        crate::log::line(format!("casa: {e}"));
    }
    if !connected() && !crate::tuya::connected() {
        return Err("Nenhuma casa conectada. Conecte o Home Assistant ou o Smart Life em Ajustes.".into());
    }
    Ok(list)
}

/// Home Assistant's entities, fresh (states change all the time: 5 s cache; areas 10 min).
async fn ha_list() -> Result<Vec<Entity>, String> {
    let (areas_fresh, areas) = {
        let g = CACHE.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(c) = g.as_ref() {
            if c.at.elapsed() < Duration::from_secs(5) {
                return Ok(c.entities.clone());
            }
            (c.areas_at.is_some_and(|t| t.elapsed() < Duration::from_secs(600)), c.areas.clone())
        } else {
            (false, HashMap::new())
        }
    };
    let areas = if areas_fresh {
        areas
    } else {
        match call(reqwest::Method::POST, "/api/template", Some(&json!({ "template": AREAS_TEMPLATE }))).await {
            Ok(Value::String(t)) => parse_areas(&t),
            _ => areas,
        }
    };
    let v = call(reqwest::Method::GET, "/api/states", None).await?;
    let mut list: Vec<Entity> = v.as_array().map(|a| a.iter().filter_map(|s| entity_from(s, &areas)).collect()).unwrap_or_default();
    list.sort_by(|a, b| (a.area.to_lowercase(), a.name.to_lowercase()).cmp(&(b.area.to_lowercase(), b.name.to_lowercase())));
    *CACHE.lock().unwrap_or_else(|e| e.into_inner()) = Some(Cache { at: Instant::now(), entities: list.clone(), areas, areas_at: Some(Instant::now()) });
    Ok(list)
}

#[tauri::command]
pub async fn ha_entities() -> Result<Vec<Entity>, String> {
    Ok(entities().await?.into_iter().filter(|e| CONTROLLABLE.contains(&e.domain.as_str()) || e.domain == "sensor" || e.domain == "binary_sensor").collect())
}

// ── Words → entities ───────────────────────────────────────────────────────────

fn fold(s: &str) -> String {
    crate::trello::fold_name(&s.replace(['_', '.'], " "))
}

/// Words that say nothing about which device.
const FILLER: &[&str] = &[
    "a", "o", "as", "os", "da", "do", "das", "dos", "de", "na", "no", "nas", "nos", "em", "e", "um", "uma", "pra", "para", "pro", "por", "favor", "jarvis", "minha", "meu",
    "todas", "todos", "toda", "todo", "tudo", "casa",
];

/// Which domains a word points to ("luz" → light, switch).
fn domain_hint(word: &str) -> &'static [&'static str] {
    match word {
        "luz" | "luzes" | "lampada" | "lampadas" | "abajur" | "lustre" | "led" | "leds" | "fita" | "spot" | "spots" => &["light", "switch"],
        "ventilador" | "ventiladores" | "exaustor" => &["fan"],
        "ar" | "condicionado" | "termostato" | "climatizador" | "aquecedor" => &["climate"],
        "cortina" | "cortinas" | "persiana" | "persianas" | "portao" | "garagem" | "toldo" => &["cover"],
        "fechadura" | "tranca" => &["lock"],
        "tv" | "televisao" | "televisor" | "som" | "caixa" | "alexa" | "chromecast" => &["media_player"],
        "cena" | "cenas" | "modo" => &["scene", "script"],
        "aspirador" | "robo" => &["vacuum"],
        "tomada" | "tomadas" | "interruptor" => &["switch"],
        "alarme" => &["alarm_control_panel"],
        "umidificador" | "desumidificador" => &["humidifier"],
        "valvula" | "registro" | "irrigacao" => &["valve"],
        "sirene" => &["siren"],
        _ => &[],
    }
}

/// What a request matched: one device, several ("todas as luzes da sala"),
/// or a question back (two equally good).
#[derive(Debug, PartialEq)]
pub enum Resolved {
    One(Entity),
    Many(Vec<Entity>),
    Ambiguous(Vec<String>),
    None,
}

/// Finds the device(s) a request names, among `list`. Every content word
/// ("teto", "sala") counts where it appears in the name, the area or the id;
/// a device word ("luz", "ar") narrows the domain. "Todas/tudo" takes all
/// the best matches.
pub fn resolve(query: &str, list: &[Entity], only: &[&str]) -> Resolved {
    let q = fold(query);
    let words: Vec<&str> = q.split(' ').filter(|w| !w.is_empty()).collect();
    let all = words.iter().any(|w| matches!(*w, "todas" | "todos" | "tudo"));
    let hints: Vec<&str> = words.iter().flat_map(|w| domain_hint(w).iter().copied()).collect();
    let content: Vec<&str> = words.iter().copied().filter(|w| !FILLER.contains(w) && domain_hint(w).is_empty()).collect();
    if content.is_empty() && hints.is_empty() {
        return Resolved::None;
    }
    // An exact name or id wins at once.
    if let Some(e) = list.iter().find(|e| fold(&e.name) == q || e.id == query.trim()) {
        return Resolved::One(e.clone());
    }
    let mut scored: Vec<(i32, &Entity)> = list
        .iter()
        .filter(|e| only.is_empty() || only.contains(&e.domain.as_str()))
        .filter(|e| hints.is_empty() || hints.contains(&e.domain.as_str()))
        .filter_map(|e| {
            let hay = format!("{} {} {}", fold(&e.name), fold(&e.area), fold(e.id.split('.').nth(1).unwrap_or("")));
            let hay: Vec<&str> = hay.split(' ').collect();
            let has = |w: &&str| hay.iter().any(|h| h == w || (w.len() >= 4 && h.starts_with(*w)));
            let hits = content.iter().filter(|w| has(w)).count() as i32;
            if !content.is_empty() && hits == 0 {
                return None;
            }
            // The device word in the name ("Abajur") tells two lights apart;
            // the first domain it points to wins over the others (light over switch).
            let named = words.iter().filter(|w| !domain_hint(w).is_empty() && has(w)).count() as i32;
            let first_hint = hints.first().is_some_and(|d| *d == e.domain);
            Some((hits * 10 + named * 3 + i32::from(first_hint), e))
        })
        .collect();
    if scored.is_empty() {
        return Resolved::None;
    }
    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.name.cmp(&b.1.name)));
    let best = scored[0].0;
    let top: Vec<Entity> = scored.iter().filter(|(s, _)| *s == best).map(|(_, e)| (*e).clone()).collect();
    if all {
        // "todas as luzes (da sala)": every match with all the content words.
        let full = scored.iter().filter(|(s, _)| *s / 10 == best / 10).map(|(_, e)| (*e).clone()).collect::<Vec<_>>();
        return if full.len() == 1 { Resolved::One(full[0].clone()) } else { Resolved::Many(full) };
    }
    match top.len() {
        1 => Resolved::One(top[0].clone()),
        _ => Resolved::Ambiguous(top.iter().take(6).map(|e| label(e)).collect()),
    }
}

/// "Luz do teto (Sala)".
pub fn label(e: &Entity) -> String {
    if e.area.is_empty() || fold(&e.name).contains(&fold(&e.area)) {
        e.name.clone()
    } else {
        format!("{} ({})", e.name, e.area)
    }
}

/// How a state reads in Portuguese.
pub fn describe(e: &Entity) -> String {
    let st = match (e.domain.as_str(), e.state.as_str()) {
        (_, "unavailable") => "indisponível".to_string(),
        (_, "unknown") => "sem informação".to_string(),
        ("light", "on") => match e.brightness {
            Some(b) => format!("ligada, {b}%"),
            None => "ligada".into(),
        },
        ("light", "off") => "desligada".into(),
        ("switch", "on") => match e.power_w {
            Some(w) => format!("ligado, {w} W"),
            None => "ligado".into(),
        },
        ("fan" | "input_boolean" | "humidifier" | "siren", "on") => "ligado".into(),
        ("switch" | "fan" | "input_boolean" | "humidifier" | "siren", "off") => "desligado".into(),
        ("climate", mode) => {
            let mut s = match mode {
                "off" => "desligado".to_string(),
                "cool" => "resfriando".into(),
                "heat" => "aquecendo".into(),
                "auto" | "heat_cool" => "automático".into(),
                "dry" => "desumidificando".into(),
                "fan_only" => "só ventilação".into(),
                m => m.to_string(),
            };
            if let Some(t) = e.target_temp.filter(|_| mode != "off") {
                s.push_str(&format!(", em {t}°"));
            }
            if let Some(c) = e.current_temp {
                s.push_str(&format!(" (ambiente {c}°)"));
            }
            s
        }
        ("cover", "open") => "aberto".into(),
        ("cover", "closed") => "fechado".into(),
        ("cover", "opening") => "abrindo".into(),
        ("cover", "closing") => "fechando".into(),
        ("lock", "locked") => "trancada".into(),
        ("lock", "unlocked") => "destrancada".into(),
        ("lock", "jammed") => "travada com problema".into(),
        ("binary_sensor", "on") => match e.device_class.as_str() {
            "door" | "window" | "garage_door" | "opening" => "aberta".into(),
            "motion" | "occupancy" | "presence" => "com movimento".into(),
            "moisture" => "detectou água".into(),
            "smoke" => "detectou fumaça".into(),
            "gas" | "carbon_monoxide" => "detectou gás".into(),
            _ => "ativo".into(),
        },
        ("binary_sensor", "off") => match e.device_class.as_str() {
            "door" | "window" | "garage_door" | "opening" => "fechada".into(),
            "motion" | "occupancy" | "presence" => "sem movimento".into(),
            _ => "normal".into(),
        },
        ("media_player", "playing") => "tocando".into(),
        ("media_player", "paused") => "pausado".into(),
        ("media_player", "off" | "standby") => "desligado".into(),
        ("media_player", "on" | "idle") => "ligado".into(),
        ("alarm_control_panel", s) => match s {
            "disarmed" => "desarmado".into(),
            "armed_home" => "armado (em casa)".into(),
            "armed_away" => "armado (fora)".into(),
            "armed_night" => "armado (noite)".into(),
            "triggered" => "DISPARADO".into(),
            "arming" => "armando".into(),
            "pending" => "aguardando".into(),
            s => s.to_string(),
        },
        ("vacuum", "cleaning") => "limpando".into(),
        ("vacuum", "docked") => "na base".into(),
        ("vacuum", "returning") => "voltando para a base".into(),
        ("sensor", v) => format!("{v}{}", if e.unit.is_empty() { String::new() } else { format!(" {}", e.unit) }),
        ("scene" | "script" | "button", _) => "disponível".into(),
        (_, s) => s.to_string(),
    };
    format!("{}: {st}", label(e))
}

// ── Actions → services ─────────────────────────────────────────────────────────

/// One Home Assistant service call.
#[derive(Debug, Clone, PartialEq)]
pub struct ServiceCall {
    pub domain: String,
    pub service: String,
    pub data: Value,
}

fn sc(domain: &str, service: &str, data: Value) -> ServiceCall {
    ServiceCall { domain: domain.into(), service: service.into(), data }
}

/// The service for an action on a device. `value` is the number or text that
/// goes with it ("70" for brightness, "23" for temperature).
pub fn plan(action: &str, value: &str, e: &Entity) -> Result<ServiceCall, String> {
    let a = fold(action);
    let d = e.domain.as_str();
    let id = json!({ "entity_id": e.id });
    let with = |extra: Value| {
        let mut v = id.clone();
        if let (Some(m), Some(x)) = (v.as_object_mut(), extra.as_object()) {
            m.extend(x.clone());
        }
        v
    };
    let num = || value.trim().trim_end_matches(['%', '°']).replace(',', ".").parse::<f64>().map_err(|_| format!("Qual valor para \"{action}\"?"));
    let verb = a.split(' ').next().unwrap_or("");
    Ok(match (verb, d) {
        ("ligar" | "liga" | "acender" | "acende" | "ativar" | "ativa" | "on", "scene") => sc("scene", "turn_on", id),
        ("ligar" | "liga" | "acender" | "acende" | "ativar" | "ativa" | "rodar" | "executar" | "on", "script") => sc("script", "turn_on", id),
        (_, "button") => sc("button", "press", id),
        ("ligar" | "liga" | "acender" | "acende" | "ativar" | "on", "vacuum") => sc("vacuum", "start", id),
        ("desligar" | "desliga" | "voltar" | "parar" | "off", "vacuum") => sc("vacuum", "return_to_base", id),
        ("ligar" | "liga" | "acender" | "acende" | "ativar" | "on", "media_player" | "climate" | "light" | "switch" | "fan" | "input_boolean" | "humidifier" | "water_heater" | "siren") => sc(d, "turn_on", id),
        ("desligar" | "desliga" | "apagar" | "apaga" | "desativar" | "off", "media_player" | "climate" | "light" | "switch" | "fan" | "input_boolean" | "humidifier" | "water_heater" | "siren") => sc(d, "turn_off", id),
        ("alternar" | "toggle", "light" | "switch" | "fan" | "input_boolean" | "media_player") => sc(d, "toggle", id),
        ("brilho" | "intensidade", "light") => {
            let pct = num()?.clamp(0.0, 100.0);
            if pct == 0.0 {
                sc("light", "turn_off", id)
            } else {
                sc("light", "turn_on", with(json!({ "brightness_pct": pct.round() as u32 })))
            }
        }
        ("temperatura" | "temp", "climate" | "water_heater") => {
            let t = num()?;
            if !(5.0..=40.0).contains(&t) && d == "climate" {
                return Err(format!("{t}° está fora do normal para um ar/termostato."));
            }
            sc(d, "set_temperature", with(json!({ "temperature": t })))
        }
        ("modo", "climate") => {
            let mode = match fold(value).as_str() {
                "frio" | "resfriar" | "gelar" | "cool" => "cool",
                "quente" | "aquecer" | "heat" => "heat",
                "auto" | "automatico" => "heat_cool",
                "seco" | "desumidificar" | "dry" => "dry",
                "ventilar" | "ventilacao" | "ventilador" | "fan" => "fan_only",
                "desligado" | "off" => "off",
                other => return Err(format!("Modo \"{other}\" desconhecido (frio, quente, automático, seco, ventilar).")),
            };
            sc("climate", "set_hvac_mode", with(json!({ "hvac_mode": mode })))
        }
        ("velocidade", "fan") => sc("fan", "set_percentage", with(json!({ "percentage": num()?.clamp(0.0, 100.0).round() as u32 }))),
        ("abrir" | "abre", "cover") => sc("cover", "open_cover", id),
        ("fechar" | "fecha", "cover") => sc("cover", "close_cover", id),
        ("parar" | "para", "cover") => sc("cover", "stop_cover", id),
        ("posicao", "cover") => sc("cover", "set_cover_position", with(json!({ "position": num()?.clamp(0.0, 100.0).round() as u32 }))),
        ("abrir" | "abre", "valve") => sc("valve", "open_valve", id),
        ("fechar" | "fecha", "valve") => sc("valve", "close_valve", id),
        ("trancar" | "tranca" | "fechar" | "fecha", "lock") => sc("lock", "lock", id),
        ("destrancar" | "destranca" | "abrir" | "abre", "lock") => sc("lock", "unlock", id),
        ("volume", "media_player") => sc("media_player", "volume_set", with(json!({ "volume_level": (num()?.clamp(0.0, 100.0) / 100.0) }))),
        ("pausar" | "pausa", "media_player") => sc("media_player", "media_pause", id),
        ("tocar" | "toca" | "continuar" | "play", "media_player") => sc("media_player", "media_play", id),
        ("proxima" | "proximo" | "pular", "media_player") => sc("media_player", "media_next_track", id),
        ("mudo" | "silenciar", "media_player") => sc("media_player", "volume_mute", with(json!({ "is_volume_muted": true }))),
        ("armar", "alarm_control_panel") => {
            let svc = match fold(value).as_str() {
                "fora" | "ausente" | "away" => "alarm_arm_away",
                "noite" | "night" => "alarm_arm_night",
                _ => "alarm_arm_home",
            };
            sc("alarm_control_panel", svc, id)
        }
        ("desarmar", "alarm_control_panel") => sc("alarm_control_panel", "alarm_disarm", id),
        _ => return Err(format!("Não sei \"{action}\" para {} ({d}).", label(e))),
    })
}

/// Calls that must wait for Permitir: locks, alarms, sirens and garage/gate doors.
pub fn sensitive(call: &ServiceCall, e: &Entity) -> bool {
    match call.domain.as_str() {
        "lock" | "alarm_control_panel" | "siren" => true,
        "cover" => matches!(e.device_class.as_str(), "garage" | "gate" | "door") && call.service != "stop_cover",
        _ => false,
    }
}

async fn run_call(c: &ServiceCall) -> Result<(), String> {
    // A Smart Life / Tuya device: its own cloud.
    if c.data["entity_id"].as_str().is_some_and(|id| id.starts_with("tuya:")) {
        return crate::tuya::run(c).await;
    }
    call(reqwest::Method::POST, &format!("/api/services/{}/{}", c.domain, c.service), Some(&c.data)).await?;
    invalidate();
    Ok(())
}

/// "Luz da sala: ligada, 70%" after an action (Home Assistant needs a moment).
async fn after(ids: &[String]) -> String {
    tokio::time::sleep(Duration::from_millis(700)).await;
    match entities().await {
        Ok(list) => ids.iter().filter_map(|id| list.iter().find(|e| &e.id == id)).map(describe).collect::<Vec<_>>().join("; "),
        Err(_) => String::new(),
    }
}

/// Does `action` on what `target` names. Sensitive calls go to `queue` (Permitir).
pub async fn control(target: &str, action: &str, value: &str, queue: &mut (dyn FnMut(&str, &str, &str) -> crate::jarvis_brain::PendingAction + Send)) -> Result<String, String> {
    let list = entities().await?;
    let found = match resolve(target, &list, CONTROLLABLE) {
        Resolved::One(e) => vec![e],
        Resolved::Many(v) => v,
        Resolved::Ambiguous(opts) => return Err(format!("Achei mais de um: {}. Qual deles?", opts.join(", "))),
        Resolved::None => return Err(format!("Não achei \"{target}\" no Home Assistant. Use casa_estado para ver os nomes, ou casa_assist.")),
    };
    if found.len() > 25 {
        return Err(format!("Isso pegaria {} dispositivos; seja mais específico.", found.len()));
    }
    let mut done: Vec<String> = Vec::new();
    let mut waiting: Vec<String> = Vec::new();
    let mut errors: Vec<String> = Vec::new();
    for e in &found {
        let c = match plan(action, value, e) {
            Ok(c) => c,
            Err(err) => {
                errors.push(err);
                continue;
            }
        };
        if sensitive(&c, e) {
            let cmd = json!({ "domain": c.domain, "service": c.service, "data": c.data, "label": label(e) }).to_string();
            let desc = format!("Home Assistant: {} — {}", label(e), human_service(&c));
            queue(CONFIRM_KIND, &cmd, &desc);
            waiting.push(label(e));
            continue;
        }
        match run_call(&c).await {
            Ok(()) => done.push(e.id.clone()),
            Err(err) => errors.push(err),
        }
    }
    let mut out = String::new();
    if !done.is_empty() {
        out.push_str(&format!("Feito. {}", after(&done).await));
    }
    if !waiting.is_empty() {
        out.push_str(&format!(" AGUARDANDO o usuário tocar em Permitir para: {}. Não diga que já fez.", waiting.join(", ")));
    }
    if done.is_empty() && waiting.is_empty() {
        return Err(errors.join(" "));
    }
    if !errors.is_empty() {
        out.push_str(&format!(" Falhou: {}", errors.join(" ")));
    }
    Ok(out.trim().to_string())
}

fn human_service(c: &ServiceCall) -> String {
    match (c.domain.as_str(), c.service.as_str()) {
        ("lock", "lock") => "trancar".into(),
        ("lock", "unlock") => "destrancar".into(),
        ("alarm_control_panel", "alarm_disarm") => "desarmar o alarme".into(),
        ("alarm_control_panel", s) if s.starts_with("alarm_arm") => "armar o alarme".into(),
        ("cover", "open_cover") => "abrir".into(),
        ("cover", "close_cover") => "fechar".into(),
        ("siren", "turn_on") => "ligar a sirene".into(),
        (_, s) => s.replace('_', " "),
    }
}

/// Runs a call the user allowed (Permitir).
pub async fn run_confirmed(command: &str) -> Result<String, String> {
    let v: Value = serde_json::from_str(command).map_err(|_| "Ação inválida.".to_string())?;
    let c = ServiceCall {
        domain: v["domain"].as_str().unwrap_or("").to_string(),
        service: v["service"].as_str().unwrap_or("").to_string(),
        data: v["data"].clone(),
    };
    if c.domain.is_empty() || c.service.is_empty() {
        return Err("Ação inválida.".into());
    }
    run_call(&c).await?;
    Ok(format!("Feito: {} — {}.", v["label"].as_str().unwrap_or(""), human_service(&c)))
}

/// What is going on at home: the matches for `query`, or a summary.
pub async fn state(query: &str) -> Result<String, String> {
    let list = entities().await?;
    if !query.trim().is_empty() {
        let found = match resolve(query, &list, &[]) {
            Resolved::One(e) => vec![e],
            Resolved::Many(v) => v,
            Resolved::Ambiguous(_) | Resolved::None => {
                // Loose: every device whose name or area has a word of the query.
                let q = fold(query);
                let ws: Vec<&str> = q.split(' ').filter(|w| w.len() > 2 && !FILLER.contains(w)).collect();
                list.iter().filter(|e| ws.iter().any(|w| fold(&format!("{} {}", e.name, e.area)).contains(w))).cloned().collect()
            }
        };
        if found.is_empty() {
            return Ok(format!("Nada com \"{query}\" no Home Assistant."));
        }
        return Ok(found.iter().take(30).map(describe).collect::<Vec<_>>().join("\n"));
    }
    Ok(summary(&list))
}

/// "3 luzes acesas: …; aberto: …; temperaturas: …" — the house at a glance.
pub fn summary(list: &[Entity]) -> String {
    let mut lines: Vec<String> = Vec::new();
    let on: Vec<String> = list.iter().filter(|e| e.domain == "light" && e.state == "on").map(label).collect();
    lines.push(match on.len() {
        0 => "Nenhuma luz acesa.".into(),
        n => format!("{n} luz(es) acesa(s): {}.", on.join(", ")),
    });
    let open: Vec<String> = list
        .iter()
        .filter(|e| (e.domain == "binary_sensor" && matches!(e.device_class.as_str(), "door" | "window" | "garage_door" | "opening") && e.state == "on") || (e.domain == "cover" && e.state == "open") || (e.domain == "lock" && e.state == "unlocked"))
        .map(|e| describe(e))
        .collect();
    if !open.is_empty() {
        lines.push(format!("Abertos/destrancados: {}.", open.join("; ")));
    }
    let alerts: Vec<String> = list.iter().filter(|e| e.domain == "binary_sensor" && matches!(e.device_class.as_str(), "smoke" | "gas" | "moisture" | "carbon_monoxide" | "safety" | "problem") && e.state == "on").map(describe).collect();
    if !alerts.is_empty() {
        lines.push(format!("ALERTAS: {}.", alerts.join("; ")));
    }
    let climate: Vec<String> = list.iter().filter(|e| e.domain == "climate" && e.state != "off").map(describe).collect();
    if !climate.is_empty() {
        lines.push(format!("Climatização: {}.", climate.join("; ")));
    }
    let temps: Vec<String> = list.iter().filter(|e| e.domain == "sensor" && e.device_class == "temperature" && e.state.parse::<f64>().is_ok()).take(6).map(describe).collect();
    if !temps.is_empty() {
        lines.push(format!("Temperaturas: {}.", temps.join("; ")));
    }
    let playing: Vec<String> = list.iter().filter(|e| e.domain == "media_player" && e.state == "playing").map(label).collect();
    if !playing.is_empty() {
        lines.push(format!("Tocando: {}.", playing.join(", ")));
    }
    if let Some(alarm) = list.iter().find(|e| e.domain == "alarm_control_panel") {
        lines.push(format!("{}.", describe(alarm)));
    }
    lines.join("\n")
}

/// Orders that must go through Permitir: Assist would just do them.
pub fn assist_blocked(text: &str) -> bool {
    let f = fold(text);
    let words: Vec<&str> = f.split(' ').collect();
    let has = |w: &str| words.iter().any(|x| x.starts_with(w));
    has("destranc") || has("desarm") || has("tranc") || has("fechadura") || has("alarme") || has("sirene") || has("portao") || has("garagem") || has("unlock") || has("disarm")
}

/// A sentence for Home Assistant's own Assist (its intents and aliases).
pub async fn assist(text: &str) -> Result<String, String> {
    if !connected() {
        return Err("O Assist é do Home Assistant, que não está conectado. Use casa_controlar.".into());
    }
    if assist_blocked(text) {
        return Err("Trancas, alarme, sirene e portão não vão pelo Assist: use casa_controlar (fica aguardando Permitir).".into());
    }
    let v = call(reqwest::Method::POST, "/api/conversation/process", Some(&json!({ "text": text, "language": "pt-BR" }))).await?;
    invalidate();
    let speech = v["response"]["speech"]["plain"]["speech"].as_str().unwrap_or("").trim().to_string();
    if v["response"]["response_type"].as_str() == Some("error") {
        return Err(if speech.is_empty() { "O Assist do Home Assistant não entendeu.".into() } else { speech });
    }
    Ok(if speech.is_empty() { "Feito pelo Assist do Home Assistant.".into() } else { speech })
}

/// The panel's tiles: turn a device on/off (or run a scene) by its id.
#[tauri::command]
pub async fn ha_toggle(entity_id: String) -> Result<Entity, String> {
    let list = entities().await?;
    let e = list.iter().find(|e| e.id == entity_id).ok_or("Dispositivo não encontrado.")?.clone();
    let action = match (e.domain.as_str(), e.state.as_str()) {
        ("scene" | "script" | "button", _) => "ativar",
        ("lock" | "alarm_control_panel" | "siren", _) => return Err("Por segurança, trancas, alarmes e sirenes só pelo Home Assistant ou por voz (com Permitir).".into()),
        ("cover", _) if matches!(e.device_class.as_str(), "garage" | "gate" | "door") => return Err("Por segurança, portão e garagem só por voz (com Permitir).".into()),
        ("cover", "open" | "opening") => "fechar",
        ("cover", _) => "abrir",
        (_, "on" | "playing" | "paused" | "idle" | "cleaning") => "desligar",
        _ => "ligar",
    };
    let c = plan(action, "", &e)?;
    if sensitive(&c, &e) {
        return Err("Por segurança, isso só por voz (com Permitir).".into());
    }
    run_call(&c).await?;
    tokio::time::sleep(Duration::from_millis(600)).await;
    let list = entities().await?;
    list.into_iter().find(|x| x.id == entity_id).ok_or_else(|| "Dispositivo sumiu.".into())
}

// ── Brain: tools, rules, quick path ────────────────────────────────────────────

/// The tools, only when connected (no point offering them otherwise).
pub fn declarations() -> Vec<Value> {
    if !any_connected() {
        return Vec::new();
    }
    let mut tools = vec![
        json!({
            "name": "casa_estado",
            "description": "Casa inteligente (Home Assistant e/ou Smart Life/Tuya): o que está ligado/aberto, consumo das tomadas, temperaturas, alarme. Sem consulta = resumo da casa; com consulta = os dispositivos que batem ('luzes da sala', 'porta', 'ar do quarto').",
            "parameters": {"type": "OBJECT", "properties": {
                "consulta": {"type": "STRING", "description": "O que procurar (vazio = resumo)."}
            }}
        }),
        json!({
            "name": "casa_controlar",
            "description": "Controla dispositivos da casa (Home Assistant e/ou Smart Life/Tuya) pelo nome falado. Ex.: alvo 'luz da sala' acao 'ligar'; alvo 'todas as luzes' acao 'desligar'; alvo 'ar do quarto' acao 'temperatura' valor '23'; alvo 'cortina' acao 'abrir'; alvo 'luz da cozinha' acao 'brilho' valor '40'. Trancas, alarme e portão ficam aguardando Permitir.",
            "parameters": {"type": "OBJECT", "properties": {
                "alvo": {"type": "STRING", "description": "O dispositivo como o usuário falou ('luz do quarto', 'tv da sala', 'cena cinema', 'todas as luzes da sala')."},
                "acao": {"type": "STRING", "description": "ligar, desligar, alternar, brilho, temperatura, modo, velocidade, abrir, fechar, parar, posicao, trancar, destrancar, volume, pausar, tocar, proxima, armar, desarmar, ativar."},
                "valor": {"type": "STRING", "description": "Número ou texto da ação: brilho/volume/posição em %, temperatura em °, modo do ar (frio, quente, automático, seco, ventilar), alarme (casa, fora, noite)."}
            }, "required": ["alvo", "acao"]}
        })
    ];
    // Assist is Home Assistant's own; Smart Life has nothing like it.
    if connected() {
        tools.push(json!({
            "name": "casa_assist",
            "description": "Manda uma frase para o Assist do próprio Home Assistant (usa os apelidos e automações dele). Use quando casa_controlar não achar o dispositivo ou para pedidos que o Home Assistant entende melhor.",
            "parameters": {"type": "OBJECT", "properties": {
                "texto": {"type": "STRING", "description": "O pedido em português, como o usuário falou."}
            }, "required": ["texto"]}
        }));
    }
    tools
}

/// The rule for the brain's prompt, for what is connected.
pub fn prompt_rule() -> String {
    let which = match (connected(), crate::tuya::connected()) {
        (true, true) => "Home Assistant e Smart Life/Tuya conectados",
        (true, false) => "Home Assistant conectado",
        _ => "Smart Life/Tuya conectado",
    };
    let assist = if connected() { " Se não achar o dispositivo, tente `casa_assist` com a frase do usuário." } else { "" };
    format!(
        "\nCasa inteligente ({which}): luzes, tomadas, ar, cortinas, TV, cenas, alarme → `casa_controlar` (ou `casa_estado` para ver como está, incluindo o consumo das tomadas).{assist} Trancas, alarme e portão ficam aguardando Permitir — avise e não diga que já fez. Responda curto (\"Tomada da sala ligada.\")."
    )
}

pub fn status_line(name: &str, args: &Value) -> Option<(String, String)> {
    let s = |k: &str| args[k].as_str().unwrap_or("").to_string();
    Some(match name {
        "casa_estado" => ("Vendo a casa…".into(), s("consulta")),
        "casa_controlar" => ("Na casa…".into(), format!("{} {}", s("acao"), s("alvo")).trim().to_string()),
        "casa_assist" => ("Pedindo ao Home Assistant…".into(), s("texto")),
        _ => return None,
    })
}

pub async fn run_tool(name: &str, args: &Value, queue: &mut (dyn FnMut(&str, &str, &str) -> crate::jarvis_brain::PendingAction + Send)) -> Option<Result<String, String>> {
    let s = |k: &str| args[k].as_str().map(str::trim).unwrap_or("").to_string();
    Some(match name {
        "casa_estado" => state(&s("consulta")).await,
        "casa_controlar" => control(&s("alvo"), &s("acao"), &s("valor"), queue).await,
        "casa_assist" => assist(&s("texto")).await,
        _ => return None,
    })
}

/// "Liga a luz da sala" → ("ligar", "luz da sala"). Only the simple on/off/
/// open/close verbs, and only with a device word or a known device name.
pub fn quick_parse(said: &str) -> Option<(&'static str, String)> {
    let f = fold(said);
    let f = f.strip_prefix("jarvis ").unwrap_or(&f).to_string();
    const VERBS: &[(&str, &str)] = &[
        ("acende ", "ligar"),
        ("acenda ", "ligar"),
        ("liga ", "ligar"),
        ("ligue ", "ligar"),
        ("apaga ", "desligar"),
        ("apague ", "desligar"),
        ("desliga ", "desligar"),
        ("desligue ", "desligar"),
        ("abre ", "abrir"),
        ("abra ", "abrir"),
        ("fecha ", "fechar"),
        ("feche ", "fechar"),
    ];
    let (verb, rest) = VERBS.iter().find_map(|(p, v)| f.strip_prefix(p).map(|r| (*v, r.trim().to_string())))?;
    if rest.is_empty() || rest.contains(" e ") || rest.split(' ').count() > 7 {
        return None;
    }
    // Things the other quick paths own.
    const NOT_HOME: &[&str] = &[
        "microfone", "mic", "pc", "computador", "musica", "spotify", "volume", "camera", "gravacao", "reuniao", "chamada", "ligacao", "whatsapp",
        "obs", "navegador", "chrome", "site", "app", "aplicativo", "programa", "aba", "janela", "pasta", "arquivo",
        // The agenda, reminders and messages are not devices ("apaga o lembrete", "desliga o alarme do celular").
        "evento", "compromisso", "lembrete", "lembretes", "timer", "despertador", "email", "mensagem", "mensagens", "notificacao", "notificacoes", "card", "tarefa",
    ];
    if rest.split(' ').any(|w| NOT_HOME.contains(&w)) || rest.starts_with("para ") || rest.starts_with("pra ") {
        return None;
    }
    Some((verb, rest))
}

/// The instant path: a simple on/off/open/close that matches exactly one
/// device (or "todas as luzes…"), done without AI. None = let the brain decide.
pub async fn quick(said: &str) -> Option<String> {
    if !any_connected() {
        return None;
    }
    let (verb, target) = quick_parse(said)?;
    let list = entities().await.ok()?;
    // "Abre/fecha" only for covers and valves (else "abre o YouTube" is an app).
    let only: &[&str] = if matches!(verb, "abrir" | "fechar") { &["cover", "valve"] } else { &["light", "switch", "fan", "climate", "media_player", "input_boolean", "humidifier", "scene", "script"] };
    let found = match resolve(&target, &list, only) {
        Resolved::One(e) => vec![e],
        Resolved::Many(v) if v.len() <= 25 => v,
        _ => return None,
    };
    let mut ids = Vec::new();
    for e in &found {
        let c = plan(verb, "", e).ok()?;
        if sensitive(&c, e) {
            return None;
        }
        if let Err(err) = run_call(&c).await {
            return Some(err);
        }
        ids.push(e.id.clone());
    }
    crate::log::line(format!("casa: {verb} {} dispositivo(s)", ids.len()));
    let what = if found.len() == 1 { label(&found[0]) } else { format!("{} dispositivos", found.len()) };
    let done = match verb {
        "ligar" => "ligado(s)",
        "desligar" => "desligado(s)",
        "abrir" => "abrindo",
        _ => "fechando",
    };
    Some(if found.len() == 1 {
        match (verb, found[0].domain.as_str()) {
            ("ligar", "light") => format!("{what}: acesa."),
            ("desligar", "light") => format!("{what}: apagada."),
            ("ligar", "scene" | "script") => format!("{what}: ativada."),
            ("ligar", _) => format!("{what}: ligado."),
            ("desligar", _) => format!("{what}: desligado."),
            ("abrir", _) => format!("{what}: abrindo."),
            _ => format!("{what}: fechando."),
        }
    } else {
        format!("Pronto: {what} {done}.")
    })
}

// ── Alerts (WebSocket) ─────────────────────────────────────────────────────────

#[derive(Serialize, Clone)]
struct AlertEvent {
    title: String,
    body: String,
    alarm: bool,
}

/// The alert for a state change, if it deserves one: (title, body, alarm).
pub fn alert_for(entity_id: &str, old: &str, new_state: &Value) -> Option<(String, String, bool)> {
    let new = new_state["state"].as_str().unwrap_or("");
    if old == new || old == "unavailable" || old == "unknown" || old.is_empty() {
        return None;
    }
    let a = &new_state["attributes"];
    let name = a["friendly_name"].as_str().unwrap_or(entity_id).to_string();
    let class = a["device_class"].as_str().unwrap_or("");
    let domain = entity_id.split('.').next().unwrap_or("");
    match (domain, class, new) {
        ("binary_sensor", "door" | "garage_door" | "opening", "on") => Some((name, "abriu".into(), false)),
        ("binary_sensor", "window", "on") => Some((name, "janela aberta".into(), false)),
        ("binary_sensor", "smoke", "on") => Some((name, "FUMAÇA detectada!".into(), true)),
        ("binary_sensor", "gas" | "carbon_monoxide", "on") => Some((name, "GÁS detectado!".into(), true)),
        ("binary_sensor", "moisture", "on") => Some((name, "vazamento de água detectado".into(), true)),
        ("binary_sensor", "safety" | "problem", "on") => Some((name, "problema detectado".into(), false)),
        ("alarm_control_panel", _, "triggered") => Some((name, "ALARME DISPARADO!".into(), true)),
        ("lock", _, "jammed") => Some((name, "a fechadura travou".into(), false)),
        _ => None,
    }
}

/// Listens to Home Assistant's events and alerts in the notch. Reconnects by
/// itself; does nothing while not connected or with the alerts off.
pub fn spawn(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let mut wait = 10u64;
        loop {
            tokio::time::sleep(Duration::from_secs(wait)).await;
            if !connected() || !crate::settings::load().jarvis_ha_alerts {
                wait = 30;
                continue;
            }
            match listen(&app).await {
                Ok(()) => wait = 10,
                Err(e) => {
                    crate::log::line(format!("casa: avisos: {e}"));
                    wait = (wait * 2).clamp(20, 300);
                }
            }
        }
    });
}

async fn listen(app: &AppHandle) -> Result<(), String> {
    let base = base().ok_or("sem endereço")?;
    let token = secrets::get(TOKEN_KEY).ok_or("sem token")?;
    let (mut ws, _) = tokio::time::timeout(Duration::from_secs(8), tokio_tungstenite::connect_async(ws_url(&base)))
        .await
        .map_err(|_| "tempo esgotado".to_string())?
        .map_err(|e| e.to_string())?;
    let mut last: HashMap<String, Instant> = HashMap::new();
    let mut authed = false;
    let mut checked = Instant::now();
    loop {
        // Every minute: still wanted? (disconnected, alerts turned off.)
        if checked.elapsed() > Duration::from_secs(60) {
            checked = Instant::now();
            if !connected() || !crate::settings::load().jarvis_ha_alerts {
                let _ = ws.close(None).await;
                return Ok(());
            }
        }
        let msg = match tokio::time::timeout(Duration::from_secs(90), ws.next()).await {
            Err(_) => {
                // Quiet for long: a ping keeps the connection honest.
                ws.send(Message::Text(json!({ "id": 99, "type": "ping" }).to_string())).await.map_err(|e| e.to_string())?;
                continue;
            }
            Ok(None) => return Err("conexão fechada".into()),
            Ok(Some(Err(e))) => return Err(e.to_string()),
            Ok(Some(Ok(Message::Text(t)))) => t,
            Ok(Some(Ok(Message::Close(_)))) => return Err("conexão fechada".into()),
            Ok(Some(Ok(_))) => continue,
        };
        let v: Value = serde_json::from_str(&msg).unwrap_or(Value::Null);
        match v["type"].as_str().unwrap_or("") {
            "auth_required" => {
                ws.send(Message::Text(json!({ "type": "auth", "access_token": token }).to_string())).await.map_err(|e| e.to_string())?;
            }
            "auth_invalid" => return Err("token recusado".into()),
            "auth_ok" if !authed => {
                authed = true;
                ws.send(Message::Text(json!({ "id": 1, "type": "subscribe_events", "event_type": "state_changed" }).to_string())).await.map_err(|e| e.to_string())?;
                crate::log::line("casa: ouvindo os avisos do Home Assistant");
            }
            "event" => {
                let d = &v["event"]["data"];
                let id = d["entity_id"].as_str().unwrap_or("");
                let old = d["old_state"]["state"].as_str().unwrap_or("");
                if d["new_state"].is_null() {
                    continue;
                }
                if let Some((title, body, alarm)) = alert_for(id, old, &d["new_state"]) {
                    // The same device at most once a minute (a door bouncing).
                    if last.get(id).is_some_and(|t| t.elapsed() < Duration::from_secs(60)) {
                        continue;
                    }
                    last.insert(id.to_string(), Instant::now());
                    invalidate();
                    crate::log::line(format!("casa: aviso {}", crate::log::private(&format!("{title} {body}"))));
                    // Danger always speaks; the rest waits while playing or recording.
                    if !alarm {
                        if let Some(why) = crate::dnd::quiet().await {
                            crate::dnd::hold_alert(&format!("{title}: {body}"), why);
                            continue;
                        }
                    }
                    let _ = app.emit_to(crate::island::WINDOW_LABEL, "jarvis-alert", AlertEvent { title, body, alarm });
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ent(id: &str, name: &str, area: &str, state: &str) -> Entity {
        Entity { id: id.into(), name: name.into(), domain: id.split('.').next().unwrap().into(), state: state.into(), area: area.into(), ..Default::default() }
    }

    fn house() -> Vec<Entity> {
        vec![
            ent("light.sala_teto", "Teto", "Sala", "on"),
            ent("light.sala_abajur", "Abajur", "Sala", "off"),
            ent("light.quarto", "Luz do quarto", "Quarto", "off"),
            ent("switch.cafeteira", "Cafeteira", "Cozinha", "off"),
            ent("climate.quarto", "Ar do quarto", "Quarto", "cool"),
            ent("cover.cortina_sala", "Cortina", "Sala", "closed"),
            Entity { device_class: "garage".into(), ..ent("cover.garagem", "Portão da garagem", "", "closed") },
            ent("lock.porta", "Fechadura da porta", "Entrada", "locked"),
            ent("scene.cinema", "Cinema", "", "unknown"),
            ent("media_player.tv_sala", "TV", "Sala", "off"),
        ]
    }

    #[test]
    fn urls_are_cleaned() {
        assert_eq!(normalize_url("homeassistant.local:8123/").unwrap(), "http://homeassistant.local:8123");
        assert_eq!(normalize_url(" https://casa.ui.nabu.casa/lovelace/0 ").unwrap(), "https://casa.ui.nabu.casa");
        assert!(normalize_url("").is_err());
        assert_eq!(ws_url("http://192.168.0.10:8123"), "ws://192.168.0.10:8123/api/websocket");
        assert_eq!(ws_url("https://casa.ui.nabu.casa"), "wss://casa.ui.nabu.casa/api/websocket");
    }

    #[test]
    fn spoken_names_find_the_device() {
        let h = house();
        let one = |q: &str| match resolve(q, &h, CONTROLLABLE) {
            Resolved::One(e) => e.id,
            other => format!("{other:?}"),
        };
        assert_eq!(one("luz do quarto"), "light.quarto");
        assert_eq!(one("abajur da sala"), "light.sala_abajur");
        assert_eq!(one("o ar do quarto"), "climate.quarto");
        assert_eq!(one("cafeteira"), "switch.cafeteira");
        assert_eq!(one("cena cinema"), "scene.cinema");
        assert_eq!(one("a tv da sala"), "media_player.tv_sala");
        assert_eq!(one("Portão da garagem"), "cover.garagem");
        // Two lights in the living room: ask which one.
        assert!(matches!(resolve("luz da sala", &h, CONTROLLABLE), Resolved::Ambiguous(v) if v.len() == 2));
        // "Todas as luzes da sala": both.
        match resolve("todas as luzes da sala", &h, CONTROLLABLE) {
            Resolved::Many(v) => assert_eq!(v.iter().map(|e| e.id.as_str()).collect::<Vec<_>>(), vec!["light.sala_abajur", "light.sala_teto"]),
            other => panic!("{other:?}"),
        }
        assert_eq!(resolve("geladeira", &h, CONTROLLABLE), Resolved::None);
        assert_eq!(resolve("a", &h, CONTROLLABLE), Resolved::None);
    }

    #[test]
    fn actions_become_services() {
        let h = house();
        let light = &h[0];
        assert_eq!(plan("ligar", "", light).unwrap(), sc("light", "turn_on", json!({"entity_id": "light.sala_teto"})));
        assert_eq!(plan("brilho", "40%", light).unwrap().data["brightness_pct"], 40);
        assert_eq!(plan("brilho", "0", light).unwrap().service, "turn_off");
        let ar = &h[4];
        assert_eq!(plan("temperatura", "23,5", ar).unwrap().data["temperature"], 23.5);
        assert_eq!(plan("modo", "frio", ar).unwrap().data["hvac_mode"], "cool");
        assert!(plan("temperatura", "90", ar).is_err());
        assert!(plan("temperatura", "", ar).is_err());
        assert_eq!(plan("abrir", "", &h[5]).unwrap().service, "open_cover");
        assert_eq!(plan("ligar", "", &h[8]).unwrap().domain, "scene");
        assert_eq!(plan("volume", "30", &h[9]).unwrap().data["volume_level"], 0.3);
        assert!(plan("brilho", "50", &h[3]).is_err(), "a switch has no brightness");
    }

    #[test]
    fn dangerous_things_wait_for_permission() {
        let h = house();
        let unlock = plan("destrancar", "", &h[7]).unwrap();
        assert!(sensitive(&unlock, &h[7]));
        let garage = plan("abrir", "", &h[6]).unwrap();
        assert!(sensitive(&garage, &h[6]));
        assert!(!sensitive(&plan("abrir", "", &h[5]).unwrap(), &h[5]), "a curtain is fine");
        assert!(!sensitive(&plan("ligar", "", &h[0]).unwrap(), &h[0]));
    }

    #[test]
    fn states_read_in_portuguese() {
        let mut l = ent("light.sala_teto", "Teto", "Sala", "on");
        l.brightness = Some(70);
        assert_eq!(describe(&l), "Teto (Sala): ligada, 70%");
        let mut ar = ent("climate.quarto", "Ar do quarto", "Quarto", "cool");
        ar.target_temp = Some(23.0);
        ar.current_temp = Some(26.5);
        assert_eq!(describe(&ar), "Ar do quarto: resfriando, em 23° (ambiente 26.5°)");
        let mut porta = ent("binary_sensor.porta", "Porta da frente", "", "on");
        porta.device_class = "door".into();
        assert_eq!(describe(&porta), "Porta da frente: aberta");
        let s = summary(&[l, porta, ent("light.quarto", "Luz do quarto", "Quarto", "off")]);
        assert!(s.starts_with("1 luz(es) acesa(s): Teto (Sala)."), "{s}");
        assert!(s.contains("Abertos/destrancados: Porta da frente: aberta."), "{s}");
    }

    #[test]
    fn home_assistant_states_are_read() {
        let areas = parse_areas("light.sala_teto=Sala\nlight.x=\n\nsensor.t=Quarto\n");
        assert_eq!(areas.len(), 2);
        let v = json!({"entity_id": "light.sala_teto", "state": "on", "attributes": {"friendly_name": "Teto", "brightness": 128}});
        let e = entity_from(&v, &areas).unwrap();
        assert_eq!((e.area.as_str(), e.brightness), ("Sala", Some(50)));
        assert!(entity_from(&json!({"entity_id": "sun.sun", "state": "above_horizon"}), &areas).is_none(), "internal domains are left out");
        assert!(entity_from(&json!({"entity_id": "light.x", "state": "on", "attributes": {"hidden": true}}), &areas).is_none());
    }

    #[test]
    fn the_quick_path_takes_only_simple_home_orders() {
        assert_eq!(quick_parse("Jarvis, liga a luz da sala"), Some(("ligar", "a luz da sala".into())));
        assert_eq!(quick_parse("apaga todas as luzes"), Some(("desligar", "todas as luzes".into())));
        assert_eq!(quick_parse("apaga o lembrete das 15h"), None);
        assert_eq!(quick_parse("desliga o despertador"), None);
        assert_eq!(quick_parse("fecha a cortina"), Some(("fechar", "a cortina".into())));
        assert_eq!(quick_parse("desliga o microfone"), None);
        assert_eq!(quick_parse("liga para a Carol"), None);
        assert_eq!(quick_parse("abre o chrome"), None);
        assert_eq!(quick_parse("liga a luz e toca música"), None);
        assert_eq!(quick_parse("qual a temperatura"), None);
    }

    #[test]
    fn assist_never_unlocks_or_disarms() {
        assert!(assist_blocked("destranca a porta da frente"));
        assert!(assist_blocked("desarmar o alarme"));
        assert!(assist_blocked("abre o portão"));
        assert!(assist_blocked("Abrir a garagem"));
        assert!(!assist_blocked("liga a luz da varanda"));
        assert!(!assist_blocked("modo cinema"));
    }

    #[test]
    fn alerts_only_for_what_matters() {
        let door = json!({"state": "on", "attributes": {"friendly_name": "Porta da frente", "device_class": "door"}});
        assert_eq!(alert_for("binary_sensor.porta", "off", &door), Some(("Porta da frente".into(), "abriu".into(), false)));
        assert_eq!(alert_for("binary_sensor.porta", "on", &door), None, "no change");
        assert_eq!(alert_for("binary_sensor.porta", "unavailable", &door), None, "coming back online");
        let smoke = json!({"state": "on", "attributes": {"friendly_name": "Detector", "device_class": "smoke"}});
        assert!(alert_for("binary_sensor.fumaca", "off", &smoke).unwrap().2, "smoke is an alarm");
        let motion = json!({"state": "on", "attributes": {"device_class": "motion"}});
        assert_eq!(alert_for("binary_sensor.mov", "off", &motion), None, "motion is too often");
        let alarm = json!({"state": "triggered", "attributes": {"friendly_name": "Alarme"}});
        assert!(alert_for("alarm_control_panel.casa", "armed_away", &alarm).unwrap().2);
    }
}
