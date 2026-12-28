use std::path::PathBuf;

use tauri::State;

use crate::history::{HistoryPage, HistoryQuery, OverviewStats};
use crate::server::connectivity::ConnectionSnapshot;
use crate::server::pairing::ConnectedDeviceInfo;
use crate::server::transfer::{DesktopFileInfo, TransferRecord};
use crate::server::upload::UploadRecord;
use crate::server::wifi_direct::{WifiDirectCredentials, WifiDirectStatus};
use crate::server::ServerStatus;
use crate::settings::{load_settings, save_settings as persist_settings, AppSettings};
use crate::AppState;

/// Storage info returned to the desktop Settings panel.
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageInfo {
    pub app_data_dir: Option<String>,
    pub destination_dir: Option<String>,
}

/// Starts the local HTTP server on the provided port (or preferred port from settings).
#[tauri::command]
pub async fn start_server(
    port: Option<u16>,
    state: State<'_, AppState>,
) -> Result<ServerStatus, String> {
    let settings = load_settings(&state.history);
    let target_port = port.unwrap_or(settings.preferred_port);
    state
        .server
        .start_with_fallback(target_port, settings.auto_fallback_port)
        .await
        .map_err(|err| err.to_string())
}

/// Stops and restarts the local HTTP server with the given port (or preferred port).
#[tauri::command]
pub async fn restart_server(
    port: Option<u16>,
    state: State<'_, AppState>,
) -> Result<ServerStatus, String> {
    let _ = state.server.stop().await;
    let settings = load_settings(&state.history);
    let target_port = port.unwrap_or(settings.preferred_port);
    state
        .server
        .start_with_fallback(target_port, settings.auto_fallback_port)
        .await
        .map_err(|err| err.to_string())
}

/// Stops the local HTTP server if it is currently running.
#[tauri::command]
pub async fn stop_server(state: State<'_, AppState>) -> Result<ServerStatus, String> {
    state.server.stop().await.map_err(|err| err.to_string())
}

/// Returns the current server status snapshot.
#[tauri::command]
pub async fn get_server_status(state: State<'_, AppState>) -> Result<ServerStatus, String> {
    Ok(state.server.status().await)
}

/// Returns active paired devices (automatically pruning stale connections).
#[tauri::command]
pub async fn get_connected_devices(
    state: State<'_, AppState>,
) -> Result<Vec<ConnectedDeviceInfo>, String> {
    Ok(state.server.connected_devices().await)
}

/// Adds explicitly selected desktop file paths to the shared download list.
#[tauri::command]
pub async fn add_shared_files(
    paths: Vec<String>,
    state: State<'_, AppState>,
) -> Result<Vec<DesktopFileInfo>, String> {
    let path_bufs: Vec<PathBuf> = paths.into_iter().map(PathBuf::from).collect();
    state.server.add_shared_files(path_bufs).await
}

/// Removes a single shared file from the available download list.
#[tauri::command]
pub async fn remove_shared_file(
    id: String,
    state: State<'_, AppState>,
) -> Result<Vec<DesktopFileInfo>, String> {
    Ok(state.server.remove_shared_file(&id).await)
}

/// Clears all shared files from the available download list.
#[tauri::command]
pub async fn clear_shared_files(state: State<'_, AppState>) -> Result<(), String> {
    state.server.clear_shared_files().await;
    Ok(())
}

/// Returns the desktop list of currently shared files.
#[tauri::command]
pub async fn get_shared_files(state: State<'_, AppState>) -> Result<Vec<DesktopFileInfo>, String> {
    Ok(state.server.shared_files().await)
}

/// Returns active and recent finished file transfers for the desktop dashboard.
#[tauri::command]
pub async fn get_transfers(state: State<'_, AppState>) -> Result<Vec<TransferRecord>, String> {
    Ok(state.server.transfers().await)
}

/// Cancels an active transfer from the Windows desktop dashboard.
#[tauri::command]
pub async fn cancel_transfer(
    transfer_id: String,
    state: State<'_, AppState>,
) -> Result<bool, String> {
    state.server.cancel_transfer(&transfer_id).await
}

/// Removes completed, failed, and cancelled transfer history items.
#[tauri::command]
pub async fn clear_finished_transfers(state: State<'_, AppState>) -> Result<(), String> {
    state.server.clear_finished_transfers().await;
    Ok(())
}

/// Validates and sets the Windows destination folder for incoming Android uploads.
#[tauri::command]
pub async fn set_upload_destination(
    path: Option<String>,
    state: State<'_, AppState>,
) -> Result<Option<String>, String> {
    let target = path.map(PathBuf::from);
    state.server.set_upload_destination(target).await
}

/// Returns the currently selected upload destination folder, if any.
#[tauri::command]
pub async fn get_upload_destination(state: State<'_, AppState>) -> Result<Option<String>, String> {
    Ok(state.server.upload_destination().await)
}

