use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Instant;

use serde::{Deserialize, Serialize};
use thiserror::Error;
use tokio::fs::{self, File};
use tokio::io::{AsyncWriteExt, BufWriter};
use tokio::sync::{OwnedSemaphorePermit, RwLock, Semaphore};
use tokio_util::sync::CancellationToken;

use crate::history::{HistoryDirection, HistoryStatus, HistoryStore};
use crate::server::pairing::{current_time_ms, generate_secure_token};
use crate::server::transfer::is_valid_transfer_id;

/// Maximum number of simultaneous incoming uploads allowed.
pub const MAX_CONCURRENT_UPLOADS: usize = 3;

/// Maximum allowed single upload file size (10 GiB).
pub const MAX_UPLOAD_FILE_BYTES: u64 = 10 * 1024 * 1024 * 1024;

/// Write buffer size used when streaming uploads directly to disk (256 KiB).
const UPLOAD_WRITE_BUFFER_BYTES: usize = 256 * 1024;

/// Maximum number of finished upload records kept in memory.
const MAX_FINISHED_UPLOAD_HISTORY: usize = 50;

/// Maximum sanitized filename length (preserving extension where possible).
const MAX_FILENAME_LEN: usize = 180;

/// Lifecycle state of an incoming upload.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UploadStatus {
    Active,
    Completed,
    Failed,
    Cancelled,
}

/// Upload record sent to the Windows desktop UI over Tauri IPC.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UploadRecord {
    pub id: String,
    pub filename: String,
    pub device_id: String,
    pub device_label: String,
    pub status: UploadStatus,
    pub total_bytes: u64,
    pub bytes_received: u64,
    pub speed_bytes_per_sec: u64,
    pub destination_dir: String,
    pub saved_path: Option<String>,
    pub started_at_ms: u64,
    pub completed_at_ms: Option<u64>,
    pub elapsed_ms: u64,
    pub error: Option<String>,
}

/// Public upload status returned only to the owning Android device.
///
/// Intentionally omits the Windows destination directory and saved path.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PublicUploadStatus {
    pub id: String,
    pub filename: String,
    pub status: UploadStatus,
    pub total_bytes: u64,
    pub bytes_received: u64,
    pub error: Option<String>,
}

/// Errors produced by incoming upload operations.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum UploadError {
    #[error("No destination folder is selected on Windows. Choose one in RustDrop first.")]
    DestinationNotSet,

    #[error("The destination folder is unavailable or not writable: {0}")]
    InvalidDestination(String),

    #[error("Upload exceeds the maximum allowed size.")]
    FileTooLarge,

    #[error("Too many uploads in progress. Please try again shortly.")]
    TooManyUploads,

    #[error("The requested upload was not found.")]
    NotFound,

    #[error("You do not have permission to access this upload.")]
    Forbidden,

    #[error("Upload was cancelled.")]
    Cancelled,

    #[error("Failed to save uploaded file: {0}")]
    IoError(String),
}

struct LiveUploadState {
    id: String,
    filename: RwLock<String>,
    device_id: String,
    device_label: String,
    destination_dir: String,
    saved_path: RwLock<Option<String>>,
    total_bytes: u64,
    bytes_received: AtomicU64,
    started_at_ms: u64,
    started_instant: Instant,
    completed_at_ms: AtomicU64,
    status: RwLock<UploadStatus>,
    error: RwLock<Option<String>>,
    cancel_token: CancellationToken,
    history: Option<Arc<HistoryStore>>,
}

impl LiveUploadState {
    async fn to_record(&self, now_ms: u64) -> UploadRecord {
        let status = *self.status.read().await;
        let filename = self.filename.read().await.clone();
        let saved_path = self.saved_path.read().await.clone();
        let error = self.error.read().await.clone();
        let bytes_received = self.bytes_received.load(Ordering::Relaxed);
        let done_raw = self.completed_at_ms.load(Ordering::Relaxed);
        let completed_at_ms = if done_raw > 0 { Some(done_raw) } else { None };
        let elapsed_ms = match completed_at_ms {
            Some(done) => done.saturating_sub(self.started_at_ms),
            None => now_ms.saturating_sub(self.started_at_ms),
        };
        let speed_bytes_per_sec = if elapsed_ms >= 50 {
            bytes_received.saturating_mul(1000) / elapsed_ms
        } else {
            0
        };

        UploadRecord {
            id: self.id.clone(),
            filename,
            device_id: self.device_id.clone(),
            device_label: self.device_label.clone(),
            status,
            total_bytes: self.total_bytes,
            bytes_received,
            speed_bytes_per_sec,
            destination_dir: self.destination_dir.clone(),
            saved_path,
            started_at_ms: self.started_at_ms,
            completed_at_ms,
            elapsed_ms,
            error,
        }
    }

