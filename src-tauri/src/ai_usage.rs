//! How much each AI account has used today and what its limits say, for the
//! account list in Ajustes → IA & Voz.
//!
//! Every brain call records its tokens and the rate-limit headers the AI sent
//! back: Groq and OpenAI (`x-ratelimit-*`), Anthropic (`anthropic-ratelimit-*`,
//! and the 5-hour/weekly use of a Claude subscription). Google's Gemini API
//! sends no such headers: for it there are only today's numbers and, after a
//! 429, until when the quota is out. Kept in `ai_usage.json` per account id
//! (an OAuth token changes every hour; the account does not).

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

use reqwest::header::HeaderMap;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Limit {
    pub label: String,
    pub remaining: Option<f64>,
    pub limit: Option<f64>,
    /// For limits given as a share (Claude subscriptions): 0–100.
    pub percent_used: Option<f64>,
    /// Unix ms.
    pub resets_at: Option<i64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountUsage {
    /// Local day the counters belong to ("2026-12-05").
    pub day: String,
    pub requests_today: u64,
    pub tokens_today: u64,
    /// Unix ms.
    pub last_used: i64,
    pub limits: Vec<Limit>,
    /// When `limits` was read (unix ms).
    pub limits_at: i64,
    /// Out of quota (or key refused) until this time, unix ms; 0 = fine.
    pub out_until: i64,
    pub out_reason: String,
}

static STORE: LazyLock<Mutex<HashMap<String, AccountUsage>>> = LazyLock::new(|| Mutex::new(load()));
/// Token hash → account id (OAuth tokens change; ids do not).
static OWNER: LazyLock<Mutex<HashMap<String, String>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

fn path() -> std::path::PathBuf {
    crate::platform::config_dir().join("ai_usage.json")
}

fn load() -> HashMap<String, AccountUsage> {
    std::fs::read_to_string(path()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

fn save(map: &HashMap<String, AccountUsage>) {
    if let Ok(json) = serde_json::to_string(map) {
        let _ = std::fs::write(path(), json);
    }
}

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

fn today() -> String {
    chrono::Local::now().format("%Y-%m-%d").to_string()
}

fn hash(token: &str) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(token.as_bytes()).iter().take(8).map(|b| format!("{b:02x}")).collect()
}

/// The account a token belongs to (or "<provider>:<hash>" for a key saved
/// outside the account list).
fn owner(provider: &str, token: &str) -> String {
    let h = hash(token);
    if let Some(id) = OWNER.lock().ok().and_then(|m| m.get(&h).cloned()) {
        return id;
    }
    let id = crate::jarvis_accounts::account_for_secret(provider, token).unwrap_or_else(|| format!("{provider}:{h}"));
    if let Ok(mut m) = OWNER.lock() {
        m.insert(h, id.clone());
    }
    id
}

fn with_entry(id: &str, f: impl FnOnce(&mut AccountUsage)) {
    let Ok(mut map) = STORE.lock() else { return };
    let e = map.entry(id.to_string()).or_default();
    let day = today();
    if e.day != day {
        e.day = day;
        e.requests_today = 0;
        e.tokens_today = 0;
    }
    f(e);
    save(&map);
}

/// "2m59.56s", "7.66s", "1h2m3s", "6ms" → milliseconds.
pub fn parse_duration_ms(s: &str) -> Option<i64> {
    let s = s.trim();
    if s.is_empty() {
        return None;
    }
    let mut total = 0f64;
    let mut num = String::new();
    let mut chars = s.chars().peekable();
    let mut any = false;
    while let Some(c) = chars.next() {
        if c.is_ascii_digit() || c == '.' {
            num.push(c);
            continue;
        }
        let n: f64 = num.parse().ok()?;
        num.clear();
        let unit = match c {
            'h' => 3_600_000.0,
            'm' if chars.peek() == Some(&'s') => {
                chars.next();
                1.0
            }
            'm' => 60_000.0,
            's' => 1000.0,
            _ => return None,
        };
        total += n * unit;
        any = true;
    }
    if !num.is_empty() {
        // A bare number: seconds (Retry-After).
        total += num.parse::<f64>().ok()? * 1000.0;
        any = true;
    }
    any.then_some(total.round() as i64)
}

fn header<'a>(h: &'a HeaderMap, name: &str) -> Option<&'a str> {
    h.get(name).and_then(|v| v.to_str().ok()).map(str::trim).filter(|v| !v.is_empty())
}

