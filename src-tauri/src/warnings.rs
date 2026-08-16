//! Balance / usage threshold warnings with Windows toast notifications.
//! Each threshold only notifies once until the balance recovers above it.

use tauri::{AppHandle, Emitter};

use crate::database;
use crate::models::{AppSettings, BalanceData};
use crate::AppState;

#[derive(Default)]
pub struct WarningState {
    pub low_notified: bool,
    pub critical_notified: bool,
    pub usage_notified_date: Option<String>,
    pub offline_notified: bool,
}

pub fn check_balance_warnings(
    state: &AppState,
    app: &AppHandle,
    data: &BalanceData,
    settings: &AppSettings,
) {
    if !settings.show_notifications {
        return;
    }
    let total = data
        .balance_infos
        .first()
        .and_then(|b| b.total_balance.parse::<f64>().ok())
        .unwrap_or(f64::MAX);
    let currency = data
        .balance_infos
        .first()
        .map(|b| b.currency.clone())
        .unwrap_or_else(|| "CNY".to_string());

    let mut warned = state.warned.lock().unwrap();
    if settings.critical_balance_warning_enabled && total < settings.critical_balance_threshold {
        if !warned.critical_notified {
            notify(
                app,
                "🔴 Critical Balance",
                &format!("Only {:.2} {currency} remaining.", total),
            );
            warned.critical_notified = true;
            warned.low_notified = true;
        }
    } else if settings.low_balance_warning_enabled && total < settings.low_balance_threshold {
        if !warned.low_notified {
            notify(
                app,
                "Low Balance",
                &format!("Remaining balance: {:.2} {currency}", total),
            );
            warned.low_notified = true;
        }
    } else {
        warned.low_notified = false;
        warned.critical_notified = false;
    }
}

pub fn check_usage_warning(state: &AppState, app: &AppHandle, settings: &AppSettings) {
    if !settings.show_notifications || !settings.usage_warning_enabled {
        return;
    }
    let today = chrono::Local::now().format("%Y-%m-%d").to_string();
    let total = {
        let conn = state.db.conn.lock().unwrap();
        database::today_total_tokens(&conn).unwrap_or(0)
    };
    let mut warned = state.warned.lock().unwrap();
    if total >= settings.usage_warning_tokens
        && warned.usage_notified_date.as_deref() != Some(today.as_str())
    {
        notify(
            app,
            "Usage Warning",
            &format!(
                "Today's usage exceeded {:.2}M tokens.",
                settings.usage_warning_tokens as f64 / 1_000_000.0
            ),
        );
        warned.usage_notified_date = Some(today);
    }
}

/// Notify once when the provider goes offline, and reset the latch once it is
/// reachable again (Phase 12 Provider Offline notification).
pub fn check_offline_warning(
    state: &AppState,
    app: &AppHandle,
    settings: &AppSettings,
    is_offline: bool,
) {
    if !settings.show_notifications {
        return;
    }
    let mut warned = state.warned.lock().unwrap();
    if is_offline {
        if !warned.offline_notified {
            notify(
                app,
                "Provider Offline",
                "DeepSeek API 暂时无法连接，正在显示最近一次成功数据。",
            );
            warned.offline_notified = true;
        }
    } else {
        warned.offline_notified = false;
    }
}

pub fn notify(app: &AppHandle, title: &str, body: &str) {
    crate::logging::info(&format!("notification: {title} — {body}"));
    let _ = app.emit("notification-shown", ());
    use tauri_plugin_notification::NotificationExt;
    if let Err(e) = app.notification().builder().title(title).body(body).show() {
        crate::logging::warn(&format!("toast notification failed: {e}"));
    }
}
