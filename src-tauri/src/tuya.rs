//! Smart Life / Tuya: the user's Wi-Fi plugs, lights, switches, curtains and
//! sensors, through Tuya's official cloud API (Tuya IoT Platform).
//!
//! The user makes a free cloud project at iot.tuya.com, links their Smart Life
//! app account to it (a QR code) and gives the Jarvis the project's Access ID
//! and Access Secret (kept in the OS keychain) and its data center (settings).
//!
//! Devices become the same `Entity` as Home Assistant's, with ids
//! `tuya:<device id>:<code>`, so voice, the Casa tab and Permitir work for
//! both. Requests are signed with HMAC-SHA256 (Tuya's "new" signature).

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use hmac::{Hmac, Mac};
use serde::Serialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::home_assistant::{Entity, ServiceCall};
use crate::secrets;

const ID_KEY: &str = "tuya-access-id";
const SECRET_KEY: &str = "tuya-access-secret";

/// Tuya's data centers: (setting, label, API host).
pub const REGIONS: &[(&str, &str, &str)] = &[
    ("us", "Américas (oeste) — Brasil e a maior parte das Américas", "https://openapi.tuyaus.com"),
    ("us-e", "Américas (leste)", "https://openapi-ueaz.tuyaus.com"),
    ("eu", "Europa (central)", "https://openapi.tuyaeu.com"),
    ("eu-w", "Europa (oeste)", "https://openapi-weaz.tuyaeu.com"),
    ("in", "Índia", "https://openapi.tuyain.com"),
    ("cn", "China", "https://openapi.tuyacn.com"),
];

fn host(region: &str) -> &'static str {
    REGIONS.iter().find(|r| r.0 == region).map(|r| r.2).unwrap_or(REGIONS[0].2)
}

fn creds() -> Option<(String, String)> {
    let id = secrets::get(ID_KEY).filter(|s| !s.trim().is_empty())?;
    let secret = secrets::get(SECRET_KEY).filter(|s| !s.trim().is_empty())?;
    Some((id.trim().to_string(), secret.trim().to_string()))
}

pub fn connected() -> bool {
    secrets::present(ID_KEY) && secrets::present(SECRET_KEY)
}

fn client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder().connect_timeout(Duration::from_secs(6)).timeout(Duration::from_secs(15)).build().map_err(|e| e.to_string())
}

// ── Signing ────────────────────────────────────────────────────────────────────

/// The path with its query sorted by key, as Tuya signs it.
pub fn canonical(path: &str) -> String {
    let Some((p, q)) = path.split_once('?') else { return path.to_string() };
    let mut pairs: Vec<&str> = q.split('&').filter(|s| !s.is_empty()).collect();
    pairs.sort_by_key(|kv| kv.split('=').next().unwrap_or("").to_string());
    if pairs.is_empty() {
        p.to_string()
    } else {
        format!("{p}?{}", pairs.join("&"))
    }
}

/// HMAC-SHA256 signature (upper-case hex) of a request: client id, access
/// token ("" for the token request), time (ms), nonce, then
/// METHOD \n SHA256(body) \n (no signed headers) \n canonical URL.
pub fn sign(client_id: &str, secret: &str, token: &str, t: &str, nonce: &str, method: &str, path: &str, body: &str) -> String {
    let content = hex::encode(Sha256::digest(body.as_bytes()));
    let to_sign = format!("{method}\n{content}\n\n{}", canonical(path));
    let msg = format!("{client_id}{token}{t}{nonce}{to_sign}");
    let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes()).expect("HMAC takes any key");
    mac.update(msg.as_bytes());
    hex::encode_upper(mac.finalize().into_bytes())
}

