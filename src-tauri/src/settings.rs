//! Persisted application settings (stored in the app_settings SQLite table).

use rusqlite::{params, Connection};

use crate::models::AppSettings;

pub fn load(conn: &Connection) -> Result<AppSettings, rusqlite::Error> {
    let mut settings = AppSettings::default();
    let mut stmt = conn.prepare("SELECT key, value FROM app_settings")?;
    let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
    for row in rows {
        let (key, value) = row?;
        settings.apply(&key, &value);
    }
    Ok(settings)
}

pub fn save(conn: &Connection, settings: &AppSettings) -> Result<(), rusqlite::Error> {
    let tx = conn.unchecked_transaction()?;
    upsert(&tx, "auto_refresh", &settings.auto_refresh.to_string())?;
    upsert(
        &tx,
        "refresh_interval_minutes",
        &settings.refresh_interval_minutes.to_string(),
    )?;
    upsert(&tx, "always_on_top", &settings.always_on_top.to_string())?;
    upsert(&tx, "opacity", &settings.opacity.to_string())?;
    upsert(&tx, "theme", &settings.theme)?;
    upsert(&tx, "start_with_windows", &settings.start_with_windows.to_string())?;
    upsert(&tx, "minimize_to_tray", &settings.minimize_to_tray.to_string())?;
    upsert(&tx, "show_notifications", &settings.show_notifications.to_string())?;
    upsert(
        &tx,
        "low_balance_warning_enabled",
        &settings.low_balance_warning_enabled.to_string(),
    )?;
    upsert(&tx, "low_balance_threshold", &settings.low_balance_threshold.to_string())?;
    upsert(
        &tx,
        "critical_balance_warning_enabled",
        &settings.critical_balance_warning_enabled.to_string(),
    )?;
    upsert(
        &tx,
        "critical_balance_threshold",
        &settings.critical_balance_threshold.to_string(),
    )?;
    upsert(
        &tx,
        "usage_warning_enabled",
        &settings.usage_warning_enabled.to_string(),
    )?;
    upsert(&tx, "usage_warning_tokens", &settings.usage_warning_tokens.to_string())?;
    upsert(&tx, "proxy_enabled", &settings.proxy_enabled.to_string())?;
    upsert(&tx, "proxy_port", &settings.proxy_port.to_string())?;
    upsert(&tx, "currency", &settings.currency)?;
    upsert(&tx, "window_shape", &settings.window_shape)?;
    upsert(&tx, "monthly_budget", &settings.monthly_budget.to_string())?;
    upsert(&tx, "weekly_budget", &settings.weekly_budget.to_string())?;
    upsert(&tx, "window_size", &settings.window_size)?;
    upsert(&tx, "custom_theme_json", &settings.custom_theme_json)?;
    upsert(&tx, "bg_image", &settings.bg_image)?;
    upsert(&tx, "bg_opacity", &settings.bg_opacity.to_string())?;
    upsert(&tx, "bg_blur", &settings.bg_blur.to_string())?;
    upsert(&tx, "bg_brightness", &settings.bg_brightness.to_string())?;
    upsert(&tx, "bg_fit", &settings.bg_fit)?;
    upsert(&tx, "currency_rates", &settings.currency_rates)?;
    upsert(&tx, "overview_modules", &settings.overview_modules)?;
    upsert(&tx, "auto_export_enabled", &settings.auto_export_enabled.to_string())?;
    upsert(
        &tx,
        "auto_export_interval_seconds",
        &settings.auto_export_interval_seconds.to_string(),
    )?;
    upsert(&tx, "auto_export_path", &settings.auto_export_path)?;
    upsert(&tx, "auto_export_format", &settings.auto_export_format)?;
    upsert(&tx, "auto_update_rates", &settings.auto_update_rates.to_string())?;
    upsert(&tx, "currency_rates_auto", &settings.currency_rates_auto)?;
    upsert(
        &tx,
        "currency_rates_auto_updated_at",
        &settings.currency_rates_auto_updated_at,
    )?;
    upsert(&tx, "onboarded", &settings.onboarded.to_string())?;
    upsert(&tx, "update_repo", &settings.update_repo)?;
    upsert(&tx, "http_api_enabled", &settings.http_api_enabled.to_string())?;
    upsert(&tx, "http_api_port", &settings.http_api_port.to_string())?;
    upsert(&tx, "http_api_secret", &settings.http_api_secret)?;
    upsert(&tx, "auto_backup_enabled", &settings.auto_backup_enabled.to_string())?;
    upsert(&tx, "hub_url", &settings.hub_url)?;
    upsert(&tx, "hub_secret", &settings.hub_secret)?;
    upsert(&tx, "hub_sync_minutes", &settings.hub_sync_minutes.to_string())?;
    upsert(&tx, "adaptive_refresh", &settings.adaptive_refresh.to_string())?;
    upsert(&tx, "tray_metric", &settings.tray_metric)?;
    upsert(&tx, "language", &settings.language)?;
    tx.commit()
}

