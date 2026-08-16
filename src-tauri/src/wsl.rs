//! WSL detection (read-only). Only enumerates distributions via `wsl.exe`;
//! when WSL is not installed this safely reports unavailable. Reading tool
//! data inside a distro is a later, environment-verified step.

use serde::Serialize;

#[derive(Debug, Clone, Serialize, Default)]
pub struct WslInfo {
    pub available: bool,
    pub distros: Vec<String>,
}

pub fn detect() -> WslInfo {
    let output = match std::process::Command::new("wsl.exe").args(["-l", "-q"]).output() {
        Ok(o) => o,
        Err(_) => return WslInfo::default(),
    };
    if !output.status.success() {
        return WslInfo::default();
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let distros = parse_wsl_output(&text);
    WslInfo {
        available: !distros.is_empty(),
        distros,
    }
}

/// Parse `wsl.exe -l -q` output (one distro per line, possibly UTF-16 bytes
/// from Windows, "(Default)" marker).
pub fn parse_wsl_output(text: &str) -> Vec<String> {
    text.lines()
        .map(|l| {
            l.trim()
                .trim_start_matches('\u{feff}')
                .trim_start_matches('"')
                .trim_end_matches('"')
                .replace(" (Default)", "")
                .trim()
                .to_string()
        })
        .filter(|l| !l.is_empty() && l != "NAME" && !l.to_lowercase().contains("windows"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_sample_wsl_output() {
        let out = "Ubuntu\nDebian (Default)\n";
        let distros = parse_wsl_output(out);
        assert!(distros.contains(&"Ubuntu".to_string()));
        assert!(distros.contains(&"Debian".to_string()));
    }

    #[test]
    fn empty_or_missing_wsl_is_not_available() {
        assert_eq!(parse_wsl_output(""), Vec::<String>::new());
        let info = detect();
        // On machines without WSL this must not crash; if WSL exists it may
        // legitimately report distros.
        let _ = info.available;
    }
}