/// Tuya's error codes, in words the user can act on.
pub fn explain(code: i64, msg: &str) -> String {
    match code {
        1004 => "A Tuya recusou a assinatura: confira o Access Secret.".into(),
        1005 | 2009 => "A Tuya não reconheceu o Access ID: confira o código e o data center.".into(),
        1106 => "Sem permissão: ligue a conta do app Smart Life ao projeto (Devices → Link App Account).".into(),
        1108 | 2406 => "O data center escolhido não é o da sua conta Smart Life. Para contas do Brasil, quase sempre é \"Américas (oeste)\".".into(),
        28841002 | 28841105 | 28841101 => "O projeto da Tuya está sem o serviço necessário: em Service API, assine (ou renove) o \"IoT Core\".".into(),
        _ => format!("Tuya ({code}): {msg}"),
    }
}

// ── Requests ───────────────────────────────────────────────────────────────────

struct Token {
    access: String,
    expires: Instant,
}

static TOKEN: LazyLock<Mutex<Option<Token>>> = LazyLock::new(|| Mutex::new(None));

fn nonce() -> String {
    let mut b = [0u8; 16];
    let _ = getrandom::getrandom(&mut b);
    hex::encode(b)
}

/// One signed request with explicit credentials (`token` "" = no token).
async fn raw(base: &str, id: &str, secret: &str, token: &str, method: reqwest::Method, path: &str, body: Option<&Value>) -> Result<Value, String> {
    let body_str = body.map(|b| b.to_string()).unwrap_or_default();
    let t = chrono::Utc::now().timestamp_millis().to_string();
    let n = nonce();
    let path = canonical(path);
    let signature = sign(id, secret, token, &t, &n, method.as_str(), &path, &body_str);
    let mut req = client()?
        .request(method, format!("{base}{path}"))
        .header("client_id", id)
        .header("sign", signature)
        .header("t", &t)
        .header("nonce", &n)
        .header("sign_method", "HMAC-SHA256");
    if !token.is_empty() {
        req = req.header("access_token", token);
    }
    if body.is_some() {
        req = req.header("Content-Type", "application/json").body(body_str);
    }
    let res = req.send().await.map_err(|e| format!("Tuya: falha de conexão ({e})"))?;
    let v: Value = res.json().await.map_err(|e| format!("Tuya: resposta inválida ({e})"))?;
    if v["success"].as_bool() == Some(true) {
        return Ok(v["result"].clone());
    }
    Err(format!("{}|{}", v["code"].as_i64().unwrap_or(0), v["msg"].as_str().unwrap_or("erro")))
}

fn split_err(e: &str) -> (i64, String) {
    match e.split_once('|') {
        Some((c, m)) => (c.parse().unwrap_or(0), m.to_string()),
        None => (0, e.to_string()),
    }
}

async fn token_for(base: &str, id: &str, secret: &str) -> Result<String, String> {
    let r = raw(base, id, secret, "", reqwest::Method::GET, "/v1.0/token?grant_type=1", None).await.map_err(|e| {
        let (c, m) = split_err(&e);
        if c == 0 { m } else { explain(c, &m) }
    })?;
    r["access_token"].as_str().map(str::to_string).ok_or_else(|| "A Tuya não devolveu o token.".into())
}

async fn access_token(force: bool) -> Result<String, String> {
    if !force {
        if let Some(t) = TOKEN.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
            if Instant::now() < t.expires {
                return Ok(t.access.clone());
            }
        }
    }
    let (id, secret) = creds().ok_or("Smart Life / Tuya não conectado.")?;
    let base = host(&crate::settings::load().jarvis_tuya_region);
    let token = token_for(base, &id, &secret).await?;
    // Tokens last 2 h; renewed a little before.
    *TOKEN.lock().unwrap_or_else(|e| e.into_inner()) = Some(Token { access: token.clone(), expires: Instant::now() + Duration::from_secs(6600) });
    Ok(token)
}

