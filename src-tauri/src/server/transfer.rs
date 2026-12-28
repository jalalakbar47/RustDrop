use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::task::{Context, Poll};
use std::time::Instant;

use serde::{Deserialize, Serialize};
use thiserror::Error;
use tokio::fs::File;
use tokio::io::{AsyncRead, ReadBuf};
use tokio::sync::{broadcast, OwnedSemaphorePermit, RwLock, Semaphore};
use tokio_util::io::ReaderStream;
use tokio_util::sync::CancellationToken;

use crate::history::{HistoryDirection, HistoryStatus, HistoryStore};
use crate::server::pairing::{current_time_ms, generate_secure_token};

/// Maximum number of simultaneous file downloads allowed by the server.
pub const MAX_CONCURRENT_DOWNLOADS: usize = 4;

/// Maximum number of concurrent SSE event streams allowed.
pub const MAX_SSE_CONNECTIONS: usize = 16;

/// Default streaming read buffer size (256 KiB), chosen from measured benchmarks.
pub const STREAM_BUFFER_BYTES: usize = 256 * 1024;

/// Maximum number of finished transfer records kept in memory.
const MAX_FINISHED_HISTORY: usize = 50;

/// Lifetime of a single-use native browser download ticket.
const DOWNLOAD_TICKET_TTL_MS: u64 = 30_000;

/// Maximum length of a sanitized filename placed in HTTP headers.
const MAX_HEADER_FILENAME_LEN: usize = 180;

/// Single-use, short-lived ticket allowing Chrome's native download manager to
/// stream directly to disk without exposing the long-lived `session_token` in a URL.
struct DownloadTicket {
    file_id: String,
    device_id: String,
    device_label: String,
    expires_at_ms: u64,
}

/// Public file metadata sent to paired mobile devices.
///
/// Intentionally omits the original Windows filesystem path.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PublicFileInfo {
    pub id: String,
    pub filename: String,
    pub extension: String,
    pub size_bytes: u64,
}

/// File metadata sent to the Windows desktop UI over Tauri IPC.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DesktopFileInfo {
    pub id: String,
    pub filename: String,
    pub extension: String,
    pub size_bytes: u64,
    pub path: String,
}

/// Lifecycle state of an individual download transfer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TransferStatus {
    Active,
    Completed,
    Failed,
    Cancelled,
}

/// Snapshot of a transfer displayed in the Windows desktop Live Transfers panel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TransferRecord {
    pub id: String,
    pub file_id: String,
    pub filename: String,
    pub device_id: String,
    pub device_label: String,
    pub status: TransferStatus,
    pub total_bytes: u64,
    pub server_bytes_sent: u64,
    pub client_bytes_received: Option<u64>,
    pub speed_bytes_per_sec: u64,
    pub peak_speed_bytes_per_sec: u64,
    pub started_at_ms: u64,
    pub completed_at_ms: Option<u64>,
    pub elapsed_ms: u64,
    pub error: Option<String>,
}

/// Server-sent event broadcast to connected mobile browsers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ServerEvent {
    FilesUpdated { count: usize },
    TransferCancelled { transfer_id: String },
}

/// Internal file entry mapping an unpredictable file ID to its original path.
struct SharedFileEntry {
    id: String,
    path: PathBuf,
    canonical_path: PathBuf,
    filename: String,
    extension: String,
    size_bytes: u64,
    added_at_ms: u64,
}

/// Live atomic metrics shared between the streaming reader and the status poller.
struct LiveTransferState {
    id: String,
    file_id: String,
    filename: String,
    device_id: String,
    device_label: String,
    total_bytes: u64,
    started_at_ms: u64,
    started_instant: Instant,
    bytes_sent: AtomicU64,
    client_bytes_received: AtomicU64,
    has_client_progress: AtomicBool,
    client_confirmed_done: AtomicBool,
    peak_speed_bps: AtomicU64,
    cancel_token: CancellationToken,
    status: RwLock<TransferStatus>,
    completed_at_ms: AtomicU64,
    error: RwLock<Option<String>>,
    history: Option<Arc<HistoryStore>>,
}

impl LiveTransferState {
    fn snapshot(&self, now_ms: u64) -> TransferRecord {
        let status = *self
            .status
            .try_read()
            .unwrap_or_else(|_| panic!("unexpected lock contention"));
        let err = self.error.try_read().ok().and_then(|e| e.clone());
        self.build_record(status, err, now_ms)
    }

    async fn snapshot_async(&self, now_ms: u64) -> TransferRecord {
        let status = *self.status.read().await;
        let err = self.error.read().await.clone();
        self.build_record(status, err, now_ms)
    }

