//! Backup / restore for files TokenPulse auto-configures.
//!
//! Every modification stores a timestamped backup (original + modified
//! content plus hashes) under %APPDATA%/DeepSeekMonitor/capture-backups/.
//! Restore only overwrites the current file when it still matches the exact
//! content TokenPulse wrote (modified_hash); if the user changed it since,
//! we refuse to overwrite their changes.

use std::collections::hash_map::DefaultHasher;
use std::fs;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupMeta {
    pub tool_id: String,
    pub config_path: String,
    pub original_hash: u64,
    pub modified_hash: u64,
    pub original_content: String,
    pub modified_content: String,
    pub created_at: String,
}

#[derive(Debug)]
pub enum RestoreOutcome {
    Restored(String),
    UserModified(String),
    NoBackup(String),
    ReadError(String),
}

/// Default backup location: %APPDATA%/DeepSeekMonitor/capture-backups
pub fn default_backup_dir() -> PathBuf {
    crate::logging::app_data_dir().join("capture-backups")
}

/// Non-cryptographic change-detection hash (stable within a build).
pub fn file_hash(content: &[u8]) -> u64 {
    let mut h = DefaultHasher::new();
    content.hash(&mut h);
    h.finish()
}

pub fn read_config(path: &Path) -> Result<String, String> {
    fs::read_to_string(path).map_err(|e| format!("cannot read {}: {e}", path.display()))
}

/// File-backed store for TokenPulse's own backups. A store instance is
/// injectable so tests can use a temp directory.
#[derive(Debug, Clone)]
pub struct BackupStore {
    pub dir: PathBuf,
}

impl BackupStore {
    pub fn default_store() -> Self {
        Self {
            dir: default_backup_dir(),
        }
    }

    pub fn create(&self, meta: &BackupMeta) -> Result<PathBuf, String> {
        fs::create_dir_all(&self.dir).map_err(|e| format!("cannot create backup dir: {e}"))?;
        let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let path = self
            .dir
            .join(format!("{}-{}-{nanos}.json", meta.tool_id, stamp));
        let json = serde_json::to_string_pretty(meta).map_err(|e| e.to_string())?;
        fs::write(&path, json).map_err(|e| format!("cannot write backup: {e}"))?;
        Ok(path)
    }

    /// List backups for a tool, newest first.
    pub fn list(&self, tool_id: &str) -> Vec<BackupMeta> {
        let mut out = Vec::new();
        let entries = match fs::read_dir(&self.dir) {
            Ok(e) => e,
            Err(_) => return out,
        };
        for entry in entries.flatten() {
            let p = entry.path();
            if p.extension().and_then(|s| s.to_str()) != Some("json") {
                continue;
            }
            let Ok(text) = fs::read_to_string(&p) else {
                continue;
            };
            if let Ok(meta) = serde_json::from_str::<BackupMeta>(&text) {
                if meta.tool_id == tool_id {
                    out.push(meta);
                }
            }
        }
        out.sort_by(|a, b| b.created_at.cmp(&a.created_at));
        out
    }

    /// Restore the newest backup for `tool_id`, refusing to clobber user
    /// changes made after TokenPulse's modification.
    pub fn restore_latest(
        &self,
        tool_id: &str,
        config_path: &Path,
    ) -> Result<RestoreOutcome, String> {
        let backups = self.list(tool_id);
        let Some(meta) = backups.into_iter().next() else {
            return Ok(RestoreOutcome::NoBackup(format!(
                "没有找到 TokenPulse 为 {tool_id} 创建的备份"
            )));
        };
        let current = match read_config(config_path) {
            Ok(c) => c,
            Err(e) => return Ok(RestoreOutcome::ReadError(e)),
        };
        if file_hash(current.as_bytes()) != meta.modified_hash {
            return Ok(RestoreOutcome::UserModified(
                "检测到配置在 TokenPulse 修改后又发生变化。为保护你的设置，不自动覆盖。\n你可以手动对比并恢复。"
                    .to_string(),
            ));
        }
        fs::write(config_path, &meta.original_content)
            .map_err(|e| format!("restore failed: {e}"))?;
        Ok(RestoreOutcome::Restored(meta.config_path))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NONCE: AtomicU64 = AtomicU64::new(0);

    fn temp_store() -> (BackupStore, PathBuf) {
        let nonce = NONCE.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!(
            "tp-backup-test-{}-{nonce}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        (BackupStore { dir: dir.clone() }, dir)
    }

    fn meta(tool: &str) -> BackupMeta {
        BackupMeta {
            tool_id: tool.into(),
            config_path: "cfg.toml".into(),
            original_hash: file_hash(b"original"),
            modified_hash: file_hash(b"modified"),
            original_content: "original".into(),
            modified_content: "modified".into(),
            created_at: "2026-08-14T13:00:00".into(),
        }
    }

    #[test]
    fn create_list_restore_roundtrip() {
        let (store, dir) = temp_store();
        let m = meta("test_tool");
        store.create(&m).unwrap();
        let list = store.list("test_tool");
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].original_content, "original");

        let cfg = dir.join("cfg.toml");
        fs::write(&cfg, "modified").unwrap();
        match store.restore_latest("test_tool", &cfg).unwrap() {
            RestoreOutcome::Restored(_) => {}
            other => panic!("expected restore, got {other:?}"),
        }
        assert_eq!(fs::read_to_string(&cfg).unwrap(), "original");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn restore_refuses_user_changes() {
        let (store, dir) = temp_store();
        store.create(&meta("test_tool")).unwrap();
        let cfg = dir.join("cfg.toml");
        fs::write(&cfg, "user-edited-after-tokenpulse").unwrap();
        match store.restore_latest("test_tool", &cfg).unwrap() {
            RestoreOutcome::UserModified(_) => {}
            other => panic!("expected refuse, got {other:?}"),
        }
        // The user's file is untouched.
        assert_eq!(fs::read_to_string(&cfg).unwrap(), "user-edited-after-tokenpulse");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn restore_without_backup_reports_no_backup() {
        let (store, dir) = temp_store();
        let cfg = dir.join("cfg.toml");
        fs::create_dir_all(&dir).unwrap();
        fs::write(&cfg, "anything").unwrap();
        match store.restore_latest("unknown_tool", &cfg).unwrap() {
            RestoreOutcome::NoBackup(_) => {}
            other => panic!("expected no-backup, got {other:?}"),
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn repeated_backups_do_not_overwrite() {
        let (store, dir) = temp_store();
        store.create(&meta("test_tool")).unwrap();
        store.create(&meta("test_tool")).unwrap();
        assert_eq!(store.list("test_tool").len(), 2);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn hash_is_deterministic() {
        assert_eq!(file_hash(b"abc"), file_hash(b"abc"));
        assert_ne!(file_hash(b"abc"), file_hash(b"abd"));
    }
}
