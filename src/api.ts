import { invoke } from "@tauri-apps/api/core";
import type {
  AppSettings,
  ConnectedDeviceInfo,
  ConnectionSnapshot,
  DesktopFileInfo,
  HistoryPage,
  HistoryQuery,
  OverviewStats,
  ServerStatus,
  StorageInfo,
  TransferRecord,
  UploadRecord,
  WifiDirectCredentials,
  WifiDirectStatus,
} from "./types";

export function startServer(port?: number): Promise<ServerStatus> {
  return invoke<ServerStatus>("start_server", { port: port ?? null });
}

export function stopServer(): Promise<ServerStatus> {
  return invoke<ServerStatus>("stop_server");
}

export function restartServer(port?: number): Promise<ServerStatus> {
  return invoke<ServerStatus>("restart_server", { port: port ?? null });
}

export function getServerStatus(): Promise<ServerStatus> {
  return invoke<ServerStatus>("get_server_status");
}

export function startWifiDirect(): Promise<WifiDirectStatus> {
  return invoke<WifiDirectStatus>("start_wifi_direct");
}

export function stopWifiDirect(): Promise<WifiDirectStatus> {
  return invoke<WifiDirectStatus>("stop_wifi_direct");
}

export function getWifiDirectCredentials(): Promise<WifiDirectCredentials> {
  return invoke<WifiDirectCredentials>("get_wifi_direct_credentials");
}

export function getConnectionSnapshot(): Promise<ConnectionSnapshot> {
  return invoke<ConnectionSnapshot>("get_connection_snapshot");
}

export function getConnectedDevices(): Promise<ConnectedDeviceInfo[]> {
  return invoke<ConnectedDeviceInfo[]>("get_connected_devices");
}

export function addSharedFiles(paths: string[]): Promise<DesktopFileInfo[]> {
  return invoke<DesktopFileInfo[]>("add_shared_files", { paths });
}

export function removeSharedFile(id: string): Promise<DesktopFileInfo[]> {
  return invoke<DesktopFileInfo[]>("remove_shared_file", { id });
}

export function clearSharedFiles(): Promise<void> {
  return invoke<void>("clear_shared_files");
}

export function getSharedFiles(): Promise<DesktopFileInfo[]> {
  return invoke<DesktopFileInfo[]>("get_shared_files");
}

export function getTransfers(): Promise<TransferRecord[]> {
  return invoke<TransferRecord[]>("get_transfers");
}

export function cancelTransfer(transferId: string): Promise<boolean> {
  return invoke<boolean>("cancel_transfer", { transferId });
}

export function clearFinishedTransfers(): Promise<void> {
  return invoke<void>("clear_finished_transfers");
}

export function setUploadDestination(path: string | null): Promise<string | null> {
  return invoke<string | null>("set_upload_destination", { path });
}

export function getUploadDestination(): Promise<string | null> {
  return invoke<string | null>("get_upload_destination");
}

export function getIncomingUploads(): Promise<UploadRecord[]> {
  return invoke<UploadRecord[]>("get_incoming_uploads");
}

export function cancelIncomingUpload(uploadId: string): Promise<boolean> {
  return invoke<boolean>("cancel_incoming_upload", { uploadId });
}

export function clearFinishedUploads(): Promise<void> {
  return invoke<void>("clear_finished_uploads");
}

export function getTransferHistory(query: HistoryQuery): Promise<HistoryPage> {
  return invoke<HistoryPage>("get_transfer_history", { query });
}

export function getOverviewStats(): Promise<OverviewStats> {
  return invoke<OverviewStats>("get_overview_stats");
}

export function deleteHistoryRecords(ids: string[]): Promise<number> {
  return invoke<number>("delete_history_records", { ids });
}

export function clearAllHistory(): Promise<number> {
  return invoke<number>("clear_all_history");
}

export function disconnectDevice(deviceId: string): Promise<boolean> {
  return invoke<boolean>("disconnect_device", { deviceId });
}

export function revokeDevice(deviceId: string): Promise<boolean> {
  return invoke<boolean>("revoke_device", { deviceId });
}

export function unrevokeDevice(deviceId: string): Promise<boolean> {
  return invoke<boolean>("unrevoke_device", { deviceId });
}

export function listRevokedDevices(): Promise<string[]> {
  return invoke<string[]>("list_revoked_devices");
}

export function getSettings(): Promise<AppSettings> {
  return invoke<AppSettings>("get_settings");
}

export function saveSettings(settings: AppSettings): Promise<AppSettings> {
  return invoke<AppSettings>("save_settings", { settings });
}

export function getStorageInfo(): Promise<StorageInfo> {
  return invoke<StorageInfo>("get_storage_info");
}

export function openDestinationFolder(): Promise<void> {
  return invoke<void>("open_destination_folder");
}

export function openReceivedFile(filename: string): Promise<void> {
  return invoke<void>("open_received_file", { filename });
}

export function revealReceivedFile(filename: string): Promise<void> {
  return invoke<void>("reveal_received_file", { filename });
}

export function openExternalUrl(url: string): Promise<void> {
  return invoke<void>("open_external_url", { url });
}
