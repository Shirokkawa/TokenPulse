//! Tauri commands exposed to the React frontend.

use tauri::{AppHandle, Emitter, State};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::capture;
use crate::database;
use crate::deepseek;
use crate::logging;
use crate::models::{
    AccountView, AppSettings, BackfillResult, BalanceResult, BudgetStatus, ConnectionTestResult,
    CostHealthItem, DailyAnalytics, DiagnosticsReport, DimensionStat, ExportResult, KeyStatus,
    DeviceInfo, ModelStat, PricingEntry, ProviderStat, ProxyStatus, SeriesPoint, SessionSummary,
    SnapshotResult, UpdateCheck, UsageRecord, UsageRecordInput, UsageStats,
};
use crate::pricing;
use crate::proxy::{self, ProxyHandle};
use crate::secure_storage;
use crate::settings;
use crate::warnings;
use crate::AppState;
use std::collections::HashMap;

// ---------- API key ----------

fn active_key(state: &AppState) -> Result<(String, String), String> {
    let conn = state.db.conn.lock().unwrap();
    let account_id = crate::accounts::active_account_id(&conn);
    let key = secure_storage::get_api_key_for(&account_id)
        .map_err(|e| format!("No API Key configured for account '{account_id}' ({e})"))?;
    Ok((account_id, key))
}

#[tauri::command]
pub fn get_api_key_status(state: State<'_, AppState>) -> Result<KeyStatus, String> {
    let conn = state.db.conn.lock().unwrap();
    let id = crate::accounts::active_account_id(&conn);
    Ok(KeyStatus {
        has_key: secure_storage::has_api_key_for(&id),
    })
}

#[tauri::command]
pub fn save_api_key(
    state: State<'_, AppState>,
    key: String,
) -> Result<(), String> {
    let key = key.trim();
    if key.is_empty() {
        return Err("API key is empty".into());
    }
    let conn = state.db.conn.lock().unwrap();
    let id = crate::accounts::active_account_id(&conn);
    secure_storage::save_api_key_for(&id, key).map_err(|e| e.to_string())?;
    logging::set_key_redact(Some(key.to_string()));
    logging::info(&format!("api key saved for account '{id}'"));
    Ok(())
}

#[tauri::command]
pub fn clear_api_key(state: State<'_, AppState>) -> Result<(), String> {
    let conn = state.db.conn.lock().unwrap();
    let id = crate::accounts::active_account_id(&conn);
    secure_storage::delete_api_key_for(&id).map_err(|e| e.to_string())?;
    logging::set_key_redact(None);
    logging::info(&format!("api key cleared for account '{id}'"));
    Ok(())
}

#[tauri::command]
pub async fn test_connection(
    state: State<'_, AppState>,
    key: Option<String>,
) -> Result<ConnectionTestResult, String> {
    // Prefer the key typed in the UI; otherwise use the active account's key.
    let key = match key {
        Some(k) if !k.trim().is_empty() => k.trim().to_string(),
        _ => match active_key(&state) {
            Ok((_, k)) => k,
            Err(e) => {
                return Ok(ConnectionTestResult {
                    ok: false,
                    message: e,
                    status_code: None,
                });
            }
        },
    };
    let client = deepseek::api_client()?;
    match deepseek::fetch_balance(&client, &key).await {
        Ok(_) => Ok(ConnectionTestResult {
            ok: true,
            message: "Connection successful".into(),
            status_code: Some(200),
        }),
        Err(e) => {
            let (status_code, message) = deepseek::describe_error(&e);
            Ok(ConnectionTestResult {
                ok: false,
                message,
                status_code,
            })
        }
    }
}

// ---------- Balance ----------

