//! DeepSeek official API client.
//! Base URL: https://api.deepseek.com — the app only ever talks to this host.

use reqwest::Client;
use thiserror::Error;

use crate::models::BalanceData;

pub const BASE_URL: &str = "https://api.deepseek.com";

#[derive(Debug, Error)]
pub enum ApiError {
    #[error("{message}")]
    Http { status: u16, message: String },
    #[error("network error: {0}")]
    Network(String),
    #[error("response parse error: {0}")]
    Parse(String),
}

pub fn api_client() -> Result<Client, String> {
    Client::builder()
        .timeout(std::time::Duration::from_secs(20))
        .user_agent("TokenPulse/0.1.0")
        .build()
        .map_err(|e| e.to_string())
}

pub async fn fetch_balance(client: &Client, api_key: &str) -> Result<BalanceData, ApiError> {
    let resp = client
        .get(format!("{BASE_URL}/user/balance"))
        .bearer_auth(api_key)
        .header("Accept", "application/json")
        .send()
        .await
        .map_err(|e| ApiError::Network(e.to_string()))?;

    let status = resp.status().as_u16();
    let text = resp
        .text()
        .await
        .map_err(|e| ApiError::Network(e.to_string()))?;

    if !(200..300).contains(&status) {
        return Err(ApiError::Http {
            status,
            message: friendly_error(status, &text),
        });
    }

    serde_json::from_str(&text).map_err(|e| ApiError::Parse(e.to_string()))
}

/// Fetch the provider's model list (GET /models) and return the model ids.
pub async fn fetch_models(client: &Client, api_key: &str) -> Result<Vec<String>, ApiError> {
    let resp = client
        .get(format!("{BASE_URL}/models"))
        .bearer_auth(api_key)
        .header("Accept", "application/json")
        .send()
        .await
        .map_err(|e| ApiError::Network(e.to_string()))?;
    let status = resp.status();
    if !status.is_success() {
        return Err(ApiError::Http {
            status: status.as_u16(),
            message: format!("HTTP {status}"),
        });
    }
    let json: serde_json::Value = resp
        .json()
        .await
        .map_err(|e| ApiError::Network(e.to_string()))?;
    let mut ids = Vec::new();
    if let Some(data) = json.get("data").and_then(|d| d.as_array()) {
        for item in data {
            if let Some(id) = item.get("id").and_then(|v| v.as_str()) {
                ids.push(id.to_string());
            }
        }
    }
    ids.sort();
    ids.dedup();
    Ok(ids)
}

/// Human friendly message for DeepSeek's documented error codes.
pub fn friendly_error(status: u16, _body: &str) -> String {
    match status {
        400 => "Invalid Request (400)".to_string(),
        401 => "Invalid API Key (401)".to_string(),
        402 => "Insufficient Balance (402)".to_string(),
        422 => "Invalid Parameters (422)".to_string(),
        429 => "Rate Limit Reached (429)".to_string(),
        500 => "Server Error (500)".to_string(),
        503 => "Service Unavailable (503)".to_string(),
        _ => format!("Request Failed ({status})"),
    }
}

/// Map an ApiError into (friendly message, optional http status).
pub fn describe_error(e: &ApiError) -> (Option<u16>, String) {
    match e {
        ApiError::Http { status, message } => (Some(*status), message.clone()),
        ApiError::Network(m) => (None, format!("Network Error: {m}")),
        ApiError::Parse(m) => (None, format!("Parse Error: {m}")),
    }
}
