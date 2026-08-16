//! Minimal local read-only HTTP API (off by default). Binds to 127.0.0.1 only;
//! exposes `/api/health` and `/api/stats` so external tools / a future Hub can
//! query live usage. Optional secret via `?secret=` or `X-Token-Monitor-Secret`.

use std::sync::{Arc, Mutex};

use axum::extract::{RawQuery, State};
use axum::body::Bytes;
use axum::http::{HeaderMap, StatusCode};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::routing::get;
use axum::{Json, Router};
use futures_util::Stream;
use rusqlite::Connection;
use serde_json::{json, Value};
use std::convert::Infallible;
use tokio_stream::StreamExt;
use tokio_stream::wrappers::IntervalStream;

struct ApiCtx {
    db: Arc<Mutex<Connection>>,
    secret: String,
}

async fn health() -> Json<Value> {
    Json(json!({ "status": "ok", "app": "TokenPulse" }))
}

fn authorized(ctx: &ApiCtx, query: Option<&str>, headers: &HeaderMap) -> bool {
    if ctx.secret.is_empty() {
        return true;
    }
    if let Some(q) = query {
        let needle = format!("secret={}", ctx.secret);
        if q.split('&').any(|pair| pair == needle) {
            return true;
        }
    }
    if let Some(v) = headers.get("x-token-monitor-secret") {
        if v.to_str().map(|s| s == ctx.secret).unwrap_or(false) {
            return true;
        }
    }
    false
}

async fn stats(
    State(ctx): State<Arc<ApiCtx>>,
    RawQuery(query): RawQuery,
    headers: HeaderMap,
) -> Result<Json<Value>, (StatusCode, String)> {
    if !authorized(&ctx, query.as_deref(), &headers) {
        return Err((StatusCode::UNAUTHORIZED, "unauthorized".into()));
    }
    let conn = ctx.db.lock().unwrap();
    let today = crate::database::get_usage_stats(&conn, "today").ok();
    let month = crate::database::get_usage_stats(&conn, "this_month").ok();
    let all = crate::database::get_usage_stats(&conn, "all_time").ok();
    Ok(Json(json!({
        "app": "TokenPulse",
        "generated_at": chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string(),
        "today": today,
        "this_month": month,
        "all_time": all,
    })))
}

/// GET /api/snapshot — metadata-only snapshot for Hub sync (auth-gated).
async fn snapshot_get(
    State(ctx): State<Arc<ApiCtx>>,
    RawQuery(query): RawQuery,
    headers: HeaderMap,
) -> Result<Json<Value>, (StatusCode, String)> {
    if !authorized(&ctx, query.as_deref(), &headers) {
        return Err((StatusCode::UNAUTHORIZED, "unauthorized".into()));
    }
    let conn = ctx.db.lock().unwrap();
    let records = crate::database::get_recent_records(&conn, i64::MAX).unwrap_or_default();
    let pricing = crate::pricing::load(&conn).unwrap_or_default();
    Ok(Json(json!({
        "schema": "tokenpulse-snapshot",
        "version": 1,
        "app": "TokenPulse",
        "exported_at": chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string(),
        "metadata_only": true,
        "records": records,
        "pricing": pricing,
    })))
}

/// POST /api/snapshot — import a metadata-only snapshot body (dedup by
/// request_id; never overwrites existing data). Auth-gated.
async fn snapshot_post(
    State(ctx): State<Arc<ApiCtx>>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Json<Value>, (StatusCode, String)> {
    if !authorized(&ctx, None, &headers) {
        return Err((StatusCode::UNAUTHORIZED, "unauthorized".into()));
    }
    let text = String::from_utf8(body.to_vec())
        .map_err(|_| (StatusCode::BAD_REQUEST, "invalid utf-8 body".into()))?;
    let tmp = std::env::temp_dir().join(format!("tp-hub-import-{}.json", uuid::Uuid::new_v4().simple()));
    std::fs::write(&tmp, &text).map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let conn = ctx.db.lock().unwrap();
    let res = crate::database::import_snapshot(&conn, &tmp.to_string_lossy())
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let _ = std::fs::remove_file(&tmp);
    Ok(Json(json!({
        "records": res.records,
        "skipped_records": res.skipped_records,
        "pricing": res.pricing,
    })))
}

/// GET /api/devices — this device's identity (auth-gated when a secret is set).
async fn devices(
    State(ctx): State<Arc<ApiCtx>>,
    RawQuery(query): RawQuery,
    headers: HeaderMap,
) -> Result<Json<Value>, (StatusCode, String)> {
    if !authorized(&ctx, query.as_deref(), &headers) {
        return Err((StatusCode::UNAUTHORIZED, "unauthorized".into()));
    }
    let conn = ctx.db.lock().unwrap();
    Ok(Json(json!({
        "devices": [{
            "id": crate::database::get_or_create_device_id(&conn),
            "name": crate::database::get_or_create_device_name(&conn),
            "platform": "windows",
            "version": crate::single_instance::APP_VERSION,
            "last_seen": chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string(),
        }]
    })))
}

/// GET /api/stats/stream — Server-Sent Events pushing live today stats every
/// few seconds (auth via query secret when configured).
async fn stats_stream(
    State(ctx): State<Arc<ApiCtx>>,
    RawQuery(query): RawQuery,
    headers: HeaderMap,
) -> Result<
    Sse<impl Stream<Item = Result<Event, Infallible>>>,
    (StatusCode, String),
> {
    if !authorized(&ctx, query.as_deref(), &headers) {
        return Err((StatusCode::UNAUTHORIZED, "unauthorized".into()));
    }
    let interval = tokio::time::interval(std::time::Duration::from_secs(5));
    let stream = IntervalStream::new(interval).map(move |_| {
        let today = {
            let conn = ctx.db.lock().unwrap();
            crate::database::get_usage_stats(&conn, "today").ok()
        };
        let data = json!({
            "app": "TokenPulse",
            "generated_at": chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string(),
            "today": today,
        })
        .to_string();
        Ok::<Event, Infallible>(Event::default().event("stats").data(data))
    });
    Ok(Sse::new(stream).keep_alive(KeepAlive::default()))
}

/// Start the HTTP API server on 127.0.0.1:port (own tokio runtime + own DB
/// connection from the shared Arc).
pub fn start(db: Arc<Mutex<Connection>>, port: u16, secret: String) {
    std::thread::spawn(move || {
        let rt = match tokio::runtime::Runtime::new() {
            Ok(r) => r,
            Err(e) => {
                crate::logging::error(&format!("HTTP API runtime failed: {e}"));
                return;
            }
        };
        rt.block_on(async move {
            let ctx = Arc::new(ApiCtx { db, secret });
            let app = Router::new()
                .route("/api/health", get(health))
                .route("/api/stats", get(stats))
                .route("/api/snapshot", get(snapshot_get).post(snapshot_post))
                .route("/api/devices", get(devices))
                .route("/api/stats/stream", get(stats_stream))
                .with_state(ctx);
            let addr = format!("127.0.0.1:{port}");
            match tokio::net::TcpListener::bind(&addr).await {
                Ok(listener) => {
                    crate::logging::info(&format!("HTTP API listening on {addr}"));
                    let _ = axum::serve(listener, app).await;
                }
                Err(e) => crate::logging::warn(&format!("HTTP API failed to bind {addr}: {e}")),
            }
        });
    });
}