/// A signed request with the stored login (a stale token is renewed once).
async fn call(method: reqwest::Method, path: &str, body: Option<&Value>) -> Result<Value, String> {
    let (id, secret) = creds().ok_or("Smart Life / Tuya não conectado. Conecte em Ajustes → IA & Voz → Pastas e integrações.")?;
    let base = host(&crate::settings::load().jarvis_tuya_region);
    let token = access_token(false).await?;
    match raw(base, &id, &secret, &token, method.clone(), path, body).await {
        Ok(v) => Ok(v),
        Err(e) => {
            let (c, m) = split_err(&e);
            if c == 1010 || c == 1011 {
                let token = access_token(true).await?;
                return raw(base, &id, &secret, &token, method, path, body).await.map_err(|e| {
                    let (c, m) = split_err(&e);
                    explain(c, &m)
                });
            }
            Err(if c == 0 { m } else { explain(c, &m) })
        }
    }
}

/// Every device of the linked app accounts (paged).
async fn devices_with(fetch: impl Fn(String) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<Value, String>> + Send>>) -> Result<Vec<Value>, String> {
    let mut out = Vec::new();
    let mut last = String::new();
    for _ in 0..20 {
        let path = if last.is_empty() { "/v1.0/iot-01/associated-users/devices?size=100".to_string() } else { format!("/v1.0/iot-01/associated-users/devices?last_row_key={last}&size=100") };
        let r = fetch(path).await?;
        out.extend(r["devices"].as_array().cloned().unwrap_or_default());
        last = r["last_row_key"].as_str().unwrap_or("").to_string();
        if r["has_more"].as_bool() != Some(true) || last.is_empty() {
            break;
        }
    }
    Ok(out)
}

// ── Devices → entities ─────────────────────────────────────────────────────────

/// What each device answers to (its status codes), for the commands.
static CODES: LazyLock<Mutex<HashMap<String, Vec<String>>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

struct Cache {
    at: Instant,
    list: Vec<Entity>,
}
static CACHE: LazyLock<Mutex<Option<Cache>>> = LazyLock::new(|| Mutex::new(None));

