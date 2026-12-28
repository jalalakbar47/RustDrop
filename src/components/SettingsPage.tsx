import { useEffect, useState } from "react";
import { ExternalLink, FolderOpen, QrCode, RefreshCw, Save } from "lucide-react";
import { open } from "@tauri-apps/plugin-dialog";
import type { AppSettings, StorageInfo, ThemePreference } from "../types";
import { formatDisplayPath } from "../utils/format";

interface SettingsPageProps {
  settings: AppSettings;
  storageInfo: StorageInfo | null;
  isRunning: boolean;
  saving: boolean;
  onSave: (next: AppSettings) => void;
  onRestartServer: (port: number) => void;
  onOpenDestination: () => void;
  onOpenConnect: () => void;
}

export function SettingsPage({
  settings,
  storageInfo,
  isRunning,
  saving,
  onSave,
  onRestartServer,
  onOpenDestination,
  onOpenConnect,
}: SettingsPageProps) {
  const [draft, setDraft] = useState<AppSettings>(settings);

  useEffect(() => {
    setDraft(settings);
  }, [settings]);

  const dirty = JSON.stringify(draft) !== JSON.stringify(settings);

  async function pickDestination() {
    const selected = await open({
      multiple: false,
      directory: true,
      title: "Select default upload destination folder",
    });
    if (typeof selected === "string" && selected.length > 0) {
      setDraft((prev) => ({ ...prev, defaultDestination: selected }));
    }
  }

  function update<K extends keyof AppSettings>(key: K, value: AppSettings[K]) {
    setDraft((prev) => ({ ...prev, [key]: value }));
  }

  return (
    <div className="page-container">
      <section className="hero-banner hero-banner--settings">
        <div>
          <h2 className="hero-banner__title">Settings</h2>
          <p className="hero-banner__sub">
            Preferences are saved locally on this Windows PC and persist across restarts.
          </p>
        </div>
        <button
          type="button"
          className="btn btn--hero"
          disabled={!dirty || saving}
          onClick={() => onSave(draft)}
        >
          <Save size={15} />
          {saving ? "Saving…" : dirty ? "Save Changes" : "Saved"}
        </button>
      </section>

      {/* General */}
      <section className="card card--accent-indigo">
        <h3 className="card-title" style={{ marginBottom: 12 }}>
          General
        </h3>
        <div className="settings-group">
          <div className="settings-row">
            <div>
              <div className="row-title">Appearance</div>
              <div className="row-meta">Choose Light, Dark, or follow Windows theme</div>
            </div>
            <select
              className="select"
              value={draft.theme}
              onChange={(e) => update("theme", e.target.value as ThemePreference)}
            >
              <option value="system">System</option>
              <option value="light">Light</option>
              <option value="dark">Dark</option>
            </select>
          </div>

          <label className="settings-row" style={{ cursor: "pointer" }}>
            <div>
              <div className="row-title">Start server automatically</div>
              <div className="row-meta">Prepare the local transfer server when RustDrop opens</div>
            </div>
            <input
              type="checkbox"
              checked={draft.autoStartServer}
              onChange={(e) => update("autoStartServer", e.target.checked)}
            />
          </label>

          <label className="settings-row" style={{ cursor: "pointer" }}>
            <div>
              <div className="row-title">Minimize to system tray</div>
              <div className="row-meta">Keep RustDrop running quietly in the taskbar tray</div>
            </div>
            <input
              type="checkbox"
              checked={draft.minimizeToTray}
              onChange={(e) => update("minimizeToTray", e.target.checked)}
            />
          </label>

          <label className="settings-row" style={{ cursor: "pointer" }}>
            <div>
              <div className="row-title">Confirm before closing during active transfers</div>
              <div className="row-meta">Prevent accidentally interrupting an upload or download</div>
            </div>
            <input
              type="checkbox"
              checked={draft.confirmCloseActive}
              onChange={(e) => update("confirmCloseActive", e.target.checked)}
            />
          </label>
        </div>
      </section>

      {/* Transfer */}
      <section className="card card--accent-emerald">
        <h3 className="card-title" style={{ marginBottom: 12 }}>
          Transfers &amp; Notifications
        </h3>
        <div className="settings-group">
          <div className="settings-row" style={{ flexWrap: "wrap" }}>
            <div style={{ minWidth: 0, flex: 1 }}>
              <div className="row-title">Default download destination</div>
              <div className="row-meta mono" style={{ wordBreak: "break-all" }}>
                {draft.defaultDestination
                  ? formatDisplayPath(draft.defaultDestination)
                  : storageInfo?.destinationDir
                    ? formatDisplayPath(storageInfo.destinationDir)
                    : "Not set"}
              </div>
            </div>
            <div className="btn-row">
              <button
                type="button"
                className="btn btn--secondary btn--sm"
                onClick={() => void pickDestination()}
              >
                <FolderOpen size={14} />
                Change
              </button>
              <button
                type="button"
                className="btn btn--ghost btn--sm"
                disabled={!storageInfo?.destinationDir}
                onClick={onOpenDestination}
              >
                <ExternalLink size={14} />
                Open
              </button>
            </div>
          </div>

          <div className="settings-row">
            <div>
              <div className="row-title">Maximum concurrent transfers</div>
              <div className="row-meta">Limit simultaneous active streams (1–16)</div>
            </div>
            <input
              type="number"
              className="input"
              style={{ width: 84 }}
              min={1}
              max={16}
              value={draft.maxConcurrentTransfers}
              onChange={(e) =>
                update("maxConcurrentTransfers", Math.min(16, Math.max(1, Number(e.target.value) || 1)))
              }
            />
          </div>

          <label className="settings-row" style={{ cursor: "pointer" }}>
            <div>
              <div className="row-title">Notify when transfers complete</div>
              <div className="row-meta">Show a Windows notification on completion</div>
            </div>
            <input
              type="checkbox"
              checked={draft.notifyOnComplete}
              onChange={(e) => update("notifyOnComplete", e.target.checked)}
            />
          </label>

          <label className="settings-row" style={{ cursor: "pointer" }}>
            <div>
              <div className="row-title">Notify on failed transfers</div>
              <div className="row-meta">Alert when an upload or download fails</div>
            </div>
            <input
              type="checkbox"
              checked={draft.notifyOnFail}
              onChange={(e) => update("notifyOnFail", e.target.checked)}
            />
          </label>

          <label className="settings-row" style={{ cursor: "pointer" }}>
            <div>
              <div className="row-title">Notify when a device connects</div>
              <div className="row-meta">Show a notification when an Android phone pairs</div>
            </div>
            <input
              type="checkbox"
              checked={draft.notifyOnDevice}
              onChange={(e) => update("notifyOnDevice", e.target.checked)}
            />
          </label>
        </div>
      </section>

      {/* Connection */}
      <section className="card card--accent-sky">
        <div className="card-head">
          <div>
            <h3 className="card-title">Connection</h3>
            <p className="card-subtitle">Wi-Fi Direct port and reconnect guidance</p>
          </div>
          <button type="button" className="btn btn--secondary btn--sm" onClick={onOpenConnect}>
            <QrCode size={14} />
            Connect Phone
          </button>
        </div>
        <div className="settings-group">
          <div className="settings-row">
            <div>
              <div className="row-title">Preferred server port</div>
              <div className="row-meta">Restart the server to apply port changes</div>
            </div>
            <div className="btn-row">
              <input
                type="number"
                className="input mono"
                style={{ width: 100 }}
                min={1024}
                max={65535}
                value={draft.preferredPort}
                onChange={(e) =>
                  update(
                    "preferredPort",
                    Math.min(65535, Math.max(1024, Number(e.target.value) || 38471))
                  )
                }
              />
              {isRunning && (
                <button
                  type="button"
                  className="btn btn--secondary btn--sm"
                  onClick={() => onRestartServer(draft.preferredPort)}
                >
                  <RefreshCw size={14} />
                  Restart
                </button>
              )}
            </div>
          </div>

          <label className="settings-row" style={{ cursor: "pointer" }}>
            <div>
              <div className="row-title">Automatic port fallback</div>
              <div className="row-meta">Pick another port if the preferred one is busy</div>
            </div>
            <input
              type="checkbox"
              checked={draft.autoFallbackPort}
              onChange={(e) => update("autoFallbackPort", e.target.checked)}
            />
          </label>
        </div>
      </section>

      {/* History */}
      <section className="card card--accent-amber">
        <h3 className="card-title" style={{ marginBottom: 12 }}>
          History &amp; Storage
        </h3>
        <div className="settings-group">
          <div className="settings-row">
            <div>
              <div className="row-title">History retention</div>
              <div className="row-meta">Automatically remove records older than this period</div>
            </div>
            <select
              className="select"
              value={draft.historyRetentionDays ?? ""}
              onChange={(e) =>
                update("historyRetentionDays", e.target.value ? Number(e.target.value) : null)
              }
            >
              <option value="">Keep forever</option>
              <option value="7">7 days</option>
              <option value="30">30 days</option>
              <option value="90">90 days</option>
              <option value="365">1 year</option>
            </select>
          </div>

          <div className="settings-row">
            <div style={{ minWidth: 0 }}>
              <div className="row-title">Local data directory</div>
              <div className="row-meta mono" style={{ wordBreak: "break-all" }}>
                {storageInfo?.appDataDir ?? "Unavailable"}
              </div>
            </div>
          </div>
        </div>
      </section>
    </div>
  );
}