#[tauri::command]
pub async fn refresh_balance(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<BalanceResult, String> {
    let settings = {
        let conn = state.db.conn.lock().unwrap();
        settings::load(&conn).map_err(|e| e.to_string())?
    };

    let result = match active_key(&state) {
        Err(e) => BalanceResult {
            status: "no-key".into(),
            data: None,
            last_success_at: None,
            error: Some(e),
            account_id: None,
        },
        Ok((account_id, key)) => {
            let client = deepseek::api_client()?;
            match deepseek::fetch_balance(&client, &key).await {
                Ok(data) => {
                    {
                        let conn = state.db.conn.lock().unwrap();
                        database::save_balance_snapshot(&conn, &account_id, &data)?;
                    }
                    warnings::check_offline_warning(&state, &app, &settings, false);
                    warnings::check_balance_warnings(&state, &app, &data, &settings);
                        BalanceResult {
                            status: "connected".into(),
                            data: Some(data),
                            last_success_at: Some(database::now_iso()),
                            error: None,
                            account_id: Some(account_id.clone()),
                        }
                }
                Err(e) => {
                    let (status, message) = match &e {
                        deepseek::ApiError::Http { status: 401, .. } => {
                            ("error", "Invalid API Key (401)")
                        }
                        _ => ("offline", "Unable to refresh"),
                    };
                    if status == "offline" {
                        warnings::check_offline_warning(&state, &app, &settings, true);
                    }
                    let (data, last_success_at) = {
                        let conn = state.db.conn.lock().unwrap();
                        database::load_balance_snapshot(&conn, &account_id)
                    };
                    let detail = deepseek::describe_error(&e).1;
                    logging::warn(&format!("balance refresh failed: {detail}"));
                    BalanceResult {
                        status: status.into(),
                        data,
                        last_success_at,
                        error: Some(message.into()),
                        account_id: Some(account_id),
                    }
                }
            }
        }
    };

    let _ = app.emit("balance-updated", result.clone());
    Ok(result)
}

#[tauri::command]
pub fn get_balance(state: State<'_, AppState>) -> Result<BalanceResult, String> {
    let conn = state.db.conn.lock().unwrap();
    let account_id = crate::accounts::active_account_id(&conn);
    let (data, last_success_at) = database::load_balance_snapshot(&conn, &account_id);
    let status = if data.is_some() {
        "connected"
    } else if secure_storage::has_api_key_for(&account_id) {
        "unknown"
    } else {
        "no-key"
    };
    Ok(BalanceResult {
        status: status.into(),
        data,
        last_success_at,
        error: None,
        account_id: Some(account_id),
    })
}

// ---------- Settings / pricing ----------

#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> Result<AppSettings, String> {
    let conn = state.db.conn.lock().unwrap();
    settings::load(&conn).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn refresh_currency_rates(state: State<'_, AppState>) -> Result<String, String> {
    let conn = state.db.conn.lock().unwrap();
    let count = crate::rates::refresh(&conn)?;
    logging::info(&format!("currency rates refreshed ({count} currencies)"));
    Ok(format!("已更新 {count} 个币种的参考汇率"))
}

#[tauri::command]
pub async fn save_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    settings: AppSettings,
    mutation_id: u64,
) -> Result<(), String> {
    // Serialize settings saves so the LAST user action wins end-to-end:
    // a stale (lower-id) save must never overwrite a newer one in the DB or
    // the native window layer.
    let _guard = state.settings_save_lock.lock().await;
    if bump_mutation(&state.settings_max_mutation, mutation_id) == MutationState::Stale {
        return Ok(());
    }

    let previous = {
        let conn = state.db.conn.lock().unwrap();
        settings::load(&conn).map_err(|e| e.to_string())?
    };

    {
        let conn = state.db.conn.lock().unwrap();
        settings::save(&conn, &settings).map_err(|e| e.to_string())?;
    }

    if settings.start_with_windows != previous.start_with_windows {
        use tauri_plugin_autostart::ManagerExt;
        let mgr = app.autolaunch();
        let res = if settings.start_with_windows {
            mgr.enable()
        } else {
            mgr.disable()
        };
        match res {
            Ok(()) => logging::info("autostart updated"),
            Err(e) => logging::warn(&format!("autostart update failed: {e}")),
        }
    }

    // Window: only touch the native window when window-relevant fields
    // changed. A full re-apply (set_size / region / reassert) on every save is
    // what made slider drags laggy, and an opacity-only change only needs the
    // cheap native alpha set.
    let window_fields_changed = previous.opacity != settings.opacity
        || previous.always_on_top != settings.always_on_top
        || previous.window_size != settings.window_size
        || previous.window_shape != settings.window_shape;
    if window_fields_changed {
        let opacity_only = previous.always_on_top == settings.always_on_top
            && previous.window_size == settings.window_size
            && previous.window_shape == settings.window_shape;
        if opacity_only {
            if let Some(win) = crate::window::main_window(&app) {
                crate::window::set_window_opacity(&win, settings.opacity);
            }
        } else {
            crate::window::apply_window_settings(&app, &settings);
        }
    }

    // Proxy: only (re)start/stop when proxy settings actually changed, so an
    // unrelated settings save (theme / currency / opacity) never triggers a
    // bind conflict or stalls the UI.
    if previous.proxy_enabled != settings.proxy_enabled
        || previous.proxy_port != settings.proxy_port
    {
        // Proxy restart failures must NOT fail the whole settings save.
        if let Err(e) = ensure_proxy(&app, &state).await {
            logging::warn(&format!("proxy restart after settings save failed: {e}"));
        }
    }
    Ok(())
}

/// Instantly set the native window opacity (no persistence, no window
/// re-apply). Used by the opacity slider for a snappy live preview; the full
/// settings save happens debounced in the frontend.
#[tauri::command]
pub fn set_window_opacity(app: AppHandle, opacity: f64) -> Result<(), String> {
    if let Some(win) = crate::window::main_window(&app) {
        crate::window::set_window_opacity(&win, opacity.clamp(0.0, 1.0));
    }
    Ok(())
}

#[derive(PartialEq, Eq)]
enum MutationState {
    Latest,
    Stale,
}