    fn build_record(
        &self,
        status: TransferStatus,
        error: Option<String>,
        now_ms: u64,
    ) -> TransferRecord {
        let sent = self.bytes_sent.load(Ordering::Relaxed);
        let client_bytes = if self.has_client_progress.load(Ordering::Relaxed) {
            Some(self.client_bytes_received.load(Ordering::Relaxed))
        } else {
            None
        };

        let completed_at_raw = self.completed_at_ms.load(Ordering::Relaxed);
        let completed_at_ms = if completed_at_raw > 0 {
            Some(completed_at_raw)
        } else {
            None
        };

        let elapsed_ms = match completed_at_ms {
            Some(done) => done.saturating_sub(self.started_at_ms),
            None => now_ms.saturating_sub(self.started_at_ms),
        };

        let effective_bytes = client_bytes.unwrap_or(sent);
        let speed_bps = if elapsed_ms >= 50 {
            effective_bytes.saturating_mul(1000) / elapsed_ms
        } else {
            0
        };

        let prev_peak = self.peak_speed_bps.load(Ordering::Relaxed);
        let peak_speed_bps = if speed_bps > prev_peak && status == TransferStatus::Active {
            self.peak_speed_bps.store(speed_bps, Ordering::Relaxed);
            speed_bps
        } else {
            prev_peak.max(speed_bps)
        };

        TransferRecord {
            id: self.id.clone(),
            file_id: self.file_id.clone(),
            filename: self.filename.clone(),
            device_id: self.device_id.clone(),
            device_label: self.device_label.clone(),
            status,
            total_bytes: self.total_bytes,
            server_bytes_sent: sent,
            client_bytes_received: client_bytes,
            speed_bytes_per_sec: speed_bps,
            peak_speed_bytes_per_sec: peak_speed_bps,
            started_at_ms: self.started_at_ms,
            completed_at_ms,
            elapsed_ms,
            error,
        }
    }
}

/// Errors produced by transfer management operations.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum TransferError {
    #[error("The requested file is not available.")]
    NotFound,

    #[error("The requested transfer was not found.")]
    TransferNotFound,

    #[error("You do not have permission to modify this transfer.")]
    Forbidden,

    #[error("The source file is no longer accessible on the desktop.")]
    SourceUnavailable,

    #[error("Permission denied while reading the selected file.")]
    PermissionDenied,

    #[error("Too many downloads in progress. Please try again shortly.")]
    TooManyDownloads,

    #[error("Failed to open the selected file: {0}")]
    IoError(String),
}

/// Holds a `tokio::fs::File`, its concurrency permit, cancellation token, and atomic byte
/// counter. Updates live transfer state with zero lock contention during streaming and
/// automatically marks the transfer finished/cancelled/failed when dropped.
pub struct TrackedFile {
    file: File,
    live: Arc<LiveTransferState>,
    _permit: OwnedSemaphorePermit,
    finished: bool,
}

impl TrackedFile {
    fn mark_terminal(&mut self, status: TransferStatus, error: Option<String>) {
        if self.finished {
            return;
        }
        self.finished = true;
        let now_ms = current_time_ms();
        self.live
            .completed_at_ms
            .compare_exchange(0, now_ms, Ordering::Relaxed, Ordering::Relaxed)
            .ok();

        if let Ok(mut st) = self.live.status.try_write() {
            if *st == TransferStatus::Active {
                *st = status;
            }
        }
        if let Some(msg) = error.as_deref() {
            if let Ok(mut err_slot) = self.live.error.try_write() {
                if err_slot.is_none() {
                    *err_slot = Some(msg.to_string());
                }
            }
        }
        if let Some(history) = self.live.history.as_ref() {
            let elapsed = now_ms.saturating_sub(self.live.started_at_ms);
            let sent = self.live.bytes_sent.load(Ordering::Relaxed);
            let avg_speed = if elapsed >= 50 {
                Some(sent.saturating_mul(1000) / elapsed)
            } else {
                None
            };
            let h_status = match status {
                TransferStatus::Completed => HistoryStatus::Completed,
                TransferStatus::Cancelled => HistoryStatus::Cancelled,
                TransferStatus::Failed => HistoryStatus::Failed,
                TransferStatus::Active => HistoryStatus::Interrupted,
            };
            let _ =
                history.record_finish(&self.live.id, h_status, now_ms, avg_speed, error.as_deref());
        }
    }
}

impl AsyncRead for TrackedFile {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        if self.live.cancel_token.is_cancelled() {
            self.mark_terminal(
                TransferStatus::Cancelled,
                Some("Transfer cancelled.".to_string()),
            );
            return Poll::Ready(Err(io::Error::new(
                io::ErrorKind::Interrupted,
                "Transfer cancelled",
            )));
        }

