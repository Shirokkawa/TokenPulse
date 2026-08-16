mod commands;
mod accounts;
mod capture;
mod database;
mod deepseek;
mod http_api;
mod hub;
mod logging;
mod models;
mod openai_compat;
mod pricing;
mod providers;
mod proxy;
mod rates;
mod secure_storage;
mod settings;
mod single_instance;
mod subscriptions;
mod tray;
mod watcher;
mod warnings;
mod window;
mod wsl;

use std::sync::atomic::AtomicU64;
use std::sync::Mutex;
use tauri::{Emitter, Manager, WindowEvent};

pub struct AppState {
    pub db: database::Database,
    pub proxy: Mutex<Option<proxy::ProxyHandle>>,
    pub warned: Mutex<warnings::WarningState>,
    /// Serializes settings saves so the LAST user action wins end-to-end.
    pub settings_save_lock: tokio::sync::Mutex<()>,
    /// Highest settings mutation id seen (from the frontend). Stale saves with
    /// a lower id are skipped entirely.
    pub settings_max_mutation: AtomicU64,
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // Single instance: a second launch focuses the existing window and exits,
    // unless the new build is NEWER — then the old instance exits and the new
    // one takes over (config in the DB stays untouched).
    let _guard = match single_instance::acquire() {
        Some(guard) => guard,
        None => match single_instance::maybe_upgrade() {
            Some(guard) => guard,
            None => {
                single_instance::focus_existing();
                return;
            }
        },
    };
    single_instance::write_version_file();
    tauri::Builder::default()
        .plugin(tauri_plugin_window_state::Builder::default().build())
        .plugin(tauri_plugin_autostart::Builder::new().build())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .setup(|app| {
            logging::init();
            logging::info("application starting");
            single_instance::poll_upgrade(app.handle().clone());

            let db = database::Database::open().map_err(setup_error)?;
            let db_arc = db.conn.clone();
            {
                let conn = db_arc.lock().unwrap();
                pricing::ensure_defaults(&conn).map_err(setup_error)?;
            }

            let settings = {
                let conn = db_arc.lock().unwrap();
                settings::load(&conn).map_err(setup_error)?
            };

            // Keep start-with-Windows in sync with the setting
            if settings.start_with_windows {
                use tauri_plugin_autostart::ManagerExt;
                if let Err(e) = app.autolaunch().enable() {
                    logging::warn(&format!("autostart enable failed: {e}"));
                }
            }

            app.manage(AppState {
                db,
                proxy: Mutex::new(None),
                warned: Mutex::new(warnings::WarningState::default()),
                settings_save_lock: tokio::sync::Mutex::new(()),
                settings_max_mutation: AtomicU64::new(0),
            });

            // Restore window position/size and apply settings
            if let Some(win) = app.get_webview_window("main") {
                use tauri_plugin_window_state::WindowExt;
                let _ = win.restore_state(tauri_plugin_window_state::StateFlags::all());
                // Stay hidden until the React first screen signals ready
                // (frontend calls show()) — eliminates the startup white flash.
                let _ = win.hide();
            }
            window::apply_window_settings(app.handle(), &settings);
            // Runtime diagnostic for the white-corner bug: log the real HWND /
            // rects / styles / DPI so it can be verified from the log.
            if let Some(win) = app.get_webview_window("main") {
                window::dump_window_state(&win);
            }

            // The window may have size 0 right after creation; keep retrying
            // the native region until it is sized so corners clip correctly.
            {
                let handle = app.handle().clone();
                let rounded = true; // Window shape is locked to rounded (product decision).
                tauri::async_runtime::spawn(async move {
                    for _ in 0..40 {
                        if let Some(win) = window::main_window(&handle) {
                            if window::apply_window_region(&win, rounded) {
                                break;
                            }
                        }
                        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                    }
                });
            }

            // Periodic borderless guard: tao/Tauri can asynchronously re-apply
            // a native caption/title bar (the white "TokenPulse" bar at the
            // top) after set_size / focus / DPI events. A cheap 2s check
            // strips it whenever it reappears; it is a no-op when clean.
            {
                let handle = app.handle().clone();
                std::thread::spawn(move || {
                    let mut tick: u32 = 0;
                    loop {
                        std::thread::sleep(std::time::Duration::from_secs(1));
                        tick += 1;
                        if let Some(win) = window::main_window(&handle) {
                            window::reassert_borderless_if_needed(&win);
                            // Keep the rounded region fresh even when no frame
                            // bit reappeared (DPI / resize races).
                            window::apply_window_region(&win, true);
                            // Periodic forensic snapshot: after an unfocus the
                            // ghost appears; this captures its HWND within 5s.
                            if tick % 5 == 0 {
                                window::dump_style(&win, "periodic");
                            }
                        }
                    }
                });
            }

            // System tray
            if let Err(e) = tray::create_tray(app.handle()) {
                logging::warn(&format!("tray creation failed: {e}"));
            }

            // Global shortcut Ctrl+Shift+D (registration failure must not crash)
            #[cfg(desktop)]
            register_shortcut(app.handle());
            // Local usage-capture proxy
            if settings.proxy_enabled {
                let handle = app.handle().clone();
                let conn = db_arc.clone();
                let port = settings.proxy_port;
                tauri::async_runtime::spawn(async move {
                    match proxy::start_proxy(handle.clone(), conn, port).await {
                        Ok(join) => {
                            *handle.state::<AppState>().proxy.lock().unwrap() =
                                Some(proxy::ProxyHandle { join, port });
                        }
                        Err(e) => {
                            logging::error(&format!("usage proxy failed to start: {e}"));
                        }
                    }
                });
            }

            // Phase 4.5: automatic local-transcript capture.
            // One scan at startup, then a light periodic rescan (cursors in
            // app_settings make each pass incremental). Runs on a dedicated
            // SQLite connection inside a plain background thread so file
            // parsing / inserts never block the UI's DB lock (WAL allows
            // concurrent access) — keeps startup and interaction snappy even
            // with many transcript files.
            {
                let handle = app.handle().clone();
                let db_path = app.state::<AppState>().db.path.clone();
                std::thread::spawn(move || {
                    // Let the window + first UI load finish first.
                    std::thread::sleep(std::time::Duration::from_secs(2));
                    let Ok(conn) = rusqlite::Connection::open(&db_path) else {
                        logging::error("capture scan connection failed to open");
                        return;
                    };
                    let _ = conn.busy_timeout(std::time::Duration::from_secs(3));
                    let _ = conn.pragma_update(None, "journal_mode", "WAL");
                    // Re-assert the borderless rounded window (shape is
                    // locked to rounded) after the first paint.
                        if let Some(win) = window::main_window(&handle) {
                            window::reassert_borderless(&win);
                            let _ = win.set_background_color(Some(tauri::window::Color(0, 0, 0, 0)));
                            window::apply_window_region(&win, true);
                            window::dump_window_state_deep(&win);
                        }
                    let proxy_running = handle
                        .state::<AppState>()
                        .proxy
                        .lock()
                        .map(|p| p.is_some())
                        .unwrap_or(false);
                    let _ = capture::manager::scan_transcripts(&conn, proxy_running)
                        .map_or((), |rs| {
                            let new_total: i64 = rs.iter().map(|r| r.new_records).sum();
                            if new_total > 0 {
                                logging::info(&format!(
                                    "startup transcript scan imported {new_total} records"
                                ));
                                let _ = handle.emit("usage-recorded", ());
                            }
                        });
                    // 6A: one idempotent historical backfill on startup so
                    // existing records get provider/model resolution + cost.
                    let _ = capture::manager::backfill(&conn);
                    loop {
                        std::thread::sleep(std::time::Duration::from_secs(120));
                        let proxy_running = handle
                            .state::<AppState>()
                            .proxy
                            .lock()
                            .map(|p| p.is_some())
                            .unwrap_or(false);
                        let new_total: i64 =
                            capture::manager::scan_transcripts(&conn, proxy_running)
                                .map(|rs| rs.iter().map(|r| r.new_records).sum())
                                .unwrap_or(0);
                        if new_total > 0 {
                            logging::info(&format!(
                                "periodic transcript scan imported {new_total} records"
                            ));
                            let _ = handle.emit("usage-recorded", ());
                        }
                    }
                });
            }

            // Phase 19 / §4: lightweight transcript watcher — near-real-time
            // incremental capture (poll-based, never breaks; the periodic scan
            // above remains as a safety net).
            {
                let home = capture::tools::home_dir();
                let db_path = app.state::<AppState>().db.path.clone();
                let handle = app.handle().clone();
                watcher::start(home, db_path, handle);
            }

            // Local read-only HTTP API (off by default).
            if settings.http_api_enabled {
                http_api::start(
                    db_arc.clone(),
                    settings.http_api_port,
                    settings.http_api_secret.clone(),
                );
            }

            // Daily auto backup (keeps the last 7 database backups).
            {
                let db_path = app.state::<AppState>().db.path.clone();
                std::thread::spawn(move || {
                    let Ok(conn) = rusqlite::Connection::open(&db_path) else {
                        return;
                    };
                    let _ = conn.busy_timeout(std::time::Duration::from_secs(3));
                    loop {
                        std::thread::sleep(std::time::Duration::from_secs(5));
                        let settings = settings::load(&conn).unwrap_or_default();
                        if settings.auto_backup_enabled {
                            match database::run_auto_backup(&conn) {
                                Ok(p) => {
                                    logging::info(&format!("auto backup: {}", p.display()))
                                }
                                Err(e) => logging::warn(&format!("auto backup failed: {e}")),
                            }
                        }
                        std::thread::sleep(std::time::Duration::from_secs(24 * 3600));
                    }
                });
            }

            // Hub auto-sync: pull from a remote Hub on a timer (0 = off).
            {
                let db_path = app.state::<AppState>().db.path.clone();
                std::thread::spawn(move || {
                    let Ok(conn) = rusqlite::Connection::open(&db_path) else {
                        return;
                    };
                    let _ = conn.busy_timeout(std::time::Duration::from_secs(3));
                    loop {
                        std::thread::sleep(std::time::Duration::from_secs(60));
                        let settings = settings::load(&conn).unwrap_or_default();
                        if settings.hub_sync_minutes <= 0 || settings.hub_url.trim().is_empty() {
                            continue;
                        }
                        let secret = if settings.hub_secret.trim().is_empty() {
                            None
                        } else {
                            Some(settings.hub_secret.as_str())
                        };
                        match crate::hub::pull(&conn, &settings.hub_url, secret) {
                            Ok(r) if r.records > 0 => logging::info(&format!(
                                "hub auto-sync pulled {} records",
                                r.records
                            )),
                            Ok(_) => {}
                            Err(e) => logging::warn(&format!("hub auto-sync failed: {e}")),
                        }
                        // Wait the configured interval between pulls.
                        let minutes = settings.hub_sync_minutes.max(1);
                        std::thread::sleep(std::time::Duration::from_secs(minutes as u64 * 60));
                    }
                });
            }

            // Phase 19: automatic incremental export on a timer. Reads the
            // latest settings each cycle; writes only when there are new
            // records (the incremental cursor makes it a no-op otherwise).
            {
                let db_path = app.state::<AppState>().db.path.clone();
                std::thread::spawn(move || {
                    let Ok(conn) = rusqlite::Connection::open(&db_path) else {
                        logging::error("auto-export connection failed to open");
                        return;
                    };
                    let _ = conn.busy_timeout(std::time::Duration::from_secs(3));
                    let _ = conn.pragma_update(None, "journal_mode", "WAL");
                    loop {
                        let settings = settings::load(&conn).unwrap_or_default();
                        let secs = settings.auto_export_interval_seconds.max(30) as u64;
                        std::thread::sleep(std::time::Duration::from_secs(secs));
                        match database::run_auto_export(&conn, &settings) {
                            Ok(Some(n)) => {
                                logging::info(&format!("auto-export wrote {n} new records"));
                            }
                            Ok(None) => {}
                            Err(e) => logging::warn(&format!("auto-export failed: {e}")),
                        }
                    }
                });
            }

            // Phase 7: daily currency-rate auto-update (only when enabled;
            // failures keep the last good rates — never fabricate).
            {
                let db_path = app.state::<AppState>().db.path.clone();
                std::thread::spawn(move || {
                    let Ok(conn) = rusqlite::Connection::open(&db_path) else {
                        return;
                    };
                    let _ = conn.busy_timeout(std::time::Duration::from_secs(3));
                    let _ = conn.pragma_update(None, "journal_mode", "WAL");
                    std::thread::sleep(std::time::Duration::from_secs(6));
                    loop {
                        let settings = settings::load(&conn).unwrap_or_default();
                        if settings.auto_update_rates {
                            match crate::rates::refresh(&conn) {
                                Ok(n) => logging::info(&format!(
                                    "daily currency rates refreshed ({n} currencies)"
                                )),
                                Err(e) => logging::warn(&format!(
                                    "daily currency rates refresh failed: {e}"
                                )),
                            }
                        }
                        std::thread::sleep(std::time::Duration::from_secs(24 * 60 * 60));
                    }
                });
            }

            Ok(())
        })
        .on_window_event(|window, event| {
            // Keep the native window region in sync with the saved shape when
            // the window is resized (region is size-dependent).
              if let WindowEvent::Resized(_) = event {
                let app = window.app_handle();
                let rounded = {
                    let app_state = app.state::<AppState>();
                    let conn = app_state.db.conn.lock().unwrap();
                    settings::load(&conn)
                        .map(|_| true)
                        .unwrap_or(true)
                };
                  if let Some(win) = window::main_window(app) {
                      window::reassert_borderless(&win);
                      window::apply_window_region(&win, rounded);
                  }
              }
              // Unfocused dimming (only when not desktop-fixed and
              // always-on-top is on): smooth fade per the product rule.
              if let WindowEvent::Focused(focused) = event {
                  let app = window.app_handle();
                  let settings = {
                      let app_state = app.state::<AppState>();
                      let conn = app_state.db.conn.lock().unwrap();
                      settings::load(&conn).unwrap_or_default()
                  };
                  if let Some(win) = window::main_window(app) {
                      window::dump_style(&win, if *focused { "focus" } else { "blur-before" });
                  }
                  window::apply_focus_opacity(app, *focused, &settings);
                  // tao can re-apply a native caption asynchronously after a
                  // focus change (the white "TokenPulse" bar that pops up on
                  // blur). Re-assert shortly after the blur so any late
                  // re-application is stripped.
                  if !*focused {
                      let app2 = app.clone();
                      std::thread::spawn(move || {
                          std::thread::sleep(std::time::Duration::from_millis(350));
                          if let Some(win) = window::main_window(&app2) {
                              window::reassert_borderless(&win);
                              window::dump_style(&win, "blur-after");
                          }
                      });
                  }
              }
              // Keep the pure popup style after DPI changes (and the rare
                // focus re-application). IMPORTANT: do NOT re-assert on
                // WindowEvent::Moved — that fires on every frame during a
                // mouse drag, and the SetWindowPos(FRAMECHANGED) work inside
                // reassert_borderless slows the native drag loop and makes the
                // window keep drifting after the mouse stops.
                if matches!(
                    event,
                    WindowEvent::Focused(_) | WindowEvent::ScaleFactorChanged { .. }
                ) {
                  let app = window.app_handle();
                  if let Some(win) = window::main_window(app) {
                      window::reassert_borderless(&win);
                      // DPI changes resize the window in physical pixels; the
                      // region must be re-applied so the corners stay clipped.
                      if matches!(event, WindowEvent::ScaleFactorChanged { .. }) {
                          window::apply_window_region(&win, true);
                      }
                  }
              }
              if let WindowEvent::CloseRequested { api, .. } = event {
                let app = window.app_handle();
                let minimize_to_tray = {
                    let app_state = app.state::<AppState>();
                    let conn = app_state.db.conn.lock().unwrap();
                    settings::load(&conn)
                        .map(|s| s.minimize_to_tray)
                        .unwrap_or(true)
                };
                if minimize_to_tray {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_api_key_status,
            commands::save_api_key,
            commands::clear_api_key,
            commands::test_connection,
            commands::refresh_balance,
            commands::get_balance,
            commands::get_settings,
            commands::save_settings,
            commands::set_window_opacity,
            commands::refresh_models,
            commands::check_update,
            commands::hub_push,
            commands::hub_pull,
            commands::get_device_info,
            commands::set_device_name,
            commands::refresh_currency_rates,
            commands::get_pricing,
            commands::save_pricing,
            commands::get_model_aliases,
            commands::get_recorded_models,
            commands::save_model_aliases,
            commands::get_usage_stats,
            commands::get_usage_series,
            commands::get_model_stats,
            commands::get_sessions,
            commands::get_session_records,
            commands::insert_usage_record,
            commands::get_recent_records,
            commands::export_usage,
            commands::export_sessions,
            commands::export_models,
            commands::export_costs,
            commands::export_projects,
            commands::export_subscriptions,
            commands::export_providers,
            commands::export_accounts,
            commands::export_usage_incremental,
            commands::export_snapshot,
            commands::import_snapshot,
            commands::backup_database,
            commands::restore_database,
            commands::clear_usage_history,
            commands::get_proxy_status,
            commands::set_proxy_enabled,
            commands::detect_tools,
            commands::get_capture_status,
            commands::scan_transcripts,
            commands::configure_tool,
            commands::restore_tool_config,
            commands::backfill_resolution,
            commands::get_cost_health,
            commands::get_daily_analytics,
            commands::get_dimension_ranking,
            commands::get_diagnostics,
            commands::get_budget_status,
            commands::get_accounts,
            commands::add_account,
            commands::remove_account,
            commands::set_active_account,
            commands::get_providers,
            commands::get_provider_stats,
            commands::add_provider,
            commands::update_provider,
            commands::remove_provider,
            commands::get_provider_key_statuses,
            commands::save_provider_api_key,
            commands::clear_provider_api_key,
            commands::test_custom_provider,
            commands::refresh_custom_provider_models,
            commands::get_subscriptions,
            commands::add_subscription,
            commands::update_subscription,
            commands::remove_subscription,
            commands::get_wsl_status,
            commands::set_background_image,
            commands::clear_background_image,
            commands::get_background_path,
            commands::open_external_url,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

fn setup_error<E: std::fmt::Display>(e: E) -> Box<dyn std::error::Error> {
    std::io::Error::other(e.to_string()).into()
}

#[cfg(desktop)]
fn register_shortcut(app: &tauri::AppHandle) {
    use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};
    let shortcut = Shortcut::new(Some(Modifiers::CONTROL | Modifiers::SHIFT), Code::KeyD);
    match app.global_shortcut().on_shortcut(shortcut, |app, _shortcut, event| {
        if event.state == ShortcutState::Pressed {
            window::toggle_window(app);
        }
    }) {
        Ok(()) => logging::info("registered global shortcut Ctrl+Shift+D"),
        Err(e) => logging::warn(&format!(
            "global shortcut registration failed (likely conflicts with another app): {e}"
        )),
    }
}