    async fn to_public_status(&self) -> PublicUploadStatus {
        PublicUploadStatus {
            id: self.id.clone(),
            filename: self.filename.read().await.clone(),
            status: *self.status.read().await,
            total_bytes: self.total_bytes,
            bytes_received: self.bytes_received.load(Ordering::Relaxed),
            error: self.error.read().await.clone(),
        }
    }

    async fn mark_terminal(&self, status: UploadStatus, error: Option<String>) {
        let mut st = self.status.write().await;
        if *st != UploadStatus::Active {
            return;
        }
        *st = status;
        let now_ms = current_time_ms();
        self.completed_at_ms
            .compare_exchange(0, now_ms, Ordering::Relaxed, Ordering::Relaxed)
            .ok();
        if let Some(msg) = error.as_deref() {
            let mut slot = self.error.write().await;
            if slot.is_none() {
                *slot = Some(msg.to_string());
            }
        }
        if let Some(history) = self.history.as_ref() {
            let elapsed = now_ms.saturating_sub(self.started_at_ms);
            let received = self.bytes_received.load(Ordering::Relaxed);
            let avg_speed = if elapsed >= 50 {
                Some(received.saturating_mul(1000) / elapsed)
            } else {
                None
            };
            let h_status = match status {
                UploadStatus::Completed => HistoryStatus::Completed,
                UploadStatus::Cancelled => HistoryStatus::Cancelled,
                UploadStatus::Failed => HistoryStatus::Failed,
                UploadStatus::Active => HistoryStatus::Interrupted,
            };
            let _ = history.record_finish(&self.id, h_status, now_ms, avg_speed, error.as_deref());
        }
    }
}

/// Active streaming upload session holding a buffered temp file and RAII cleanup guard.
pub struct UploadSession {
    pub id: String,
    pub cancel_token: CancellationToken,
    live: Arc<LiveUploadState>,
    dest_dir: PathBuf,
    temp_path: PathBuf,
    writer: Option<BufWriter<File>>,
    max_file_bytes: u64,
    _permit: OwnedSemaphorePermit,
    finalized: bool,
}

impl UploadSession {
    /// Streams a chunk directly to the temporary file on disk.
    pub async fn write_chunk(&mut self, data: &[u8]) -> Result<(), UploadError> {
        if self.cancel_token.is_cancelled() {
            return Err(UploadError::Cancelled);
        }

        let current = self.live.bytes_received.load(Ordering::Relaxed);
        let next = current.saturating_add(data.len() as u64);
        if next > self.max_file_bytes {
            return Err(UploadError::FileTooLarge);
        }

        let writer = self
            .writer
            .as_mut()
            .ok_or_else(|| UploadError::IoError("Upload writer already closed.".to_string()))?;

        writer.write_all(data).await.map_err(|err| {
            let msg = format_io_error(err);
            UploadError::IoError(msg)
        })?;

        self.live.bytes_received.store(next, Ordering::Relaxed);
        Ok(())
    }

