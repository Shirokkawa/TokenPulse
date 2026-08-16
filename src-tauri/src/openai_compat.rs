//! Generic OpenAI-compatible API client for user-added custom providers
//! (Phase 6 / 6I).
//!
//! Used only for connection tests and model discovery. Credentials never
//! touch the database or the logs, and error messages never include raw
//! response bodies (some providers echo the API key inside error bodies).

use reqwest::Client;
use serde_json::Value;

use crate::deepseek::{friendly_error, ApiError};

/// Strip whitespace and a trailing slash so `{base}/chat/completions` is
/// well-formed regardless of whether the user entered a trailing `/`.
pub fn normalize_base_url(base_url: &str) -> String {
    base_url.trim().trim_end_matches('/').to_string()
}

/// GET {base}/models and return the sorted, de-duplicated model ids.
pub async fn fetch_models(
    client: &Client,
    base_url: &str,
    api_key: &str,
) -> Result<Vec<String>, ApiError> {
    let base = normalize_base_url(base_url);
    let resp = client
        .get(format!("{base}/models"))
        .bearer_auth(api_key)
        .header("Accept", "application/json")
        .send()
        .await
        .map_err(|e| ApiError::Network(e.to_string()))?;
    let status = resp.status();
    if !status.is_success() {
        return Err(ApiError::Http {
            status: status.as_u16(),
            message: friendly_error(status.as_u16(), ""),
        });
    }
    let json: Value = resp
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

/// Minimal chat probe for providers that do not implement GET /models.
/// `model` is the user-configured default model; when empty we cannot pick a
/// model ourselves, so we refuse to guess and report the models failure.
async fn chat_probe(
    client: &Client,
    base_url: &str,
    api_key: &str,
    model: &str,
) -> Result<(), ApiError> {
    let base = normalize_base_url(base_url);
    let body = serde_json::json!({
        "model": model,
        "messages": [ { "role": "user", "content": "ping" } ],
        "max_tokens": 1
    });
    let resp = client
        .post(format!("{base}/chat/completions"))
        .bearer_auth(api_key)
        .json(&body)
        .send()
        .await
        .map_err(|e| ApiError::Network(e.to_string()))?;
    let status = resp.status();
    if !status.is_success() {
        return Err(ApiError::Http {
            status: status.as_u16(),
            message: friendly_error(status.as_u16(), ""),
        });
    }
    Ok(())
}

/// Verify a custom provider connection.
///
/// Tries GET /models first (the standard OpenAI-compatible discovery
/// endpoint). If the provider does not implement it (404/405/501) and the
/// user configured a default model, falls back to a minimal chat request.
/// Never guesses and never exposes response bodies.
pub async fn test_connection(
    client: &Client,
    base_url: &str,
    api_key: &str,
    default_model: &str,
) -> Result<(u16, String), ApiError> {
    let base = normalize_base_url(base_url);
    let resp = client
        .get(format!("{base}/models"))
        .bearer_auth(api_key)
        .header("Accept", "application/json")
        .send()
        .await
        .map_err(|e| ApiError::Network(e.to_string()))?;
    let status = resp.status();
    if status.is_success() {
        let json: Value = resp
            .json()
            .await
            .map_err(|e| ApiError::Network(e.to_string()))?;
        let count = json
            .get("data")
            .and_then(|d| d.as_array())
            .map(|a| a.len())
            .unwrap_or(0);
        return Ok((
            status.as_u16(),
            format!("连接成功：GET /models 返回 {count} 个模型"),
        ));
    }
    let code = status.as_u16();
    if matches!(code, 404 | 405 | 501) && !default_model.trim().is_empty() {
        chat_probe(client, &base, api_key, default_model.trim()).await?;
        return Ok((
            200,
            "连接成功：Chat Completions 可访问（该服务未提供 /models）".into(),
        ));
    }
    Err(ApiError::Http {
        status: code,
        message: friendly_error(code, ""),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_handles_trailing_slash_and_space() {
        assert_eq!(
            normalize_base_url("  https://api.example.com/v1/  "),
            "https://api.example.com/v1"
        );
        assert_eq!(normalize_base_url("https://api.example.com"), "https://api.example.com");
    }

    #[test]
    fn friendly_errors_never_include_bodies() {
        // Even when called with a body that would leak a key, the returned
        // message is the generic friendly text only.
        let msg = friendly_error(401, "Incorrect API key provided: sk-abc123");
        assert_eq!(msg, "Invalid API Key (401)");
        assert!(!msg.contains("sk-"));
    }
}