fn invalidate() {
    *CACHE.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

fn base_entity(dev: &Value, code: &str, name: String, domain: &str) -> Entity {
    let online = dev["online"].as_bool().unwrap_or(true);
    Entity {
        id: format!("tuya:{}:{code}", dev["id"].as_str().unwrap_or("")),
        name,
        domain: domain.into(),
        state: if online { String::new() } else { "unavailable".into() },
        ..Default::default()
    }
}

fn onoff(v: Option<&Value>) -> String {
    if v.and_then(Value::as_bool).unwrap_or(false) { "on".into() } else { "off".into() }
}

/// A Tuya device as the entities the Jarvis shows and controls: one per
/// switch channel (a power strip has several), the light, the curtain, or
/// each measurement of a sensor. Unknown devices with no switch are left out.
pub fn entities_from_device(dev: &Value) -> Vec<Entity> {
    let name = dev["name"].as_str().unwrap_or("Dispositivo").trim().to_string();
    let cat = dev["category"].as_str().unwrap_or("");
    let status: HashMap<String, Value> = dev["status"]
        .as_array()
        .map(|a| a.iter().filter_map(|s| Some((s["code"].as_str()?.to_string(), s["value"].clone()))).collect())
        .unwrap_or_default();
    let online = dev["online"].as_bool().unwrap_or(true);
    let st = |e: &mut Entity, v: String| {
        if online {
            e.state = v;
        }
    };
    let num = |code: &str| status.get(code).and_then(Value::as_f64);
    let mut out = Vec::new();
    // Plugs report the power in tenths of a watt.
    let power = num("cur_power").map(|p| p.round() / 10.0);

    match cat {
        // Lights (bulbs, strips, dimmers).
        "dj" | "dd" | "xdd" | "fwd" | "dc" | "tgq" | "tgkg" => {
            let code = ["switch_led", "switch_1", "switch"].into_iter().find(|c| status.contains_key(*c));
            if let Some(code) = code {
                let mut e = base_entity(dev, code, name, "light");
                st(&mut e, onoff(status.get(code)));
                if e.state == "on" {
                    e.brightness = num("bright_value_v2").map(|b| (((b - 10.0) / 990.0) * 100.0).round().clamp(1.0, 100.0) as u32)
                        .or_else(|| num("bright_value").map(|b| (((b - 25.0) / 230.0) * 100.0).round().clamp(1.0, 100.0) as u32));
                }
                out.push(e);
            }
        }
        // Curtains.
        "cl" | "clkg" => {
            let mut e = base_entity(dev, "control", name, "cover");
            let pos = num("percent_state").or_else(|| num("percent_control"));
            st(&mut e, match pos {
                Some(p) if p > 2.0 => "open".into(),
                Some(_) => "closed".into(),
                None => match status.get("control").and_then(Value::as_str) {
                    Some("open") => "open".into(),
                    _ => "closed".into(),
                },
            });
            out.push(e);
        }
        // Temperature and humidity.
        "wsdcg" => {
            if let Some(t) = num("va_temperature") {
                let mut e = base_entity(dev, "va_temperature", format!("{name} (temperatura)"), "sensor");
                e.device_class = "temperature".into();
                e.unit = "°C".into();
                st(&mut e, format!("{}", t / 10.0));
                out.push(e);
            }
            if let Some(h) = num("va_humidity") {
                let mut e = base_entity(dev, "va_humidity", format!("{name} (umidade)"), "sensor");
                e.device_class = "humidity".into();
                e.unit = "%".into();
                st(&mut e, format!("{h}"));
                out.push(e);
            }
        }
        // Binary sensors: door, smoke, gas, leak, motion.
        "mcs" | "ywbj" | "rqbj" | "sj" | "pir" => {
            let (code, class, on) = match cat {
                "mcs" => ("doorcontact_state", "door", status.get("doorcontact_state").and_then(Value::as_bool).unwrap_or(false)),
                "ywbj" => ("smoke_sensor_status", "smoke", status.get("smoke_sensor_status").and_then(Value::as_str) == Some("alarm")),
                "rqbj" => ("gas_sensor_status", "gas", status.get("gas_sensor_status").and_then(Value::as_str) == Some("alarm")),
                "sj" => ("watersensor_state", "moisture", status.get("watersensor_state").and_then(Value::as_str) == Some("alarm")),
                _ => ("pir", "motion", status.get("pir").and_then(Value::as_str) == Some("pir")),
            };
            let mut e = base_entity(dev, code, name, "binary_sensor");
            e.device_class = class.into();
            st(&mut e, if on { "on".into() } else { "off".into() });
            out.push(e);
        }
        // Plugs, power strips, wall switches, fans, air conditioners, anything
        // else that has a switch: one entity per channel.
        _ => {
            let domain = match cat {
                "fs" | "fsd" => "fan",
                "kt" | "ktkzq" => "climate",
                _ => "switch",
            };
            let mut chans: Vec<&String> = status.keys().filter(|k| k.starts_with("switch_") && k[7..].chars().all(|c| c.is_ascii_digit())).collect();
            chans.sort_by_key(|k| k[7..].parse::<u32>().unwrap_or(0));
            if chans.is_empty() {
                if let Some(c) = ["switch", "switch_on", "switch_led"].into_iter().find(|c| status.contains_key(*c)) {
                    let mut e = base_entity(dev, c, name.clone(), domain);
                    st(&mut e, if domain == "climate" { if onoff(status.get(c)) == "on" { "cool".into() } else { "off".into() } } else { onoff(status.get(c)) });
                    e.power_w = power;
                    out.push(e);
                }
            } else {
                let many = chans.len() > 1;
                for (i, c) in chans.into_iter().enumerate() {
                    let n = if many { format!("{name} {}", i + 1) } else { name.clone() };
                    let mut e = base_entity(dev, c, n, domain);
                    st(&mut e, onoff(status.get(c)));
                    // The plug's reading is the device's, shown on its first channel.
                    if i == 0 {
                        e.power_w = power;
                    }
                    out.push(e);
                }
            }
        }
    }
    out
}

/// The entities of every linked device (5 s cache).
pub async fn entities() -> Result<Vec<Entity>, String> {
    if let Some(c) = CACHE.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
        if c.at.elapsed() < Duration::from_secs(5) {
            return Ok(c.list.clone());
        }
    }
    let devs = devices_with(|p| Box::pin(async move { call(reqwest::Method::GET, &p, None).await })).await?;
    let mut codes = HashMap::new();
    let mut list = Vec::new();
    for d in &devs {
        let id = d["id"].as_str().unwrap_or("").to_string();
        let cs: Vec<String> = d["status"].as_array().map(|a| a.iter().filter_map(|s| s["code"].as_str().map(str::to_string)).collect()).unwrap_or_default();
        codes.insert(id, cs);
        list.extend(entities_from_device(d));
    }
    list.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    *CODES.lock().unwrap_or_else(|e| e.into_inner()) = codes;
    *CACHE.lock().unwrap_or_else(|e| e.into_inner()) = Some(Cache { at: Instant::now(), list: list.clone() });
    Ok(list)
}

