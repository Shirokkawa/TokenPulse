//! Windows system tray: Show / Hide / Refresh / Settings / Exit.

use tauri::{
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Emitter, Listener, Manager,
};
use std::sync::Mutex;

/// Held so the "Today" summary line can be updated at runtime (Tauri 2 does
/// not expose a tray menu getter).
static TODAY_ITEM: Mutex<Option<MenuItem<tauri::Wry>>> = Mutex::new(None);

pub fn create_tray(app: &AppHandle) -> tauri::Result<()> {
    let today = MenuItem::with_id(app, "today", "Today: --", true, None::<&str>)?;
    let sep = PredefinedMenuItem::separator(app)?;
    let show = MenuItem::with_id(app, "show", "Show", true, None::<&str>)?;
    let hide = MenuItem::with_id(app, "hide", "Hide", true, None::<&str>)?;
    let refresh = MenuItem::with_id(app, "refresh", "Refresh", true, None::<&str>)?;
    let settings = MenuItem::with_id(app, "settings", "Settings", true, None::<&str>)?;
    let exit = MenuItem::with_id(app, "exit", "Exit", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&today, &sep, &show, &hide, &refresh, &settings, &exit])?;
    *TODAY_ITEM.lock().unwrap() = Some(today.clone());

    let mut builder = TrayIconBuilder::with_id("main-tray")
        .menu(&menu)
        .tooltip("TokenPulse")
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "show" => crate::window::show_window(app),
            "hide" => crate::window::hide_window(app),
            "refresh" => {
                let _ = app.emit("refresh-requested", ());
            }
            "settings" => {
                crate::window::show_window(app);
                let _ = app.emit("open-settings", ());
            }
            "exit" => {
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                crate::window::toggle_window(tray.app_handle());
            }
        });

    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    builder.build(app)?;

    update_tray_summary(app);
    let a1 = app.clone();
    let _ = app.listen("usage-recorded", move |_| update_tray_summary(&a1));
    let a2 = app.clone();
    let _ = app.listen("balance-updated", move |_| update_tray_summary(&a2));
    let a3 = app.clone();
    let _ = app.listen("refresh-requested", move |_| update_tray_summary(&a3));
    Ok(())
}

/// Refresh the tray "Today" summary line from the database (tokens + cost).
fn update_tray_summary(app: &AppHandle) {
    // Run off the main thread so the DB lock never blocks the UI.
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let text = {
            let state = app.state::<crate::AppState>();
            let conn = state.db.conn.lock().unwrap();
            let settings = crate::settings::load(&conn).unwrap_or_default();
            let metric = settings.tray_metric.clone();
            let stats = crate::database::get_usage_stats(&conn, "today").ok();
            let balance = crate::database::load_balance_snapshot(&conn, &crate::accounts::active_account_id(&conn));
            let balance = balance.0;
            let tokens = stats
                .as_ref()
                .map(|s| {
                    if s.total_tokens >= 1_000_000 {
                        format!("{:.1}M", s.total_tokens as f64 / 1e6)
                    } else if s.total_tokens >= 1_000 {
                        format!("{:.1}K", s.total_tokens as f64 / 1e3)
                    } else {
                        s.total_tokens.to_string()
                    }
                })
                .unwrap_or_else(|| "--".into());
            let cost = stats
                .as_ref()
                .map(|s| {
                    if s.priced_request_count > 0 {
                        format!("¥{:.2}", s.estimated_cost)
                    } else {
                        "N/A".into()
                    }
                })
                .unwrap_or_else(|| "--".into());
            let balance_str = balance
                .as_ref()
                .and_then(|b| b.balance_infos.first())
                .map(|info| format!("{} {}", info.currency, info.total_balance))
                .unwrap_or_else(|| "N/A".into());
            match metric.as_str() {
                "cost" => format!("Cost: {cost}"),
                "balance" => format!("Balance: {balance_str}"),
                "quota" => {
                    let budget = crate::database::get_budget_status(
                        &conn,
                        settings.monthly_budget,
                        settings.weekly_budget,
                        &settings.currency,
                    )
                    .ok();
                    match budget {
                        Some(b) if b.month_budget > 0.0 => format!(
                            "Budget: {:.0}%",
                            b.month_percent.unwrap_or(0.0)
                        ),
                        Some(_) => "Budget: off".into(),
                        None => "Budget: --".into(),
                    }
                }
                "all" => format!("Today: {tokens} · Cost {cost} · Balance {balance_str}"),
                _ => format!("Today: {tokens} · Cost {cost}"),
            }
        };
        // Hover tooltip carries the same live summary (visible even from the
        // "hidden icons" overflow).
        let tooltip = format!("TokenPulse — {text}");
        if let Some(item) = TODAY_ITEM.lock().unwrap().as_ref() {
            let _ = item.set_text(text);
        }
        if let Some(tray) = app.tray_by_id("main-tray") {
            let _ = tray.set_tooltip(Some(tooltip));
        }
    });
}
