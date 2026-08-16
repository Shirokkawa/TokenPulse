use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;

static LOG_PATH: Mutex<Option<PathBuf>> = Mutex::new(None);
static REDACT: Mutex<Option<String>> = Mutex::new(None);

/// %APPDATA%/TokenPulse (Roaming) — also used for the database.
pub fn app_data_dir() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("TokenPulse")
}

/// One-time migration from the legacy %APPDATA%/DeepSeekMonitor dir (product
/// rename). Copies the database, WAL files, backups, logs and background image
/// so existing user data is never lost. Only runs when the new dir has no
/// database yet.
pub fn migrate_legacy_data() {
    let legacy = dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("DeepSeekMonitor");
    let current = app_data_dir();
    if !legacy.exists() || !legacy.is_dir() {
        return;
    }
    if current.join("data.db").exists() {
        return; // already migrated
    }
    let _ = fs::create_dir_all(&current);
    for f in ["data.db", "data.db-wal", "data.db-shm", "background.png"] {
        let src = legacy.join(f);
        if src.exists() {
            let _ = fs::copy(&src, current.join(f));
        }
    }
    for d in ["backups", "logs"] {
        let src = legacy.join(d);
        if src.is_dir() {
            let _ = fs::create_dir_all(current.join(d));
            if let Ok(entries) = fs::read_dir(&src) {
                for e in entries.flatten() {
                    let _ = fs::copy(e.path(), current.join(d).join(e.file_name()));
                }
            }
        }
    }
}

pub fn init() {
    migrate_legacy_data();
    let dir = app_data_dir().join("logs");
    let _ = fs::create_dir_all(&dir);
    let path = dir.join("app.log");
    *LOG_PATH.lock().unwrap() = Some(path);
    info("logging initialized");
}

/// Remember the current API key so it can be redacted from every log line.
pub fn set_key_redact(key: Option<String>) {
    *REDACT.lock().unwrap() = key;
}

pub fn info(msg: &str) {
    write_log("INFO", msg);
}

pub fn warn(msg: &str) {
    write_log("WARN", msg);
}

pub fn error(msg: &str) {
    write_log("ERROR", msg);
}

fn write_log(level: &str, msg: &str) {
    let msg = redact(msg);
    let line = format!(
        "[{}] {} {}\n",
        chrono::Local::now().format("%Y-%m-%d %H:%M:%S"),
        level,
        msg
    );
    if let Some(path) = LOG_PATH.lock().unwrap().as_ref() {
        if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(path) {
            let _ = f.write_all(line.as_bytes());
        }
    }
    println!("{}", line.trim_end());
}

/// Redact the configured API key and any `sk-...` token from a message.
pub fn redact(s: &str) -> String {
    let key = REDACT.lock().unwrap().clone();
    let mut out = s.to_string();
    if let Some(k) = key {
        if !k.is_empty() && out.contains(&k) {
            out = out.replace(&k, "sk-***");
        }
    }
    mask_sk(&out)
}

fn mask_sk(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == 's'
            && i + 2 < chars.len()
            && chars[i + 1] == 'k'
            && chars[i + 2] == '-'
            && (chars.len() - (i + 3)) >= 6
        {
            out.push_str("sk-***");
            i = chars.len();
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    out
}