/// Returns active and recent finished incoming Android uploads.
#[tauri::command]
pub async fn get_incoming_uploads(state: State<'_, AppState>) -> Result<Vec<UploadRecord>, String> {
    Ok(state.server.incoming_uploads().await)
}

/// Cancels an active incoming upload from the Windows desktop UI.
#[tauri::command]
pub async fn cancel_incoming_upload(
    upload_id: String,
    state: State<'_, AppState>,
) -> Result<bool, String> {
    state.server.cancel_incoming_upload(&upload_id).await
}

/// Removes completed, failed, and cancelled incoming upload records.
#[tauri::command]
pub async fn clear_finished_uploads(state: State<'_, AppState>) -> Result<(), String> {
    state.server.clear_finished_uploads().await;
    Ok(())
}

/// Queries persistent local transfer history.
#[tauri::command]
pub async fn get_transfer_history(
    query: HistoryQuery,
    state: State<'_, AppState>,
) -> Result<HistoryPage, String> {
    state.history.query(&query).map_err(|err| err.to_string())
}

/// Returns overview statistics calculated strictly from local records.
#[tauri::command]
pub async fn get_overview_stats(state: State<'_, AppState>) -> Result<OverviewStats, String> {
    let connected = state.server.connected_devices().await.len();
    state
        .history
        .stats(connected)
        .map_err(|err| err.to_string())
}

/// Deletes selected transfer history records without touching user files.
#[tauri::command]
pub async fn delete_history_records(
    ids: Vec<String>,
    state: State<'_, AppState>,
) -> Result<usize, String> {
    state
        .history
        .delete_ids(&ids)
        .map_err(|err| err.to_string())
}

/// Clears all persistent transfer history without touching user files.
#[tauri::command]
pub async fn clear_all_history(state: State<'_, AppState>) -> Result<usize, String> {
    state.history.clear_all().map_err(|err| err.to_string())
}

/// Temporarily disconnects a paired device.
#[tauri::command]
pub async fn disconnect_device(
    device_id: String,
    state: State<'_, AppState>,
) -> Result<bool, String> {
    Ok(state.server.disconnect_device(&device_id).await)
}

/// Revokes a device's pairing authorization.
#[tauri::command]
pub async fn revoke_device(device_id: String, state: State<'_, AppState>) -> Result<bool, String> {
    Ok(state.server.revoke_device(&device_id).await)
}

/// Removes a device from the revoked list.
#[tauri::command]
pub async fn unrevoke_device(
    device_id: String,
    state: State<'_, AppState>,
) -> Result<bool, String> {
    Ok(state.server.unrevoke_device(&device_id).await)
}

/// Returns the list of currently revoked device IDs.
#[tauri::command]
pub async fn list_revoked_devices(state: State<'_, AppState>) -> Result<Vec<String>, String> {
    Ok(state.server.list_revoked_devices().await)
}

/// Returns persisted desktop application settings.
#[tauri::command]
pub async fn get_settings(state: State<'_, AppState>) -> Result<AppSettings, String> {
    Ok(load_settings(&state.history))
}

/// Validates and persists desktop application settings.
#[tauri::command]
pub async fn save_settings(
    settings: AppSettings,
    state: State<'_, AppState>,
) -> Result<AppSettings, String> {
    persist_settings(&state.history, &settings).map_err(|err| err.to_string())?;
    if let Some(days) = settings.history_retention_days {
        let _ = state.history.prune_older_than_days(days);
    }
    if let Some(dest) = settings.default_destination.as_deref() {
        let _ = state
            .server
            .set_upload_destination(Some(PathBuf::from(dest)))
            .await;
    }
    Ok(settings)
}

