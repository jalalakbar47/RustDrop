import { Lock, QrCode, ShieldCheck, Wifi } from "lucide-react";

interface AboutPageProps {
  onOpenConnect: () => void;
}

export function AboutPage({ onOpenConnect }: AboutPageProps) {
  return (
    <div className="page-container">
      <section className="hero-banner hero-banner--about">
        <div>
          <h2 className="hero-banner__title">About RustDrop</h2>
          <p className="hero-banner__sub">
            Offline-first, peer-to-peer file sharing between Windows and Android.
          </p>
        </div>
        <span className="pill" style={{ background: "rgba(255,255,255,0.22)", color: "#fff" }}>
          Version 0.1.0
        </span>
      </section>

      <section className="card card--accent-teal">
        <div className="list-row__main" style={{ marginBottom: 12 }}>
          <div className="brand-logo" style={{ width: 44, height: 44 }}>
            <Wifi size={22} strokeWidth={2.2} />
          </div>
          <div>
            <h3 className="card-title" style={{ fontSize: 17 }}>
              RustDrop
            </h3>
            <p className="card-subtitle">Windows ↔ Android · Wi-Fi Direct Only</p>
          </div>
        </div>
        <p style={{ margin: 0, color: "var(--text-secondary)", fontSize: 13.5, lineHeight: 1.65 }}>
          RustDrop creates a temporary, password-protected Wi-Fi Direct network directly between
          your Windows PC and Android phone. Files stream directly between devices without a
          router, internet connection, cloud account, or cables.
        </p>
      </section>

      <section className="card card--accent-indigo">
        <h3 className="card-title" style={{ marginBottom: 12 }}>
          Privacy &amp; Security
        </h3>
        <div className="settings-group">
          <div className="settings-row">
            <div className="list-row__main">
              <div className="file-icon-box">
                <Lock size={16} />
              </div>
              <div>
                <div className="row-title">Local-only transfers</div>
                <div className="row-meta">
                  No cloud servers, no accounts, and no telemetry. Transfer history stays in a
                  local SQLite database on this PC.
                </div>
              </div>
            </div>
          </div>
          <div className="settings-row">
            <div className="list-row__main">
              <div className="file-icon-box">
                <ShieldCheck size={16} />
              </div>
              <div>
                <div className="row-title">Temporary pairing &amp; Wi-Fi credentials</div>
                <div className="row-meta">
                  Wi-Fi Direct passphrases and pairing tokens are generated in memory only, never
                  saved to disk, and reset when the connection stops.
                </div>
              </div>
            </div>
          </div>
        </div>
      </section>

      <section className="card">
        <div className="card-head">
          <div>
            <h3 className="card-title">How to Reconnect</h3>
            <p className="card-subtitle">If your phone drops off the Wi-Fi Direct network</p>
          </div>
          <button type="button" className="btn btn--secondary btn--sm" onClick={onOpenConnect}>
            <QrCode size={14} />
            Open QR Codes
          </button>
        </div>
        <ol
          style={{
            margin: 0,
            paddingLeft: 20,
            color: "var(--text-secondary)",
            fontSize: 13.5,
            lineHeight: 1.75,
          }}
        >
          <li>Start Wi-Fi Direct from the sidebar status pill or the Connect Phone button.</li>
          <li>
            Scan the Step 1 QR code with your <strong>Android Camera</strong> or{" "}
            <strong>Google Lens</strong> to join the temporary network.
          </li>
          <li>
            Scan the Step 2 QR code with <strong>Camera</strong> or <strong>Google Lens</strong>{" "}
            to open RustDrop securely in Chrome.
          </li>
          <li>If Windows Firewall prompts you, allow RustDrop on Private networks.</li>
        </ol>
      </section>

      <section className="card">
        <h3 className="card-title" style={{ marginBottom: 8 }}>
          Built With
        </h3>
        <div className="btn-row">
          <span className="pill pill--primary">Tauri 2</span>
          <span className="pill pill--warning">Rust</span>
          <span className="pill" style={{ background: "var(--sky-soft)", color: "var(--sky)" }}>
            Axum &amp; Tokio
          </span>
          <span className="pill pill--success">SQLite</span>
          <span className="pill" style={{ background: "var(--pink-soft)", color: "var(--pink)" }}>
            React &amp; TypeScript
          </span>
          <span className="pill" style={{ background: "var(--teal-soft)", color: "var(--teal)" }}>
            WinRT Wi-Fi Direct
          </span>
        </div>
      </section>
    </div>
  );
}
