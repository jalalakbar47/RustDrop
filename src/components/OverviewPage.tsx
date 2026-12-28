import {
  ArrowDownLeft,
  ArrowDownToLine,
  ArrowRight,
  ArrowUpFromLine,
  ArrowUpRight,
  QrCode,
  Smartphone,
  Wifi,
} from "lucide-react";
import type {
  ConnectedDeviceInfo,
  HistoryRecord,
  TransferRecord,
  UploadRecord,
} from "../types";
import { formatBytes, formatDateTime, formatDuration } from "../utils/format";
import type { NavPage } from "./Sidebar";

interface OverviewPageProps {
  isWifiDirectActive: boolean;
  devices: ConnectedDeviceInfo[];
  transfers: TransferRecord[];
  uploads: UploadRecord[];
  recentHistory: HistoryRecord[];
  onNavigate: (page: NavPage) => void;
  onOpenConnect: () => void;
}

function statusPillClass(status: string): string {
  if (status === "completed") return "pill--success";
  if (status === "active") return "pill--primary";
  if (status === "failed") return "pill--error";
  return "pill--neutral";
}

export function OverviewPage({
  isWifiDirectActive,
  devices,
  transfers,
  uploads,
  recentHistory,
  onNavigate,
  onOpenConnect,
}: OverviewPageProps) {
  const activeOutgoing = transfers.filter((t) => t.status === "active");
  const activeIncoming = uploads.filter((u) => u.status === "active");
  const hasActive = activeOutgoing.length > 0 || activeIncoming.length > 0;
  const primaryDevice = devices[0] ?? null;

  return (
    <div className="page-container">
      {/* Hero welcome banner */}
      <section className="hero-banner">
        <div>
          <h2 className="hero-banner__title">Welcome to RustDrop</h2>
          <p className="hero-banner__sub">
            Fast, colorful, private file sharing between Windows and Android over Wi-Fi Direct.
          </p>
        </div>
        <button type="button" className="btn btn--hero" onClick={onOpenConnect}>
          <QrCode size={16} />
          {isWifiDirectActive ? "View Connection QR" : "Connect Phone"}
        </button>
      </section>

      {/* Connection status card */}
      <section className="card">
        {primaryDevice ? (
          <div
            style={{
              display: "flex",
              alignItems: "center",
              justifyContent: "space-between",
              gap: 14,
              flexWrap: "wrap",
            }}
          >
            <div className="list-row__main">
              <div
                className="action-card__icon"
                style={{ background: "var(--success-soft)", color: "var(--success)" }}
              >
                <Smartphone size={22} />
              </div>
              <div>
                <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
                  <span style={{ fontSize: 15, fontWeight: 650 }}>{primaryDevice.deviceLabel}</span>
                  <span className="pill pill--success">Connected</span>
                </div>
                <div className="row-meta" style={{ marginTop: 2 }}>
                  {devices.length > 1
                    ? `${devices.length} devices paired · Ready to transfer files`
                    : "Paired over Wi-Fi Direct · Ready to transfer files"}
                </div>
              </div>
            </div>
            <button
              type="button"
              className="btn btn--secondary btn--sm"
              onClick={() => onNavigate("devices")}
            >
              Manage Devices
            </button>
          </div>
        ) : isWifiDirectActive ? (
          <div
            style={{
              display: "flex",
              alignItems: "center",
              justifyContent: "space-between",
              gap: 14,
              flexWrap: "wrap",
            }}
          >
            <div className="list-row__main">
              <div className="action-card__icon">
                <Wifi size={22} />
              </div>
              <div>
                <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
                  <span style={{ fontSize: 15, fontWeight: 650 }}>Waiting for your phone</span>
                  <span className="pill pill--primary">Wi-Fi Direct Active</span>
                </div>
                <div className="row-meta" style={{ marginTop: 2 }}>
                  Open the connection QR codes and scan Step 1, then Step 2 on Android.
                </div>
              </div>
            </div>
            <button type="button" className="btn btn--primary btn--sm" onClick={onOpenConnect}>
              Show QR Codes
            </button>
          </div>
        ) : (
          <div
            style={{
              display: "flex",
              alignItems: "center",
              justifyContent: "space-between",
              gap: 14,
              flexWrap: "wrap",
            }}
          >
            <div className="list-row__main">
              <div
                className="action-card__icon"
                style={{ background: "var(--surface-hover)", color: "var(--text-muted)" }}
              >
                <Smartphone size={22} />
              </div>
              <div>
                <div style={{ fontSize: 15, fontWeight: 650 }}>No phone connected</div>
                <div className="row-meta" style={{ marginTop: 2 }}>
                  Click Connect Phone to start Wi-Fi Direct and scan the QR code from Android.
                </div>
              </div>
            </div>
            <button type="button" className="btn btn--primary btn--sm" onClick={onOpenConnect}>
              Connect Phone
            </button>
          </div>
        )}
      </section>

      {/* Primary actions */}
      <section className="action-grid" aria-label="Primary transfer actions">
        <button type="button" className="action-card" onClick={() => onNavigate("send")}>
          <div className="action-card__icon">
            <ArrowUpFromLine size={22} />
          </div>
          <div style={{ minWidth: 0, flex: 1 }}>
            <div className="action-card__title">Send Files</div>
            <div className="action-card__desc">Share files from this PC to your Android phone</div>
          </div>
          <ArrowRight size={17} style={{ color: "var(--text-muted)", flexShrink: 0 }} />
        </button>

        <button type="button" className="action-card" onClick={() => onNavigate("receive")}>
          <div className="action-card__icon action-card__icon--receive">
            <ArrowDownToLine size={22} />
          </div>
          <div style={{ minWidth: 0, flex: 1 }}>
            <div className="action-card__title">Receive Files</div>
            <div className="action-card__desc">Choose a folder and accept files from Android</div>
          </div>
          <ArrowRight size={17} style={{ color: "var(--text-muted)", flexShrink: 0 }} />
        </button>
      </section>

      {/* Active transfers */}
      {hasActive && (
        <section className="card">
          <div className="card-head">
            <div>
              <h3 className="card-title">Active Transfers</h3>
              <p className="card-subtitle">
                {activeOutgoing.length + activeIncoming.length} in progress
              </p>
            </div>
            <button
              type="button"
              className="btn btn--ghost btn--sm"
              onClick={() => onNavigate("transfers")}
            >
              View All
            </button>
          </div>
          <div className="list">
            {activeOutgoing.map((t) => {
              const doneBytes = t.clientBytesReceived ?? t.serverBytesSent;
              const pct =
                t.totalBytes > 0 ? Math.min(100, Math.round((doneBytes / t.totalBytes) * 100)) : 0;
              return (
                <div key={`out-${t.id}`} className="transfer-item">
                  <div className="transfer-item__top">
                    <div className="list-row__main">
                      <ArrowUpRight size={16} style={{ color: "var(--primary)", flexShrink: 0 }} />
                      <div style={{ minWidth: 0 }}>
                        <div className="row-title">{t.filename}</div>
                        <div className="row-meta">Sending to {t.deviceLabel}</div>
                      </div>
                    </div>
                    <span className="pill pill--primary">{pct}%</span>
                  </div>
                  <div className="progress-track">
                    <div className="progress-fill" style={{ width: `${pct}%` }} />
                  </div>
                  <div className="transfer-item__foot">
                    <span>
                      {formatBytes(doneBytes)} / {formatBytes(t.totalBytes)}
                    </span>
                    <span>
                      {formatBytes(t.speedBytesPerSec)}/s · {formatDuration(t.elapsedMs)}
                    </span>
                  </div>
                </div>
              );
            })}
            {activeIncoming.map((u) => {
              const pct =
                u.totalBytes > 0
                  ? Math.min(100, Math.round((u.bytesReceived / u.totalBytes) * 100))
                  : 0;
              return (
                <div key={`in-${u.id}`} className="transfer-item">
                  <div className="transfer-item__top">
                    <div className="list-row__main">
                      <ArrowDownLeft size={16} style={{ color: "var(--success)", flexShrink: 0 }} />
                      <div style={{ minWidth: 0 }}>
                        <div className="row-title">{u.filename}</div>
                        <div className="row-meta">Receiving from {u.deviceLabel}</div>
                      </div>
                    </div>
                    <span className="pill pill--success">{pct}%</span>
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
        </section>
      )}

      {/* Recent transfers */}
      <section className="card">
        <div className="card-head">
          <div>
            <h3 className="card-title">Recent Transfers</h3>
            <p className="card-subtitle">Your latest sent and received files</p>
          </div>
          {recentHistory.length > 0 && (
            <button
              type="button"
              className="btn btn--ghost btn--sm"
              onClick={() => onNavigate("transfers")}
            >
              See History
            </button>
          )}
        </div>

        {recentHistory.length === 0 ? (
          <div className="empty-box" style={{ padding: "24px 12px" }}>
            <p className="empty-box__title">No transfers yet</p>
            <p className="empty-box__sub">
              Once you send or receive a file, it will show up here for quick reference.
            </p>
          </div>
        ) : (
          <ul className="list">
            {recentHistory.slice(0, 5).map((item) => (
              <li key={item.id} className="list-row">
                <div className="list-row__main">
                  <div className="file-icon-box">
                    {item.direction === "outgoing" ? (
                      <ArrowUpRight size={16} />
                    ) : (
                      <ArrowDownLeft size={16} style={{ color: "var(--success)" }} />
                    )}
                  </div>
                  <div style={{ minWidth: 0 }}>
                    <div className="row-title">{item.filename}</div>
                    <div className="row-meta">
                      {item.direction === "outgoing" ? "Sent" : "Received"} ·{" "}
                      {formatBytes(item.fileSize)} · {item.deviceName} ·{" "}
                      {formatDateTime(item.startedAtMs)}
                    </div>
                  </div>
                </div>
                <span className={`pill ${statusPillClass(item.status)}`}>{item.status}</span>
              </li>
            ))}
          </ul>
        )}
      </section>
    </div>
  );
}