fn upsert(tx: &rusqlite::Transaction, key: &str, value: &str) -> Result<(), rusqlite::Error> {
    tx.execute(
        "INSERT OR REPLACE INTO app_settings(key, value) VALUES (?1, ?2)",
        params![key, value],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn save_and_load_cover_all_fields() {
        let conn = Connection::open_in_memory().unwrap();
        crate::database::migrate(&conn).unwrap();

        let mut s = AppSettings::default();
        s.custom_theme_json = r##"{"accent":"#123456"}"##.into();
        s.bg_image = "background.png".into();
        s.bg_opacity = 0.6;
        s.bg_blur = 8.0;
        s.bg_brightness = 1.2;
        s.bg_fit = "contain".into();
        s.currency_rates = r##"{"CNY":{"USD":0.14}}"##.into();
        s.overview_modules = r##"["balance","usage","chart"]"##.into();
        s.auto_export_enabled = true;
        s.auto_export_interval_seconds = 10;
        s.auto_export_path = r"C:\tmp\usage.csv".into();
        s.auto_export_format = "csv".into();
        s.auto_update_rates = false;
        s.currency_rates_auto = r##"{"CNY":{"USD":0.15}}"##.into();
        s.currency_rates_auto_updated_at = "2026-08-15T00:00:00".into();
        s.onboarded = true;
        s.update_repo = "wzh/TokenPulse".into();
        s.http_api_enabled = true;
        s.http_api_port = 17321;
        s.http_api_secret = "abc".into();
        s.auto_backup_enabled = false;
        s.hub_url = "http://127.0.0.1:17321".into();
        s.hub_secret = "abc".into();
        s.hub_sync_minutes = 10;
        s.adaptive_refresh = true;
        s.tray_metric = "cost".into();
        save(&conn, &s).unwrap();

        let loaded = load(&conn).unwrap();
        assert_eq!(loaded.custom_theme_json, s.custom_theme_json);
        assert_eq!(loaded.bg_image, "background.png");
        assert_eq!(loaded.bg_opacity, 0.6);
        assert_eq!(loaded.bg_blur, 8.0);
        assert_eq!(loaded.bg_brightness, 1.2);
        assert_eq!(loaded.bg_fit, "contain");
        assert_eq!(loaded.currency_rates, s.currency_rates);
        assert_eq!(loaded.overview_modules, s.overview_modules);
        assert!(loaded.auto_export_enabled);
        assert_eq!(loaded.auto_export_interval_seconds, 10);
        assert_eq!(loaded.auto_export_path, r"C:\tmp\usage.csv");
        assert_eq!(loaded.auto_export_format, "csv");
        assert!(!loaded.auto_update_rates);
        assert_eq!(loaded.currency_rates_auto, s.currency_rates_auto);
        assert_eq!(loaded.currency_rates_auto_updated_at, s.currency_rates_auto_updated_at);
        assert!(loaded.onboarded);
        assert_eq!(loaded.update_repo, "wzh/TokenPulse");
        assert!(loaded.http_api_enabled);
        assert_eq!(loaded.http_api_port, 17321);
        assert_eq!(loaded.http_api_secret, "abc");
        assert!(!loaded.auto_backup_enabled);
        assert_eq!(loaded.hub_url, "http://127.0.0.1:17321");
        assert_eq!(loaded.hub_secret, "abc");
        assert_eq!(loaded.hub_sync_minutes, 10);
        assert!(loaded.adaptive_refresh);
        assert_eq!(loaded.tray_metric, "cost");
    }
}
