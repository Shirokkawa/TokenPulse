//! Exchange-rate auto-update (Phase 7). Fetches CNY-based reference rates from
//! a public free endpoint (once a day, or on demand). Auto rates are stored
//! separately from the user-editable manual rates; the UI uses the manual rate
//! when present and the auto rate as a fallback. A failed fetch keeps the last
//! good rates — we never fabricate a conversion.

use rusqlite::Connection;
use serde_json::Value;

/// Currencies TokenPulse displays (CNY is the base).
pub const SUPPORTED: &[&str] = &["USD", "JPY", "KRW", "TWD", "HKD", "EUR", "GBP"];

/// Fetch 1 CNY = X <currency> for the supported display currencies.
async fn fetch_cny_rates() -> Result<serde_json::Map<String, Value>, String> {
    let url = "https://open.er-api.com/v6/latest/CNY";
    let json: Value = reqwest::get(url)
        .await
        .map_err(|e| format!("汇率请求失败: {e}"))?
        .json()
        .await
        .map_err(|e| format!("汇率响应解析失败: {e}"))?;
    let rates = json
        .get("rates")
        .and_then(|r| r.as_object())
        .ok_or_else(|| "汇率 API 返回格式异常".to_string())?;
    let mut out = serde_json::Map::new();
    for c in SUPPORTED {
        if let Some(v) = rates.get(*c).and_then(|v| v.as_f64()) {
            out.insert((*c).to_string(), Value::from(v));
        }
    }
    if out.is_empty() {
        return Err("汇率 API 未返回可用币种".into());
    }
    Ok(out)
}

/// Fetch and store auto rates. Returns the number of currencies updated.
pub fn refresh(conn: &Connection) -> Result<usize, String> {
    let map = tauri::async_runtime::block_on(fetch_cny_rates())?;
    let payload = serde_json::json!({ "CNY": map }).to_string();
    let now = chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string();
    conn.execute(
        "INSERT OR REPLACE INTO app_settings(key, value) VALUES ('currency_rates_auto', ?1)",
        [payload],
    )
    .map_err(|e| e.to_string())?;
    conn.execute(
        "INSERT OR REPLACE INTO app_settings(key, value) VALUES ('currency_rates_auto_updated_at', ?1)",
        [now],
    )
    .map_err(|e| e.to_string())?;
    Ok(SUPPORTED.len())
}
