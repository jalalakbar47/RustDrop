import { useState } from "react";
import {
  ArrowDownLeft,
  ArrowLeftRight,
  ArrowUpRight,
  ExternalLink,
  FolderOpen,
  RefreshCw,
  Trash2,
} from "lucide-react";
import type {
  HistoryDirection,
  HistoryPage,
  HistoryQuery,
  HistoryStatus,
  TransferRecord,
  UploadRecord,
} from "../types";
import { formatBytes, formatDateTime, formatDuration } from "../utils/format";

interface TransfersPageProps {
  page: HistoryPage;
  query: HistoryQuery;
  transfers: TransferRecord[];
  uploads: UploadRecord[];
  onQueryChange: (next: HistoryQuery) => void;
  onDeleteSelected: (ids: string[]) => void;
  onClearAll: () => void;
  onRefresh: () => void;
  onOpenReceivedFile: (filename: string) => void;
  onRevealReceivedFile: (filename: string) => void;
  onCancelTransfer: (id: string) => void;
  onCancelUpload: (id: string) => void;
}

const STATUS_TABS: { label: string; value: HistoryStatus | null }[] = [
  { label: "All", value: null },
  { label: "Completed", value: "completed" },
  { label: "Failed", value: "failed" },
  { label: "Cancelled", value: "cancelled" },
];

function statusPillClass(status: string): string {
  if (status === "completed") return "pill--success";
  if (status === "active") return "pill--primary";
  if (status === "failed") return "pill--error";
  if (status === "interrupted") return "pill--warning";
  return "pill--neutral";
}