        let before = buf.filled().len();
        let poll = Pin::new(&mut self.file).poll_read(cx, buf);
        match poll {
            Poll::Ready(Ok(())) => {
                let read = (buf.filled().len() - before) as u64;
                if read > 0 {
                    let total_sent = self.live.bytes_sent.fetch_add(read, Ordering::Relaxed) + read;
                    let elapsed_ms = self.live.started_instant.elapsed().as_millis() as u64;
                    if elapsed_ms >= 50 {
                        let bps = total_sent.saturating_mul(1000) / elapsed_ms;
                        let prev = self.live.peak_speed_bps.load(Ordering::Relaxed);
                        if bps > prev {
                            self.live.peak_speed_bps.store(bps, Ordering::Relaxed);
                        }
                    }
                } else {
                    self.mark_terminal(TransferStatus::Completed, None);
                }
                Poll::Ready(Ok(()))
            }
            Poll::Ready(Err(err)) => {
                self.mark_terminal(TransferStatus::Failed, Some(err.to_string()));
                Poll::Ready(Err(err))
            }
            Poll::Pending => Poll::Pending,
        }
    }
}

impl Drop for TrackedFile {
    fn drop(&mut self) {
        if !self.finished {
            if self.live.cancel_token.is_cancelled() {
                self.mark_terminal(
                    TransferStatus::Cancelled,
                    Some("Transfer cancelled.".to_string()),
                );
            } else {
                let sent = self.live.bytes_sent.load(Ordering::Relaxed);
                if sent >= self.live.total_bytes
                    || self.live.client_confirmed_done.load(Ordering::Relaxed)
                {
                    self.mark_terminal(TransferStatus::Completed, None);
                } else {
                    self.mark_terminal(
                        TransferStatus::Failed,
                        Some("Connection closed before download finished.".to_string()),
                    );
                }
            }
        }
    }
}

/// Ready-to-stream file download handle returned to the HTTP download handler.
pub struct DownloadStream {
    pub transfer_id: String,
    pub filename: String,
    pub size_bytes: u64,
    pub stream: ReaderStream<TrackedFile>,
}

/// Thread-safe registry of explicitly selected desktop files, active transfers,
/// and SSE notification broadcasts.
pub struct TransferManager {
    files: RwLock<HashMap<String, SharedFileEntry>>,
    transfers: RwLock<HashMap<String, Arc<LiveTransferState>>>,
    tickets: RwLock<HashMap<String, DownloadTicket>>,
    download_slots: Arc<Semaphore>,
    sse_slots: Arc<Semaphore>,
    events_tx: broadcast::Sender<ServerEvent>,
    buffer_bytes: usize,
    history: RwLock<Option<Arc<HistoryStore>>>,
}

impl Default for TransferManager {
    fn default() -> Self {
        Self::new()
    }
}

impl TransferManager {
    pub fn new() -> Self {
        Self::with_options(MAX_CONCURRENT_DOWNLOADS, STREAM_BUFFER_BYTES)
    }

    pub fn with_max_concurrent(max_concurrent: usize) -> Self {
        Self::with_options(max_concurrent, STREAM_BUFFER_BYTES)
    }

    pub fn with_options(max_concurrent: usize, buffer_bytes: usize) -> Self {
        let (events_tx, _) = broadcast::channel(64);
        Self {
            files: RwLock::new(HashMap::new()),
            transfers: RwLock::new(HashMap::new()),
            tickets: RwLock::new(HashMap::new()),
            download_slots: Arc::new(Semaphore::new(max_concurrent)),
            sse_slots: Arc::new(Semaphore::new(MAX_SSE_CONNECTIONS)),
            events_tx,
            buffer_bytes: buffer_bytes.max(16 * 1024),
            history: RwLock::new(None),
        }
    }

    /// Attaches a persistent `HistoryStore` so outgoing transfers are recorded.
    pub async fn set_history(&self, store: Arc<HistoryStore>) {
        *self.history.write().await = Some(store);
    }

    /// Issues a single-use, 30-second download ticket for an authenticated device so
    /// mobile browsers can use their native C++ download manager directly to disk.
    pub async fn create_download_ticket(
        &self,
        file_id: &str,
        device_id: &str,
        device_label: &str,
    ) -> Result<String, TransferError> {
        if !is_valid_transfer_id(file_id) {
            return Err(TransferError::NotFound);
        }

        let exists = self.files.read().await.contains_key(file_id);
        if !exists {
            return Err(TransferError::NotFound);
        }

        let ticket =
            generate_secure_token().map_err(|err| TransferError::IoError(err.to_string()))?;
        let now_ms = current_time_ms();

        let mut tickets = self.tickets.write().await;
        tickets.retain(|_, entry| entry.expires_at_ms > now_ms);
        tickets.insert(
            ticket.clone(),
            DownloadTicket {
                file_id: file_id.to_string(),
                device_id: device_id.to_string(),
                device_label: device_label.to_string(),
                expires_at_ms: now_ms + DOWNLOAD_TICKET_TTL_MS,
            },
        );
        Ok(ticket)
    }

