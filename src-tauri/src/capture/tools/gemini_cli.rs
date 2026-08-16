//! Gemini CLI detection (detector only).
//!
//! As of this phase Gemini CLI is NOT installed on the target machine and its
//! on-disk session format has NOT been verified. Per the product rule "宁可
//! 显示不支持，也绝不伪造支持", we only detect presence and mark everything
//! else as unverified — no parser, no guessed format, no fake support.

use std::path::Path;

use rusqlite::Connection;

use crate::capture::models::ToolDetection;
use crate::capture::registry::CaptureTool;

pub const TOOL_ID: &str = "gemini_cli";
pub const DISPLAY_NAME: &str = "Gemini CLI";

pub struct GeminiCliTool;

impl CaptureTool for GeminiCliTool {
    fn id(&self) -> &'static str {
        TOOL_ID
    }
    fn display(&self) -> &'static str {
        DISPLAY_NAME
    }
    fn detect(&self, home: &Path, conn: &Connection) -> ToolDetection {
        detect(home, conn)
    }
}

fn candidate_dirs(home: &Path) -> Vec<std::path::PathBuf> {
    let mut out = vec![
        home.join(".gemini"),
        home.join(".config/gemini"),
    ];
    if let Some(cfg) = dirs::config_dir() {
        out.push(cfg.join("gemini"));
    }
    out
}

fn cli_on_path() -> bool {
    let Some(paths) = std::env::var_os("PATH") else {
        return false;
    };
    std::env::split_paths(&paths).any(|dir| {
        ["gemini.exe", "gemini.cmd", "gemini"].iter().any(|name| {
            let p = dir.join(name);
            p.is_file()
        })
    })
}

pub fn detect(home: &Path, _conn: &Connection) -> ToolDetection {
    let dir_exists = candidate_dirs(home).iter().any(|d| d.exists());
    let installed = dir_exists || cli_on_path();
    ToolDetection {
        tool_id: TOOL_ID.into(),
        display_name: DISPLAY_NAME.into(),
        installed,
        detection_method: "~/.gemini / gemini CLI on PATH".into(),
        data_path: dir_exists
            .then(|| home.join(".gemini").to_string_lossy().into_owned()),
        config_path: None,
        capture_method: "manual".into(),
        local_capture: if installed {
            "unverified".into()
        } else {
            "not_installed".into()
        },
        proxy_configuration: if installed {
            "unverified".into()
        } else {
            "not_installed".into()
        },
        preferred_method: "unavailable".into(),
        protocol: None,
        configuration_supported: false,
        currently_configured: false,
        can_capture: false,
        status: if installed { "detected".into() } else { "not_detected".into() },
        detail: if installed {
            "已检测到 Gemini CLI，但本地使用数据格式尚未验证，暂不自动捕获（未来单独验证后实现）。"
                .into()
        } else {
            "未检测到 Gemini CLI".into()
        },
        last_activity_at: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::Connection;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn not_installed_reports_not_detected() {
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let home = std::env::temp_dir().join(format!("tp-gemini-none-{}-{}", std::process::id(), ts));
        let conn = Connection::open_in_memory().unwrap();
        let det = detect(&home, &conn);
        assert!(!det.installed);
        assert_eq!(det.status, "not_detected");
        assert_eq!(det.local_capture, "not_installed");
        assert_eq!(det.proxy_configuration, "not_installed");
        assert!(!det.configuration_supported);
        assert!(!det.can_capture);
    }

    #[test]
    fn installed_but_unverified_never_fakes_support() {
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let home = std::env::temp_dir().join(format!("tp-gemini-dir-{}-{}", std::process::id(), ts));
        let _ = std::fs::create_dir_all(home.join(".gemini"));
        let conn = Connection::open_in_memory().unwrap();
        let det = detect(&home, &conn);
        assert!(det.installed);
        assert_eq!(det.local_capture, "unverified");
        assert_eq!(det.proxy_configuration, "unverified");
        assert_eq!(det.preferred_method, "unavailable");
        assert!(!det.configuration_supported);
        assert!(!det.can_capture);
        let _ = std::fs::remove_dir_all(&home);
    }
}