/// Returns local application data and upload destination paths.
#[tauri::command]
pub async fn get_storage_info(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<StorageInfo, String> {
    use tauri::Manager;
    let app_data_dir = app
        .path()
        .app_data_dir()
        .ok()
        .map(|p| p.to_string_lossy().into_owned());
    let destination_dir = state.server.upload_destination().await;
    Ok(StorageInfo {
        app_data_dir,
        destination_dir,
    })
}

/// Opens only the explicitly selected upload destination folder in Windows Explorer.
#[tauri::command]
pub async fn open_destination_folder(state: State<'_, AppState>) -> Result<(), String> {
    let dest = state
        .server
        .upload_destination()
        .await
        .ok_or_else(|| "No destination folder selected.".to_string())?;
    let path = PathBuf::from(&dest);
    if !path.is_dir() {
        return Err("Selected destination folder no longer exists.".to_string());
    }
    std::process::Command::new("explorer.exe")
        .arg(&path)
        .spawn()
        .map_err(|err| format!("Failed to open folder: {err}"))?;
    Ok(())
}

fn resolve_safe_received_file(dest: &str, filename: &str) -> Result<PathBuf, String> {
    let trimmed = filename.trim();
    if trimmed.is_empty()
        || trimmed.contains('/')
        || trimmed.contains('\\')
        || trimmed.contains("..")
        || trimmed == "."
    {
        return Err("Invalid filename.".to_string());
    }
    let dir = PathBuf::from(dest);
    if !dir.is_dir() {
        return Err("Selected destination folder no longer exists.".to_string());
    }
    let candidate = dir.join(trimmed);
    let canonical_dir = std::fs::canonicalize(&dir)
        .map_err(|err| format!("Cannot access destination folder: {err}"))?;
    let canonical_file = std::fs::canonicalize(&candidate)
        .map_err(|_| "File was not found in the destination folder.".to_string())?;
    if !canonical_file.starts_with(&canonical_dir) || !canonical_file.is_file() {
        return Err("File is outside the selected destination folder.".to_string());
    }
    Ok(canonical_file)
}

/// Opens a received file located strictly inside the selected upload destination folder.
#[tauri::command]
pub async fn open_received_file(
    state: State<'_, AppState>,
    filename: String,
) -> Result<(), String> {
    let dest = state
        .server
        .upload_destination()
        .await
        .ok_or_else(|| "No destination folder selected.".to_string())?;
    let path = resolve_safe_received_file(&dest, &filename)?;
    let display = path.to_string_lossy();
    let clean = display.strip_prefix(r"\\?\").unwrap_or(&display);
    std::process::Command::new("cmd")
        .args(["/C", "start", "", clean])
        .spawn()
        .map_err(|err| format!("Failed to open file: {err}"))?;
    Ok(())
}

/// Opens Windows Explorer with a received file highlighted inside the destination folder.
#[tauri::command]
pub async fn reveal_received_file(
    state: State<'_, AppState>,
    filename: String,
) -> Result<(), String> {
    let dest = state
        .server
        .upload_destination()
        .await
        .ok_or_else(|| "No destination folder selected.".to_string())?;
    let path = resolve_safe_received_file(&dest, &filename)?;
    let display = path.to_string_lossy();
    let clean = display.strip_prefix(r"\\?\").unwrap_or(&display);
    std::process::Command::new("explorer.exe")
        .arg(format!("/select,{clean}"))
        .spawn()
        .map_err(|err| format!("Failed to show file in folder: {err}"))?;
    Ok(())
}

/// Opens an allowlisted external link in the user's default Windows browser or mail app.
#[tauri::command]
pub fn open_external_url(url: String) -> Result<(), String> {
    const ALLOWED_URLS: &[&str] = &[
        "https://github.com/jalalakbar47",
        "https://www.linkedin.com/in/jalalakbar47",
        "mailto:jalalakbarbjr@gmail.com",
    ];
    let trimmed = url.trim();
    if !ALLOWED_URLS.contains(&trimmed) {
        return Err("External link is not allowed.".to_string());
    }
    std::process::Command::new("explorer.exe")
        .arg(trimmed)
        .spawn()
        .map_err(|err| format!("Failed to open link: {err}"))?;
    Ok(())
}

/// Returns the count of currently active incoming and outgoing transfers.
#[tauri::command]
pub async fn get_active_transfer_count(state: State<'_, AppState>) -> Result<usize, String> {
    Ok(state.server.active_transfer_count().await)
}

/// Starts the Windows Wi-Fi Direct Group Owner.
#[tauri::command]
pub async fn start_wifi_direct(state: State<'_, AppState>) -> Result<WifiDirectStatus, String> {
    state.server.start_wifi_direct().await
}

/// Stops the Windows Wi-Fi Direct Group Owner.
#[tauri::command]
pub async fn stop_wifi_direct(state: State<'_, AppState>) -> Result<WifiDirectStatus, String> {
    Ok(state.server.stop_wifi_direct().await)
}

/// Returns safe diagnostic status for Wi-Fi Direct (never includes password).
#[tauri::command]
pub async fn get_wifi_direct_status(
    state: State<'_, AppState>,
) -> Result<WifiDirectStatus, String> {
    Ok(state.server.wifi_direct_status().await)
}

/// Returns temporary Wi-Fi Direct credentials strictly for QR pairing while active.
#[tauri::command]
pub async fn get_wifi_direct_credentials(
    state: State<'_, AppState>,
) -> Result<WifiDirectCredentials, String> {
    state.server.wifi_direct_credentials().await
}

/// Returns the safe Wi-Fi Direct connection snapshot.
#[tauri::command]
pub async fn get_connection_snapshot(
    state: State<'_, AppState>,
) -> Result<ConnectionSnapshot, String> {
    Ok(state.server.connection_snapshot().await)
}