    /// Atomically consumes a valid, unexpired single-use download ticket and opens the stream.
    pub async fn open_with_ticket(&self, ticket: &str) -> Result<DownloadStream, TransferError> {
        if !is_valid_transfer_id(ticket) {
            return Err(TransferError::NotFound);
        }

        let entry = {
            let now_ms = current_time_ms();
            let mut tickets = self.tickets.write().await;
            tickets.retain(|_, item| item.expires_at_ms > now_ms);
            tickets.remove(ticket).ok_or(TransferError::NotFound)?
        };

        self.open_for_download(&entry.file_id, &entry.device_id, &entry.device_label)
            .await
    }

    /// Subscribes a connected mobile browser to live SSE events, enforcing connection limits.
    pub fn subscribe_events(
        &self,
    ) -> Result<(broadcast::Receiver<ServerEvent>, OwnedSemaphorePermit), TransferError> {
        let permit = self
            .sse_slots
            .clone()
            .try_acquire_owned()
            .map_err(|_| TransferError::TooManyDownloads)?;
        Ok((self.events_tx.subscribe(), permit))
    }

    fn emit_files_updated(&self, count: usize) {
        let _ = self.events_tx.send(ServerEvent::FilesUpdated { count });
    }

    /// Registers one or more selected file paths without copying their contents.
    pub async fn add_files(&self, paths: Vec<PathBuf>) -> Result<Vec<DesktopFileInfo>, String> {
        let mut new_entries = Vec::new();
        let now_ms = current_time_ms();

        for path in paths {
            let metadata = match tokio::fs::metadata(&path).await {
                Ok(meta) if meta.is_file() => meta,
                _ => continue,
            };

            let canonical_path = tokio::fs::canonicalize(&path)
                .await
                .unwrap_or_else(|_| path.clone());
            let filename = extract_filename(&path);
            let extension = extract_extension(&filename);
            let id = generate_secure_token().map_err(|err| err.to_string())?;

            new_entries.push(SharedFileEntry {
                id,
                path,
                canonical_path,
                filename,
                extension,
                size_bytes: metadata.len(),
                added_at_ms: now_ms,
            });
        }

        let mut added_any = false;
        let count = if !new_entries.is_empty() {
            let mut files = self.files.write().await;
            for entry in new_entries {
                let already_shared = files
                    .values()
                    .any(|existing| existing.canonical_path == entry.canonical_path);
                if !already_shared {
                    files.insert(entry.id.clone(), entry);
                    added_any = true;
                }
            }
            files.len()
        } else {
            self.files.read().await.len()
        };

        if added_any {
            self.emit_files_updated(count);
        }

        Ok(self.list_desktop_files().await)
    }

    /// Removes a single file from the available download list by file ID.
    pub async fn remove_file(&self, id: &str) -> Vec<DesktopFileInfo> {
        let (removed, count) = {
            let mut files = self.files.write().await;
            let existed = files.remove(id).is_some();
            (existed, files.len())
        };
        if removed {
            self.emit_files_updated(count);
        }
        self.list_desktop_files().await
    }

    /// Clears all shared files from the available download list.
    pub async fn clear_files(&self) {
        let had_files = {
            let mut files = self.files.write().await;
            let had = !files.is_empty();
            files.clear();
            had
        };
        if had_files {
            self.emit_files_updated(0);
        }
    }

    /// Cancels all active transfers (called when the server stops).
    pub async fn cancel_all_active(&self) {
        let active: Vec<Arc<LiveTransferState>> = {
            let transfers = self.transfers.read().await;
            transfers.values().cloned().collect()
        };

        let now_ms = current_time_ms();
        for live in active {
            let mut st = live.status.write().await;
            if *st == TransferStatus::Active {
                *st = TransferStatus::Cancelled;
                live.cancel_token.cancel();
                live.completed_at_ms
                    .compare_exchange(0, now_ms, Ordering::Relaxed, Ordering::Relaxed)
                    .ok();
                let mut err = live.error.write().await;
                if err.is_none() {
                    *err = Some("Server stopped.".to_string());
                }
            }
        }
    }

    /// Lists available files for paired mobile clients (no Windows paths exposed).
    pub async fn list_public_files(&self) -> Vec<PublicFileInfo> {
        let files = self.files.read().await;
        let mut list: Vec<(&SharedFileEntry, PublicFileInfo)> = files
            .values()
            .map(|entry| {
                (
                    entry,
                    PublicFileInfo {
                        id: entry.id.clone(),
                        filename: entry.filename.clone(),
                        extension: entry.extension.clone(),
                        size_bytes: entry.size_bytes,
                    },
                )
            })
            .collect();

        list.sort_by(|(a, _), (b, _)| {
            a.added_at_ms
                .cmp(&b.added_at_ms)
                .then_with(|| a.filename.cmp(&b.filename))
        });

        list.into_iter().map(|(_, info)| info).collect()
    }

