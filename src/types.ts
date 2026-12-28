export type ServerState = "stopped" | "running" | "error";

export type TransferStatus = "active" | "completed" | "failed" | "cancelled";

export interface ServerStatus {
  state: ServerState;
  port: number;
  bindAddress: string;
  primaryIp: string | null;
  interfaceName: string | null;
  ssid: string | null;
  url: string | null;
  pairingToken: string | null;
  pairingUrl: string | null;
  connectedCount: number;
  error: string | null;
}

export interface ConnectedDeviceInfo {
  deviceId: string;
  deviceLabel: string;
  connectedAtMs: number;
  lastSeenMs: number;
  secondsSinceSeen: number;
  status: string;
}

export interface DesktopFileInfo {
  id: string;
  filename: string;
  extension: string;
  sizeBytes: number;
  path: string;
}

export interface TransferRecord {
  id: string;
  fileId: string;
  filename: string;
  deviceId: string;
  deviceLabel: string;
  status: TransferStatus;
  totalBytes: number;
  serverBytesSent: number;
  clientBytesReceived: number | null;
  speedBytesPerSec: number;
  peakSpeedBytesPerSec: number;
  startedAtMs: number;
  completedAtMs: number | null;
  elapsedMs: number;
  error: string | null;
}

export interface UploadRecord {
  id: string;
  filename: string;
  deviceId: string;
  deviceLabel: string;
  status: TransferStatus;
  totalBytes: number;
  bytesReceived: number;
  speedBytesPerSec: number;
  destinationDir: string;
  savedPath: string | null;
  startedAtMs: number;
  completedAtMs: number | null;
  elapsedMs: number;
  error: string | null;
}

export type HistoryDirection = "incoming" | "outgoing";

export type HistoryStatus = "active" | "completed" | "failed" | "cancelled" | "interrupted";

export interface HistoryRecord {
  id: string;
  filename: string;
  fileSize: number;
  direction: HistoryDirection;
  deviceName: string;
  startedAtMs: number;
  completedAtMs: number | null;
  status: HistoryStatus;
  avgSpeedBps: number | null;
  error: string | null;
}

export interface HistoryQuery {
  search?: string;
  direction?: HistoryDirection | null;
  status?: HistoryStatus | null;
  sort?: "newest" | "oldest";
  limit?: number;
  offset?: number;
}

export interface HistoryPage {
  items: HistoryRecord[];
  total: number;
}

export interface OverviewStats {
  totalCompleted: number;
  totalIncoming: number;
  totalOutgoing: number;
  totalBytesTransferred: number;
  connectedDevices: number;
}

export type ThemePreference = "system" | "light" | "dark";

export interface AppSettings {
  theme: ThemePreference;
  autoStartServer: boolean;
  minimizeToTray: boolean;
  notifyOnComplete: boolean;
  notifyOnFail: boolean;
  notifyOnDevice: boolean;
  confirmCloseActive: boolean;
  preferredPort: number;
  autoFallbackPort: boolean;
  defaultDestination: string | null;
  maxConcurrentTransfers: number;
  historyRetentionDays: number | null;
}

export interface StorageInfo {
  appDataDir: string | null;
  destinationDir: string | null;
}

export type WifiDirectPublisherState = "stopped" | "starting" | "running" | "aborted" | "error";

export interface WifiDirectStatus {
  state: WifiDirectPublisherState;
  publisherStatus: string | null;
  ssid: string | null;
  interfaceName: string | null;
  ip: string | null;
  startupDurationMs: number | null;
  error: string | null;
}

export interface WifiDirectCredentials {
  ssid: string;
  passphrase: string;
}

export type ConnectionState = "stopped" | "starting" | "running" | "error";

export interface ConnectionSnapshot {
  state: ConnectionState;
  wifiDirectAvailable: boolean;
  interfaceName: string | null;
  ip: string | null;
  port: number;
  url: string | null;
  ssid: string | null;
  publisherStatus: string | null;
  startupDurationMs: number | null;
  error: string | null;
}