    /// Flushes the temporary file and atomically moves it into the destination folder
    /// using a collision-safe unique filename.
    pub async fn finish(mut self) -> Result<PublicUploadStatus, UploadError> {
        if self.cancel_token.is_cancelled() {
            self.cleanup_temp_and_mark(UploadStatus::Cancelled, "Upload cancelled.".to_string())
                .await;
            return Err(UploadError::Cancelled);
        }

        let Some(mut writer) = self.writer.take() else {
            return Err(UploadError::IoError(
                "Upload already finalized.".to_string(),
            ));
        };

        if let Err(err) = writer.flush().await {
            let msg = format_io_error(err);
            self.cleanup_temp_and_mark(UploadStatus::Failed, msg.clone())
                .await;
            return Err(UploadError::IoError(msg));
        }
        drop(writer);

        // Re-validate destination directory before final move.
        validate_destination_dir(&self.dest_dir).await?;

        let desired_name = self.live.filename.read().await.clone();
        let final_path = unique_destination_path(&self.dest_dir, &desired_name);

        if let Err(err) = fs::rename(&self.temp_path, &final_path).await {
            let msg = format_io_error(err);
            self.cleanup_temp_and_mark(UploadStatus::Failed, msg.clone())
                .await;
            return Err(UploadError::IoError(msg));
        }

        let final_filename = final_path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or(desired_name);

        *self.live.filename.write().await = final_filename;
        *self.live.saved_path.write().await = Some(final_path.to_string_lossy().into_owned());
        self.live.mark_terminal(UploadStatus::Completed, None).await;
        self.finalized = true;

        Ok(self.live.to_public_status().await)
    }

    /// Cancels or fails the upload and immediately removes its temporary `.part` file.
    pub async fn abort(mut self, status: UploadStatus, reason: String) {
        self.cleanup_temp_and_mark(status, reason).await;
    }

    async fn cleanup_temp_and_mark(&mut self, status: UploadStatus, reason: String) {
        if self.finalized {
            return;
        }
        self.finalized = true;
        self.writer.take();
        let _ = fs::remove_file(&self.temp_path).await;
        self.live.mark_terminal(status, Some(reason)).await;
    }

    #[cfg(test)]
    pub fn elapsed_ms(&self) -> u64 {
        self.live.started_instant.elapsed().as_millis() as u64
    }
}

impl Drop for UploadSession {
    fn drop(&mut self) {
        if !self.finalized {
            self.writer.take();
            let temp_path = self.temp_path.clone();
            let live = Arc::clone(&self.live);
            let is_cancelled = self.cancel_token.is_cancelled();
            // Best-effort synchronous cleanup if dropped unexpectedly (e.g. client disconnect).
            let _ = std::fs::remove_file(temp_path);
            let now_ms = current_time_ms();
            live.completed_at_ms
                .compare_exchange(0, now_ms, Ordering::Relaxed, Ordering::Relaxed)
                .ok();
            if let Ok(mut st) = live.status.try_write() {
                if *st == UploadStatus::Active {
                    *st = if is_cancelled {
                        UploadStatus::Cancelled
                    } else {
                        UploadStatus::Failed
                    };
                }
            }
            if let Ok(mut err) = live.error.try_write() {
                if err.is_none() {
                    *err = Some(if is_cancelled {
                        "Upload cancelled.".to_string()
                    } else {
                        "Connection closed before upload finished.".to_string()
                    });
                }
            };
        }
        let _ = self.live.started_instant.elapsed();
    }
}

/// Thread-safe manager for destination folder validation and incoming Android uploads.
pub struct UploadManager {
    destination: RwLock<Option<PathBuf>>,
    uploads: RwLock<HashMap<String, Arc<LiveUploadState>>>,
    upload_slots: Arc<Semaphore>,
    max_file_bytes: u64,
    history: RwLock<Option<Arc<HistoryStore>>>,
}

impl Default for UploadManager {
    fn default() -> Self {
        Self::new()
    }
}

impl UploadManager {
    pub fn new() -> Self {
        Self::with_limits(MAX_CONCURRENT_UPLOADS, MAX_UPLOAD_FILE_BYTES)
    }

    pub fn with_limits(max_concurrent: usize, max_file_bytes: u64) -> Self {
        Self {
            destination: RwLock::new(None),
            uploads: RwLock::new(HashMap::new()),
            upload_slots: Arc::new(Semaphore::new(max_concurrent)),
            max_file_bytes,
            history: RwLock::new(None),
        }
    }

    /// Attaches a persistent `HistoryStore` so incoming uploads are recorded.
    pub async fn set_history(&self, store: Arc<HistoryStore>) {
        *self.history.write().await = Some(store);
    }

