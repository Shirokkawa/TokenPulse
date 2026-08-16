//! Hub sync core: push/pull metadata-only snapshots to/from a remote
//! TokenPulse HTTP API (dedup by request_id; never overwrites existing data).

use rusqlite::Connection;

use crate::models::SnapshotResult;

/// POST this device's snapshot to `url/api/snapshot`.
pub fn push(conn: &Connection, url: &str, secret: Option<&str>) -> Result<SnapshotResult, String> {
    let body = {
        let records = crate::database::get_recent_records(conn, i64::MAX)?;
        let pricing = crate::pricing::load(conn)?;
        serde_json::json!({
            "schema": "tokenpulse-snapshot",
            "version": 1,
            "app": "TokenPulse",
            "exported_at": chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string(),
            "metadata_only": true,
            "records": records,
            "pricing": pricing,
        })
        .to_string()
    };
    let target = format!("{}/api/snapshot", url.trim_end_matches('/'));
    let result = tauri::async_runtime::block_on(async {
        let client = reqwest::Client::new();
        let mut req = client.post(&target).header("Content-Type", "application/json");
        if let Some(s) = secret {
            req = req.header("x-token-monitor-secret", s);
        }
        let resp = req.body(body).send().await.map_err(|e| e.to_string())?;
        if !resp.status().is_success() {
            return Err(format!("远程返回 HTTP {}", resp.status()));
        }
        resp.json::<serde_json::Value>().await.map_err(|e| e.to_string())
    })?;
    Ok(SnapshotResult {
        path: target,
        records: result.get("records").and_then(|v| v.as_u64()).unwrap_or(0) as usize,
        skipped_records: result
            .get("skipped_records")
            .and_then(|v| v.as_u64())
            .unwrap_or(0) as usize,
        pricing: result.get("pricing").and_then(|v| v.as_u64()).unwrap_or(0) as usize,
        empty: false,
    })
}

/// GET a snapshot from `url/api/snapshot` and import it (dedup).
pub fn pull(conn: &Connection, url: &str, secret: Option<&str>) -> Result<SnapshotResult, String> {
    let target = format!("{}/api/snapshot", url.trim_end_matches('/'));
    let body = tauri::async_runtime::block_on(async {
        let client = reqwest::Client::new();
        let mut req = client.get(&target);
        if let Some(s) = secret {
            req = req.header("x-token-monitor-secret", s);
        }
        let resp = req.send().await.map_err(|e| e.to_string())?;
        if !resp.status().is_success() {
            return Err(format!("远程返回 HTTP {}", resp.status()));
        }
        resp.text().await.map_err(|e| e.to_string())
    })?;
    let tmp = std::env::temp_dir().join(format!("tp-hub-pull-{}.json", uuid::Uuid::new_v4().simple()));
    std::fs::write(&tmp, &body).map_err(|e| e.to_string())?;
    let res = crate::database::import_snapshot(conn, &tmp.to_string_lossy())?;
    let _ = std::fs::remove_file(&tmp);
    Ok(res)
}