    /// Lists available files for the Windows desktop UI.
    pub async fn list_desktop_files(&self) -> Vec<DesktopFileInfo> {
        let files = self.files.read().await;
        let mut list: Vec<(&SharedFileEntry, DesktopFileInfo)> = files
            .values()
            .map(|entry| {
                (
                    entry,
                    DesktopFileInfo {
                        id: entry.id.clone(),
                        filename: entry.filename.clone(),
                        extension: entry.extension.clone(),
                        size_bytes: entry.size_bytes,
                        path: entry.path.to_string_lossy().into_owned(),
                    },
                )
            })
            .collect();

        list.sort_by(|(a, _), (b, _)| {
            a.added_at_ms
                .cmp(&b.added_at_ms)
                .then_with(|| a.filename.cmp(&b.filename))
        });

        list.into_iter().map(|(_, info)| info).collect()
    }

    /// Opens an explicitly shared file for asynchronous streaming download and
    /// creates a tracked `TransferRecord` owned by `(device_id, device_label)`.
    pub async fn open_for_download(
        &self,
        file_id: &str,
        device_id: &str,
        device_label: &str,
    ) -> Result<DownloadStream, TransferError> {
        if !is_valid_transfer_id(file_id) {
            return Err(TransferError::NotFound);
        }

        let (path, filename) = {
            let files = self.files.read().await;
            let entry = files.get(file_id).ok_or(TransferError::NotFound)?;
            (entry.path.clone(), entry.filename.clone())
        };

        let permit = self
            .download_slots
            .clone()
            .try_acquire_owned()
            .map_err(|_| TransferError::TooManyDownloads)?;

        let file = File::open(&path).await.map_err(|err| match err.kind() {
            io::ErrorKind::NotFound => TransferError::SourceUnavailable,
            io::ErrorKind::PermissionDenied => TransferError::PermissionDenied,
            _ => TransferError::IoError(err.to_string()),
        })?;

        let metadata = file
            .metadata()
            .await
            .map_err(|_| TransferError::SourceUnavailable)?;
        if !metadata.is_file() {
            return Err(TransferError::SourceUnavailable);
        }

        let transfer_id =
            generate_secure_token().map_err(|err| TransferError::IoError(err.to_string()))?;
        let total_bytes = metadata.len();
        let started_at_ms = current_time_ms();
        let history = self.history.read().await.clone();

        if let Some(store) = history.as_ref() {
            let _ = store.record_start(
                &transfer_id,
                &filename,
                total_bytes,
                HistoryDirection::Outgoing,
                device_label,
                started_at_ms,
            );
        }

        let live = Arc::new(LiveTransferState {
            id: transfer_id.clone(),
            file_id: file_id.to_string(),
            filename: filename.clone(),
            device_id: device_id.to_string(),
            device_label: device_label.to_string(),
            total_bytes,
            started_at_ms,
            started_instant: Instant::now(),
            bytes_sent: AtomicU64::new(0),
            client_bytes_received: AtomicU64::new(0),
            has_client_progress: AtomicBool::new(false),
            client_confirmed_done: AtomicBool::new(false),
            peak_speed_bps: AtomicU64::new(0),
            cancel_token: CancellationToken::new(),
            status: RwLock::new(TransferStatus::Active),
            completed_at_ms: AtomicU64::new(0),
            error: RwLock::new(None),
            history,
        });

        {
            let mut transfers = self.transfers.write().await;
            transfers.insert(transfer_id.clone(), Arc::clone(&live));
            prune_finished_history(&mut transfers);
        }

        let tracked = TrackedFile {
            file,
            live,
            _permit: permit,
            finished: false,
        };

        Ok(DownloadStream {
            transfer_id,
            filename: sanitize_header_filename(&filename),
            size_bytes: total_bytes,
            stream: ReaderStream::with_capacity(tracked, self.buffer_bytes),
        })
    }