export function TransfersPage({
  page,
  query,
  transfers,
  uploads,
  onQueryChange,
  onDeleteSelected,
  onClearAll,
  onRefresh,
  onOpenReceivedFile,
  onRevealReceivedFile,
  onCancelTransfer,
  onCancelUpload,
}: TransfersPageProps) {
  const [selectedIds, setSelectedIds] = useState<string[]>([]);
  const [confirmClear, setConfirmClear] = useState(false);

  const activeOut = transfers.filter((t) => t.status === "active");
  const activeIn = uploads.filter((u) => u.status === "active");
  const hasActive = activeOut.length > 0 || activeIn.length > 0;

  const limit = query.limit ?? 10;
  const offset = query.offset ?? 0;
  const totalPages = Math.max(1, Math.ceil(page.total / limit));
  const currentPage = Math.floor(offset / limit) + 1;

  function toggleSelect(id: string) {
    setSelectedIds((prev) =>
      prev.includes(id) ? prev.filter((item) => item !== id) : [...prev, id]
    );
  }

  function handleDeleteSelected() {
    if (selectedIds.length === 0) return;
    onDeleteSelected(selectedIds);
    setSelectedIds([]);
  }

  function handleConfirmClear() {
    setConfirmClear(false);
    setSelectedIds([]);
    onClearAll();
  }

  return (
    <div className="page-container">
      <section className="hero-banner hero-banner--transfers">
        <div>
          <h2 className="hero-banner__title">Transfers</h2>
          <p className="hero-banner__sub">
            Live progress and persistent local history for all sent and received files.
          </p>
        </div>
        <div className="btn-row">
          <button type="button" className="btn btn--hero-ghost btn--sm" onClick={onRefresh}>
            <RefreshCw size={14} />
            Refresh
          </button>
          {selectedIds.length > 0 && (
            <button
              type="button"
              className="btn btn--hero btn--sm"
              style={{ color: "#dc2626" }}
              onClick={handleDeleteSelected}
            >
              <Trash2 size={14} />
              Delete ({selectedIds.length})
            </button>
          )}
          {page.total > 0 && !confirmClear && (
            <button
              type="button"
              className="btn btn--hero-ghost btn--sm"
              onClick={() => setConfirmClear(true)}
            >
              Clear History
            </button>
          )}
        </div>
      </section>

      {confirmClear && (
        <div className="alert alert--warning" role="alert">
          <div
            style={{
              display: "flex",
              alignItems: "center",
              justifyContent: "space-between",
              gap: 12,
              flexWrap: "wrap",
            }}
          >
            <span>Clear all transfer history records? Your actual files will not be deleted.</span>
            <div className="btn-row">
              <button
                type="button"
                className="btn btn--danger-ghost btn--sm"
                onClick={handleConfirmClear}
              >
                Clear All
              </button>
              <button
                type="button"
                className="btn btn--ghost btn--sm"
                onClick={() => setConfirmClear(false)}
              >
                Cancel
              </button>
            </div>
          </div>
        </div>
      )}

      {hasActive && (
        <section className="card">
          <div className="card-head">
            <div>
              <h3 className="card-title">Active Now</h3>
              <p className="card-subtitle">
                {activeOut.length + activeIn.length} transfer
                {activeOut.length + activeIn.length === 1 ? "" : "s"} in progress
              </p>
            </div>
          </div>
          <div className="list">
            {activeOut.map((t) => {
              const done = t.clientBytesReceived ?? t.serverBytesSent;
              const pct = t.totalBytes > 0 ? Math.min(100, Math.round((done / t.totalBytes) * 100)) : 0;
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
            {activeIn.map((u) => {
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
        </section>
      )}

      <section className="card card--accent-amber">
        <div
          style={{
            display: "flex",
            alignItems: "center",
            justifyContent: "space-between",
            gap: 12,
            flexWrap: "wrap",
            marginBottom: 14,
          }}
        >
          <div className="tabs" role="tablist" aria-label="Filter by transfer status">
            {STATUS_TABS.map((tab) => {
              const active = (query.status ?? null) === tab.value;
              return (
                <button
                  key={tab.label}
                  type="button"
                  role="tab"
                  aria-selected={active}
                  className={`tab ${active ? "tab--active" : ""}`}
                  onClick={() => onQueryChange({ ...query, status: tab.value, offset: 0 })}
                >
                  {tab.label}
                </button>
              );
            })}
          </div>
          <span className="row-meta">{page.total} record{page.total === 1 ? "" : "s"}</span>
        </div>

        <div className="filter-bar">
          <input
            type="text"
            className="input"
            placeholder="Search by filename…"
            value={query.search ?? ""}
            onChange={(e) => onQueryChange({ ...query, search: e.target.value, offset: 0 })}
          />
          <select
            className="select"
            value={query.direction ?? ""}
            onChange={(e) =>
              onQueryChange({
                ...query,
                direction: (e.target.value || null) as HistoryDirection | null,
                offset: 0,
              })
            }
          >
            <option value="">All directions</option>
            <option value="outgoing">Sent (PC → Phone)</option>
            <option value="incoming">Received (Phone → PC)</option>
          </select>
          <select
            className="select"
            value={query.status ?? ""}
            onChange={(e) =>
              onQueryChange({
                ...query,
                status: (e.target.value || null) as HistoryStatus | null,
                offset: 0,
              })
            }
          >
            <option value="">All statuses</option>
            <option value="completed">Completed</option>
            <option value="failed">Failed</option>
            <option value="cancelled">Cancelled</option>
            <option value="interrupted">Interrupted</option>
          </select>
          <select
            className="select"
            value={query.sort ?? "newest"}
            onChange={(e) =>
              onQueryChange({
                ...query,
                sort: e.target.value === "oldest" ? "oldest" : "newest",
                offset: 0,
              })
            }
          >
            <option value="newest">Newest first</option>
            <option value="oldest">Oldest first</option>
          </select>
        </div>

        {page.items.length === 0 ? (
          <div className="empty-box" style={{ padding: "28px 16px" }}>
            <div className="empty-box__icon">
              <ArrowLeftRight size={20} />
            </div>
            <p className="empty-box__title">No transfer records found</p>
            <p className="empty-box__sub">
              Completed, failed, and cancelled transfers will appear here automatically.
            </p>
          </div>
        ) : (
          <ul className="list">
            {page.items.map((item) => (
              <li key={item.id} className="list-row">
                <div className="list-row__main">
                  <input
                    type="checkbox"
                    checked={selectedIds.includes(item.id)}
                    onChange={() => toggleSelect(item.id)}
                    aria-label={`Select ${item.filename}`}
                    style={{ width: 16, height: 16, accentColor: "var(--primary)", flexShrink: 0 }}
                  />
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
                      {item.avgSpeedBps ? ` · ${formatBytes(item.avgSpeedBps)}/s avg` : ""}
                    </div>
                    {item.error && (
                      <div className="row-meta" style={{ color: "var(--error)", marginTop: 2 }}>
                        {item.error}
                      </div>
                    )}
                  </div>
                </div>
                <div className="btn-row">
                  {item.direction === "incoming" && item.status === "completed" && (
                    <>
                      <button
                        type="button"
                        className="btn btn--secondary btn--sm"
                        title="Open file"
                        onClick={() => onOpenReceivedFile(item.filename)}
                      >
                        <ExternalLink size={13} />
                        Open
                      </button>
                      <button
                        type="button"
                        className="btn btn--ghost btn--sm"
                        title="Show in folder"
                        onClick={() => onRevealReceivedFile(item.filename)}
                      >
                        <FolderOpen size={13} />
                      </button>
                    </>
                  )}
                  <span className={`pill ${statusPillClass(item.status)}`}>{item.status}</span>
                </div>
              </li>
            ))}
          </ul>
        )}

        {totalPages > 1 && (
          <div
            style={{
              display: "flex",
              alignItems: "center",
              justifyContent: "space-between",
              marginTop: 14,
              paddingTop: 12,
              borderTop: "1px solid var(--border)",
            }}
          >
            <button
              type="button"
              className="btn btn--ghost btn--sm"
              disabled={offset === 0}
              onClick={() => onQueryChange({ ...query, offset: Math.max(0, offset - limit) })}
            >
              Previous
            </button>
            <span className="row-meta">
              Page {currentPage} of {totalPages}
            </span>
            <button
              type="button"
              className="btn btn--ghost btn--sm"
              disabled={offset + limit >= page.total}
              onClick={() => onQueryChange({ ...query, offset: offset + limit })}
            >
              Next
            </button>
          </div>
        )}
      </section>
    </div>
  );
}