    /// Validates and sets the explicit destination folder for incoming uploads.
    pub async fn set_destination(&self, path: Option<PathBuf>) -> Result<Option<String>, String> {
        match path {
            None => {
                *self.destination.write().await = None;
                Ok(None)
            }
            Some(dir) => {
                validate_destination_dir(&dir)
                    .await
                    .map_err(|err| err.to_string())?;
                let canonical = fs::canonicalize(&dir).await.unwrap_or(dir);
                let display = canonical.to_string_lossy().into_owned();
                *self.destination.write().await = Some(canonical);
                Ok(Some(display))
            }
        }
    }

    /// Returns the currently selected destination folder path, if any.
    pub async fn get_destination(&self) -> Option<String> {
        self.destination
            .read()
            .await
            .as_ref()
            .map(|p| p.to_string_lossy().into_owned())
    }

    /// Returns `true` if a destination folder is currently configured.
    pub async fn is_enabled(&self) -> bool {
        self.destination.read().await.is_some()
    }

    /// Begins a new streaming upload directly into a temporary file inside the
    /// validated destination directory.
    pub async fn begin_upload(
        &self,
        raw_filename: &str,
        expected_size: u64,
        device_id: &str,
        device_label: &str,
        provided_upload_id: Option<&str>,
    ) -> Result<UploadSession, UploadError> {
        if expected_size > self.max_file_bytes {
            return Err(UploadError::FileTooLarge);
        }

        let dest_dir = self
            .destination
            .read()
            .await
            .clone()
            .ok_or(UploadError::DestinationNotSet)?;

        validate_destination_dir(&dest_dir).await?;

        let permit = self
            .upload_slots
            .clone()
            .try_acquire_owned()
            .map_err(|_| UploadError::TooManyUploads)?;

        let upload_id = match provided_upload_id.filter(|id| is_valid_transfer_id(id)) {
            Some(id) => id.to_string(),
            None => generate_secure_token().map_err(|e| UploadError::IoError(e.to_string()))?,
        };

        let safe_filename = sanitize_upload_filename(raw_filename);
        let temp_path = dest_dir.join(format!(".rustdrop-{upload_id}.part"));

        let file = File::create(&temp_path)
            .await
            .map_err(|err| UploadError::IoError(format_io_error(err)))?;
        let writer = BufWriter::with_capacity(UPLOAD_WRITE_BUFFER_BYTES, file);
        let started_at_ms = current_time_ms();
        let history = self.history.read().await.clone();

        if let Some(store) = history.as_ref() {
            let _ = store.record_start(
                &upload_id,
                &safe_filename,
                expected_size,
                HistoryDirection::Incoming,
                device_label,
                started_at_ms,
            );
        }

        let live = Arc::new(LiveUploadState {
            id: upload_id.clone(),
            filename: RwLock::new(safe_filename),
            device_id: device_id.to_string(),
            device_label: device_label.to_string(),
            destination_dir: dest_dir.to_string_lossy().into_owned(),
            saved_path: RwLock::new(None),
            total_bytes: expected_size,
            bytes_received: AtomicU64::new(0),
            started_at_ms,
            started_instant: Instant::now(),
            completed_at_ms: AtomicU64::new(0),
            status: RwLock::new(UploadStatus::Active),
            error: RwLock::new(None),
            cancel_token: CancellationToken::new(),
            history,
        });

        {
            let mut uploads = self.uploads.write().await;
            uploads.insert(upload_id.clone(), Arc::clone(&live));
            prune_finished_uploads(&mut uploads).await;
        }

        Ok(UploadSession {
            id: upload_id,
            cancel_token: live.cancel_token.clone(),
            live,
            dest_dir,
            temp_path,
            writer: Some(writer),
            max_file_bytes: self.max_file_bytes,
            _permit: permit,
            finalized: false,
        })
    }

    /// Returns upload status only to the owning device.
    pub async fn status_for_device(
        &self,
        upload_id: &str,
        device_id: &str,
    ) -> Result<PublicUploadStatus, UploadError> {
        let live = self.get_upload(upload_id).await?;
        if live.device_id != device_id {
            return Err(UploadError::Forbidden);
        }
        Ok(live.to_public_status().await)
    }

