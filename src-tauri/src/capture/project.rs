//! 6D — Project Attribution (centralized, evidence-graded).
//!
//! One attribution implementation for ALL adapters. Adapters only provide a
//! `cwd` hint inside NormalizedUsage; `ingest()` calls `attribute()` here.
//!
//! Evidence grading:
//!   high   : git repository root found by walking up from the cwd
//!   medium : only a workspace cwd (no git root found)
//!   low    : reserved (path-only inference) — not emitted yet
//!   unknown: no reliable information -> all fields stay NULL
//!
//! Project identity is a stable hash of the repository/workspace root (never
//! the display name). Full local paths may be stored locally, but a future
//! sync layer must only use project_id/name (never absolute paths).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub const CONFIDENCE_HIGH: &str = "high";
pub const CONFIDENCE_MEDIUM: &str = "medium";
#[allow(dead_code)] // part of the documented evidence vocabulary
pub const CONFIDENCE_LOW: &str = "low";
pub const CONFIDENCE_UNKNOWN: &str = "unknown";

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ProjectInfo {
    pub project_id: Option<String>,
    pub project_name: Option<String>,
    pub workspace_root: Option<String>,
    pub repository_root: Option<String>,
    pub confidence: String,
    pub source: String,
}

const MAX_GIT_WALK: usize = 12;
const CACHE_CAP: usize = 512;

static CACHE: Mutex<Option<HashMap<String, ProjectInfo>>> = Mutex::new(None);

/// Attribute a usage record to a project from a cwd hint (memoized).
pub fn attribute(cwd: Option<&str>) -> ProjectInfo {
    let Some(cwd) = cwd.map(str::trim).filter(|s| !s.is_empty()) else {
        return ProjectInfo {
            confidence: CONFIDENCE_UNKNOWN.into(),
            source: String::new(),
            ..Default::default()
        };
    };
    let key = cwd.to_string();
    if let Ok(guard) = CACHE.lock() {
        if let Some(cache) = guard.as_ref() {
            if let Some(info) = cache.get(&key) {
                return info.clone();
            }
        }
    }
    let info = attribute_uncached(Path::new(cwd));
    if let Ok(mut guard) = CACHE.lock() {
        let cache = guard.get_or_insert_with(HashMap::new);
        if cache.len() >= CACHE_CAP {
            cache.clear();
        }
        cache.insert(key, info.clone());
    }
    info
}

fn attribute_uncached(cwd: &Path) -> ProjectInfo {
    if let Some(root) = find_git_root(cwd) {
        return ProjectInfo {
            project_id: Some(project_id(&root)),
            project_name: basename(&root),
            workspace_root: Some(cwd.to_string_lossy().into_owned()),
            repository_root: Some(root.to_string_lossy().into_owned()),
            confidence: CONFIDENCE_HIGH.into(),
            source: "git_root".into(),
        };
    }
    ProjectInfo {
        project_id: Some(project_id(cwd)),
        project_name: basename(cwd),
        workspace_root: Some(cwd.to_string_lossy().into_owned()),
        repository_root: None,
        confidence: CONFIDENCE_MEDIUM.into(),
        source: "cwd".into(),
    }
}

/// Walk up from `start` looking for a `.git` directory (bounded).
fn find_git_root(start: &Path) -> Option<PathBuf> {
    let mut dir = Some(start.to_path_buf());
    let mut hops = 0usize;
    while let Some(d) = dir {
        if d.join(".git").exists() {
            return Some(d);
        }
        hops += 1;
        if hops > MAX_GIT_WALK {
            return None;
        }
        dir = d.parent().map(|p| p.to_path_buf());
    }
    None
}

fn basename(p: &Path) -> Option<String> {
    p.file_name().map(|n| n.to_string_lossy().into_owned())
}

/// Stable project identity: hash of the root path. Not cryptographic, but
/// deterministic and sync-safe (never exposes the absolute path).
pub fn project_id(root: &Path) -> String {
    format!(
        "{:016x}",
        crate::capture::backup::file_hash(root.to_string_lossy().as_bytes())
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp() -> PathBuf {
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!("tp-project-{}-{}", std::process::id(), ts))
    }

    #[test]
    fn git_root_is_high_confidence() {
        let dir = temp();
        let repo = dir.join("repo");
        std::fs::create_dir_all(repo.join(".git")).unwrap();
        let cwd = repo.join("src");
        std::fs::create_dir_all(&cwd).unwrap();
        let info = attribute(Some(&cwd.to_string_lossy()));
        assert_eq!(info.confidence, CONFIDENCE_HIGH);
        assert_eq!(info.source, "git_root");
        assert_eq!(info.project_name.as_deref(), Some("repo"));
        assert_eq!(
            info.repository_root.as_deref(),
            Some(repo.to_string_lossy().as_ref())
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn cwd_without_git_is_medium() {
        let dir = temp();
        let cwd = dir.join("work").join("myapp");
        std::fs::create_dir_all(&cwd).unwrap();
        let info = attribute(Some(&cwd.to_string_lossy()));
        assert_eq!(info.confidence, CONFIDENCE_MEDIUM);
        assert_eq!(info.source, "cwd");
        assert_eq!(info.repository_root, None);
        assert_eq!(info.project_name.as_deref(), Some("myapp"));
        assert!(info.project_id.is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn no_cwd_is_unknown() {
        let info = attribute(None);
        assert_eq!(info.confidence, CONFIDENCE_UNKNOWN);
        assert_eq!(info.project_id, None);
        assert_eq!(info.project_name, None);
    }

    #[test]
    fn blank_cwd_is_unknown() {
        assert_eq!(attribute(Some("   ")).confidence, CONFIDENCE_UNKNOWN);
    }

    #[test]
    fn project_id_is_stable_and_path_free() {
        let a = project_id(Path::new("C:/Users/me/repo"));
        let b = project_id(Path::new("C:/Users/me/repo"));
        assert_eq!(a, b);
        assert_ne!(project_id(Path::new("C:/Users/me/repo")), project_id(Path::new("C:/Users/me/other")));
        assert!(!a.contains("Users"));
        assert!(!a.contains("\\"));
    }
}
