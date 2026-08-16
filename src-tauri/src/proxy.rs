//! Local OpenAI-compatible proxy.
//!
//! Point other tools (Claude Code, Cursor, OpenCode, ...) at
//! `http://127.0.0.1:PORT` as their API base URL; every /chat/completions
//! request is forwarded to DeepSeek and its `usage` is recorded locally.
//! Streaming requests get `stream_options.include_usage: true` injected so the
//! final SSE chunk carries real token usage (per DeepSeek docs).

use std::sync::{Arc, Mutex};

use axum::{
    body::{to_bytes, Body},
    extract::State,
    http::{header, Request, Response, StatusCode},
    routing::{get, post},
    Router,
};
use bytes::Bytes;
use futures_util::StreamExt;
use rusqlite::Connection;
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter};

use crate::database;
use crate::deepseek::BASE_URL;
use crate::logging;
use crate::models::UsageRecordInput;
use crate::secure_storage;

pub struct ProxyState {
    pub conn: Arc<Mutex<Connection>>,
    pub client: reqwest::Client,
    pub app: AppHandle,
}

pub struct ProxyHandle {
    pub join: tauri::async_runtime::JoinHandle<()>,
    pub port: u16,
}

pub async fn start_proxy(
    app: AppHandle,
    conn: Arc<Mutex<Connection>>,
    port: u16,
) -> Result<tauri::async_runtime::JoinHandle<()>, String> {
    let client = crate::deepseek::api_client()?;
    let state = Arc::new(ProxyState {
        conn,
        client,
        app,
    });

    let router = Router::new()
        .route("/chat/completions", post(proxy_chat))
        .route("/v1/chat/completions", post(proxy_chat))
        .route("/user/balance", get(proxy_balance))
        .route("/v1/user/balance", get(proxy_balance))
        .route("/health", get(|| async { "ok" }))
        .with_state(state);

    let listener = tokio::net::TcpListener::bind(("127.0.0.1", port))
        .await
        .map_err(|e| format!("cannot bind 127.0.0.1:{port}: {e}"))?;
    logging::info(&format!("usage proxy listening on 127.0.0.1:{port}"));
    let join = tauri::async_runtime::spawn(async move {
        if let Err(e) = axum::serve(listener, router).await {
            logging::error(&format!("usage proxy server error: {e}"));
        }
    });
    Ok(join)
}

fn json_response(status: StatusCode, value: &Value) -> Response<Body> {
    Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(value.to_string()))
        .unwrap_or_else(|_| {
            Response::builder()
                .status(StatusCode::INTERNAL_SERVER_ERROR)
                .body(Body::from("{}"))
                .unwrap()
        })
}

fn error_body(status: StatusCode, code: &str, message: &str) -> Response<Body> {
    json_response(
        status,
        &json!({ "error": { "message": message, "type": code } }),
    )
}

