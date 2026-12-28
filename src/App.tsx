import { useCallback, useEffect, useRef, useState } from "react";
import { AlertCircle, CheckCircle2, Info, Moon, QrCode, Smartphone, Sun, X } from "lucide-react";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import {
  addSharedFiles,
  cancelIncomingUpload,
  cancelTransfer,
  clearAllHistory,
  clearSharedFiles,
  deleteHistoryRecords,
  disconnectDevice,
  getConnectedDevices,
  getConnectionSnapshot,
  getIncomingUploads,
  getServerStatus,
  getSettings,
  getSharedFiles,
  getStorageInfo,
  getTransferHistory,
  getTransfers,
  getUploadDestination,
  getWifiDirectCredentials,
  listRevokedDevices,
  openDestinationFolder,
  openReceivedFile,
  removeSharedFile,
  restartServer,
  revealReceivedFile,
  revokeDevice,
  saveSettings,
  setUploadDestination,
  startServer,
  startWifiDirect,
  stopServer,
  stopWifiDirect,
  unrevokeDevice,
} from "./api";
import { AboutPage } from "./components/AboutPage";
import { ConnectModal } from "./components/ConnectModal";
import { DevicesPage } from "./components/DevicesPage";
import { OverviewPage } from "./components/OverviewPage";
import { ReceiveFilesPage } from "./components/ReceiveFilesPage";
import { SendFilesPage } from "./components/SendFilesPage";
import { SettingsPage } from "./components/SettingsPage";
import { Sidebar, type NavPage } from "./components/Sidebar";
import { TransfersPage } from "./components/TransfersPage";
import type {
  AppSettings,
  ConnectedDeviceInfo,
  ConnectionSnapshot,
  DesktopFileInfo,
  HistoryPage,
  HistoryQuery,
  ServerStatus,
  StorageInfo,
  ThemePreference,
  TransferRecord,
  UploadRecord,
  WifiDirectCredentials,
} from "./types";

const DEFAULT_SETTINGS: AppSettings = {
  theme: "system",
  autoStartServer: false,
  minimizeToTray: true,
  notifyOnComplete: true,
  notifyOnFail: true,
  notifyOnDevice: true,
  confirmCloseActive: true,
  preferredPort: 38471,
  autoFallbackPort: true,
  defaultDestination: null,
  maxConcurrentTransfers: 4,
  historyRetentionDays: null,
};

const PAGE_TITLES: Record<NavPage, string> = {
  overview: "Overview",
  send: "Send Files",
  receive: "Receive Files",
  transfers: "Transfers",
  devices: "Devices",
  settings: "Settings",
  about: "About RustDrop",
};

function resolveTheme(pref: ThemePreference): "light" | "dark" {
  if (pref === "light" || pref === "dark") return pref;
  if (typeof window !== "undefined" && window.matchMedia("(prefers-color-scheme: dark)").matches) {
    return "dark";
  }
  return "light";
}

function formatError(err: unknown): string {
  if (typeof err === "string") return err;
  if (err instanceof Error) return err.message;
  return "An unexpected error occurred.";
}