/// ("device id", "code") of a Tuya entity id.
pub fn parse_id(id: &str) -> Option<(&str, &str)> {
    let rest = id.strip_prefix("tuya:")?;
    let (dev, code) = rest.split_once(':')?;
    (!dev.is_empty() && !code.is_empty()).then_some((dev, code))
}

/// The Tuya commands for a Home Assistant-style call on one of its entities.
pub fn commands_for(c: &ServiceCall, e: &Entity, codes: &[String]) -> Result<Vec<Value>, String> {
    let (_, code) = parse_id(&e.id).ok_or("Dispositivo Tuya inválido.")?;
    let has = |k: &str| codes.iter().any(|c| c == k);
    let cmd = |k: &str, v: Value| json!({ "code": k, "value": v });
    Ok(match (c.domain.as_str(), c.service.as_str()) {
        ("cover", "open_cover") => vec![cmd("control", json!("open"))],
        ("cover", "close_cover") => vec![cmd("control", json!("close"))],
        ("cover", "stop_cover") => vec![cmd("control", json!("stop"))],
        ("cover", "set_cover_position") => vec![cmd("percent_control", c.data["position"].clone())],
        ("light", "turn_on") if c.data.get("brightness_pct").is_some() => {
            let pct = c.data["brightness_pct"].as_f64().unwrap_or(100.0).clamp(1.0, 100.0);
            let mut v = vec![cmd(code, json!(true))];
            if has("bright_value_v2") {
                v.push(cmd("bright_value_v2", json!((10.0 + pct / 100.0 * 990.0).round() as i64)));
            } else if has("bright_value") {
                v.push(cmd("bright_value", json!((25.0 + pct / 100.0 * 230.0).round() as i64)));
            }
            v
        }
        (_, "turn_on") => vec![cmd(code, json!(true))],
        (_, "turn_off") => vec![cmd(code, json!(false))],
        (_, "toggle") => vec![cmd(code, json!(e.state != "on"))],
        _ => return Err(format!("{}: isso pelo app Smart Life (o Jarvis liga, desliga, ajusta o brilho e abre/fecha cortinas).", e.name)),
    })
}

/// Runs a call on a Tuya entity.
pub async fn run(c: &ServiceCall) -> Result<(), String> {
    let id = c.data["entity_id"].as_str().unwrap_or("");
    let (dev, _) = parse_id(id).ok_or("Dispositivo Tuya inválido.")?;
    let list = entities().await?;
    let e = list.iter().find(|x| x.id == id).ok_or("Dispositivo não encontrado na Tuya.")?.clone();
    let codes = CODES.lock().unwrap_or_else(|e| e.into_inner()).get(dev).cloned().unwrap_or_default();
    let commands = commands_for(c, &e, &codes)?;
    call(reqwest::Method::POST, &format!("/v1.0/devices/{dev}/commands"), Some(&json!({ "commands": commands }))).await?;
    invalidate();
    Ok(())
}