async fn proxy_chat(
    State(state): State<Arc<ProxyState>>,
    req: Request<Body>,
) -> Response<Body> {
    let (account_id, api_key) = match active_account_key(&state) {
        Some(k) => k,
        None => {
            logging::warn("proxy request without api key for the active account");
            return error_body(
                StatusCode::SERVICE_UNAVAILABLE,
                "no_api_key",
                "No API key configured for the active account. Set it in TokenPulse settings.",
            );
        }
    };

    let body = match to_bytes(req.into_body(), 32 * 1024 * 1024).await {
        Ok(b) => b,
        Err(e) => {
            return error_body(
                StatusCode::BAD_REQUEST,
                "bad_request",
                &format!("cannot read request body: {e}"),
            );
        }
    };

    let mut payload: Value = match serde_json::from_slice(&body) {
        Ok(v) => v,
        Err(_) => {
            return error_body(
                StatusCode::BAD_REQUEST,
                "invalid_request_error",
                "request body must be a JSON object",
            );
        }
    };

    let is_stream = payload
        .get("stream")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    if is_stream {
        if let Some(obj) = payload.as_object_mut() {
            obj.insert(
                "stream_options".to_string(),
                json!({ "include_usage": true }),
            );
        }
    }

    let model = payload
        .get("model")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    // `user` is only a *session identification hint* for now — it is NOT a
    // formal session model. Formal sessions/conversations land in Phase 5.
    // If no reliable session identifier is present, session_id stays NULL.
    let session_hint = payload
        .get("user")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    // request_id is unique per request (not derived from the user field).
    let request_id = uuid::Uuid::new_v4().to_string();

    let mut upstream_req = state
        .client
        .post(format!("{BASE_URL}/chat/completions"))
        .bearer_auth(&api_key)
        .header(header::CONTENT_TYPE, "application/json")
        .json(&payload);
    if is_stream {
        upstream_req = upstream_req.header(header::ACCEPT, "text/event-stream");
    }

    let resp = match upstream_req.send().await {
        Ok(r) => r,
        Err(e) => {
            logging::error(&format!("proxy upstream network error: {e}"));
            return error_body(
                StatusCode::BAD_GATEWAY,
                "upstream_error",
                &format!("upstream network error: {e}"),
            );
        }
    };

    let status = resp.status();

    if is_stream && status.is_success() {
        return forward_stream(state, resp, model, request_id, session_hint, account_id).await;
    }

    let text = match resp.text().await {
        Ok(t) => t,
        Err(e) => {
            return error_body(
                StatusCode::BAD_GATEWAY,
                "upstream_error",
                &format!("upstream read error: {e}"),
            );
        }
    };

    if !status.is_success() {
        let parsed = serde_json::from_str::<Value>(&text).unwrap_or_else(|_| json!({}));
        return json_response(status, &parsed);
    }

    if let Ok(v) = serde_json::from_str::<Value>(&text) {
        if let Some(u) = v.get("usage") {
            record_usage(&state, &model, &request_id, session_hint.as_deref(), u, &account_id);
        }
        json_response(status, &v)
    } else {
        json_response(status, &json!({ "raw": text }))
    }
}

async fn forward_stream(
    state: Arc<ProxyState>,
    resp: reqwest::Response,
    model: String,
    request_id: String,
    session_hint: Option<String>,
    account_id: String,
) -> Response<Body> {
    let (tx, rx) = tokio::sync::mpsc::channel::<Result<Bytes, axum::Error>>(32);
    let mut stream = resp.bytes_stream();
    let state_for_usage = state.clone();

    tauri::async_runtime::spawn(async move {
        let mut buffer: Vec<u8> = Vec::new();
        let mut usage: Option<Value> = None;
        while let Some(chunk) = stream.next().await {
            match chunk {
                Ok(bytes) => {
                    buffer.extend_from_slice(&bytes);
                    // Scan complete SSE lines for the final `data: {...usage...}` chunk.
                    while let Some(pos) = buffer.iter().position(|&b| b == b'\n') {
                        let line: Vec<u8> = buffer.drain(..=pos).collect();
                        let line_str = String::from_utf8_lossy(&line);
                        let trimmed = line_str.trim();
                        if let Some(data) = trimmed.strip_prefix("data:") {
                            let data = data.trim();
                            if data != "[DONE]" {
                                if let Ok(v) = serde_json::from_str::<Value>(data) {
                                    if let Some(u) = v.get("usage") {
                                        usage = Some(u.clone());
                                    }
                                }
                            }
                        }
                    }
                    if tx.send(Ok(bytes)).await.is_err() {
                        break;
                    }
                }
                Err(e) => {
                    let _ = tx.send(Err(axum::Error::new(e))).await;
                    break;
                }
            }
        }
        drop(tx);
        if let Some(u) = usage {
            record_usage(
                &state_for_usage,
                &model,
                &request_id,
                session_hint.as_deref(),
                &u,
                &account_id,
            );
        }
    });

    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "text/event-stream")
        .header(header::CACHE_CONTROL, "no-cache")
        .header(header::CONNECTION, "keep-alive")
        .body(Body::from_stream(
            tokio_stream::wrappers::ReceiverStream::new(rx),
        ))
        .unwrap_or_else(|_| json_response(StatusCode::INTERNAL_SERVER_ERROR, &json!({})))
}