export function App() {
  const [activePage, setActivePage] = useState<NavPage>("overview");
  const [sidebarCollapsed, setSidebarCollapsed] = useState(false);
  const [connectOpen, setConnectOpen] = useState(false);
  const [settings, setSettings] = useState<AppSettings>(DEFAULT_SETTINGS);
  const [savingSettings, setSavingSettings] = useState(false);
  const [storageInfo, setStorageInfo] = useState<StorageInfo | null>(null);
  const [status, setStatus] = useState<ServerStatus | null>(null);
  const [devices, setDevices] = useState<ConnectedDeviceInfo[]>([]);
  const [revokedDevices, setRevokedDevices] = useState<string[]>([]);
  const [sharedFiles, setSharedFiles] = useState<DesktopFileInfo[]>([]);
  const [transfers, setTransfers] = useState<TransferRecord[]>([]);
  const [uploadDestination, setUploadDestState] = useState<string | null>(null);
  const [uploads, setUploads] = useState<UploadRecord[]>([]);
  const [historyQuery, setHistoryQuery] = useState<HistoryQuery>({
    sort: "newest",
    limit: 10,
    offset: 0,
  });
  const [historyPage, setHistoryPage] = useState<HistoryPage>({ items: [], total: 0 });
  const [connSnapshot, setConnSnapshot] = useState<ConnectionSnapshot | null>(null);
  const [wifiDirectCreds, setWifiDirectCreds] = useState<WifiDirectCredentials | null>(null);
  const [connBusy, setConnBusy] = useState(false);
  const [connError, setConnError] = useState<string | null>(null);
  const [actionError, setActionError] = useState<string | null>(null);
  const [isDraggingFiles, setIsDraggingFiles] = useState(false);
  const [notifications, setNotifications] = useState<
    { id: number; kind: "success" | "info" | "device" | "error"; title: string; message: string }[]
  >([]);

  const notifiedDevicesRef = useRef<Set<string>>(new Set());
  const notifiedTransfersRef = useRef<Set<string>>(new Set());
  const nextNotifIdRef = useRef(1);

  const isRunning = status?.state === "running";
  const isWifiDirectActive = isRunning && connSnapshot?.state === "running";
  const isConnected = devices.length > 0;
  const activeOutgoingCount = transfers.filter((item) => item.status === "active").length;
  const activeIncomingCount = uploads.filter((item) => item.status === "active").length;
  const activeTransferCount = activeOutgoingCount + activeIncomingCount;
  const hasActiveTransfers = activeOutgoingCount > 0;
  const hasActiveUploads = activeIncomingCount > 0;
  const effectiveTheme = resolveTheme(settings.theme);

  const dismissNotification = useCallback((id: number) => {
    setNotifications((prev) => prev.filter((item) => item.id !== id));
  }, []);

  const pushNotification = useCallback(
    (kind: "success" | "info" | "device" | "error", title: string, message: string) => {
      const id = nextNotifIdRef.current++;
      setNotifications((prev) => [...prev.slice(-3), { id, kind, title, message }]);
      window.setTimeout(() => {
        setNotifications((prev) => prev.filter((item) => item.id !== id));
      }, 4200);
    },
    []
  );

  const showToast = useCallback(
    (message: string) => {
      pushNotification("info", "RustDrop", message);
    },
    [pushNotification]
  );

  const notify = useCallback(
    (
      title: string,
      body: string,
      kind: "success" | "info" | "device" | "error" = "success"
    ) => {
      // Render rich in-app notifications instead of black PowerShell dev toasts.
      pushNotification(kind, title, body);
    },
    [pushNotification]
  );

  useEffect(() => {
    const apply = () => {
      document.documentElement.dataset.theme = resolveTheme(settings.theme);
    };
    apply();
    if (settings.theme !== "system") return;
    const mq = window.matchMedia("(prefers-color-scheme: dark)");
    mq.addEventListener("change", apply);
    return () => mq.removeEventListener("change", apply);
  }, [settings.theme]);

  const refreshDevices = useCallback(async () => {
    try {
      const list = await getConnectedDevices();
      if (settings.notifyOnDevice) {
        for (const d of list) {
          if (!notifiedDevicesRef.current.has(d.deviceId)) {
            notifiedDevicesRef.current.add(d.deviceId);
            notify("Device connected", `${d.deviceLabel} paired over Wi-Fi Direct.`, "device");
          }
        }
      }
      setDevices(list);
    } catch {
      // Keep current list visible on transient errors.
    }
  }, [notify, settings.notifyOnDevice]);

  const refreshHistory = useCallback(
    async (override?: HistoryQuery) => {
      try {
        const q = override ?? historyQuery;
        setHistoryPage(await getTransferHistory(q));
      } catch {
        // Keep current history visible.
      }
    },
    [historyQuery]
  );

  const refreshTransfers = useCallback(async () => {
    try {
      const list = await getTransfers();
      let finishedChanged = false;
      for (const t of list) {
        const key = `out:${t.id}:${t.status}`;
        if (t.status === "completed" && !notifiedTransfersRef.current.has(key)) {
          notifiedTransfersRef.current.add(key);
          finishedChanged = true;
          if (settings.notifyOnComplete) {
            notify("Transfer sent", `${t.filename} finished sending to ${t.deviceLabel}.`, "info");
          }
        } else if (t.status === "failed" && !notifiedTransfersRef.current.has(key)) {
          notifiedTransfersRef.current.add(key);
          finishedChanged = true;
          if (settings.notifyOnFail) {
            notify("Transfer failed", `${t.filename} failed to send.`, "error");
          }
        }
      }
      setTransfers(list);
      if (finishedChanged) void refreshHistory();
    } catch {
      // Keep current list visible.
    }
  }, [notify, refreshHistory, settings.notifyOnComplete, settings.notifyOnFail]);

  const refreshUploads = useCallback(async () => {
    try {
      const list = await getIncomingUploads();
      let finishedChanged = false;
      for (const u of list) {
        const key = `in:${u.id}:${u.status}`;
        if (u.status === "completed" && !notifiedTransfersRef.current.has(key)) {
          notifiedTransfersRef.current.add(key);
          finishedChanged = true;
          if (settings.notifyOnComplete) {
            notify("File received", `${u.filename} saved from ${u.deviceLabel}.`, "success");
          }
        } else if (u.status === "failed" && !notifiedTransfersRef.current.has(key)) {
          notifiedTransfersRef.current.add(key);
          finishedChanged = true;
          if (settings.notifyOnFail) {
            notify("Upload failed", `${u.filename} failed to upload.`, "error");
          }
        }
      }
      setUploads(list);
      if (finishedChanged) void refreshHistory();
    } catch {
      // Keep current list visible.
    }
  }, [notify, refreshHistory, settings.notifyOnComplete, settings.notifyOnFail]);

  const refreshRevoked = useCallback(async () => {
    try {
      setRevokedDevices(await listRevokedDevices());
    } catch {
      // Ignore transient errors.
    }
  }, []);

  const refreshAll = useCallback(async () => {
    try {
      const [current, files, tx, dest, incoming, revoked, loadedSettings, storage, snap] =
        await Promise.all([
          getServerStatus(),
          getSharedFiles(),
          getTransfers(),
          getUploadDestination(),
          getIncomingUploads(),
          listRevokedDevices(),
          getSettings(),
          getStorageInfo(),
          getConnectionSnapshot(),
        ]);
      setStatus(current);
      setSharedFiles(files);
      setTransfers(tx);
      setUploadDestState(dest);
      setUploads(incoming);
      setRevokedDevices(revoked);
      setSettings(loadedSettings);
      setStorageInfo(storage);
      setConnSnapshot(snap);
      if (snap.state === "running") {
        try {
          setWifiDirectCreds(await getWifiDirectCredentials());
        } catch {
          setWifiDirectCreds(null);
        }
      } else {
        setWifiDirectCreds(null);
      }
      await refreshHistory();
      if (current.state === "running") {
        await refreshDevices();
      }
      setActionError(null);
    } catch (err) {
      setActionError(formatError(err));
    }
  }, [refreshDevices, refreshHistory]);

  useEffect(() => {
    void refreshAll();
  }, [refreshAll]);

  useEffect(() => {
    if (!isRunning) return;
    void refreshDevices();
    const timer = window.setInterval(() => {
      void refreshDevices();
    }, 2000);
    return () => window.clearInterval(timer);
  }, [isRunning, refreshDevices]);

  useEffect(() => {
    if (!isRunning && !hasActiveTransfers && !hasActiveUploads) return;
    void refreshTransfers();
    void refreshUploads();
    const intervalMs = hasActiveTransfers || hasActiveUploads ? 500 : 1500;
    const timer = window.setInterval(() => {
      void refreshTransfers();
      void refreshUploads();
    }, intervalMs);
    return () => window.clearInterval(timer);
  }, [isRunning, hasActiveTransfers, hasActiveUploads, refreshTransfers, refreshUploads]);

  async function handleStartWifiDirect() {
    setConnBusy(true);
    setConnError(null);
    setActionError(null);
    try {
      let currentStatus = status;
      if (currentStatus?.state !== "running") {
        currentStatus = await startServer(settings.preferredPort);
        setStatus(currentStatus);
      }
      await startWifiDirect();
      const [updatedStatus, snap, creds] = await Promise.all([
        getServerStatus(),
        getConnectionSnapshot(),
        getWifiDirectCredentials(),
      ]);
      setStatus(updatedStatus);
      setConnSnapshot(snap);
      setWifiDirectCreds(creds);
      setDevices([]);
      showToast("Wi-Fi Direct started. Ready to pair.");
    } catch (err) {
      setWifiDirectCreds(null);
      setConnError(formatError(err));
      try {
        await stopWifiDirect();
        const stopped = await stopServer();
        setStatus(stopped);
        setConnSnapshot(await getConnectionSnapshot());
      } catch {
        // Keep original error visible.
      }
    } finally {
      setConnBusy(false);
    }
  }

  async function handleStopWifiDirect() {
    setConnBusy(true);
    setConnError(null);
    setWifiDirectCreds(null);
    try {
      await stopWifiDirect();
      const stopped = await stopServer();
      setStatus(stopped);
      setDevices([]);
      setConnSnapshot(await getConnectionSnapshot());
      await refreshTransfers();
      await refreshUploads();
      showToast("Wi-Fi Direct stopped.");
    } catch (err) {
      setConnError(formatError(err));
    } finally {
      setConnBusy(false);
    }
  }

  async function handleRestartServer(port: number) {
    setConnBusy(true);
    try {
      const next = await restartServer(port);
      setStatus(next);
      setConnSnapshot(await getConnectionSnapshot());
      setActionError(null);
      showToast(`Server restarted on port ${next.port}.`);
    } catch (err) {
      setActionError(formatError(err));
    } finally {
      setConnBusy(false);
    }
  }

  const handleAddFiles = useCallback(
    async (paths: string[]) => {
      try {
        setSharedFiles(await addSharedFiles(paths));
        setActionError(null);
        pushNotification(
          "info",
          "Files ready to send",
          paths.length === 1 ? "Added 1 file to send." : `Added ${paths.length} files to send.`
        );
      } catch (err) {
        setActionError(formatError(err));
      }
    },
    [pushNotification]
  );

  useEffect(() => {
    let unlisten: (() => void) | null = null;
    void getCurrentWebview()
      .onDragDropEvent((event) => {
        if (event.payload.type === "enter" || event.payload.type === "over") {
          setIsDraggingFiles(true);
        } else if (event.payload.type === "leave") {
          setIsDraggingFiles(false);
        } else if (event.payload.type === "drop") {
          setIsDraggingFiles(false);
          const dropped = event.payload.paths;
          if (dropped.length > 0) {
            setActivePage("send");
            void handleAddFiles(dropped);
          }
        }
      })
      .then((fn) => {
        unlisten = fn;
      })
      .catch(() => {
        // Ignore if drag-drop listener is unavailable.
      });
    return () => {
      if (unlisten) unlisten();
    };
  }, [handleAddFiles]);

  async function handleRemoveFile(id: string) {
    try {
      setSharedFiles(await removeSharedFile(id));
    } catch (err) {
      setActionError(formatError(err));
    }
  }

  async function handleClearFiles() {
    try {
      await clearSharedFiles();
      setSharedFiles([]);
      showToast("Cleared selected files.");
    } catch (err) {
      setActionError(formatError(err));
    }
  }

  async function handleCancelTransfer(transferId: string) {
    try {
      await cancelTransfer(transferId);
      await refreshTransfers();
      showToast("Transfer cancelled.");
    } catch (err) {
      setActionError(formatError(err));
    }
  }

  async function handleSelectDestination(path: string) {
    try {
      setUploadDestState(await setUploadDestination(path));
      setStorageInfo(await getStorageInfo());
      setActionError(null);
      showToast("Destination folder updated.");
    } catch (err) {
      setActionError(formatError(err));
    }
  }

  async function handleCancelUpload(uploadId: string) {
    try {
      await cancelIncomingUpload(uploadId);
      await refreshUploads();
      showToast("Upload cancelled.");
    } catch (err) {
      setActionError(formatError(err));
    }
  }

  async function handleHistoryQueryChange(next: HistoryQuery) {
    setHistoryQuery(next);
    await refreshHistory(next);
  }

  async function handleDeleteHistory(ids: string[]) {
    try {
      await deleteHistoryRecords(ids);
      await refreshHistory();
      showToast(`Deleted ${ids.length} history record${ids.length === 1 ? "" : "s"}.`);
    } catch (err) {
      setActionError(formatError(err));
    }
  }

  async function handleClearAllHistory() {
    try {
      await clearAllHistory();
      await refreshHistory({ ...historyQuery, offset: 0 });
      showToast("Transfer history cleared.");
    } catch (err) {
      setActionError(formatError(err));
    }
  }

  async function handleDisconnectDevice(deviceId: string) {
    try {
      await disconnectDevice(deviceId);
      await refreshDevices();
      await refreshHistory();
      showToast("Device disconnected.");
    } catch (err) {
      setActionError(formatError(err));
    }
  }

  async function handleRevokeDevice(deviceId: string) {
    try {
      await revokeDevice(deviceId);
      await refreshDevices();
      await refreshRevoked();
      await refreshHistory();
      showToast("Device access revoked.");
    } catch (err) {
      setActionError(formatError(err));
    }
  }

  async function handleUnrevokeDevice(deviceId: string) {
    try {
      await unrevokeDevice(deviceId);
      await refreshRevoked();
      showToast("Device allowed again.");
    } catch (err) {
      setActionError(formatError(err));
    }
  }

  async function handleSaveSettings(next: AppSettings) {
    setSavingSettings(true);
    try {
      setSettings(await saveSettings(next));
      setStorageInfo(await getStorageInfo());
      setUploadDestState(await getUploadDestination());
      setActionError(null);
      showToast("Settings saved.");
    } catch (err) {
      setActionError(formatError(err));
    } finally {
      setSavingSettings(false);
    }
  }

  async function handleToggleThemeQuick() {
    const nextTheme: ThemePreference = effectiveTheme === "dark" ? "light" : "dark";
    await handleSaveSettings({ ...settings, theme: nextTheme });
  }

  async function handleOpenDestination() {
    try {
      await openDestinationFolder();
    } catch (err) {
      setActionError(formatError(err));
    }
  }

  async function handleOpenReceivedFile(filename: string) {
    try {
      await openReceivedFile(filename);
    } catch (err) {
      pushNotification("error", "Cannot open file", formatError(err));
    }
  }

  async function handleRevealReceivedFile(filename: string) {
    try {
      await revealReceivedFile(filename);
    } catch (err) {
      pushNotification("error", "Cannot locate file", formatError(err));
    }
  }

  const pairingUrl =
    isWifiDirectActive && connSnapshot?.ip && status?.pairingToken
      ? `http://${connSnapshot.ip}:${status.port}/connect#token=${status.pairingToken}`
      : null;

  return (
    <div className="shell">
      <Sidebar
        activePage={activePage}
        collapsed={sidebarCollapsed}
        isConnected={isConnected}
        isWifiDirectActive={isWifiDirectActive}
        connBusy={connBusy}
        connError={connError}
        activeTransferCount={activeTransferCount}
        connectedDeviceCount={devices.length}
        onSelectPage={setActivePage}
        onToggleCollapse={() => setSidebarCollapsed((c) => !c)}
        onOpenConnect={() => setConnectOpen(true)}
      />

      <div className="workspace">
        <header className="topbar">
          <div className="topbar__left">
            <h1 className="topbar__title">{PAGE_TITLES[activePage]}</h1>
          </div>
          <div className="topbar__actions">
            <button
              type="button"
              className="btn btn--secondary btn--sm"
              onClick={() => setConnectOpen(true)}
            >
              <QrCode size={14} />
              {isWifiDirectActive ? "Connection QR" : "Connect"}
            </button>
            <button
              type="button"
              className="icon-btn"
              onClick={() => void handleToggleThemeQuick()}
              title={`Switch to ${effectiveTheme === "dark" ? "light" : "dark"} theme`}
              aria-label={`Switch to ${effectiveTheme === "dark" ? "light" : "dark"} theme`}
            >
              {effectiveTheme === "dark" ? <Sun size={17} /> : <Moon size={17} />}
            </button>
          </div>
        </header>

        <main className="page-scroll">
          {actionError && (
            <div className="page-container" style={{ marginBottom: 16 }}>
              <div
                className="alert alert--error"
                role="alert"
                style={{
                  display: "flex",
                  alignItems: "center",
                  justifyContent: "space-between",
                  gap: 10,
                }}
              >
                <span>{actionError}</span>
                <button
                  type="button"
                  className="icon-btn"
                  aria-label="Dismiss error"
                  onClick={() => setActionError(null)}
                >
                  <X size={15} />
                </button>
              </div>
            </div>
          )}

          {activePage === "overview" && (
            <OverviewPage
              isWifiDirectActive={isWifiDirectActive}
              devices={devices}
              transfers={transfers}
              uploads={uploads}
              recentHistory={historyPage.items}
              onNavigate={setActivePage}
              onOpenConnect={() => setConnectOpen(true)}
            />
          )}

          {activePage === "send" && (
            <SendFilesPage
              files={sharedFiles}
              transfers={transfers}
              isConnected={isConnected}
              isDragging={isDraggingFiles}
              onAddPaths={(paths) => void handleAddFiles(paths)}
              onRemoveFile={(id) => void handleRemoveFile(id)}
              onClearAll={() => void handleClearFiles()}
              onCancelTransfer={(id) => void handleCancelTransfer(id)}
              onOpenConnect={() => setConnectOpen(true)}
            />
          )}

          {activePage === "receive" && (
            <ReceiveFilesPage
              destination={uploadDestination}
              devices={devices}
              uploads={uploads}
              onSelectDestination={(path) => void handleSelectDestination(path)}
              onOpenDestination={() => void handleOpenDestination()}
              onOpenReceivedFile={(name) => void handleOpenReceivedFile(name)}
              onRevealReceivedFile={(name) => void handleRevealReceivedFile(name)}
              onCancelUpload={(id) => void handleCancelUpload(id)}
              onOpenConnect={() => setConnectOpen(true)}
            />
          )}

          {activePage === "transfers" && (
            <TransfersPage
              page={historyPage}
              query={historyQuery}
              transfers={transfers}
              uploads={uploads}
              onQueryChange={(next) => void handleHistoryQueryChange(next)}
              onDeleteSelected={(ids) => void handleDeleteHistory(ids)}
              onClearAll={() => void handleClearAllHistory()}
              onRefresh={() => void refreshHistory()}
              onOpenReceivedFile={(name) => void handleOpenReceivedFile(name)}
              onRevealReceivedFile={(name) => void handleRevealReceivedFile(name)}
              onCancelTransfer={(id) => void handleCancelTransfer(id)}
              onCancelUpload={(id) => void handleCancelUpload(id)}
            />
          )}

          {activePage === "devices" && (
            <DevicesPage
              devices={devices}
              revokedDevices={revokedDevices}
              isWifiDirectActive={isWifiDirectActive}
              onRefresh={() => void refreshDevices()}
              onDisconnect={(id) => void handleDisconnectDevice(id)}
              onRevoke={(id) => void handleRevokeDevice(id)}
              onUnrevoke={(id) => void handleUnrevokeDevice(id)}
              onOpenConnect={() => setConnectOpen(true)}
            />
          )}

          {activePage === "settings" && (
            <SettingsPage
              settings={settings}
              storageInfo={storageInfo}
              isRunning={isRunning}
              saving={savingSettings}
              onSave={(next) => void handleSaveSettings(next)}
              onRestartServer={(port) => void handleRestartServer(port)}
              onOpenDestination={() => void handleOpenDestination()}
              onOpenConnect={() => setConnectOpen(true)}
            />
          )}

          {activePage === "about" && <AboutPage onOpenConnect={() => setConnectOpen(true)} />}
        </main>
      </div>

      <ConnectModal
        open={connectOpen}
        isWifiDirectActive={isWifiDirectActive}
        snapshot={connSnapshot}
        credentials={wifiDirectCreds}
        pairingUrl={pairingUrl}
        devices={devices}
        hasActiveTransfers={hasActiveTransfers || hasActiveUploads}
        busy={connBusy}
        error={connError}
        onStart={() => void handleStartWifiDirect()}
        onStop={() => void handleStopWifiDirect()}
        onClose={() => setConnectOpen(false)}
      />

      {notifications.length > 0 && (
        <div className="notif-stack" role="status" aria-live="polite">
          {notifications.map((n) => (
            <div key={n.id} className={`notif-card notif-card--${n.kind}`}>
              <div className="notif-icon" aria-hidden="true">
                {n.kind === "success" ? (
                  <CheckCircle2 size={17} />
                ) : n.kind === "device" ? (
                  <Smartphone size={17} />
                ) : n.kind === "error" ? (
                  <AlertCircle size={17} />
                ) : (
                  <Info size={17} />
                )}
              </div>
              <div className="notif-body">
                <div className="notif-title">{n.title}</div>
                <div className="notif-message">{n.message}</div>
              </div>
              <button
                type="button"
                className="icon-btn"
                style={{ width: 24, height: 24 }}
                aria-label="Dismiss notification"
                onClick={() => dismissNotification(n.id)}
              >
                <X size={14} />
              </button>
            </div>
          ))}
        </div>
      )}
    </div>
  );
}