// ── Connection (Ajustes and the Casa tab) ──────────────────────────────────────

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TuyaStatus {
    pub connected: bool,
    pub region: String,
    /// How many devices it can see (when reached).
    pub devices: usize,
    pub error: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RegionChoice {
    pub id: String,
    pub label: String,
}

#[tauri::command]
pub fn tuya_regions() -> Vec<RegionChoice> {
    REGIONS.iter().map(|r| RegionChoice { id: r.0.into(), label: r.1.into() }).collect()
}

#[tauri::command]
pub async fn tuya_status() -> TuyaStatus {
    let region = crate::settings::load().jarvis_tuya_region;
    if !connected() {
        return TuyaStatus { connected: false, region, devices: 0, error: String::new() };
    }
    match entities().await {
        Ok(list) => TuyaStatus { connected: true, region, devices: list.len(), error: String::new() },
        Err(e) => TuyaStatus { connected: true, region, devices: 0, error: e },
    }
}

/// Checks the project's keys (a token and the device list), then saves them.
#[tauri::command]
pub async fn tuya_connect(access_id: String, access_secret: String, region: String) -> Result<TuyaStatus, String> {
    let (id, secret) = (access_id.trim().to_string(), access_secret.trim().to_string());
    if id.len() < 10 || secret.len() < 16 {
        return Err("Cole o Access ID e o Access Secret do seu projeto na Tuya (iot.tuya.com → Cloud → seu projeto → Overview).".into());
    }
    let region = if REGIONS.iter().any(|r| r.0 == region) { region } else { "us".into() };
    let base = host(&region);
    let token = token_for(base, &id, &secret).await?;
    let devs = devices_with(|p| {
        let (b, i, s, t) = (base.to_string(), id.clone(), secret.clone(), token.clone());
        Box::pin(async move {
            raw(&b, &i, &s, &t, reqwest::Method::GET, &p, None).await.map_err(|e| {
                let (c, m) = split_err(&e);
                explain(c, &m)
            })
        })
    })
    .await?;
    secrets::set(ID_KEY, &id)?;
    secrets::set(SECRET_KEY, &secret)?;
    let mut cfg = crate::settings::load();
    cfg.jarvis_tuya_region = region.clone();
    crate::settings::save(&cfg).map_err(|e| e.to_string())?;
    *TOKEN.lock().unwrap_or_else(|e| e.into_inner()) = None;
    invalidate();
    let n: usize = devs.iter().map(|d| entities_from_device(d).len()).sum();
    let error = if devs.is_empty() {
        "Conectado, mas nenhum aparelho apareceu: confira o data center e se a conta do app Smart Life está ligada ao projeto (Devices → Link App Account).".to_string()
    } else {
        String::new()
    };
    Ok(TuyaStatus { connected: true, region, devices: n, error })
}

#[tauri::command]
pub fn tuya_disconnect() -> Result<(), String> {
    *TOKEN.lock().unwrap_or_else(|e| e.into_inner()) = None;
    invalidate();
    let _ = secrets::clear(SECRET_KEY);
    secrets::clear(ID_KEY)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_are_signed_the_tuya_way() {
        assert_eq!(canonical("/v1.0/devices?size=100&last_row_key=abc"), "/v1.0/devices?last_row_key=abc&size=100");
        assert_eq!(canonical("/v1.0/token?grant_type=1"), "/v1.0/token?grant_type=1");
        assert_eq!(canonical("/v1.0/devices/x/commands"), "/v1.0/devices/x/commands");
        let a = sign("id", "secret", "", "1700000000000", "n", "GET", "/v1.0/token?grant_type=1", "");
        assert_eq!(a.len(), 64);
        assert_eq!(a, a.to_uppercase());
        assert_eq!(a, sign("id", "secret", "", "1700000000000", "n", "GET", "/v1.0/token?grant_type=1", ""), "stable");
        assert_ne!(a, sign("id", "secret", "tok", "1700000000000", "n", "GET", "/v1.0/token?grant_type=1", ""), "the token is signed");
        assert_ne!(a, sign("id", "secret", "", "1700000000000", "n", "POST", "/v1.0/token?grant_type=1", "{}"), "method and body are signed");
        assert!(explain(28841105, "x").contains("IoT Core"));
        assert!(explain(1004, "x").contains("Access Secret"));
    }

    #[test]
    fn plugs_lights_and_sensors_become_entities() {
        let plug = json!({"id": "p1", "name": "Tomada da sala", "category": "cz", "online": true,
            "status": [{"code": "switch_1", "value": true}, {"code": "cur_power", "value": 352}]});
        let e = entities_from_device(&plug);
        assert_eq!(e.len(), 1);
        assert_eq!((e[0].id.as_str(), e[0].domain.as_str(), e[0].state.as_str()), ("tuya:p1:switch_1", "switch", "on"));
        assert_eq!(e[0].power_w, Some(35.2));
        let strip = json!({"id": "s1", "name": "Filtro", "category": "pc", "status": [
            {"code": "switch_2", "value": false}, {"code": "switch_1", "value": true}, {"code": "switch_usb1", "value": true}]});
        let e = entities_from_device(&strip);
        assert_eq!(e.iter().map(|x| x.name.as_str()).collect::<Vec<_>>(), vec!["Filtro 1", "Filtro 2"], "one per channel, in order (USB left out)");
        let bulb = json!({"id": "b1", "name": "Luz do quarto", "category": "dj", "status": [
            {"code": "switch_led", "value": true}, {"code": "bright_value_v2", "value": 505}]});
        let e = entities_from_device(&bulb);
        assert_eq!((e[0].domain.as_str(), e[0].brightness), ("light", Some(50)));
        let off = json!({"id": "o1", "name": "Ventilador", "category": "fs", "online": false, "status": [{"code": "switch", "value": true}]});
        assert_eq!(entities_from_device(&off)[0].state, "unavailable");
        let th = json!({"id": "t1", "name": "Sensor", "category": "wsdcg", "status": [{"code": "va_temperature", "value": 246}, {"code": "va_humidity", "value": 61}]});
        let e = entities_from_device(&th);
        assert_eq!((e[0].state.as_str(), e[1].state.as_str()), ("24.6", "61"));
        let door = json!({"id": "d1", "name": "Porta", "category": "mcs", "status": [{"code": "doorcontact_state", "value": true}]});
        assert_eq!((entities_from_device(&door)[0].device_class.as_str(), entities_from_device(&door)[0].state.as_str()), ("door", "on"));
        assert!(entities_from_device(&json!({"id": "x", "name": "Câmera", "category": "sp", "status": [{"code": "basic_flip", "value": false}]})).is_empty());
    }

    #[test]
    fn calls_become_tuya_commands() {
        let e = |id: &str, domain: &str, state: &str| Entity { id: id.into(), name: "X".into(), domain: domain.into(), state: state.into(), ..Default::default() };
        let call = |domain: &str, service: &str, data: Value| ServiceCall { domain: domain.into(), service: service.into(), data };
        let plug = e("tuya:p1:switch_1", "switch", "off");
        assert_eq!(commands_for(&call("switch", "turn_on", json!({})), &plug, &[]).unwrap(), vec![json!({"code": "switch_1", "value": true})]);
        assert_eq!(commands_for(&call("switch", "toggle", json!({})), &plug, &[]).unwrap()[0]["value"], true);
        let bulb = e("tuya:b1:switch_led", "light", "on");
        let v = commands_for(&call("light", "turn_on", json!({"brightness_pct": 50})), &bulb, &["bright_value_v2".into()]).unwrap();
        assert_eq!(v[1], json!({"code": "bright_value_v2", "value": 505}));
        let curtain = e("tuya:c1:control", "cover", "closed");
        assert_eq!(commands_for(&call("cover", "open_cover", json!({})), &curtain, &[]).unwrap()[0]["value"], "open");
        assert!(commands_for(&call("climate", "set_temperature", json!({"temperature": 23})), &e("tuya:a:switch", "climate", "cool"), &[]).is_err());
        assert_eq!(parse_id("tuya:abc:switch_1"), Some(("abc", "switch_1")));
        assert_eq!(parse_id("light.sala"), None);
    }
}