    /// Updates client-reported download progress for a transfer owned by `device_id`.
    pub async fn report_client_progress(
        &self,
        transfer_id: &str,
        device_id: &str,
        bytes_received: u64,
        status: Option<TransferStatus>,
        error: Option<String>,
    ) -> Result<(), TransferError> {
        if !is_valid_transfer_id(transfer_id) {
            return Err(TransferError::TransferNotFound);
        }

        let live = {
            let transfers = self.transfers.read().await;
            transfers
                .get(transfer_id)
                .cloned()
                .ok_or(TransferError::TransferNotFound)?
        };

        if live.device_id != device_id {
            return Err(TransferError::Forbidden);
        }

        let clamped = bytes_received.min(live.total_bytes);
        live.client_bytes_received.store(clamped, Ordering::Relaxed);
        live.has_client_progress.store(true, Ordering::Relaxed);

        if let Some(next) = status {
            match next {
                TransferStatus::Completed => {
                    live.client_confirmed_done.store(true, Ordering::Relaxed);
                    let mut st = live.status.write().await;
                    if *st == TransferStatus::Active || *st == TransferStatus::Completed {
                        *st = TransferStatus::Completed;
                        live.completed_at_ms
                            .compare_exchange(
                                0,
                                current_time_ms(),
                                Ordering::Relaxed,
                                Ordering::Relaxed,
                            )
                            .ok();
                    }
                }
                TransferStatus::Cancelled => {
                    live.cancel_token.cancel();
                    let mut st = live.status.write().await;
                    if *st == TransferStatus::Active {
                        *st = TransferStatus::Cancelled;
                        live.completed_at_ms
                            .compare_exchange(
                                0,
                                current_time_ms(),
                                Ordering::Relaxed,
                                Ordering::Relaxed,
                            )
                            .ok();
                        let mut err_slot = live.error.write().await;
                        *err_slot = error.or_else(|| Some("Cancelled on device.".to_string()));
                    }
                }
                TransferStatus::Failed => {
                    live.cancel_token.cancel();
                    let mut st = live.status.write().await;
                    if *st == TransferStatus::Active {
                        *st = TransferStatus::Failed;
                        live.completed_at_ms
                            .compare_exchange(
                                0,
                                current_time_ms(),
                                Ordering::Relaxed,
                                Ordering::Relaxed,
                            )
                            .ok();
                        let mut err_slot = live.error.write().await;
                        *err_slot =
                            error.or_else(|| Some("Download failed on device.".to_string()));
                    }
                }
                TransferStatus::Active => {}
            }
        }

        Ok(())
    }

    /// Cancels an active transfer initiated by `device_id`. Rejects other devices.
    pub async fn cancel_by_device(
        &self,
        transfer_id: &str,
        device_id: &str,
    ) -> Result<bool, TransferError> {
        let live = self.get_transfer(transfer_id).await?;
        if live.device_id != device_id {
            return Err(TransferError::Forbidden);
        }
        Ok(cancel_live_transfer(&live, "Cancelled on Android device.", &self.events_tx).await)
    }

    /// Cancels any active transfer from the authorized Windows desktop app.
    pub async fn cancel_by_desktop(&self, transfer_id: &str) -> Result<bool, TransferError> {
        let live = self.get_transfer(transfer_id).await?;
        Ok(cancel_live_transfer(&live, "Cancelled on Windows desktop.", &self.events_tx).await)
    }

    /// Removes completed, failed, and cancelled records while keeping active transfers.
    pub async fn clear_finished_transfers(&self) {
        let mut transfers = self.transfers.write().await;
        let mut keep = HashMap::new();
        for (id, live) in transfers.drain() {
            let st = *live.status.read().await;
            if st == TransferStatus::Active {
                keep.insert(id, live);
            }
        }
        *transfers = keep;
    }

    /// Returns all active and recent finished transfer records, newest first.
    pub async fn list_transfers(&self) -> Vec<TransferRecord> {
        let lives: Vec<Arc<LiveTransferState>> = {
            let transfers = self.transfers.read().await;
            transfers.values().cloned().collect()
        };

        let now_ms = current_time_ms();
        let mut records = Vec::with_capacity(lives.len());
        for live in lives {
            records.push(live.snapshot_async(now_ms).await);
        }

        records.sort_by(|a, b| {
            let a_active = a.status == TransferStatus::Active;
            let b_active = b.status == TransferStatus::Active;
            b_active
                .cmp(&a_active)
                .then_with(|| b.started_at_ms.cmp(&a.started_at_ms))
        });
        records
    }

    async fn get_transfer(
        &self,
        transfer_id: &str,
    ) -> Result<Arc<LiveTransferState>, TransferError> {
        if !is_valid_transfer_id(transfer_id) {
            return Err(TransferError::TransferNotFound);
        }
        let transfers = self.transfers.read().await;
        transfers
            .get(transfer_id)
            .cloned()
            .ok_or(TransferError::TransferNotFound)
    }
}

async fn cancel_live_transfer(
    live: &LiveTransferState,
    reason: &str,
    events_tx: &broadcast::Sender<ServerEvent>,
) -> bool {
    let mut st = live.status.write().await;
    if *st != TransferStatus::Active {
        return false;
    }
    *st = TransferStatus::Cancelled;
    live.cancel_token.cancel();
    live.completed_at_ms
        .compare_exchange(0, current_time_ms(), Ordering::Relaxed, Ordering::Relaxed)
        .ok();
    let mut err_slot = live.error.write().await;
    if err_slot.is_none() {
        *err_slot = Some(reason.to_string());
    }
    let _ = events_tx.send(ServerEvent::TransferCancelled {
        transfer_id: live.id.clone(),
    });
    true
}

fn prune_finished_history(transfers: &mut HashMap<String, Arc<LiveTransferState>>) {
    let now_ms = current_time_ms();
    let mut finished: Vec<(String, u64)> = Vec::new();
    for (id, live) in transfers.iter() {
        let snap = live.snapshot(now_ms);
        if snap.status != TransferStatus::Active {
            finished.push((id.clone(), snap.started_at_ms));
        }
    }
    if finished.len() <= MAX_FINISHED_HISTORY {
        return;
    }
    finished.sort_by_key(|(_, started)| *started);
    let remove_count = finished.len() - MAX_FINISHED_HISTORY;
    for (id, _) in finished.into_iter().take(remove_count) {
        transfers.remove(&id);
    }
}

