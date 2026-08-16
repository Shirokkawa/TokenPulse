//! Lightweight local transcript watcher (Phase 19 / §4).
//!
//! Polls the modification times of the known coding-tool transcript
//! directories every few seconds and, on any change, runs an INCREMENTAL
//! transcript scan. Pure polling means there is no OS watcher dependency and
//! no watcher that can "break" — a failed scan is simply logged and the loop
//! continues, so the slower periodic scan remains as a safety net.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use rusqlite::Connection;
use tauri::{AppHandle, Emitter, Manager};

use crate::capture;
use crate::logging;

/// Transcript directories that are watched (missing ones are skipped).
fn candidate_dirs(home: &Path) -> Vec<PathBuf> {
    vec![
        home.join(".codex").join("sessions"),
        home.join(".claude").join("projects"),
        home.join(".config").join("opencode"),
        home.join(".cursor"),
        home.join(".gemini"),
    ]
}

fn walk(dir: &Path, out: &mut Vec<(PathBuf, u128)>, depth: usize) {
    if depth > 4 {
        return;
    }
    if out.len() > 20_000 {
        return; // safety cap on huge directories
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            walk(&p, out, depth + 1);
        } else if let Ok(md) = p.metadata() {
            if let Ok(m) = md.modified() {
                if let Ok(n) = m.duration_since(SystemTime::UNIX_EPOCH) {
                    out.push((p, n.as_nanos()));
                }
            }
        }
    }
}

fn fingerprint(home: &Path) -> Vec<(PathBuf, u128)> {
    let mut out = Vec::new();
    for dir in candidate_dirs(home) {
        if dir.is_dir() {
            walk(&dir, &mut out, 0);
        }
    }
    out
}

/// Start the watch loop. It owns its own SQLite connection so the shared DB
/// lock is never held while scanning.
pub fn start(home: PathBuf, db_path: PathBuf, handle: AppHandle) {
    std::thread::spawn(move || {
        logging::info(&format!("transcript watcher started (home={})", home.display()));
        let Ok(conn) = Connection::open(&db_path) else {
            logging::error("watcher connection failed to open");
            return;
        };
        let _ = conn.busy_timeout(Duration::from_secs(3));
        let _ = conn.pragma_update(None, "journal_mode", "WAL");
        let mut last = fingerprint(&home);
        loop {
            std::thread::sleep(Duration::from_secs(3));
            let cur = fingerprint(&home);
            if cur == last {
                continue;
            }
            last = cur;
            let proxy_running = handle
                .state::<crate::AppState>()
                .proxy
                .lock()
                .map(|p| p.is_some())
                .unwrap_or(false);
            let new_total: i64 =
                capture::manager::scan_transcripts(&conn, proxy_running)
                    .map(|rs| rs.iter().map(|r| r.new_records).sum())
                    .unwrap_or(0);
            if new_total > 0 {
                logging::info(&format!(
                    "watcher: transcript change detected, imported {new_total} records"
                ));
                let _ = handle.emit("usage-recorded", ());
            }
        }
    });
}