async fn proxy_balance(State(state): State<Arc<ProxyState>>) -> Response<Body> {
    let account_id = {
        let conn = state.conn.lock().unwrap();
        crate::accounts::active_account_id(&conn)
    };
    let api_key = match secure_storage::get_api_key_for(&account_id) {
        Ok(k) => k,
        Err(_) => {
            return error_body(
                StatusCode::SERVICE_UNAVAILABLE,
                "no_api_key",
                "No API key configured for the active account.",
            );
        }
    };
    match state
        .client
        .get(format!("{BASE_URL}/user/balance"))
        .bearer_auth(&api_key)
        .header(header::ACCEPT, "application/json")
        .send()
        .await
    {
        Ok(resp) => {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            let parsed = serde_json::from_str::<Value>(&text).unwrap_or_else(|_| json!({}));
            json_response(status, &parsed)
        }
        Err(e) => error_body(
            StatusCode::BAD_GATEWAY,
            "upstream_error",
            &format!("upstream network error: {e}"),
        ),
    }
}

fn record_usage(
    state: &ProxyState,
    model: &str,
    request_id: &str,
    session_hint: Option<&str>,
    usage: &Value,
    account_id: &str,
) {
    let conn = state.conn.lock().unwrap();
    let prompt_tokens = usage.get("prompt_tokens").and_then(|v| v.as_i64()).unwrap_or(0);
    let completion_tokens = usage.get("completion_tokens").and_then(|v| v.as_i64()).unwrap_or(0);
    let total_tokens = usage
        .get("total_tokens")
        .and_then(|v| v.as_i64())
        .unwrap_or(prompt_tokens + completion_tokens);
    let hit = usage
        .get("prompt_cache_hit_tokens")
        .and_then(|v| v.as_i64())
        .unwrap_or(0);
    let miss = usage
        .get("prompt_cache_miss_tokens")
        .and_then(|v| v.as_i64())
        .unwrap_or(0);
    let reasoning = usage
        .get("completion_tokens_details")
        .and_then(|d| d.get("reasoning_tokens"))
        .and_then(|v| v.as_i64())
        .unwrap_or(0);

    let rec = UsageRecordInput {
        timestamp: None,
        request_id: request_id.to_string(),
        model: model.to_string(),
        model_canonical: crate::capture::resolver::canonicalize_model(
            Some(model),
            &crate::capture::resolver::load_aliases(&conn),
        ),
        // The proxy forwards to the official DeepSeek endpoint, so the real
        // provider is known with high confidence.
        provider_resolved: Some("deepseek".to_string()),
        provider_confidence: Some(crate::capture::resolver::CONFIDENCE_HIGH.to_string()),
        provider_evidence: Some("proxy upstream api.deepseek.com".to_string()),
        cwd: None,
        project_id: None,
        project_name: None,
        workspace_root: None,
        repository_root: None,
        attribution_confidence: None,
        attribution_source: None,
        prompt_tokens,
        completion_tokens,
        total_tokens,
        prompt_cache_hit_tokens: hit,
        prompt_cache_miss_tokens: miss,
        reasoning_tokens: reasoning,
        estimated_cost: None,
        currency: None,
        status: "ok".to_string(),
        provider_id: "deepseek".to_string(),
        account_id: account_id.to_string(),
        session_id: session_hint.map(|s| s.to_string()),
        session_title: None,
        usage_source: "local_proxy".to_string(),
        cost_source: String::new(),
    };

    match database::insert_usage_record(&conn, &rec) {
        Ok(_) => {
            drop(conn);
            logging::info(&format!("usage recorded: model={model} total={total_tokens}"));
            let _ = state.app.emit("usage-recorded", ());
        }
        Err(e) => {
            drop(conn);
            logging::error(&format!("failed to record usage: {e}"));
        }
    }
}

/// Resolve the ACTIVE account's API key (credentials stay in Credential
/// Manager; never logged).
fn active_account_key(state: &ProxyState) -> Option<(String, String)> {
    let id = {
        let conn = state.conn.lock().unwrap();
        crate::accounts::active_account_id(&conn)
    };
    secure_storage::get_api_key_for(&id)
        .ok()
        .map(|key| (id, key))
}