/// Ensures transfer/file IDs contain only lowercase hex characters and match token length.
pub fn is_valid_transfer_id(id: &str) -> bool {
    id.len() == 64 && id.bytes().all(|b| b.is_ascii_hexdigit())
}

fn extract_filename(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .filter(|name| !name.trim().is_empty())
        .unwrap_or_else(|| "file".to_string())
}

fn extract_extension(filename: &str) -> String {
    Path::new(filename)
        .extension()
        .map(|ext| ext.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default()
}

/// Sanitizes a filename for safe use inside an HTTP `Content-Disposition` header.
pub fn sanitize_header_filename(raw: &str) -> String {
    let base = raw.rsplit(['/', '\\']).next().unwrap_or("file");
    let cleaned: String = base
        .chars()
        .filter(|c| !c.is_control() && *c != '"' && *c != ';' && *c != '\\' && *c != '/')
        .take(MAX_HEADER_FILENAME_LEN)
        .collect();
    let trimmed = cleaned.trim().trim_matches('.');
    if trimmed.is_empty() {
        "download".to_string()
    } else {
        trimmed.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};
    use tokio_stream::StreamExt;

    fn unique_temp_file(name: &str) -> PathBuf {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        std::env::temp_dir().join(format!("rustdrop_test_{stamp}_{name}"))
    }

    #[test]
    fn sanitizes_header_filenames_safely() {
        assert_eq!(sanitize_header_filename("report.pdf"), "report.pdf");
        assert_eq!(
            sanitize_header_filename("..\\..\\secret\"name\r\n.txt"),
            "secretname.txt"
        );
        assert_eq!(sanitize_header_filename("/etc/passwd"), "passwd");
        assert_eq!(sanitize_header_filename("   \r\n  "), "download");
        assert_eq!(
            sanitize_header_filename("file;evil=1.zip"),
            "fileevil=1.zip"
        );
    }

    #[test]
    fn validates_transfer_id_format() {
        let token = generate_secure_token().expect("token should generate");
        assert!(is_valid_transfer_id(&token));
        assert!(!is_valid_transfer_id("../secret"));
        assert!(!is_valid_transfer_id("short"));
        assert!(!is_valid_transfer_id(&"z".repeat(64)));
    }

    #[tokio::test]
    async fn registers_emits_sse_events_and_removes_files() {
        let temp_path = unique_temp_file("hello.txt");
        tokio::fs::write(&temp_path, b"hello rustdrop")
            .await
            .expect("failed to write temp file");

        let manager = TransferManager::new();
        let (mut rx, _permit) = manager.subscribe_events().expect("subscribe failed");

        let added = manager
            .add_files(vec![temp_path.clone(), temp_path.clone()])
            .await
            .expect("add_files failed");
        assert_eq!(added.len(), 1);
        assert_eq!(rx.try_recv(), Ok(ServerEvent::FilesUpdated { count: 1 }));

        let after_remove = manager.remove_file(&added[0].id).await;
        assert!(after_remove.is_empty());
        assert_eq!(rx.try_recv(), Ok(ServerEvent::FilesUpdated { count: 0 }));

        let _ = tokio::fs::remove_file(&temp_path).await;
    }

    #[tokio::test]
    async fn tracks_progress_cancellation_and_ownership() {
        let temp_path = unique_temp_file("tracked.bin");
        let payload = vec![42u8; 256 * 1024];
        tokio::fs::write(&temp_path, &payload)
            .await
            .expect("write failed");

        let manager = TransferManager::new();
        let added = manager
            .add_files(vec![temp_path.clone()])
            .await
            .expect("add_files failed");
        let file_id = added[0].id.clone();

        let dl = manager
            .open_for_download(&file_id, "device-a", "Android A")
            .await
            .expect("open failed");
        let transfer_id = dl.transfer_id.clone();

        // Another device must not be able to report progress or cancel.
        assert!(matches!(
            manager.cancel_by_device(&transfer_id, "device-b").await,
            Err(TransferError::Forbidden)
        ));
        assert!(matches!(
            manager
                .report_client_progress(&transfer_id, "device-b", 10, None, None)
                .await,
            Err(TransferError::Forbidden)
        ));

        // Owner reports progress.
        manager
            .report_client_progress(&transfer_id, "device-a", 128 * 1024, None, None)
            .await
            .expect("progress update failed");

        // Cancel by owner stops stream.
        let cancelled = manager
            .cancel_by_device(&transfer_id, "device-a")
            .await
            .expect("cancel failed");
        assert!(cancelled);

        drop(dl);

        let list = manager.list_transfers().await;
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].status, TransferStatus::Cancelled);
        assert_eq!(list[0].client_bytes_received, Some(128 * 1024));

        manager.clear_finished_transfers().await;
        assert!(manager.list_transfers().await.is_empty());

        let _ = tokio::fs::remove_file(&temp_path).await;
    }

    #[tokio::test]
    async fn streams_complete_file_and_marks_completed() {
        let temp_path = unique_temp_file("complete.bin");
        let expected = vec![7u8; 300 * 1024];
        tokio::fs::write(&temp_path, &expected)
            .await
            .expect("write failed");

        let manager = TransferManager::new();
        let added = manager
            .add_files(vec![temp_path.clone()])
            .await
            .expect("add_files failed");
        let mut dl = manager
            .open_for_download(&added[0].id, "device-1", "Infinix Note 10 Pro")
            .await
            .expect("open failed");

        let mut received = Vec::with_capacity(expected.len());
        while let Some(chunk) = dl.stream.next().await {
            received.extend_from_slice(&chunk.expect("chunk read failed"));
        }
        drop(dl);

        assert_eq!(received.len(), expected.len());
        assert_eq!(received, expected);

        let records = manager.list_transfers().await;
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].status, TransferStatus::Completed);
        assert_eq!(records[0].server_bytes_sent, expected.len() as u64);

        let _ = tokio::fs::remove_file(&temp_path).await;
    }

    #[tokio::test]
    async fn enforces_concurrent_download_limit() {
        let temp_path = unique_temp_file("concurrent.bin");
        tokio::fs::write(&temp_path, b"0123456789")
            .await
            .expect("write failed");

        let manager = TransferManager::with_max_concurrent(1);
        let added = manager
            .add_files(vec![temp_path.clone()])
            .await
            .expect("add_files failed");
        let id = added[0].id.clone();

        let first = manager
            .open_for_download(&id, "d1", "Phone 1")
            .await
            .expect("first download should acquire slot");
        assert!(matches!(
            manager.open_for_download(&id, "d2", "Phone 2").await,
            Err(TransferError::TooManyDownloads)
        ));

        drop(first);
        let second = manager.open_for_download(&id, "d2", "Phone 2").await;
        assert!(second.is_ok());

        let _ = tokio::fs::remove_file(&temp_path).await;
    }

    #[tokio::test]
    async fn rejects_unknown_and_missing_files() {
        let manager = TransferManager::new();
        let unknown_id = generate_secure_token().expect("token failed");
        assert!(matches!(
            manager.open_for_download(&unknown_id, "d1", "Phone").await,
            Err(TransferError::NotFound)
        ));
        assert!(matches!(
            manager
                .open_for_download("../../etc/passwd", "d1", "Phone")
                .await,
            Err(TransferError::NotFound)
        ));

        let temp_path = unique_temp_file("ephemeral.txt");
        tokio::fs::write(&temp_path, b"temp")
            .await
            .expect("write failed");
        let added = manager
            .add_files(vec![temp_path.clone()])
            .await
            .expect("add_files failed");
        let _ = tokio::fs::remove_file(&temp_path).await;

        assert!(matches!(
            manager.open_for_download(&added[0].id, "d1", "Phone").await,
            Err(TransferError::SourceUnavailable)
        ));
    }

    #[tokio::test]
    #[ignore = "Manual performance benchmark comparing 64KB, 256KB, 512KB, and 1MB buffers"]
    async fn benchmark_stream_buffer_sizes() {
        let size_bytes = 50 * 1024 * 1024usize; // 50 MB temp file
        let temp_path = unique_temp_file("bench_50mb.bin");
        let chunk = vec![0x5Au8; 1024 * 1024];
        {
            let mut f = File::create(&temp_path).await.expect("create failed");
            use tokio::io::AsyncWriteExt;
            for _ in 0..(size_bytes / chunk.len()) {
                f.write_all(&chunk).await.expect("write failed");
            }
            f.flush().await.expect("flush failed");
        }

        for buf_kb in [64usize, 256, 512, 1024] {
            let manager = TransferManager::with_options(4, buf_kb * 1024);
            let added = manager
                .add_files(vec![temp_path.clone()])
                .await
                .expect("add_files failed");
            let start = Instant::now();
            let mut dl = manager
                .open_for_download(&added[0].id, "bench", "Benchmark")
                .await
                .expect("open failed");
            let mut total = 0usize;
            while let Some(c) = dl.stream.next().await {
                total += c.expect("read failed").len();
            }
            let secs = start.elapsed().as_secs_f64();
            let mbps = (total as f64 / (1024.0 * 1024.0)) / secs;
            println!(
                "buffer={buf_kb}KB total={total}B elapsed={secs:.4}s throughput={mbps:.1} MB/s"
            );
        }

        let _ = tokio::fs::remove_file(&temp_path).await;
    }
}
