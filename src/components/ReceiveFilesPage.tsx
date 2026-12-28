import { ArrowDownToLine, ExternalLink, FolderOpen, Smartphone } from "lucide-react";
import { open } from "@tauri-apps/plugin-dialog";
import type { ConnectedDeviceInfo, UploadRecord } from "../types";
import { formatBytes, formatDisplayPath, formatDuration } from "../utils/format";

interface ReceiveFilesPageProps {
  destination: string | null;
  devices: ConnectedDeviceInfo[];
  uploads: UploadRecord[];
  onSelectDestination: (path: string) => void;
  onOpenDestination: () => void;
  onOpenReceivedFile: (filename: string) => void;
  onRevealReceivedFile: (filename: string) => void;
  onCancelUpload: (id: string) => void;
  onOpenConnect: () => void;
}

export function ReceiveFilesPage({
  destination,
  devices,
  uploads,
  onSelectDestination,
  onOpenDestination,
  onOpenReceivedFile,
  onRevealReceivedFile,
  onCancelUpload,
  onOpenConnect,
}: ReceiveFilesPageProps) {
  const activeUploads = uploads.filter((u) => u.status === "active");
  const completedUploads = uploads.filter((u) => u.status === "completed");
  const primaryDevice = devices[0] ?? null;

  async function handlePickFolder() {
    const selected = await open({
      multiple: false,
      directory: true,
      title: "Select destination folder for received files",
    });
    if (typeof selected === "string" && selected.length > 0) {
      onSelectDestination(selected);
    }
  }

  return (
    <div className="page-container">
      <section className="hero-banner hero-banner--receive">
        <div>
          <h2 className="hero-banner__title">Receive Files</h2>
          <p className="hero-banner__sub">
            Files sent from your Android phone are saved directly to your chosen folder.
          </p>
        </div>
        <div className="btn-row">
          <button
            type="button"
            className="btn btn--hero"
            onClick={() => void handlePickFolder()}
          >
            <FolderOpen size={15} />
            {destination ? "Change Folder" : "Choose Folder"}
          </button>
          {destination && (
            <button type="button" className="btn btn--hero-ghost" onClick={onOpenDestination}>
              <ExternalLink size={15} />
              Open Folder
            </button>
          )}
        </div>
      </section>

      {/* Connected phone & destination status */}
      <section className="card card--accent-emerald">
        <div className="settings-group">
          <div className="settings-row">
            <div className="list-row__main">
              <div
                className="file-icon-box"
                style={
                  primaryDevice
                    ? { background: "var(--success-soft)", color: "var(--success)" }
                    : undefined
                }
              >
                <Smartphone size={17} />
              </div>
              <div>
                <div className="row-title">
                  {primaryDevice ? primaryDevice.deviceLabel : "Waiting for phone connection"}
                </div>
                <div className="row-meta">
                  {primaryDevice
                    ? "Open “Send Files to PC” on your phone to start uploading."
                    : "Connect your Android phone to receive incoming files."}
                </div>
              </div>
            </div>
            {primaryDevice ? (
              <span className="pill pill--success">Ready</span>
            ) : (
              <button type="button" className="btn btn--primary btn--sm" onClick={onOpenConnect}>
                Connect Phone
              </button>
            )}
          </div>

          <div className="settings-row">
            <div className="list-row__main">
              <div className="file-icon-box">
                <FolderOpen size={17} />
              </div>
              <div style={{ minWidth: 0 }}>
                <div className="row-title">Destination Folder</div>
                <div className="row-meta mono" style={{ wordBreak: "break-all" }}>
                  {destination ? formatDisplayPath(destination) : "No destination folder selected yet"}
                </div>
              </div>
            </div>
          </div>
        </div>
      </section>

      {!destination && (
        <div className="alert alert--warning" role="status">
          Please choose a destination folder before uploading files from your Android phone.
        </div>
      )}

      {/* Active incoming transfers */}
      <section className="card card--accent-teal">
        <div className="card-head">
          <div>
            <h3 className="card-title">Incoming Transfers</h3>
            <p className="card-subtitle">
              {activeUploads.length === 0
                ? "No files uploading right now"
                : `${activeUploads.length} upload${activeUploads.length === 1 ? "" : "s"} in progress`}
            </p>
          </div>
        </div>

        {activeUploads.length === 0 ? (
          <div className="empty-box" style={{ padding: "28px 16px" }}>
            <div className="empty-box__icon">
              <ArrowDownToLine size={20} />
            </div>
            <p className="empty-box__title">Ready to receive</p>
            <p className="empty-box__sub">
              When your phone sends photos, videos, or documents, live progress will appear here.
            </p>
          </div>
        ) : (
          <div className="list">
            {activeUploads.map((u) => {
              const pct =
                u.totalBytes > 0
                  ? Math.min(100, Math.round((u.bytesReceived / u.totalBytes) * 100))
                  : 0;
              return (
                <div key={u.id} className="transfer-item">
                  <div className="transfer-item__top">
                    <div style={{ minWidth: 0 }}>
                      <div className="row-title">{u.filename}</div>
                      <div className="row-meta">From {u.deviceLabel}</div>
                    </div>
                    <div className="btn-row">
                      <span className="pill pill--success">{pct}%</span>
                      <button
                        type="button"
                        className="btn btn--danger-ghost btn--sm"
                        onClick={() => onCancelUpload(u.id)}
                      >
                        Cancel
                      </button>
                    </div>
                  </div>
                  <div className="progress-track">
                    <div
                      className="progress-fill progress-fill--success"
                      style={{ width: `${pct}%` }}
                    />
                  </div>
                  <div className="transfer-item__foot">
                    <span>
                      {formatBytes(u.bytesReceived)} / {formatBytes(u.totalBytes)}
                    </span>
                    <span>
                      {formatBytes(u.speedBytesPerSec)}/s · {formatDuration(u.elapsedMs)}
                    </span>
                  </div>
                </div>
              );
            })}
          </div>
        )}
      </section>

      {completedUploads.length > 0 && (
        <section className="card card--accent-emerald">
          <div className="card-head">
            <div>
              <h3 className="card-title">Received Files</h3>
              <p className="card-subtitle">
                {completedUploads.length} file{completedUploads.length === 1 ? "" : "s"} saved in
                this session
              </p>
            </div>
          </div>
          <ul className="list">
            {completedUploads.map((u) => (
              <li key={u.id} className="list-row">
                <div className="list-row__main">
                  <div className="file-icon-box file-icon-box--other">
                    <ArrowDownToLine size={16} />
                  </div>
                  <div style={{ minWidth: 0 }}>
                    <div className="row-title">{u.filename}</div>
                    <div className="row-meta">
                      {formatBytes(u.totalBytes)} · From {u.deviceLabel}
                    </div>
                  </div>
                </div>
                <div className="btn-row">
                  <button
                    type="button"
                    className="btn btn--primary btn--sm"
                    onClick={() => onOpenReceivedFile(u.filename)}
                  >
                    <ExternalLink size={13} />
                    Open
                  </button>
                  <button
                    type="button"
                    className="btn btn--secondary btn--sm"
                    onClick={() => onRevealReceivedFile(u.filename)}
                  >
                    <FolderOpen size={13} />
                    Folder
                  </button>
                </div>
              </li>
            ))}
          </ul>
        </section>
      )}
    </div>
  );
}
