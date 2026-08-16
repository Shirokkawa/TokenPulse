//! Cursor detection.
//!
//! Cursor's local data store is a private, frequently-changing format. The
//! audit explicitly recommended NOT parsing it. We only detect installation
//! and point the user at the existing (manual) proxy option. We never modify
//! Cursor's private database.

use std::path::Path;

use rusqlite::Connection;

use crate::capture::models::ToolDetection;
use crate::capture::registry::CaptureTool;

pub const TOOL_ID: &str = "cursor";
pub const DISPLAY_NAME: &str = "Cursor";

pub struct CursorTool;

impl CaptureTool for CursorTool {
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

pub fn base_dir(home: &Path) -> std::path::PathBuf {
    home.join(".cursor")
}

pub fn detect(home: &Path, _conn: &Connection) -> ToolDetection {
    let dir = base_dir(home);
    let installed = dir.exists();
    ToolDetection {
        tool_id: TOOL_ID.into(),
        display_name: DISPLAY_NAME.into(),
        installed,
        detection_method: "~/.cursor".into(),
        data_path: installed.then(|| dir.to_string_lossy().into_owned()),
        config_path: None,
        capture_method: "unsupported".into(),
        local_capture: if installed {
            "unavailable".into()
        } else {
            "not_installed".into()
        },
        // Cursor's data store is private and its config cannot be safely
        // auto-modified -> manual setup only.
        proxy_configuration: if installed {
            "manual".into()
        } else {
            "not_installed".into()
        },
        preferred_method: if installed {
            "manual".into()
        } else {
            "unavailable".into()
        },
        protocol: None,
        configuration_supported: false,
        currently_configured: false,
        can_capture: false,
        status: if installed { "blocked".into() } else { "not_detected".into() },
        detail: if installed {
            "Cursor 本地数据为私有格式，TokenPulse 不解析也不修改其私有数据库。可在 Cursor 设置中手动把 API Base URL 指向 TokenPulse 代理。"
                .into()
        } else {
            "未检测到 Cursor".into()
        },
        last_activity_at: None,
    }
}