    /// Cancels an active upload initiated by `device_id`.
    pub async fn cancel_by_device(
        &self,
        upload_id: &str,
        device_id: &str,
    ) -> Result<bool, UploadError> {
        let live = self.get_upload(upload_id).await?;
        if live.device_id != device_id {
            return Err(UploadError::Forbidden);
        }
        Ok(cancel_live_upload(&live, "Cancelled on Android device.").await)
    }

    /// Cancels any active upload from the authorized Windows desktop app.
    pub async fn cancel_by_desktop(&self, upload_id: &str) -> Result<bool, UploadError> {
        let live = self.get_upload(upload_id).await?;
        Ok(cancel_live_upload(&live, "Cancelled on Windows desktop.").await)
    }

    /// Cancels all active incoming uploads (called on server stop).
    pub async fn cancel_all_active(&self) {
        let lives: Vec<Arc<LiveUploadState>> =
            { self.uploads.read().await.values().cloned().collect() };
        for live in lives {
            cancel_live_upload(&live, "Server stopped.").await;
        }
    }

    /// Removes completed, failed, and cancelled upload records while keeping active ones.
    pub async fn clear_finished(&self) {
        let mut uploads = self.uploads.write().await;
        let mut keep = HashMap::new();
        for (id, live) in uploads.drain() {
            if *live.status.read().await == UploadStatus::Active {
                keep.insert(id, live);
            }
        }
        *uploads = keep;
    }

    /// Returns all active and recent finished upload records, newest first.
    pub async fn list_uploads(&self) -> Vec<UploadRecord> {
        let lives: Vec<Arc<LiveUploadState>> =
            { self.uploads.read().await.values().cloned().collect() };
        let now_ms = current_time_ms();
        let mut records = Vec::with_capacity(lives.len());
        for live in lives {
            records.push(live.to_record(now_ms).await);
        }
        records.sort_by(|a, b| {
            let a_active = a.status == UploadStatus::Active;
            let b_active = b.status == UploadStatus::Active;
            b_active
                .cmp(&a_active)
                .then_with(|| b.started_at_ms.cmp(&a.started_at_ms))
        });
        records
    }

    async fn get_upload(&self, upload_id: &str) -> Result<Arc<LiveUploadState>, UploadError> {
        if !is_valid_transfer_id(upload_id) {
            return Err(UploadError::NotFound);
        }
        self.uploads
            .read()
            .await
            .get(upload_id)
            .cloned()
            .ok_or(UploadError::NotFound)
    }
}

async fn cancel_live_upload(live: &LiveUploadState, reason: &str) -> bool {
    let mut st = live.status.write().await;
    if *st != UploadStatus::Active {
        return false;
    }
    *st = UploadStatus::Cancelled;
    live.cancel_token.cancel();
    live.completed_at_ms
        .compare_exchange(0, current_time_ms(), Ordering::Relaxed, Ordering::Relaxed)
        .ok();
    let mut err = live.error.write().await;
    if err.is_none() {
        *err = Some(reason.to_string());
    }
    true
}

async fn prune_finished_uploads(uploads: &mut HashMap<String, Arc<LiveUploadState>>) {
    let mut finished = Vec::new();
    for (id, live) in uploads.iter() {
        if *live.status.read().await != UploadStatus::Active {
            finished.push((id.clone(), live.started_at_ms));
        }
    }
    if finished.len() <= MAX_FINISHED_UPLOAD_HISTORY {
        return;
    }
    finished.sort_by_key(|(_, started)| *started);
    let remove_count = finished.len() - MAX_FINISHED_UPLOAD_HISTORY;
    for (id, _) in finished.into_iter().take(remove_count) {
        uploads.remove(&id);
    }
}

/// Verifies that `dir` exists, is a directory, and is writable by creating and deleting
/// a tiny temporary probe file.
pub async fn validate_destination_dir(dir: &Path) -> Result<(), UploadError> {
    let meta = fs::metadata(dir)
        .await
        .map_err(|err| UploadError::InvalidDestination(format_io_error(err)))?;
    if !meta.is_dir() {
        return Err(UploadError::InvalidDestination(
            "Selected path is not a folder.".to_string(),
        ));
    }

    let probe_id =
        generate_secure_token().map_err(|e| UploadError::InvalidDestination(e.to_string()))?;
    let probe_path = dir.join(format!(".rustdrop-probe-{probe_id}"));
    let file = File::create(&probe_path)
        .await
        .map_err(|err| UploadError::InvalidDestination(format_io_error(err)))?;
    drop(file);
    let _ = fs::remove_file(&probe_path).await;
    Ok(())
}