fn num(h: &HeaderMap, name: &str) -> Option<f64> {
    header(h, name).and_then(|v| v.parse().ok())
}

/// The limits in a response's headers, in words. `per_day_requests`: Groq
/// counts requests per day (OpenAI per minute).
pub fn limits_from_headers(provider: &str, h: &HeaderMap, now: i64) -> Vec<Limit> {
    let mut out = Vec::new();
    match provider {
        "groq" | "openai" => {
            let req_label = if provider == "groq" { "Pedidos por dia" } else { "Pedidos por minuto" };
            for (kind, label) in [("requests", req_label), ("tokens", "Tokens por minuto")] {
                let limit = num(h, &format!("x-ratelimit-limit-{kind}"));
                let remaining = num(h, &format!("x-ratelimit-remaining-{kind}"));
                if limit.is_none() && remaining.is_none() {
                    continue;
                }
                let resets_at = header(h, &format!("x-ratelimit-reset-{kind}")).and_then(parse_duration_ms).map(|ms| now + ms);
                out.push(Limit { label: label.into(), remaining, limit, percent_used: None, resets_at });
            }
        }
        "claude" => {
            // A Claude subscription (Pro/Max): share used of the 5-hour and weekly windows.
            for (key, label) in [("5h", "Limite de 5 horas"), ("7d", "Limite semanal")] {
                if let Some(u) = num(h, &format!("anthropic-ratelimit-unified-{key}-utilization")) {
                    let resets_at = num(h, &format!("anthropic-ratelimit-unified-{key}-reset")).map(|s| (s * 1000.0) as i64);
                    let pct = if u <= 1.0 { u * 100.0 } else { u };
                    out.push(Limit { label: label.into(), remaining: None, limit: None, percent_used: Some(pct.clamp(0.0, 100.0)), resets_at });
                }
            }
            // An API key: requests and tokens per minute.
            for (kind, label) in [("requests", "Pedidos por minuto"), ("tokens", "Tokens por minuto")] {
                let limit = num(h, &format!("anthropic-ratelimit-{kind}-limit"));
                let remaining = num(h, &format!("anthropic-ratelimit-{kind}-remaining"));
                if limit.is_none() && remaining.is_none() {
                    continue;
                }
                let resets_at = header(h, &format!("anthropic-ratelimit-{kind}-reset"))
                    .and_then(|v| chrono::DateTime::parse_from_rfc3339(v).ok())
                    .map(|d| d.timestamp_millis());
                out.push(Limit { label: label.into(), remaining, limit, percent_used: None, resets_at });
            }
        }
        _ => {}
    }
    out
}

/// A call that answered: one request and its tokens, and the limits it carried.
pub fn record(provider: &str, token: &str, tokens: u64, headers: Option<&HeaderMap>) {
    if token.trim().is_empty() {
        return;
    }
    let id = owner(provider, token);
    let now = now_ms();
    let limits = headers.map(|h| limits_from_headers(provider, h, now)).unwrap_or_default();
    with_entry(&id, |e| {
        e.requests_today += 1;
        e.tokens_today += tokens;
        e.last_used = now;
        if !limits.is_empty() {
            e.limits = limits;
            e.limits_at = now;
        }
        // It answered: it is not out of quota.
        e.out_until = 0;
        e.out_reason.clear();
    });
}

/// Next midnight in California (when Google's daily free quota renews), unix ms.
pub fn next_pacific_midnight(now_ms: i64) -> i64 {
    use chrono::{Datelike, Duration, TimeZone, Utc};
    let now = Utc.timestamp_millis_opt(now_ms).single().unwrap_or_else(Utc::now);
    // Daylight time from March to early November (close enough for a hint).
    let offset_h = if (4..=10).contains(&now.month()) { 7 } else { 8 };
    let pacific = now - Duration::hours(offset_h);
    let next = pacific.date_naive().succ_opt().unwrap_or(pacific.date_naive()).and_hms_opt(0, 0, 0).unwrap();
    (Utc.from_utc_datetime(&next) + Duration::hours(offset_h)).timestamp_millis()
}