/// Record `mutation_id` as the latest seen; returns `Stale` when a newer
/// mutation already exists (i.e. this save is an old user action that must not
/// take effect).
fn bump_mutation(max: &AtomicU64, mutation_id: u64) -> MutationState {
    let mut cur = max.load(Ordering::SeqCst);
    while mutation_id > cur {
        match max.compare_exchange(
            cur,
            mutation_id,
            Ordering::SeqCst,
            Ordering::SeqCst,
        ) {
            Ok(_) => break,
            Err(actual) => cur = actual,
        }
    }
    if mutation_id < max.load(Ordering::SeqCst) {
        MutationState::Stale
    } else {
        MutationState::Latest
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicU64;

    struct Fake {
        max: AtomicU64,
    }

    fn fake() -> Fake {
        Fake {
            max: AtomicU64::new(0),
        }
    }

    #[test]
    fn last_mutation_wins_sequentially() {
        let f = fake();
        assert!(matches!(bump_mutation(&f.max, 1), MutationState::Latest)); // Rounded
        assert!(matches!(bump_mutation(&f.max, 2), MutationState::Latest)); // Sharp (latest)
        // An old in-flight save (id 1) arriving late must be stale.
        assert!(matches!(bump_mutation(&f.max, 1), MutationState::Stale));
        assert!(matches!(bump_mutation(&f.max, 2), MutationState::Latest));
    }

    #[test]
    fn out_of_order_arrival_keeps_highest() {
        let f = fake();
        // Sharp (id 2) arrives before Rounded (id 1).
        assert!(matches!(bump_mutation(&f.max, 2), MutationState::Latest));
        assert!(matches!(bump_mutation(&f.max, 1), MutationState::Stale));
    }

    #[test]
    fn repeated_same_id_is_latest() {
        let f = fake();
        assert!(matches!(bump_mutation(&f.max, 3), MutationState::Latest));
        assert!(matches!(bump_mutation(&f.max, 3), MutationState::Latest));
    }
}

#[tauri::command]
pub fn get_pricing(state: State<'_, AppState>) -> Result<Vec<PricingEntry>, String> {
    let conn = state.db.conn.lock().unwrap();
    pricing::load(&conn)
}

#[tauri::command]
pub fn refresh_models(state: State<'_, AppState>) -> Result<Vec<String>, String> {
    let (_account_id, key) = active_key(&state)?;
    let client = reqwest::Client::new();
    let models =
        tauri::async_runtime::block_on(crate::deepseek::fetch_models(&client, &key))
            .map_err(|e| e.to_string())?;
    let conn = state.db.conn.lock().unwrap();
    let currency = crate::settings::load(&conn)
        .map(|s| s.currency)
        .unwrap_or_else(|_| "CNY".into());
    let mut added = 0;
    for m in &models {
        let n = conn
            .execute(
                "INSERT OR IGNORE INTO pricing
                    (provider_id, model, input_cache_hit, input_cache_miss, output, currency, basis, enabled)
                 VALUES ('deepseek', ?1, 0, 0, 0, ?2, 'custom', 0)",
                rusqlite::params![m, currency],
            )
            .map_err(|e| e.to_string())?;
        added += n;
    }
    logging::info(&format!(
        "model discovery: {} models from provider, {added} new rows added (disabled)",
        models.len()
    ));
    Ok(models)
}

#[tauri::command]
pub fn check_update(state: State<'_, AppState>) -> Result<UpdateCheck, String> {
    let conn = state.db.conn.lock().unwrap();
    let repo = crate::settings::load(&conn)
        .map(|s| s.update_repo.trim().to_string())
        .unwrap_or_default();
    let current = crate::single_instance::APP_VERSION.to_string();
    if repo.is_empty() {
        return Ok(UpdateCheck {
            ok: true,
            message: "未配置更新源（在设置中填写 GitHub 仓库 owner/name 后启用检查）".into(),
            has_update: false,
            latest_version: None,
            download_url: None,
            current_version: current,
        });
    }
    let url = format!("https://api.github.com/repos/{repo}/releases/latest");
    let result = tauri::async_runtime::block_on(async {
        let resp = reqwest::Client::new()
            .get(&url)
            .header("User-Agent", "TokenPulse")
            .header("Accept", "application/vnd.github+json")
            .send()
            .await
            .map_err(|e| e.to_string())?;
        let json: serde_json::Value = resp.json().await.map_err(|e| e.to_string())?;
        let tag = json
            .get("tag_name")
            .and_then(|t| t.as_str())
            .unwrap_or("")
            .trim_start_matches('v')
            .to_string();
        let html = json
            .get("html_url")
            .and_then(|t| t.as_str())
            .unwrap_or("")
            .to_string();
        Ok::<(String, String), String>((tag, html))
    });
    match result {
        Ok((latest, html)) => {
            let has = crate::single_instance::version_greater(&latest, &current);
            Ok(UpdateCheck {
                ok: true,
                message: if has {
                    format!("发现新版本 {latest}")
                } else {
                    "已是最新版本".into()
                },
                has_update: has,
                latest_version: Some(latest),
                download_url: if has { Some(html) } else { None },
                current_version: current,
            })
        }
        Err(e) => Ok(UpdateCheck {
            ok: false,
            message: format!("检查更新失败：{e}"),
            has_update: false,
            latest_version: None,
            download_url: None,
            current_version: current,
        }),
    }
}

#[tauri::command]
pub fn get_device_info(state: State<'_, AppState>) -> Result<DeviceInfo, String> {
    let conn = state.db.conn.lock().unwrap();
    Ok(DeviceInfo {
        id: database::get_or_create_device_id(&conn),
        name: database::get_or_create_device_name(&conn),
        platform: "windows".into(),
        version: crate::single_instance::APP_VERSION.into(),
        last_seen: chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string(),
    })
}

#[tauri::command]
pub fn set_device_name(state: State<'_, AppState>, name: String) -> Result<(), String> {
    let conn = state.db.conn.lock().unwrap();
    database::set_device_name(&conn, &name)
}

/// Push this device's metadata-only snapshot to a remote Hub (its /api/snapshot).
#[tauri::command]
pub fn hub_push(
    state: State<'_, AppState>,
    url: String,
    secret: Option<String>,
) -> Result<SnapshotResult, String> {
    let conn = state.db.conn.lock().unwrap();
    let res = crate::hub::push(&conn, &url, secret.as_deref())?;
    logging::info(&format!("hub push to {url} ok"));
    Ok(res)
}

/// Pull a metadata-only snapshot from a remote Hub and import it (dedup).
#[tauri::command]
pub fn hub_pull(
    state: State<'_, AppState>,
    url: String,
    secret: Option<String>,
) -> Result<SnapshotResult, String> {
    let conn = state.db.conn.lock().unwrap();
    let res = crate::hub::pull(&conn, &url, secret.as_deref())?;
    logging::info(&format!(
        "hub pull from {url}: {} new, {} skipped",
        res.records, res.skipped_records
    ));
    Ok(res)
}

#[tauri::command]
pub fn save_pricing(
    state: State<'_, AppState>,
    entries: Vec<PricingEntry>,
) -> Result<(), String> {
    let conn = state.db.conn.lock().unwrap();
    pricing::save(&conn, &entries)?;
    logging::info(&format!("pricing table updated ({} entries)", entries.len()));
    Ok(())
}

#[tauri::command]
pub fn get_model_aliases(state: State<'_, AppState>) -> Result<HashMap<String, String>, String> {
    let conn = state.db.conn.lock().unwrap();
    Ok(crate::capture::resolver::load_aliases(&conn))
}

#[tauri::command]
pub fn get_recorded_models(state: State<'_, AppState>) -> Result<Vec<String>, String> {
    let conn = state.db.conn.lock().unwrap();
    database::get_recorded_models(&conn)
}

/// Save user-confirmed model aliases ({raw lower -> canonical}) and
/// recompute canonical model + cost for every affected usage record.
#[tauri::command]
pub fn save_model_aliases(
    state: State<'_, AppState>,
    aliases: HashMap<String, String>,
) -> Result<crate::models::ModelAliasResult, String> {
    let conn = state.db.conn.lock().unwrap();
    let updated = database::apply_model_aliases(&conn, &aliases)?;
    logging::info(&format!(
        "model aliases saved ({} rules), recomputed {updated} records",
        aliases.len()
    ));
    Ok(crate::models::ModelAliasResult {
        updated_records: updated,
    })
}


// ---------- Usage / stats ----------

#[tauri::command]
pub fn get_usage_stats(
    state: State<'_, AppState>,
    period: String,
) -> Result<UsageStats, String> {
    let conn = state.db.conn.lock().unwrap();
    database::get_usage_stats(&conn, &period)
}

#[tauri::command]
pub fn get_usage_series(
    state: State<'_, AppState>,
    mode: String,
    count: i64,
) -> Result<Vec<SeriesPoint>, String> {
    let conn = state.db.conn.lock().unwrap();
    database::get_usage_series(&conn, &mode, count)
}

#[tauri::command]
pub fn get_model_stats(
    state: State<'_, AppState>,
    since: Option<String>,
) -> Result<Vec<ModelStat>, String> {
    let conn = state.db.conn.lock().unwrap();
    database::get_model_stats(&conn, since.as_deref())
}

#[tauri::command]
pub fn get_sessions(
    state: State<'_, AppState>,
    since: Option<String>,
) -> Result<Vec<SessionSummary>, String> {
    let conn = state.db.conn.lock().unwrap();
    database::get_sessions(&conn, since.as_deref())
}

#[tauri::command]
pub fn get_session_records(
    state: State<'_, AppState>,
    provider_id: String,
    account_id: String,
    session_id: String,
    limit: i64,
) -> Result<Vec<UsageRecord>, String> {
    let conn = state.db.conn.lock().unwrap();
    database::get_session_records(&conn, &provider_id, &account_id, &session_id, limit)
}

#[tauri::command]
pub fn insert_usage_record(
    app: AppHandle,
    state: State<'_, AppState>,
    record: UsageRecordInput,
) -> Result<i64, String> {
    let mut record = record;
    // Manual inserts through this command are explicitly tagged 'manual'
    // (the proxy path tags its own records 'local_proxy').
    if record.usage_source.is_empty() {
        record.usage_source = "manual".to_string();
    }
    let id = {
        let conn = state.db.conn.lock().unwrap();
        database::insert_usage_record(&conn, &record)?
    };
    logging::info(&format!("usage record inserted (id={id})"));
    let _ = app.emit("usage-recorded", ());

    let settings = {
        let conn = state.db.conn.lock().unwrap();
        settings::load(&conn).unwrap_or_default()
    };
    warnings::check_usage_warning(&state, &app, &settings);
    Ok(id)
}

#[tauri::command]
pub fn get_recent_records(
    state: State<'_, AppState>,
    limit: i64,
) -> Result<Vec<UsageRecord>, String> {
    let conn = state.db.conn.lock().unwrap();
    database::get_recent_records(&conn, limit)
}

#[tauri::command]
pub fn export_usage(
    state: State<'_, AppState>,
    path: String,
    format: String,
) -> Result<ExportResult, String> {
    let conn = state.db.conn.lock().unwrap();
    let records = database::export_usage(&conn, &path, &format)?;
    logging::info(&format!("exported {records} records to {path}"));
    Ok(ExportResult { path, records, skipped: false })
}

#[tauri::command]
pub fn export_usage_incremental(
    state: State<'_, AppState>,
    path: String,
    format: String,
) -> Result<ExportResult, String> {
    let conn = state.db.conn.lock().unwrap();
    let result = database::export_usage_incremental(&conn, &path, &format)?;
    logging::info(&format!(
        "incremental export to {path}: {} records{}",
        result.records,
        if result.skipped { " (no changes)" } else { "" }
    ));
    Ok(result)
}

#[tauri::command]
pub fn export_sessions(
    state: State<'_, AppState>,
    path: String,
    format: String,
) -> Result<ExportResult, String> {
    let conn = state.db.conn.lock().unwrap();
    let records = database::export_sessions(&conn, &path, &format)?;
    logging::info(&format!("exported {records} sessions to {path}"));
    Ok(ExportResult { path, records, skipped: false })
}

#[tauri::command]
pub fn export_models(
    state: State<'_, AppState>,
    path: String,
    format: String,
) -> Result<ExportResult, String> {
    let conn = state.db.conn.lock().unwrap();
    let records = database::export_models(&conn, &path, &format)?;
    logging::info(&format!("exported {records} models to {path}"));
    Ok(ExportResult { path, records, skipped: false })
}

#[tauri::command]
pub fn export_costs(
    state: State<'_, AppState>,
    path: String,
    format: String,
) -> Result<ExportResult, String> {
    let conn = state.db.conn.lock().unwrap();
    let records = database::export_costs(&conn, &path, &format)?;
    logging::info(&format!("exported {records} cost rows to {path}"));
    Ok(ExportResult { path, records, skipped: false })
}

#[tauri::command]
pub fn export_projects(
    state: State<'_, AppState>,
    path: String,
    format: String,
) -> Result<ExportResult, String> {
    let conn = state.db.conn.lock().unwrap();
    let records = database::export_projects(&conn, &path, &format)?;
    logging::info(&format!("exported {records} project rows to {path}"));
    Ok(ExportResult { path, records, skipped: false })
  }
  #[tauri::command]
pub fn export_subscriptions(
      state: State<'_, AppState>,
      path: String,
      format: String,
  ) -> Result<ExportResult, String> {
      let conn = state.db.conn.lock().unwrap();
      let records = database::export_subscriptions(&conn, &path, &format)?;
      logging::info(&format!("exported {records} subscriptions to {path}"));
    Ok(ExportResult { path, records, skipped: false })
}

#[tauri::command]
pub fn export_providers(
    state: State<'_, AppState>,
    path: String,
    format: String,
) -> Result<ExportResult, String> {
    let conn = state.db.conn.lock().unwrap();
    let records = database::export_providers(&conn, &path, &format)?;
    logging::info(&format!("exported {records} providers to {path}"));
    Ok(ExportResult { path, records, skipped: false })
}

#[tauri::command]
pub fn export_accounts(
    state: State<'_, AppState>,
    path: String,
    format: String,
) -> Result<ExportResult, String> {
    let conn = state.db.conn.lock().unwrap();
    let records = database::export_accounts(&conn, &path, &format)?;
    logging::info(&format!("exported {records} accounts to {path}"));
    Ok(ExportResult { path, records, skipped: false })
}

  #[tauri::command]
  pub fn export_snapshot(
    state: State<'_, AppState>,
    path: String,
) -> Result<SnapshotResult, String> {
    let conn = state.db.conn.lock().unwrap();
    let result = database::export_snapshot(&conn, &path)?;
    logging::info(&format!(
        "snapshot exported: {} records, {} pricing rows",
        result.records, result.pricing
    ));
    Ok(result)
}

#[tauri::command]
pub fn import_snapshot(
    state: State<'_, AppState>,
    path: String,
) -> Result<SnapshotResult, String> {
    let conn = state.db.conn.lock().unwrap();
    let result = database::import_snapshot(&conn, &path)?;
    logging::info(&format!(
        "snapshot imported: {} records ({} skipped), {} pricing rows",
        result.records, result.skipped_records, result.pricing
    ));
    Ok(result)
}

#[tauri::command]
pub fn backup_database(
    state: State<'_, AppState>,
    path: String,
) -> Result<String, String> {
    let conn = state.db.conn.lock().unwrap();
    database::backup_database(&conn, &path)?;
    logging::info(&format!("database backup written to {path}"));
    Ok(path)
}

#[tauri::command]
pub fn restore_database(path: String) -> Result<String, String> {
    database::validate_sqlite_file(&path)?;
    database::queue_restore(&path)?;
    logging::info(&format!("database restore queued from {path} (applies on restart)"));
    Ok("已排队，重启 TokenPulse 后生效；当前数据库已自动备份为 data.db.pre-restore-*".into())
}

#[tauri::command]
pub fn clear_usage_history(state: State<'_, AppState>) -> Result<(), String> {
    let conn = state.db.conn.lock().unwrap();
    database::clear_usage_history(&conn)?;
    logging::info("usage history cleared");
    Ok(())
}

// ---------- Proxy ----------

#[tauri::command]
pub fn get_proxy_status(state: State<'_, AppState>) -> Result<ProxyStatus, String> {
    let settings = {
        let conn = state.db.conn.lock().unwrap();
        settings::load(&conn).unwrap_or_default()
    };
    let running = state.proxy.lock().unwrap().is_some();
    Ok(ProxyStatus {
        running,
        port: settings.proxy_port,
    })
}

#[tauri::command]
pub async fn set_proxy_enabled(
    app: AppHandle,
    state: State<'_, AppState>,
    enabled: bool,
) -> Result<ProxyStatus, String> {
    {
        let conn = state.db.conn.lock().unwrap();
        let mut s = settings::load(&conn).map_err(|e| e.to_string())?;
        s.proxy_enabled = enabled;
        settings::save(&conn, &s).map_err(|e| e.to_string())?;
    }
    ensure_proxy(&app, &state).await
}

/// (Re)start or stop the local usage proxy to match the saved settings.
async fn ensure_proxy(
    app: &AppHandle,
    state: &AppState,
) -> Result<ProxyStatus, String> {
    let settings = {
        let conn = state.db.conn.lock().unwrap();
        settings::load(&conn).map_err(|e| e.to_string())?
    };

    let mut status = ProxyStatus {
        running: false,
        port: settings.proxy_port,
    };

    let was_running = state.proxy.lock().unwrap().is_some();
    let needs_stop = was_running && !settings.proxy_enabled;
    let needs_start = settings.proxy_enabled
        && (!was_running || {
            let current = state.proxy.lock().unwrap().as_ref().map(|h| h.port);
            current != Some(settings.proxy_port)
        });

    if needs_stop || (needs_start && was_running) {
        let mut guard = state.proxy.lock().unwrap();
        if let Some(handle) = guard.take() {
            handle.join.abort();
        }
    }
    if !settings.proxy_enabled {
        logging::info("usage proxy stopped");
        return Ok(status);
    }

    // (Re)start with retries — the old listener may take a moment to release
    // the port after abort().
    let mut last_err = String::from("usage proxy failed to start");
    for _attempt in 0..4 {
        match proxy::start_proxy(app.clone(), state.db.conn.clone(), settings.proxy_port).await {
            Ok(join) => {
                *state.proxy.lock().unwrap() = Some(ProxyHandle { join, port: settings.proxy_port });
                status.running = true;
                logging::info("usage proxy started");
                return Ok(status);
            }
            Err(e) => {
                last_err = format!("cannot start usage proxy: {e}");
                tokio::time::sleep(std::time::Duration::from_millis(250)).await;
            }
        }
    }
    Err(last_err)
}

// ---------- Capture Manager (Phase 4.5) ----------

#[tauri::command]
pub fn detect_tools(state: State<'_, AppState>) -> Result<Vec<capture::models::ToolDetection>, String> {
    let conn = state.db.conn.lock().unwrap();
    capture::manager::detect_tools(&conn)
}

#[tauri::command]
pub fn get_capture_status(state: State<'_, AppState>) -> Result<capture::models::CaptureStatusReport, String> {
    let conn = state.db.conn.lock().unwrap();
    let proxy_running = state.proxy.lock().unwrap().is_some();
    capture::manager::capture_status(&conn, proxy_running)
}

#[tauri::command]
pub fn scan_transcripts(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Vec<capture::models::ScanResult>, String> {
    let results = {
        let conn = state.db.conn.lock().unwrap();
        let proxy_running = state.proxy.lock().unwrap().is_some();
        capture::manager::scan_transcripts(&conn, proxy_running)?
    };
    let new_total: i64 = results.iter().map(|r| r.new_records).sum();
    if new_total > 0 {
        logging::info(&format!("manual transcript scan imported {new_total} records"));
        let _ = app.emit("usage-recorded", ());
    }
    Ok(results)
}

#[tauri::command]
pub fn configure_tool(
    state: State<'_, AppState>,
    tool_id: String,
) -> Result<capture::models::ConfigureResult, String> {
    let settings = {
        let conn = state.db.conn.lock().unwrap();
        settings::load(&conn).map_err(|e| e.to_string())?
    };
    let proxy_running = state.proxy.lock().unwrap().is_some();
    let conn = state.db.conn.lock().unwrap();
    capture::manager::configure_tool(&conn, &tool_id, settings.proxy_port, proxy_running)
}

#[tauri::command]
pub fn restore_tool_config(
    state: State<'_, AppState>,
    tool_id: String,
) -> Result<capture::models::RestoreResult, String> {
    let conn = state.db.conn.lock().unwrap();
    capture::manager::restore_tool_config(&conn, &tool_id)
}

#[tauri::command]
pub fn backfill_resolution(state: State<'_, AppState>) -> Result<BackfillResult, String> {
    let conn = state.db.conn.lock().unwrap();
    capture::manager::backfill(&conn)
}

#[tauri::command]
pub fn get_cost_health(state: State<'_, AppState>) -> Result<Vec<CostHealthItem>, String> {
    let conn = state.db.conn.lock().unwrap();
    database::get_cost_health(&conn)
}

#[tauri::command]
pub fn get_daily_analytics(state: State<'_, AppState>, days: i64) -> Result<Vec<DailyAnalytics>, String> {
    let conn = state.db.conn.lock().unwrap();
    database::get_daily_analytics(&conn, days)
}

#[tauri::command]
pub fn get_dimension_ranking(
    state: State<'_, AppState>,
    dimension: String,
    limit: i64,
) -> Result<Vec<DimensionStat>, String> {
    let conn = state.db.conn.lock().unwrap();
    database::get_dimension_ranking(&conn, &dimension, limit)
}

#[tauri::command]
pub fn get_diagnostics(state: State<'_, AppState>) -> Result<DiagnosticsReport, String> {
    let conn = state.db.conn.lock().unwrap();
    database::get_diagnostics(&conn)
}

#[tauri::command]
pub fn get_budget_status(state: State<'_, AppState>) -> Result<BudgetStatus, String> {
    let conn = state.db.conn.lock().unwrap();
    let settings = settings::load(&conn).map_err(|e| e.to_string())?;
    database::get_budget_status(
        &conn,
        settings.monthly_budget,
        settings.weekly_budget,
        &settings.currency,
    )
}

// ---------- Accounts (6E) ----------

#[tauri::command]
pub fn get_accounts(state: State<'_, AppState>) -> Result<Vec<AccountView>, String> {
    let conn = state.db.conn.lock().unwrap();
    let active = crate::accounts::active_account_id(&conn);
    Ok(crate::accounts::load_accounts(&conn)
        .into_iter()
        .map(|a| AccountView {
            id: a.id.clone(),
            name: a.name,
            has_key: secure_storage::has_api_key_for(&a.id),
            is_active: a.id == active,
        })
        .collect())
}

#[tauri::command]
pub fn add_account(
    state: State<'_, AppState>,
    name: String,
    api_key: String,
) -> Result<AccountView, String> {
    let key = api_key.trim();
    if key.is_empty() {
        return Err("API Key 不能为空".into());
    }
    let conn = state.db.conn.lock().unwrap();
    let acc = crate::accounts::add_account(&conn, &name)?;
    secure_storage::save_api_key_for(&acc.id, key).map_err(|e| e.to_string())?;
    logging::set_key_redact(Some(key.to_string()));
    logging::info(&format!("account '{}' added with key", acc.name));
    Ok(AccountView {
        id: acc.id,
        name: acc.name,
        has_key: true,
        is_active: false,
    })
}

#[tauri::command]
pub fn remove_account(state: State<'_, AppState>, account_id: String) -> Result<(), String> {
    let conn = state.db.conn.lock().unwrap();
    crate::accounts::remove_account(&conn, &account_id)?;
    let _ = secure_storage::delete_api_key_for(&account_id);
    logging::info(&format!("account '{account_id}' removed"));
    Ok(())
}

#[tauri::command]
pub fn set_active_account(state: State<'_, AppState>, account_id: String) -> Result<(), String> {
    let conn = state.db.conn.lock().unwrap();
    crate::accounts::set_active_account(&conn, &account_id)?;
    logging::info(&format!("active account set to '{account_id}'"));
    Ok(())
}

#[tauri::command]
pub fn get_providers(state: State<'_, AppState>) -> Result<Vec<crate::providers::ProviderDef>, String> {
    let conn = state.db.conn.lock().unwrap();
    Ok(crate::providers::load_providers(&conn))
}

#[tauri::command]
pub fn get_provider_stats(state: State<'_, AppState>) -> Result<Vec<ProviderStat>, String> {
    let conn = state.db.conn.lock().unwrap();
    database::get_provider_stats(&conn)
}

#[tauri::command]
pub fn add_provider(
    state: State<'_, AppState>,
    name: String,
    api_type: String,
    base_url: String,
    default_model: String,
) -> Result<crate::providers::ProviderDef, String> {
    let conn = state.db.conn.lock().unwrap();
    let def = crate::providers::add_provider(&conn, &name, &api_type, &base_url, &default_model)?;
    logging::info(&format!("provider '{}' added ({})", def.name, def.api_type));
    Ok(def)
}

#[tauri::command]
pub fn update_provider(
    state: State<'_, AppState>,
    id: String,
    name: Option<String>,
    base_url: Option<String>,
    default_model: Option<String>,
    enabled: Option<bool>,
) -> Result<crate::providers::ProviderDef, String> {
    let conn = state.db.conn.lock().unwrap();
    let def = crate::providers::update_provider(
        &conn,
        &id,
        name.as_deref(),
        base_url.as_deref(),
        default_model.as_deref(),
        enabled,
    )?;
    logging::info(&format!("provider '{id}' updated"));
    Ok(def)
}

#[tauri::command]
pub fn remove_provider(state: State<'_, AppState>, id: String) -> Result<(), String> {
    {
        let conn = state.db.conn.lock().unwrap();
        crate::providers::remove_provider(&conn, &id)?;
    }
    // Clean up the provider's credential too (never touched by the DB). The
    // provider's pricing rows are intentionally kept so historical cost
    // calculations stay intact.
    let _ = secure_storage::delete_provider_api_key(&id);
    logging::info(&format!("provider '{id}' removed"));
    Ok(())
}

/// Which custom providers already have an API key in the Credential Manager.
/// The key itself never leaves secure storage.
#[tauri::command]
pub fn get_provider_key_statuses(
    state: State<'_, AppState>,
) -> Result<Vec<crate::models::ProviderKeyStatus>, String> {
    let conn = state.db.conn.lock().unwrap();
    let providers = crate::providers::load_providers(&conn);
    Ok(providers
        .iter()
        .map(|p| crate::models::ProviderKeyStatus {
            provider_id: p.id.clone(),
            has_key: secure_storage::has_provider_api_key(&p.id),
        })
        .collect())
}

#[tauri::command]
pub fn save_provider_api_key(
    state: State<'_, AppState>,
    provider_id: String,
    key: String,
) -> Result<(), String> {
    let key = key.trim();
    if key.is_empty() {
        return Err("API key is empty".into());
    }
    {
        let conn = state.db.conn.lock().unwrap();
        let providers = crate::providers::load_providers(&conn);
        let target = providers
            .iter()
            .find(|p| p.id == provider_id)
            .ok_or_else(|| "Provider 不存在".to_string())?;
        if target.builtin {
            return Err("内置 Provider 的 API Key 请通过账号卡片配置".into());
        }
    }
    secure_storage::save_provider_api_key(&provider_id, key).map_err(|e| e.to_string())?;
    logging::info(&format!("provider api key saved for provider '{provider_id}'"));
    Ok(())
}

#[tauri::command]
pub fn clear_provider_api_key(
    state: State<'_, AppState>,
    provider_id: String,
) -> Result<(), String> {
    {
        let conn = state.db.conn.lock().unwrap();
        let providers = crate::providers::load_providers(&conn);
        let target = providers
            .iter()
            .find(|p| p.id == provider_id)
            .ok_or_else(|| "Provider 不存在".to_string())?;
        if target.builtin {
            return Err("内置 Provider 的 API Key 请通过账号卡片配置".into());
        }
    }
    secure_storage::delete_provider_api_key(&provider_id).map_err(|e| e.to_string())?;
    logging::info(&format!("provider api key cleared for provider '{provider_id}'"));
    Ok(())
}

/// Read a custom provider's stored key together with its base URL / default
/// model. Built-in DeepSeek is managed via the account cards instead.
fn custom_provider_ctx(
    state: &AppState,
    provider_id: &str,
) -> Result<(String, String, String), String> {
    let conn = state.db.conn.lock().unwrap();
    let providers = crate::providers::load_providers(&conn);
    let p = providers
        .iter()
        .find(|p| p.id == provider_id)
        .ok_or_else(|| "Provider 不存在".to_string())?;
    if p.api_type != "openai_compatible" {
        return Err("内置 DeepSeek 的连接与余额请使用账号卡片".into());
    }
    let key = secure_storage::get_provider_api_key(&provider_id)
        .map_err(|e| format!("未配置该 Provider 的 API Key（{e}）"))?;
    Ok((p.base_url.clone(), p.default_model.clone(), key))
}

/// Verify a custom OpenAI-compatible provider (GET /models, with a chat
/// fallback when the service does not implement /models).
#[tauri::command]
pub async fn test_custom_provider(
    state: State<'_, AppState>,
    provider_id: String,
) -> Result<ConnectionTestResult, String> {
    let (base_url, default_model, key) = custom_provider_ctx(&state, &provider_id)?;
    let client = crate::deepseek::api_client()?;
    match crate::openai_compat::test_connection(&client, &base_url, &key, &default_model).await {
        Ok((status, message)) => Ok(ConnectionTestResult {
            ok: true,
            message,
            status_code: Some(status),
        }),
        Err(e) => {
            let (status_code, message) = crate::deepseek::describe_error(&e);
            Ok(ConnectionTestResult {
                ok: false,
                message,
                status_code,
            })
        }
    }
}

/// Fetch a custom provider's model list and register it in the pricing table
/// (disabled rows so they never produce a fake ¥0 cost until priced).
#[tauri::command]
pub fn refresh_custom_provider_models(
    state: State<'_, AppState>,
    provider_id: String,
) -> Result<Vec<String>, String> {
    let (base_url, _default_model, key) = custom_provider_ctx(&state, &provider_id)?;
    let client = reqwest::Client::new();
    let models =
        tauri::async_runtime::block_on(crate::openai_compat::fetch_models(&client, &base_url, &key))
            .map_err(|e| crate::deepseek::describe_error(&e).1)?;
    let conn = state.db.conn.lock().unwrap();
    let currency = crate::settings::load(&conn)
        .map(|s| s.currency)
        .unwrap_or_else(|_| "CNY".into());
    let mut added = 0;
    for m in &models {
        let n = conn
            .execute(
                "INSERT OR IGNORE INTO pricing
                    (provider_id, model, input_cache_hit, input_cache_miss, output, currency, basis, enabled)
                 VALUES (?1, ?2, 0, 0, 0, ?3, 'custom', 0)",
                rusqlite::params![provider_id, m, currency],
            )
            .map_err(|e| e.to_string())?;
        added += n;
    }
    logging::info(&format!(
        "custom provider model discovery: {} models for '{provider_id}', {added} new rows (disabled)",
        models.len()
    ));
    Ok(models)
}

#[tauri::command]
pub fn get_subscriptions(
    state: State<'_, AppState>,
) -> Result<Vec<crate::subscriptions::SubscriptionSummary>, String> {
    let conn = state.db.conn.lock().unwrap();
    let subs = crate::subscriptions::load_subscriptions(&conn);
    crate::subscriptions::summarize(&conn, &subs)
}

#[tauri::command]
pub fn add_subscription(
    state: State<'_, AppState>,
    provider_id: String,
    account_id: String,
    plan: String,
    price: f64,
    currency: String,
    start_date: Option<String>,
    renewal_date: Option<String>,
    expiration_date: Option<String>,
    duration_days: Option<i64>,
) -> Result<crate::subscriptions::SubscriptionDef, String> {
    let conn = state.db.conn.lock().unwrap();
    let def = crate::subscriptions::add_subscription(
        &conn,
        &provider_id,
        &account_id,
        &plan,
        price,
        &currency,
        start_date.as_deref(),
        renewal_date.as_deref(),
        expiration_date.as_deref(),
        duration_days,
    )?;
    logging::info(&format!("subscription '{}' added", def.plan));
    Ok(def)
}

#[tauri::command]
pub fn update_subscription(
    state: State<'_, AppState>,
    id: String,
    plan: Option<String>,
    price: Option<f64>,
    currency: Option<String>,
    renewal_date: Option<Option<String>>,
    expiration_date: Option<Option<String>>,
    duration_days: Option<Option<i64>>,
) -> Result<crate::subscriptions::SubscriptionDef, String> {
    let conn = state.db.conn.lock().unwrap();
    let def = crate::subscriptions::update_subscription(
        &conn,
        &id,
        plan.as_deref(),
        price,
        currency.as_deref(),
        renewal_date.as_ref().map(|v| v.as_deref()),
        expiration_date.as_ref().map(|v| v.as_deref()),
        duration_days.map(|v| v),
    )?;
    logging::info(&format!("subscription '{id}' updated"));
    Ok(def)
}

#[tauri::command]
pub fn remove_subscription(state: State<'_, AppState>, id: String) -> Result<(), String> {
    let conn = state.db.conn.lock().unwrap();
    crate::subscriptions::remove_subscription(&conn, &id)?;
    logging::info(&format!("subscription '{id}' removed"));
    Ok(())
}

#[tauri::command]
pub fn get_wsl_status() -> crate::wsl::WslInfo {
    crate::wsl::detect()
}

// ---------- Custom background image (Phase 14) ----------

/// Copy a user-chosen image into the app data dir so the frontend can load it
/// through the Tauri asset protocol. Returns the stored file name; the caller
/// persists it as `settings.bg_image`. Only local images, size-capped.
#[tauri::command]
pub fn set_background_image(source_path: String) -> Result<String, String> {
    let ext = Path::new(&source_path)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_lowercase())
        .unwrap_or_default();
    let ext = match ext.as_str() {
        "jpg" | "jpeg" => "jpg",
        "png" => "png",
        "webp" => "webp",
        _ => return Err("仅支持 PNG / JPG / WebP 图片".into()),
    };
    let meta = std::fs::metadata(&source_path).map_err(|e| e.to_string())?;
    if meta.len() > 8 * 1024 * 1024 {
        return Err("图片过大（超过 8MB）".into());
    }
    let dir = crate::logging::app_data_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let file_name = format!("background.{ext}");
    let dest = dir.join(&file_name);
    std::fs::copy(&source_path, &dest).map_err(|e| e.to_string())?;
    logging::info(&format!("background image stored as {file_name}"));
    Ok(file_name)
}

/// Remove the custom background image file (if any).
#[tauri::command]
pub fn clear_background_image(state: State<'_, AppState>) -> Result<(), String> {
    let conn = state.db.conn.lock().unwrap();
    let bg = settings::load(&conn).map_err(|e| e.to_string())?.bg_image;
    drop(conn);
    if bg.is_empty() {
        return Ok(());
    }
    let path = crate::logging::app_data_dir().join(&bg);
    if path.exists() {
        std::fs::remove_file(&path).map_err(|e| e.to_string())?;
    }
    logging::info("background image removed");
    Ok(())
}

/// Full path to the current background image (empty string when none), so the
/// frontend can build an asset URL.
#[tauri::command]
pub fn get_background_path(state: State<'_, AppState>) -> Result<String, String> {
    let conn = state.db.conn.lock().unwrap();
    let bg = settings::load(&conn).map_err(|e| e.to_string())?.bg_image;
    if bg.is_empty() {
        return Ok(String::new());
    }
    let path = crate::logging::app_data_dir().join(&bg);
    if path.exists() {
        Ok(path.to_string_lossy().to_string())
    } else {
        Ok(String::new())
    }
}
/// Open an external URL in the user's default browser (used by the sponsor
/// footer links). No credentials or page content are ever sent.
#[tauri::command]
pub fn open_external_url(url: String) -> Result<(), String> {
    if url.is_empty() {
        return Err("empty url".into());
    }
    #[cfg(windows)]
    {
        use windows::core::PCWSTR;
        use windows::Win32::UI::Shell::ShellExecuteW;
        use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
        let mut wide: Vec<u16> = url.encode_utf16().collect();
        wide.push(0);
        let res = unsafe {
            ShellExecuteW(
                None,
                PCWSTR::null(),
                PCWSTR(wide.as_ptr()),
                PCWSTR::null(),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            )
        };
        if (res.0 as usize) <= 32 {
            return Err(format!("failed to open url (code {})", res.0 as usize));
        }
    }
    #[cfg(not(windows))]
    {
        let _ = std::process::Command::new("open").arg(&url).spawn();
    }
    Ok(())
}

