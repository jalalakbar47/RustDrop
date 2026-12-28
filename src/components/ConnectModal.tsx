import { useEffect, useRef, useState } from "react";
import {
  Check,
  CheckCircle2,
  Copy,
  Eye,
  EyeOff,
  Loader2,
  RefreshCw,
  Smartphone,
  Wifi,
  WifiOff,
  X,
} from "lucide-react";
import { QRCodeSVG } from "qrcode.react";
import type { ConnectedDeviceInfo, ConnectionSnapshot, WifiDirectCredentials } from "../types";
import { buildWifiQrPayload } from "../utils/wifiQr";

interface ConnectModalProps {
  open: boolean;
  isWifiDirectActive: boolean;
  snapshot: ConnectionSnapshot | null;
  credentials: WifiDirectCredentials | null;
  pairingUrl: string | null;
  devices: ConnectedDeviceInfo[];
  hasActiveTransfers: boolean;
  busy: boolean;
  error: string | null;
  onStart: () => void;
  onStop: () => void;
  onClose: () => void;
}

export function ConnectModal({
  open,
  isWifiDirectActive,
  snapshot,
  credentials,
  pairingUrl,
  devices,
  hasActiveTransfers,
  busy,
  error,
  onStart,
  onStop,
  onClose,
}: ConnectModalProps) {
  const [showPassword, setShowPassword] = useState(false);
  const [copiedKey, setCopiedKey] = useState<string | null>(null);
  const [confirmStop, setConfirmStop] = useState(false);
  const prevDeviceCountRef = useRef<number>(devices.length);

  useEffect(() => {
    if (!open) {
      setShowPassword(false);
      setConfirmStop(false);
      prevDeviceCountRef.current = devices.length;
      return;
    }
    const prev = prevDeviceCountRef.current;
    prevDeviceCountRef.current = devices.length;
    if (prev === 0 && devices.length > 0) {
      const timer = window.setTimeout(() => {
        onClose();
      }, 900);
      return () => window.clearTimeout(timer);
    }
  }, [open, devices.length, onClose]);

  useEffect(() => {
    if (!open) return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [open, onClose]);

  if (!open) return null;

  const wifiPayload = credentials
    ? buildWifiQrPayload(credentials.ssid, credentials.passphrase)
    : null;

  async function copyText(key: string, value: string) {
    try {
      await navigator.clipboard.writeText(value);
      setCopiedKey(key);
      window.setTimeout(() => {
        setCopiedKey((prev) => (prev === key ? null : prev));
      }, 1800);
    } catch {
      // Clipboard may be unavailable in restricted contexts.
    }
  }

  function handleStopClick() {
    if (hasActiveTransfers && !confirmStop) {
      setConfirmStop(true);
      return;
    }
    setConfirmStop(false);
    onStop();
  }

  return (
    <div
      className="modal-backdrop"
      role="dialog"
      aria-modal="true"
      aria-labelledby="connect-modal-title"
      onClick={onClose}
    >
      <div className="modal" onClick={(e) => e.stopPropagation()}>
        <div className="modal-head">
          <div>
            <h2 id="connect-modal-title">Connect Android Phone</h2>
            <p>
              Pair your phone directly with this PC over Wi-Fi Direct — no router or internet
              needed.
            </p>
          </div>
          <button type="button" className="icon-btn" onClick={onClose} aria-label="Close modal">
            <X size={18} />
          </button>
        </div>

        <div className="modal-body">

        {error && (
          <div className="alert alert--error" role="alert" style={{ marginBottom: 14 }}>
            {error}
          </div>
        )}

        {confirmStop && (
          <div className="alert alert--warning" role="alert" style={{ marginBottom: 14 }}>
            <div
              style={{
                display: "flex",
                alignItems: "center",
                justifyContent: "space-between",
                gap: 12,
                flexWrap: "wrap",
              }}
            >
              <span>Transfers are currently active. Stop Wi-Fi Direct anyway?</span>
              <div className="btn-row">
                <button
                  type="button"
                  className="btn btn--danger-ghost btn--sm"
                  onClick={handleStopClick}
                >
                  Stop Anyway
                </button>
                <button
                  type="button"
                  className="btn btn--ghost btn--sm"
                  onClick={() => setConfirmStop(false)}
                >
                  Cancel
                </button>
              </div>
            </div>
          </div>
        )}

        {!isWifiDirectActive ? (
          <div className="empty-box" style={{ padding: "28px 16px" }}>
            <div className="empty-box__icon" style={{ width: 52, height: 52 }}>
              {busy ? (
                <Loader2 size={24} className="spin" />
              ) : error ? (
                <WifiOff size={24} />
              ) : (
                <Wifi size={24} />
              )}
            </div>
            <h3 className="empty-box__title">
              {busy
                ? "Starting Wi-Fi Direct…"
                : error
                  ? "Could not start Wi-Fi Direct"
                  : "Start a private Wi-Fi Direct link"}
            </h3>
            <p className="empty-box__sub">
              RustDrop creates a temporary, password-protected wireless network on this PC. When
              prompted by Windows Firewall, allow access on Private networks.
            </p>
            <div className="btn-row" style={{ marginTop: 8 }}>
              <button
                type="button"
                className="btn btn--primary"
                onClick={onStart}
                disabled={busy}
              >
                {busy ? (
                  <>
                    <Loader2 size={15} />
                    Starting…
                  </>
                ) : error ? (
                  <>
                    <RefreshCw size={15} />
                    Retry Connection
                  </>
                ) : (
                  <>
                    <Wifi size={15} />
                    Start Wi-Fi Direct
                  </>
                )}
              </button>
            </div>
          </div>
        ) : (
          <div style={{ display: "flex", flexDirection: "column", gap: 16 }}>
            {devices.length > 0 && (
              <div
                className="list-row"
                style={{
                  background: "var(--success-soft)",
                  borderColor: "rgba(22, 163, 74, 0.28)",
                }}
              >
                <div className="list-row__main">
                  <CheckCircle2 size={20} style={{ color: "var(--success)", flexShrink: 0 }} />
                  <div>
                    <div className="row-title" style={{ color: "var(--success)" }}>
                      {devices.length === 1
                        ? `${devices[0].deviceLabel} is paired and ready`
                        : `${devices.length} devices are paired and ready`}
                    </div>
                    <div className="row-meta">
                      You can close this window and start sending or receiving files.
                    </div>
                  </div>
                </div>
                <button type="button" className="btn btn--secondary btn--sm" onClick={onClose}>
                  Done
                </button>
              </div>
            )}

            <div className="qr-pair-grid">
              <div className="qr-step-card qr-step-card--wifi">
                <span className="step-badge">Step 1 · Join Wi-Fi</span>
                <div className="qr-frame">
                  {wifiPayload ? (
                    <QRCodeSVG value={wifiPayload} size={156} level="M" />
                  ) : (
                    <div
                      style={{
                        width: 156,
                        height: 156,
                        display: "grid",
                        placeItems: "center",
                        color: "#6b7280",
                        fontSize: 12,
                      }}
                    >
                      Preparing QR…
                    </div>
                  )}
                </div>
                <div style={{ fontSize: 12.5, color: "var(--text-secondary)" }}>
                  Scan with your <strong>Android Camera</strong> or <strong>Google Lens</strong> to
                  join this temporary network.
                </div>
                {credentials && (
                  <div style={{ width: "100%", display: "flex", flexDirection: "column", gap: 6 }}>
                    <div
                      className="cred-pill mono"
                      style={{
                        display: "flex",
                        alignItems: "center",
                        justifyContent: "space-between",
                        gap: 6,
                      }}
                    >
                      <span>{credentials.ssid}</span>
                      <button
                        type="button"
                        className="icon-btn"
                        style={{ width: 24, height: 24 }}
                        title="Copy network name"
                        onClick={() => void copyText("ssid", credentials.ssid)}
                      >
                        {copiedKey === "ssid" ? <Check size={13} /> : <Copy size={13} />}
                      </button>
                    </div>
                    <div
                      className="cred-pill mono"
                      style={{
                        display: "flex",
                        alignItems: "center",
                        justifyContent: "space-between",
                        gap: 6,
                      }}
                    >
                      <span>{showPassword ? credentials.passphrase : "••••••••••••"}</span>
                      <span style={{ display: "inline-flex", gap: 2 }}>
                        <button
                          type="button"
                          className="icon-btn"
                          style={{ width: 24, height: 24 }}
                          title={showPassword ? "Hide password" : "Reveal password"}
                          onClick={() => setShowPassword((v) => !v)}
                        >
                          {showPassword ? <EyeOff size={13} /> : <Eye size={13} />}
                        </button>
                        <button
                          type="button"
                          className="icon-btn"
                          style={{ width: 24, height: 24 }}
                          title="Copy password"
                          onClick={() => void copyText("pass", credentials.passphrase)}
                        >
                          {copiedKey === "pass" ? <Check size={13} /> : <Copy size={13} />}
                        </button>
                      </span>
                    </div>
                  </div>
                )}
              </div>

              <div className="qr-step-card qr-step-card--pair">
                <span className="step-badge step-badge--pair">Step 2 · Pair RustDrop</span>
                <div className="qr-frame">
                  {pairingUrl ? (
                    <QRCodeSVG value={pairingUrl} size={156} level="M" />
                  ) : (
                    <div
                      style={{
                        width: 156,
                        height: 156,
                        display: "grid",
                        placeItems: "center",
                        color: "#6b7280",
                        fontSize: 12,
                      }}
                    >
                      Waiting for address…
                    </div>
                  )}
                </div>
                <div style={{ fontSize: 12.5, color: "var(--text-secondary)" }}>
                  After joining Wi-Fi, scan again with <strong>Camera</strong> or{" "}
                  <strong>Google Lens</strong> to open RustDrop in Chrome.
                </div>
                {pairingUrl && (
                  <button
                    type="button"
                    className="btn btn--secondary btn--sm"
                    style={{ width: "100%" }}
                    onClick={() => void copyText("url", pairingUrl)}
                  >
                    {copiedKey === "url" ? (
                      <>
                        <Check size={14} />
                        Pairing URL Copied
                      </>
                    ) : (
                      <>
                        <Copy size={14} />
                        Copy Pairing URL
                      </>
                    )}
                  </button>
                )}
                {snapshot?.ip && (
                  <div className="row-meta mono" style={{ fontSize: 11.5 }}>
                    {snapshot.ip}:{snapshot.port}
                  </div>
                )}
              </div>
            </div>

            <div
              style={{
                display: "flex",
                alignItems: "center",
                justifyContent: "space-between",
                gap: 12,
                paddingTop: 12,
                borderTop: "1px solid var(--border)",
                flexWrap: "wrap",
              }}
            >
              <div className="row-meta" style={{ display: "inline-flex", alignItems: "center", gap: 6 }}>
                <Smartphone size={14} />
                Credentials stay in memory only and reset when you stop.
              </div>
              <button
                type="button"
                className="btn btn--danger-ghost btn--sm"
                onClick={handleStopClick}
                disabled={busy}
              >
                <WifiOff size={14} />
                Stop Wi-Fi Direct
              </button>
            </div>
          </div>
        )}
        </div>
      </div>
    </div>
  );
}
