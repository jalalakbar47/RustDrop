import { QrCode, RefreshCw, ShieldBan, Smartphone, Unplug } from "lucide-react";
import type { ConnectedDeviceInfo } from "../types";
import { formatRelativeSeconds } from "../utils/format";

interface DevicesPageProps {
  devices: ConnectedDeviceInfo[];
  revokedDevices: string[];
  isWifiDirectActive: boolean;
  onRefresh: () => void;
  onDisconnect: (deviceId: string) => void;
  onRevoke: (deviceId: string) => void;
  onUnrevoke: (deviceId: string) => void;
  onOpenConnect: () => void;
}

export function DevicesPage({
  devices,
  revokedDevices,
  isWifiDirectActive,
  onRefresh,
  onDisconnect,
  onRevoke,
  onUnrevoke,
  onOpenConnect,
}: DevicesPageProps) {
  return (
    <div className="page-container">
      <section className="hero-banner hero-banner--devices">
        <div>
          <h2 className="hero-banner__title">Connected Devices</h2>
          <p className="hero-banner__sub">
            Manage paired Android phones and revoke access whenever needed.
          </p>
        </div>
        <div className="btn-row">
          <button type="button" className="btn btn--hero-ghost btn--sm" onClick={onRefresh}>
            <RefreshCw size={14} />
            Refresh
          </button>
          <button type="button" className="btn btn--hero btn--sm" onClick={onOpenConnect}>
            <QrCode size={14} />
            {isWifiDirectActive ? "Pairing QR" : "Connect Phone"}
          </button>
        </div>
      </section>

      <section className="card card--accent-pink">
        <div className="card-head">
          <div>
            <h3 className="card-title">Paired Phones</h3>
            <p className="card-subtitle">
              {devices.length === 0
                ? "No devices currently paired"
                : `${devices.length} active device${devices.length === 1 ? "" : "s"}`}
            </p>
          </div>
        </div>

        {devices.length === 0 ? (
          <div className="empty-box" style={{ padding: "28px 16px" }}>
            <div className="empty-box__icon">
              <Smartphone size={20} />
            </div>
            <p className="empty-box__title">No phone paired</p>
            <p className="empty-box__sub">
              {isWifiDirectActive
                ? "Scan the Step 1 and Step 2 QR codes to pair your Android phone."
                : "Start Wi-Fi Direct and scan the QR code with your Android camera."}
            </p>
            <button
              type="button"
              className="btn btn--primary btn--sm"
              style={{ marginTop: 6 }}
              onClick={onOpenConnect}
            >
              <QrCode size={14} />
              {isWifiDirectActive ? "Show QR Codes" : "Connect Phone"}
            </button>
          </div>
        ) : (
          <ul className="list">
            {devices.map((device) => (
              <li key={device.deviceId} className="list-row">
                <div className="list-row__main">
                  <div
                    className="file-icon-box"
                    style={{ background: "var(--success-soft)", color: "var(--success)" }}
                  >
                    <Smartphone size={17} />
                  </div>
                  <div style={{ minWidth: 0 }}>
                    <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
                      <span className="row-title">{device.deviceLabel}</span>
                      <span className="pill pill--success">{device.status}</span>
                    </div>
                    <div className="row-meta">
                      Last active {formatRelativeSeconds(device.secondsSinceSeen)} · ID{" "}
                      <span className="mono">{device.deviceId.slice(0, 8)}</span>
                    </div>
                  </div>
                </div>
                <div className="btn-row">
                  <button
                    type="button"
                    className="btn btn--secondary btn--sm"
                    onClick={() => onDisconnect(device.deviceId)}
                  >
                    <Unplug size={14} />
                    Disconnect
                  </button>
                  <button
                    type="button"
                    className="btn btn--danger-ghost btn--sm"
                    onClick={() => onRevoke(device.deviceId)}
                  >
                    <ShieldBan size={14} />
                    Revoke
                  </button>
                </div>
              </li>
            ))}
          </ul>
        )}
      </section>

      {revokedDevices.length > 0 && (
        <section className="card">
          <div className="card-head">
            <div>
              <h3 className="card-title">Revoked Devices</h3>
              <p className="card-subtitle">
                Revoked phones cannot access transfers until you allow them again.
              </p>
            </div>
          </div>
          <ul className="list">
            {revokedDevices.map((id) => (
              <li key={id} className="list-row">
                <div className="list-row__main">
                  <div className="file-icon-box" style={{ color: "var(--error)" }}>
                    <ShieldBan size={16} />
                  </div>
                  <div>
                    <div className="row-title mono">{id.slice(0, 12)}…</div>
                    <div className="row-meta">Access revoked</div>
                  </div>
                </div>
                <button
                  type="button"
                  className="btn btn--secondary btn--sm"
                  onClick={() => onUnrevoke(id)}
                >
                  Allow Again
                </button>
              </li>
            ))}
          </ul>
        </section>
      )}
    </div>
  );
}
