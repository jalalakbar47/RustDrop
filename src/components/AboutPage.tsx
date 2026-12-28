import { Code2, Lock, Mail, QrCode, ShieldCheck, Wifi } from "lucide-react";
import { openExternalUrl } from "../api";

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

      <section className="dev-card" aria-label="Developer and dedication">
        <div className="dev-card__top">
          <div className="dev-card__identity">
            <div className="dev-card__icon" aria-hidden="true">
              <Code2 size={20} />
            </div>
            <div>
              <p className="dev-card__title">Designed &amp; Built with ❤️ by Jalaluddin Khan</p>
              <p className="dev-card__sub">
                Software Developer · BS Computer Science · @jalalakbar47 · GPGC Khar Bajaur
              </p>
            </div>
          </div>
          <div className="dev-card__links">
            <button
              type="button"
              className="dev-btn dev-btn--github"
              onClick={() => void openExternalUrl("https://github.com/jalalakbar47")}
            >
              <svg viewBox="0 0 24 24" width="14" height="14" fill="currentColor" aria-hidden="true">
                <path d="M12 .5C5.65.5.5 5.65.5 12c0 5.08 3.29 9.39 7.86 10.91.58.11.79-.25.79-.55 0-.27-.01-1.17-.02-2.13-3.2.7-3.88-1.36-3.88-1.36-.52-1.33-1.28-1.69-1.28-1.69-1.05-.72.08-.7.08-.7 1.16.08 1.77 1.19 1.77 1.19 1.03 1.77 2.7 1.26 3.36.96.1-.75.4-1.26.73-1.55-2.55-.29-5.23-1.28-5.23-5.68 0-1.25.45-2.28 1.18-3.08-.12-.29-.51-1.46.11-3.04 0 0 .97-.31 3.16 1.18a10.9 10.9 0 0 1 5.76 0c2.19-1.49 3.16-1.18 3.16-1.18.62 1.58.23 2.75.11 3.04.74.8 1.18 1.83 1.18 3.08 0 4.41-2.69 5.38-5.25 5.67.41.36.78 1.06.78 2.13 0 1.54-.01 2.78-.01 3.16 0 .31.21.67.8.55A11.51 11.51 0 0 0 23.5 12C23.5 5.65 18.35.5 12 .5Z" />
              </svg>
              GitHub
            </button>
            <button
              type="button"
              className="dev-btn dev-btn--linkedin"
              onClick={() => void openExternalUrl("https://www.linkedin.com/in/jalalakbar47")}
            >
              <svg viewBox="0 0 24 24" width="14" height="14" fill="currentColor" aria-hidden="true">
                <path d="M20.45 20.45h-3.55v-5.57c0-1.33-.03-3.04-1.85-3.04-1.85 0-2.14 1.45-2.14 2.94v5.67H9.36V9h3.41v1.56h.05c.47-.9 1.63-1.85 3.36-1.85 3.59 0 4.26 2.37 4.26 5.45v6.29ZM5.34 7.43a2.06 2.06 0 1 1 0-4.12 2.06 2.06 0 0 1 0 4.12ZM7.12 20.45H3.56V9h3.56v11.45ZM22.22 0H1.77C.79 0 0 .77 0 1.72v20.56C0 23.23.79 24 1.77 24h20.45c.98 0 1.78-.77 1.78-1.72V1.72C24 .77 23.2 0 22.22 0Z" />
              </svg>
              LinkedIn
            </button>
            <button
              type="button"
              className="dev-btn dev-btn--mail"
              onClick={() => void openExternalUrl("mailto:jalalakbarbjr@gmail.com")}
            >
              <Mail size={14} />
              Contact
            </button>
          </div>
        </div>
        <div className="dev-card__dedication">Dedicated To My ❤️ J/S — My Inspiration.</div>
      </section>
    </div>
  );
}