/// Sanitizes an untrusted client filename for safe saving on Windows.
///
/// Strips directory components, control chars, forbidden Windows characters,
/// reserved device names (`CON`, `NUL`, etc.), and trailing dots/spaces.
pub fn sanitize_upload_filename(raw: &str) -> String {
    let base = raw.rsplit(['/', '\\']).next().unwrap_or("upload");
    let cleaned: String = base
        .chars()
        .filter(|c| {
            !c.is_control() && !matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*')
        })
        .collect();
    let trimmed = cleaned.trim().trim_end_matches(['.', ' ']);

    if trimmed.is_empty() || trimmed == "." || trimmed == ".." {
        return "upload.bin".to_string();
    }

    let truncated = if trimmed.chars().count() > MAX_FILENAME_LEN {
        let path = Path::new(trimmed);
        let ext = path
            .extension()
            .map(|e| e.to_string_lossy().into_owned())
            .unwrap_or_default();
        let stem_budget = MAX_FILENAME_LEN.saturating_sub(ext.len() + 1).max(16);
        let stem: String = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default()
            .chars()
            .take(stem_budget)
            .collect();
        if ext.is_empty() {
            stem
        } else {
            format!("{stem}.{ext}")
        }
    } else {
        trimmed.to_string()
    };

    if is_windows_reserved_name(&truncated) {
        format!("file_{truncated}")
    } else {
        truncated
    }
}

fn is_windows_reserved_name(name: &str) -> bool {
    let stem = Path::new(name)
        .file_stem()
        .map(|s| s.to_string_lossy().to_ascii_uppercase())
        .unwrap_or_default();
    matches!(
        stem.as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    )
}

/// Generates a non-overwriting path inside `dir` by appending ` (1)`, ` (2)`, etc.
pub fn unique_destination_path(dir: &Path, sanitized_filename: &str) -> PathBuf {
    let candidate = dir.join(sanitized_filename);
    if !candidate.exists() {
        return candidate;
    }

    let path = Path::new(sanitized_filename);
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "upload".to_string());
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().into_owned())
        .unwrap_or_default();

    for index in 1..10_000 {
        let name = if ext.is_empty() {
            format!("{stem} ({index})")
        } else {
            format!("{stem} ({index}).{ext}")
        };
        let next = dir.join(name);
        if !next.exists() {
            return next;
        }
    }

    let fallback = generate_secure_token().unwrap_or_else(|_| "dup".to_string());
    if ext.is_empty() {
        dir.join(format!("{stem}-{fallback}"))
    } else {
        dir.join(format!("{stem}-{fallback}.{ext}"))
    }
}

