import {
  FileArchive,
  FileAudio,
  FileImage,
  FileText,
  FileVideo,
  File as FileIcon,
  FolderOpen,
  Trash2,
  Upload,
  X,
} from "lucide-react";
import { open } from "@tauri-apps/plugin-dialog";
import type { DesktopFileInfo, TransferRecord } from "../types";
import { classifyExtension, formatBytes, formatDuration } from "../utils/format";

interface SendFilesPageProps {
  files: DesktopFileInfo[];
  transfers: TransferRecord[];
  isConnected: boolean;
  isDragging: boolean;
  onAddPaths: (paths: string[]) => void;
  onRemoveFile: (id: string) => void;
  onClearAll: () => void;
  onCancelTransfer: (id: string) => void;
  onOpenConnect: () => void;
}

function renderFileIcon(extension: string) {
  const category = classifyExtension(extension);
  if (category === "image") return <FileImage size={17} />;
  if (category === "video") return <FileVideo size={17} />;
  if (category === "audio") return <FileAudio size={17} />;
  if (category === "archive") return <FileArchive size={17} />;
  if (category === "document") return <FileText size={17} />;
  return <FileIcon size={17} />;
}

function fileIconClass(extension: string): string {
  const category = classifyExtension(extension);
  return `file-icon-box file-icon-box--${category}`;
}

export function SendFilesPage({
  files,
  transfers,
  isConnected,
  isDragging,
  onAddPaths,
  onRemoveFile,
  onClearAll,
  onCancelTransfer,
  onOpenConnect,
}: SendFilesPageProps) {
  const totalBytes = files.reduce((sum, f) => sum + f.sizeBytes, 0);
  const outgoingActive = transfers.filter((t) => t.status === "active");

  async function handleSelectFiles() {
    const selected = await open({
      multiple: true,
      directory: false,
      title: "Select files to send with RustDrop",
    });
    if (!selected) return;
    const paths = Array.isArray(selected) ? selected : [selected];
    if (paths.length > 0) {
      onAddPaths(paths);
    }
  }

  return (
    <div className="page-container">
      <section className="hero-banner hero-banner--send">
        <div>
          <h2 className="hero-banner__title">Send Files</h2>
          <p className="hero-banner__sub">
            Drag &amp; drop files here or pick from your PC to share with Android instantly.
          </p>
        </div>
        <button
          type="button"
          className="btn btn--hero"
          onClick={() => void handleSelectFiles()}
        >
          <FolderOpen size={15} />
          Select Files
        </button>
      </section>

      {!isConnected && (
        <div className="alert alert--warning" role="status">
          <div
            style={{
              display: "flex",
              alignItems: "center",
              justifyContent: "space-between",
              gap: 12,
              flexWrap: "wrap",
            }}
          >
            <span>No phone is paired yet. You can queue files now, then connect to download.</span>
            <button type="button" className="btn btn--secondary btn--sm" onClick={onOpenConnect}>
              Connect Phone
            </button>
          </div>
        </div>
      )}

      <div
        className={`dropzone ${isDragging ? "dropzone--active" : ""}`}
        role="button"
        tabIndex={0}
        onClick={() => void handleSelectFiles()}
        onKeyDown={(e) => {
          if (e.key === "Enter" || e.key === " ") {
            e.preventDefault();
            void handleSelectFiles();
          }
        }}
      >
        <div className="dropzone__icon">
          <Upload size={24} />
        </div>
        <div className="dropzone__title">
          {isDragging ? "Drop files to add them!" : "Drag & drop files or click to browse"}
        </div>
        <div className="dropzone__sub">
          Files stay in their original location on your PC — nothing is copied or uploaded to a
          cloud.
        </div>
      </div>

      <section className="card card--accent-sky">
        <div className="card-head">
          <div>
            <h3 className="card-title">Ready to Send</h3>
            <p className="card-subtitle">
              {files.length === 0
                ? "No files selected"
                : `${files.length} file${files.length === 1 ? "" : "s"} · ${formatBytes(totalBytes)} total`}
            </p>
          </div>
          {files.length > 0 && (
            <button type="button" className="btn btn--ghost btn--sm" onClick={onClearAll}>
              <Trash2 size={14} />
              Clear Selection
            </button>
          )}
        </div>

        {files.length === 0 ? (
          <div className="empty-box" style={{ padding: "24px 12px" }}>
            <p className="empty-box__title">Your send list is empty</p>
            <p className="empty-box__sub">
              Pick one or more files above. Paired Android devices see them automatically.
            </p>
          </div>
        ) : (
          <ul className="list">
            {files.map((file) => (
              <li key={file.id} className="list-row">
                <div className="list-row__main">
                  <div className={fileIconClass(file.extension)}>{renderFileIcon(file.extension)}</div>
                  <div style={{ minWidth: 0 }}>
                    <div className="row-title">{file.filename}</div>
                    <div className="row-meta">
                      {file.extension ? file.extension.toUpperCase() : "FILE"} ·{" "}
                      {formatBytes(file.sizeBytes)}
                    </div>
                  </div>
                </div>
                <button
                  type="button"
                  className="icon-btn"
                  title="Remove from list"
                  aria-label={`Remove ${file.filename}`}
                  onClick={() => onRemoveFile(file.id)}
                >
                  <X size={16} />
                </button>
              </li>
            ))}
          </ul>
        )}
      </section>

      {outgoingActive.length > 0 && (
        <section className="card">
          <div className="card-head">
            <div>
              <h3 className="card-title">Sending Now</h3>
              <p className="card-subtitle">
                {outgoingActive.length} active download{outgoingActive.length === 1 ? "" : "s"} on
                Android
              </p>
            </div>
          </div>
          <div className="list">
            {outgoingActive.map((t) => {
              const done = t.clientBytesReceived ?? t.serverBytesSent;
              const pct = t.totalBytes > 0 ? Math.min(100, Math.round((done / t.totalBytes) * 100)) : 0;
              return (
                <div key={t.id} className="transfer-item">
                  <div className="transfer-item__top">
                    <div style={{ minWidth: 0 }}>
                      <div className="row-title">{t.filename}</div>
                      <div className="row-meta">To {t.deviceLabel}</div>
                    </div>
                    <div className="btn-row">
                      <span className="pill pill--primary">{pct}%</span>
                      <button
                        type="button"
                        className="btn btn--danger-ghost btn--sm"
                        onClick={() => onCancelTransfer(t.id)}
                      >
                        Cancel
                      </button>
                    </div>
                  </div>
                  <div className="progress-track">
                    <div className="progress-fill" style={{ width: `${pct}%` }} />
                  </div>
                  <div className="transfer-item__foot">
                    <span>
                      {formatBytes(done)} / {formatBytes(t.totalBytes)}
                    </span>
                    <span>
                      {formatBytes(t.speedBytesPerSec)}/s · {formatDuration(t.elapsedMs)}
                    </span>
                  </div>
                </div>
              );
            })}
          </div>
        </section>
      )}
    </div>
  );
}