/// Why a failed call failed, in words, and until when the account rests.
pub fn out_of_quota(provider: &str, status: u16, message: &str, headers: Option<&HeaderMap>, now: i64) -> Option<(i64, String)> {
    let m = message.to_lowercase();
    match status {
        403 if m.contains("has not been used in project") || m.contains("it is disabled") || m.contains("service_disabled") => {
            Some((now + 15 * 60_000, "A API do Gemini está desligada no seu projeto do Google Cloud".into()))
        }
        401 | 403 => Some((now + 15 * 60_000, "Chave recusada ou sem permissão".into())),
        402 => Some((now + 60 * 60_000, "Sem créditos na conta".into())),
        429 => {
            if provider == "gemini" && (m.contains("perday") || m.contains("per day") || m.contains("per_day") || m.contains("daily")) {
                return Some((next_pacific_midnight(now), "Cota do dia do Google acabou".into()));
            }
            if provider == "openai" && (m.contains("insufficient_quota") || m.contains("exceeded your current quota")) {
                return Some((now + 60 * 60_000, "Sem créditos na conta".into()));
            }
            let wait = headers
                .and_then(|h| header(h, "retry-after").and_then(parse_duration_ms))
                .unwrap_or(60_000);
            let reason = if provider == "groq" && m.contains("per day") { "Limite do dia atingido" } else { "Limite atingido" };
            Some((now + wait.max(1000), reason.into()))
        }
        _ => None,
    }
}

/// A call that failed for quota or key reasons.
pub fn record_error(provider: &str, token: &str, status: u16, message: &str, headers: Option<&HeaderMap>) {
    if token.trim().is_empty() {
        return;
    }
    let now = now_ms();
    let Some((until, reason)) = out_of_quota(provider, status, message, headers, now) else { return };
    let id = owner(provider, token);
    let limits = headers.map(|h| limits_from_headers(provider, h, now)).unwrap_or_default();
    with_entry(&id, |e| {
        e.out_until = until;
        e.out_reason = reason;
        if !limits.is_empty() {
            e.limits = limits;
            e.limits_at = now;
        }
    });
}

/// Usage of every account, by account id (counters of another day read as 0).
#[tauri::command]
pub fn jarvis_ai_usage() -> HashMap<String, AccountUsage> {
    let day = today();
    let now = now_ms();
    let map = STORE.lock().map(|m| m.clone()).unwrap_or_default();
    map.into_iter()
        .map(|(id, mut e)| {
            if e.day != day {
                e.requests_today = 0;
                e.tokens_today = 0;
            }
            if e.out_until != 0 && e.out_until <= now {
                e.out_until = 0;
                e.out_reason.clear();
            }
            (id, e)
        })
        .collect()
}