fn format_io_error(err: io::Error) -> String {
    match err.kind() {
        io::ErrorKind::PermissionDenied => "Permission denied.".to_string(),
        io::ErrorKind::NotFound => "Path not found.".to_string(),
        io::ErrorKind::StorageFull => "Insufficient disk space.".to_string(),
        _ => err.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn unique_temp_dir(name: &str) -> PathBuf {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        std::env::temp_dir().join(format!("rustdrop_upload_test_{stamp}_{name}"))
    }

    #[test]
    fn sanitizes_traversal_and_reserved_windows_filenames() {
        assert_eq!(sanitize_upload_filename("photo.jpg"), "photo.jpg");
        assert_eq!(sanitize_upload_filename("../../etc/passwd"), "passwd");
        assert_eq!(
            sanitize_upload_filename("..\\..\\evil<name>:?.pdf"),
            "evilname.pdf"
        );
        assert_eq!(sanitize_upload_filename("CON.txt"), "file_CON.txt");
        assert_eq!(sanitize_upload_filename("nul"), "file_nul");
        assert_eq!(sanitize_upload_filename("   ...  "), "upload.bin");
    }

    #[tokio::test]
    async fn streams_upload_deduplicates_names_and_cleans_up_temp() {
        let dir = unique_temp_dir("ok");
        fs::create_dir_all(&dir).await.expect("mkdir failed");

        let manager = UploadManager::new();
        assert!(matches!(
            manager.begin_upload("a.txt", 4, "d1", "Phone", None).await,
            Err(UploadError::DestinationNotSet)
        ));

        manager
            .set_destination(Some(dir.clone()))
            .await
            .expect("set_destination failed");

        // First upload creates report.txt
        let mut s1 = manager
            .begin_upload("report.txt", 5, "d1", "Infinix", None)
            .await
            .expect("begin 1 failed");
        s1.write_chunk(b"hello").await.expect("write failed");
        let done1 = s1.finish().await.expect("finish 1 failed");
        assert_eq!(done1.filename, "report.txt");
        assert_eq!(done1.status, UploadStatus::Completed);

        // Second upload with same name creates report (1).txt without overwriting
        let mut s2 = manager
            .begin_upload("report.txt", 5, "d1", "Infinix", None)
            .await
            .expect("begin 2 failed");
        s2.write_chunk(b"world").await.expect("write failed");
        let done2 = s2.finish().await.expect("finish 2 failed");
        assert_eq!(done2.filename, "report (1).txt");

        assert_eq!(fs::read(dir.join("report.txt")).await.unwrap(), b"hello");
        assert_eq!(
            fs::read(dir.join("report (1).txt")).await.unwrap(),
            b"world"
        );

        // No leftover .part files
        let mut entries = fs::read_dir(&dir).await.unwrap();
        while let Some(entry) = entries.next_entry().await.unwrap() {
            let name = entry.file_name().to_string_lossy().to_string();
            assert!(!name.ends_with(".part"), "leftover temp file: {name}");
        }

        let _ = fs::remove_dir_all(&dir).await;
    }

    #[tokio::test]
    async fn cancellation_and_abort_remove_partial_temp_files() {
        let dir = unique_temp_dir("cancel");
        fs::create_dir_all(&dir).await.expect("mkdir failed");

        let manager = UploadManager::new();
        manager
            .set_destination(Some(dir.clone()))
            .await
            .expect("set_destination failed");

        let mut session = manager
            .begin_upload("video.mp4", 1024, "phone-a", "Phone A", None)
            .await
            .expect("begin failed");
        let id = session.id.clone();
        let temp_path = session.temp_path.clone();

        session.write_chunk(b"partial").await.expect("write failed");
        assert!(temp_path.exists());

        // Phone B cannot cancel Phone A's upload.
        assert!(matches!(
            manager.cancel_by_device(&id, "phone-b").await,
            Err(UploadError::Forbidden)
        ));

        // Phone A cancels its upload.
        assert!(manager
            .cancel_by_device(&id, "phone-a")
            .await
            .expect("cancel failed"));
        assert!(matches!(
            session.write_chunk(b"more").await,
            Err(UploadError::Cancelled)
        ));
        session
            .abort(UploadStatus::Cancelled, "Cancelled on device.".to_string())
            .await;

        assert!(
            !temp_path.exists(),
            "temp file must be removed after cancel"
        );
        assert!(!dir.join("video.mp4").exists());

        let _ = fs::remove_dir_all(&dir).await;
    }

    #[tokio::test]
    async fn enforces_concurrent_upload_and_size_limits() {
        let dir = unique_temp_dir("limits");
        fs::create_dir_all(&dir).await.expect("mkdir failed");

        let manager = UploadManager::with_limits(1, 10);
        manager
            .set_destination(Some(dir.clone()))
            .await
            .expect("set_destination failed");

        // Rejects oversized declared size.
        assert!(matches!(
            manager
                .begin_upload("big.bin", 11, "d1", "Phone", None)
                .await,
            Err(UploadError::FileTooLarge)
        ));

        // Rejects second concurrent upload.
        let s1 = manager
            .begin_upload("one.bin", 5, "d1", "Phone", None)
            .await
            .expect("first upload failed");
        assert!(matches!(
            manager
                .begin_upload("two.bin", 5, "d2", "Phone 2", None)
                .await,
            Err(UploadError::TooManyUploads)
        ));

        s1.abort(UploadStatus::Cancelled, "done".to_string()).await;
        let _ = fs::remove_dir_all(&dir).await;
    }
}
