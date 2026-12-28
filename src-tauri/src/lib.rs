mod commands;
pub mod history;
pub mod server;
pub mod settings;

use std::path::PathBuf;
use std::sync::Arc;

use history::HistoryStore;
use server::ServerManager;
use settings::load_settings;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{Manager, RunEvent, WindowEvent};

/// Shared application state managed by Tauri.
pub struct AppState {
    pub server: Arc<ServerManager>,
    pub history: Arc<HistoryStore>,
}

fn show_main_window(app: &tauri::AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

/// Builds and runs the RustDrop Tauri desktop application.
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let server = Arc::new(ServerManager::new());
    let server_for_setup = Arc::clone(&server);
    let server_for_exit = Arc::clone(&server);

    let app = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .setup(move |app| {
            let db_store = match app.path().app_data_dir() {
                Ok(dir) => HistoryStore::open(&dir.join("rustdrop.db"))
                    .or_else(|_| HistoryStore::in_memory()),
                Err(_) => HistoryStore::in_memory(),
            }
            .expect("failed to initialize local transfer history database");

            // Recover any transfers left active by an unclean shutdown.
            let _ = db_store.mark_unfinished_as_interrupted();

            let loaded_settings = load_settings(&db_store);
            if let Some(days) = loaded_settings.history_retention_days {
                let _ = db_store.prune_older_than_days(days);
            }

            let history = Arc::new(db_store);
            let history_for_server = Arc::clone(&history);
            let mgr = Arc::clone(&server_for_setup);
            let default_dest = loaded_settings.default_destination.clone();
            let auto_start = loaded_settings.auto_start_server;
            let preferred_port = loaded_settings.preferred_port;
            let auto_fallback = loaded_settings.auto_fallback_port;

            tauri::async_runtime::block_on(async move {
                mgr.attach_history(history_for_server).await;
                if let Some(dest) = default_dest {
                    let _ = mgr.set_upload_destination(Some(PathBuf::from(dest))).await;
                }
                if auto_start {
                    let _ = mgr.start_with_fallback(preferred_port, auto_fallback).await;
                }
            });

            app.manage(AppState {
                server: Arc::clone(&server_for_setup),
                history,
            });

            // Build Windows system tray menu.
            let open_item = MenuItem::with_id(app, "open", "Open RustDrop", true, None::<&str>)?;
            let start_item = MenuItem::with_id(app, "start", "Start Server", true, None::<&str>)?;
            let stop_item = MenuItem::with_id(app, "stop", "Stop Server", true, None::<&str>)?;
            let exit_item = MenuItem::with_id(app, "exit", "Exit RustDrop", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&open_item, &start_item, &stop_item, &exit_item])?;

            let mut tray_builder = TrayIconBuilder::new()
                .menu(&menu)
                .tooltip("RustDrop — Local File Sharing")
                .on_menu_event(|app_handle, event| {
                    let id = event.id().as_ref();
                    match id {
                        "open" => show_main_window(app_handle),
                        "start" => {
                            let state = app_handle.state::<AppState>();
                            let server = Arc::clone(&state.server);
                            let settings = load_settings(&state.history);
                            tauri::async_runtime::spawn(async move {
                                let _ = server
                                    .start_with_fallback(
                                        settings.preferred_port,
                                        settings.auto_fallback_port,
                                    )
                                    .await;
                            });
                        }
                        "stop" => {
                            let state = app_handle.state::<AppState>();
                            let server = Arc::clone(&state.server);
                            tauri::async_runtime::spawn(async move {
                                let _ = server.stop().await;
                            });
                        }
                        "exit" => {
                            let state = app_handle.state::<AppState>();
                            let server = Arc::clone(&state.server);
                            tauri::async_runtime::block_on(async move {
                                let _ = server.stop().await;
                            });
                            app_handle.exit(0);
                        }
                        _ => {}
                    }
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        show_main_window(tray.app_handle());
                    }
                });

            if let Some(icon) = app.default_window_icon() {
                tray_builder = tray_builder.icon(icon.clone());
            }

            let _ = tray_builder.build(app)?;
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                let app_handle = window.app_handle();
                let state = app_handle.state::<AppState>();
                let settings = load_settings(&state.history);
                let active_count =
                    tauri::async_runtime::block_on(state.server.active_transfer_count());

                if active_count > 0 && settings.confirm_close_active {
                    // Prevent silent shutdown during active transfers; keep running in tray if enabled.
                    api.prevent_close();
                    if settings.minimize_to_tray {
                        let _ = window.hide();
                    }
                } else if settings.minimize_to_tray {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::start_server,
            commands::restart_server,
            commands::stop_server,
            commands::get_server_status,
            commands::get_connected_devices,
            commands::add_shared_files,
            commands::remove_shared_file,
            commands::clear_shared_files,
            commands::get_shared_files,
            commands::get_transfers,
            commands::cancel_transfer,
            commands::clear_finished_transfers,
            commands::set_upload_destination,
            commands::get_upload_destination,
            commands::get_incoming_uploads,
            commands::cancel_incoming_upload,
            commands::clear_finished_uploads,
            commands::get_transfer_history,
            commands::get_overview_stats,
            commands::delete_history_records,
            commands::clear_all_history,
            commands::disconnect_device,
            commands::revoke_device,
            commands::unrevoke_device,
            commands::list_revoked_devices,
            commands::get_settings,
            commands::save_settings,
            commands::get_storage_info,
            commands::open_destination_folder,
            commands::open_received_file,
            commands::reveal_received_file,
            commands::open_external_url,
            commands::get_active_transfer_count,
            commands::start_wifi_direct,
            commands::stop_wifi_direct,
            commands::get_wifi_direct_status,
            commands::get_wifi_direct_credentials,
            commands::get_connection_snapshot,
        ])
        .build(tauri::generate_context!())
        .expect("error while building RustDrop application");

    app.run(move |_app_handle, event| {
        if let RunEvent::Exit = event {
            // Ensure the local HTTP server shuts down cleanly when the app exits.
            let manager = Arc::clone(&server_for_exit);
            tauri::async_runtime::block_on(async move {
                let _ = manager.stop().await;
            });
        }
    });
}