/// Sends the smallest possible request with this account to read its limits now.
#[tauri::command]
pub async fn jarvis_ai_usage_check(account_id: String) -> Result<AccountUsage, String> {
    let (acc, token) = crate::jarvis_accounts::account_with_secret(&account_id).ok_or("Conta não encontrada.")?;
    let probe = crate::jarvis_brain::probe_account(&acc.provider, &token, acc.auth_method == "oauth").await;
    let usage = jarvis_ai_usage().remove(&account_id).unwrap_or_default();
    match probe {
        Ok(()) => Ok(usage),
        // The failure is already in `usage` when it was a quota/key problem.
        Err(e) if usage.out_until != 0 => {
            crate::log::line(format!("ai usage check {}: {e}", acc.provider));
            Ok(usage)
        }
        Err(e) => Err(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use reqwest::header::{HeaderName, HeaderValue};

    fn headers(pairs: &[(&str, &str)]) -> HeaderMap {
        let mut h = HeaderMap::new();
        for (k, v) in pairs {
            h.insert(HeaderName::from_bytes(k.as_bytes()).unwrap(), HeaderValue::from_str(v).unwrap());
        }
        h
    }

    #[test]
    fn durations_as_the_apis_write_them() {
        assert_eq!(parse_duration_ms("2m59.56s"), Some(179_560));
        assert_eq!(parse_duration_ms("7.66s"), Some(7_660));
        assert_eq!(parse_duration_ms("1h2m3s"), Some(3_723_000));
        assert_eq!(parse_duration_ms("6ms"), Some(6));
        assert_eq!(parse_duration_ms("30"), Some(30_000));
        assert_eq!(parse_duration_ms(""), None);
        assert_eq!(parse_duration_ms("soon"), None);
    }

    #[test]
    fn groq_counts_requests_per_day_and_tokens_per_minute() {
        let h = headers(&[
            ("x-ratelimit-limit-requests", "14400"),
            ("x-ratelimit-remaining-requests", "14370"),
            ("x-ratelimit-reset-requests", "2m59.56s"),
            ("x-ratelimit-limit-tokens", "6000"),
            ("x-ratelimit-remaining-tokens", "5997"),
            ("x-ratelimit-reset-tokens", "7.66s"),
        ]);
        let l = limits_from_headers("groq", &h, 1_000);
        assert_eq!(l.len(), 2);
        assert_eq!(l[0], Limit { label: "Pedidos por dia".into(), remaining: Some(14370.0), limit: Some(14400.0), percent_used: None, resets_at: Some(180_560) });
        assert_eq!(l[1].label, "Tokens por minuto");
        assert_eq!(limits_from_headers("openai", &h, 0)[0].label, "Pedidos por minuto");
        assert!(limits_from_headers("gemini", &h, 0).is_empty());
    }

    #[test]
    fn a_claude_subscription_shows_its_5_hour_and_weekly_use() {
        let h = headers(&[
            ("anthropic-ratelimit-unified-5h-utilization", "0.42"),
            ("anthropic-ratelimit-unified-5h-reset", "1765000000"),
            ("anthropic-ratelimit-unified-7d-utilization", "0.1"),
            ("anthropic-ratelimit-tokens-limit", "80000"),
            ("anthropic-ratelimit-tokens-remaining", "79000"),
            ("anthropic-ratelimit-tokens-reset", "2026-12-05T12:00:00Z"),
        ]);
        let l = limits_from_headers("claude", &h, 0);
        assert_eq!(l[0].label, "Limite de 5 horas");
        assert!((l[0].percent_used.unwrap() - 42.0).abs() < 1e-9);
        assert_eq!(l[0].resets_at, Some(1_765_000_000_000));
        assert_eq!(l[1].label, "Limite semanal");
        assert_eq!(l[2].label, "Tokens por minuto");
        assert_eq!(l[2].remaining, Some(79000.0));
        assert!(l[2].resets_at.is_some());
    }

    #[test]
    fn quota_errors_say_until_when() {
        let now = 1_000_000;
        let (until, reason) = out_of_quota("gemini", 429, "Quota exceeded for metric: generate_content_free_tier_requests, limit: 250, quotaId: GenerateRequestsPerDayPerProjectPerModel-FreeTier", None, now).unwrap();
        assert_eq!(reason, "Cota do dia do Google acabou");
        assert!(until > now);
        let h = headers(&[("retry-after", "12")]);
        assert_eq!(out_of_quota("groq", 429, "Rate limit reached", Some(&h), now).unwrap().0, now + 12_000);
        assert_eq!(out_of_quota("openai", 401, "bad key", None, now).unwrap().1, "Chave recusada ou sem permissão");
        assert!(out_of_quota("groq", 500, "boom", None, now).is_none());
        let off = "Gemini API has not been used in project 522837867471 before or it is disabled. Enable it by visiting https://console.developers.google.com/...";
        assert_eq!(out_of_quota("gemini", 403, off, None, now).unwrap().1, "A API do Gemini está desligada no seu projeto do Google Cloud");
    }

    #[test]
    fn google_quota_renews_at_midnight_in_california() {
        // 2026-12-05 12:00 UTC (04:00 in California, winter) → 2026-12-06 08:00 UTC.
        let now = chrono::DateTime::parse_from_rfc3339("2026-12-05T12:00:00Z").unwrap().timestamp_millis();
        let next = chrono::DateTime::parse_from_rfc3339("2026-12-06T08:00:00Z").unwrap().timestamp_millis();
        assert_eq!(next_pacific_midnight(now), next);
    }
}
