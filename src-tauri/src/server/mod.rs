pub mod connectivity;
pub mod http;
pub mod network;
pub mod pairing;
pub mod transfer;
pub mod upload;
pub mod wifi_direct;

use std::io;
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use thiserror::Error;
use tokio::net::TcpListener;
use tokio::sync::{oneshot, Mutex};
use tokio::task::JoinHandle;

use crate::server::connectivity::{ConnectionManager, ConnectionSnapshot};
use crate::server::http::build_router;
use crate::server::network::build_server_url;
use crate::server::pairing::{build_pairing_url, ConnectedDeviceInfo, PairingStore};
use crate::server::transfer::{DesktopFileInfo, TransferManager, TransferRecord};
use crate::server::upload::{UploadManager, UploadRecord};
use crate::server::wifi_direct::{WifiDirectCredentials, WifiDirectStatus};

/// Default TCP port used by the RustDrop local HTTP server.
pub const DEFAULT_PORT: u16 = 38471;

/// Minimum allowed non-privileged port for user configuration.
pub const MIN_PORT: u16 = 1024;

/// Maximum shutdown wait time before aborting the background server task.
const SHUTDOWN_TIMEOUT: Duration = Duration::from_secs(5);

/// Validated configuration for the local HTTP server.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ServerConfig {
    pub bind_ip: Ipv4Addr,
    pub port: u16,
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            bind_ip: Ipv4Addr::UNSPECIFIED,
            port: DEFAULT_PORT,
        }
    }
}

impl ServerConfig {
    /// Creates a new configuration bound to `0.0.0.0` with port validation.
    pub fn new(port: u16) -> Result<Self, ServerError> {
        validate_port(port)?;
        Ok(Self {
            bind_ip: Ipv4Addr::UNSPECIFIED,
            port,
        })
    }

    pub fn socket_addr(&self) -> SocketAddr {
        SocketAddr::from((self.bind_ip, self.port))
    }
}

/// Validates that `port` is inside the allowed unprivileged TCP port range.
pub fn validate_port(port: u16) -> Result<u16, ServerError> {
    if port < MIN_PORT {
        return Err(ServerError::InvalidPort { port });
    }
    Ok(port)
}

/// Lifecycle state of the local server.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ServerState {
    Stopped,
    Running,
    Error,
}

/// Snapshot sent to the frontend describing the live Wi-Fi Direct server state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerStatus {
    pub state: ServerState,
    pub port: u16,
    pub bind_address: String,
    pub primary_ip: Option<String>,
    pub interface_name: Option<String>,
    pub ssid: Option<String>,
    pub url: Option<String>,
    pub pairing_token: Option<String>,
    pub pairing_url: Option<String>,
    pub connected_count: usize,
    pub error: Option<String>,
}

/// Structured errors returned by server lifecycle operations.
#[derive(Debug, Error)]
pub enum ServerError {
    #[error("Port {port} is invalid. Choose a port between {MIN_PORT} and 65535.")]
    InvalidPort { port: u16 },

    #[error("Server is already running on port {port}. Stop it before starting again.")]
    AlreadyRunning { port: u16 },

    #[error("Port {port} is already in use by another application. Choose a different port.")]
    PortInUse { port: u16 },

    #[error("Permission denied while binding port {port}. Try another port or check firewall permissions.")]
    PermissionDenied { port: u16 },

    #[error("Failed to bind to port {port}: {reason}")]
    BindFailed { port: u16, reason: String },

    #[error("Failed to initialize pairing security: {0}")]
    PairingInitFailed(String),
}

struct RunningHandle {
    shutdown_tx: oneshot::Sender<()>,
    task: JoinHandle<()>,
    port: u16,
}

struct ServerInner {
    state: ServerState,
    port: u16,
    last_error: Option<String>,
    running: Option<RunningHandle>,
}

impl Default for ServerInner {
    fn default() -> Self {
        Self {
            state: ServerState::Stopped,
            port: DEFAULT_PORT,
            last_error: None,
            running: None,
        }
    }
}

/// Thread-safe controller that owns the Tokio/Axum local HTTP server task,
/// the in-memory pairing store, shared file transfer registry, and incoming uploads.
pub struct ServerManager {
    inner: Mutex<ServerInner>,
    connectivity: ConnectionManager,
    pairing: Arc<PairingStore>,
    transfer: Arc<TransferManager>,
    upload: Arc<UploadManager>,
}

impl Default for ServerManager {
    fn default() -> Self {
        Self::new()
    }
}

impl ServerManager {
    pub fn new() -> Self {
        Self {
            inner: Mutex::new(ServerInner::default()),
            connectivity: ConnectionManager::new(),
            pairing: Arc::new(PairingStore::new()),
            transfer: Arc::new(TransferManager::new()),
            upload: Arc::new(UploadManager::new()),
        }
    }

    /// Starts the local HTTP server bound to `0.0.0.0:<port>` with a fresh pairing token.
    ///
    /// Rejects duplicate startup if a server instance is already running.
    pub async fn start(&self, port: u16) -> Result<ServerStatus, ServerError> {
        let mut inner = self.inner.lock().await;

        if let Some(handle) = inner.running.as_ref() {
            if !handle.task.is_finished() {
                return Err(ServerError::AlreadyRunning { port: handle.port });
            }
            // Clear a stale finished handle before starting a new instance.
            inner.running = None;
        }

        let config = match ServerConfig::new(port) {
            Ok(cfg) => cfg,
            Err(err) => {
                inner.state = ServerState::Error;
                inner.last_error = Some(err.to_string());
                return Err(err);
            }
        };

        let listener = match TcpListener::bind(config.socket_addr()).await {
            Ok(listener) => listener,
            Err(err) => {
                let server_err = map_bind_error(config.port, err);
                inner.state = ServerState::Error;
                inner.port = config.port;
                inner.last_error = Some(server_err.to_string());
                return Err(server_err);
            }
        };

        // Rotate pairing token and clear any old device sessions on every start.
        if let Err(err) = self.pairing.start_session().await {
            let server_err = ServerError::PairingInitFailed(err.to_string());
            inner.state = ServerState::Error;
            inner.last_error = Some(server_err.to_string());
            return Err(server_err);
        }

        let (shutdown_tx, shutdown_rx) = oneshot::channel::<()>();
        let router = build_router(
            Arc::clone(&self.pairing),
            Arc::clone(&self.transfer),
            Arc::clone(&self.upload),
        );

        let task = tokio::spawn(async move {
            let server = axum::serve(listener, router).with_graceful_shutdown(async move {
                let _ = shutdown_rx.await;
            });

            if let Err(err) = server.await {
                eprintln!("RustDrop HTTP server stopped with error: {err}");
            }
        });

        inner.state = ServerState::Running;
        inner.port = config.port;
        inner.last_error = None;
        inner.running = Some(RunningHandle {
            shutdown_tx,
            task,
            port: config.port,
        });

        Ok(self.build_status_snapshot(&inner).await)
    }

    /// Gracefully stops the running local HTTP server and clears all paired sessions.
    ///
    /// Safe to call when the server is already stopped.
    pub async fn stop(&self) -> Result<ServerStatus, ServerError> {
        let mut inner = self.inner.lock().await;

        if let Some(handle) = inner.running.take() {
            let _ = handle.shutdown_tx.send(());
            let mut task = handle.task;
            if tokio::time::timeout(SHUTDOWN_TIMEOUT, &mut task)
                .await
                .is_err()
            {
                task.abort();
            }
        }

        self.connectivity.deactivate().await;
        self.transfer.cancel_all_active().await;
        self.upload.cancel_all_active().await;
        self.pairing.clear_session().await;
        inner.state = ServerState::Stopped;
        inner.last_error = None;
        Ok(self.build_status_snapshot(&inner).await)
    }

    /// Returns the current server status along with freshly discovered local IPv4 addresses.
    pub async fn status(&self) -> ServerStatus {
        let mut inner = self.inner.lock().await;

        // If the task exited unexpectedly, reflect that accurately instead of claiming Running.
        if let Some(handle) = inner.running.as_ref() {
            if handle.task.is_finished() {
                inner.running = None;
                self.pairing.clear_session().await;
                inner.state = ServerState::Error;
                inner.last_error = Some("Server stopped unexpectedly.".to_string());
            }
        }

        self.build_status_snapshot(&inner).await
    }

    /// Returns the current list of active paired devices (automatically prunes stale entries).
    pub async fn connected_devices(&self) -> Vec<ConnectedDeviceInfo> {
        self.pairing.list_connections().await
    }

    /// Registers selected desktop file paths in the shared transfer registry.
    pub async fn add_shared_files(
        &self,
        paths: Vec<std::path::PathBuf>,
    ) -> Result<Vec<DesktopFileInfo>, String> {
        self.transfer.add_files(paths).await
    }

    /// Removes a single shared file from the transfer registry.
    pub async fn remove_shared_file(&self, id: &str) -> Vec<DesktopFileInfo> {
        self.transfer.remove_file(id).await
    }

    /// Clears all shared files from the transfer registry.
    pub async fn clear_shared_files(&self) {
        self.transfer.clear_files().await;
    }

    /// Returns the desktop list of currently shared files.
    pub async fn shared_files(&self) -> Vec<DesktopFileInfo> {
        self.transfer.list_desktop_files().await
    }

    /// Returns the total count of active outgoing downloads and incoming uploads.
    pub async fn active_transfer_count(&self) -> usize {
        let outgoing = self
            .transfer
            .list_transfers()
            .await
            .into_iter()
            .filter(|t| t.status == crate::server::transfer::TransferStatus::Active)
            .count();
        let incoming = self
            .upload
            .list_uploads()
            .await
            .into_iter()
            .filter(|u| u.status == crate::server::upload::UploadStatus::Active)
            .count();
        outgoing + incoming
    }

    /// Starts on `preferred_port`; when `allow_fallback` is true and the port is in use,
    /// binds an available unprivileged OS port automatically.
    pub async fn start_with_fallback(
        &self,
        preferred_port: u16,
        allow_fallback: bool,
    ) -> Result<ServerStatus, ServerError> {
        match self.start(preferred_port).await {
            Ok(status) => Ok(status),
            Err(ServerError::PortInUse { .. }) if allow_fallback => {
                let probe = TcpListener::bind((Ipv4Addr::UNSPECIFIED, 0))
                    .await
                    .map_err(|err| map_bind_error(0, err))?;
                let fallback_port = probe
                    .local_addr()
                    .map_err(|err| map_bind_error(0, err))?
                    .port();
                drop(probe);
                self.start(fallback_port).await
            }
            Err(err) => Err(err),
        }
    }

    /// Returns all active and recent finished transfer records.
    pub async fn transfers(&self) -> Vec<TransferRecord> {
        self.transfer.list_transfers().await
    }

    /// Cancels an active transfer from the authorized Windows desktop UI.
    pub async fn cancel_transfer(&self, transfer_id: &str) -> Result<bool, String> {
        self.transfer
            .cancel_by_desktop(transfer_id)
            .await
            .map_err(|err| err.to_string())
    }

    /// Clears finished transfer records while preserving active transfers.
    pub async fn clear_finished_transfers(&self) {
        self.transfer.clear_finished_transfers().await;
    }

    /// Validates and sets the explicit destination folder for incoming uploads.
    pub async fn set_upload_destination(
        &self,
        path: Option<std::path::PathBuf>,
    ) -> Result<Option<String>, String> {
        self.upload.set_destination(path).await
    }

    /// Returns the currently selected destination folder path, if configured.
    pub async fn upload_destination(&self) -> Option<String> {
        self.upload.get_destination().await
    }

    /// Returns active and recent finished incoming uploads.
    pub async fn incoming_uploads(&self) -> Vec<UploadRecord> {
        self.upload.list_uploads().await
    }

    /// Cancels an active incoming upload from the Windows desktop UI.
    pub async fn cancel_incoming_upload(&self, upload_id: &str) -> Result<bool, String> {
        self.upload
            .cancel_by_desktop(upload_id)
            .await
            .map_err(|err| err.to_string())
    }

    /// Clears finished incoming upload records while keeping active ones.
    pub async fn clear_finished_uploads(&self) {
        self.upload.clear_finished().await;
    }

    /// Attaches a persistent SQLite `HistoryStore` to both download and upload managers.
    pub async fn attach_history(&self, store: Arc<crate::history::HistoryStore>) {
        self.transfer.set_history(Arc::clone(&store)).await;
        self.upload.set_history(store).await;
    }

    /// Temporarily disconnects a paired device (session invalidated; may re-pair).
    pub async fn disconnect_device(&self, device_id: &str) -> bool {
        self.pairing.disconnect_device(device_id).await
    }

    /// Revokes a device's pairing authorization (invalidates session and blocks re-pair).
    pub async fn revoke_device(&self, device_id: &str) -> bool {
        self.pairing.revoke_device(device_id).await
    }

    /// Removes a device from the revoked list.
    pub async fn unrevoke_device(&self, device_id: &str) -> bool {
        self.pairing.unrevoke_device(device_id).await
    }

    /// Returns currently revoked device IDs.
    pub async fn list_revoked_devices(&self) -> Vec<String> {
        self.pairing.list_revoked_devices().await
    }

    /// Starts the Windows Wi-Fi Direct Group Owner.
    pub async fn start_wifi_direct(&self) -> Result<WifiDirectStatus, String> {
        let port = self.inner.lock().await.port;
        self.connectivity
            .start_wifi_direct(port)
            .await
            .map_err(|err| err.to_string())
    }

    /// Stops the Windows Wi-Fi Direct Group Owner.
    pub async fn stop_wifi_direct(&self) -> WifiDirectStatus {
        self.connectivity.stop_wifi_direct().await
    }

    /// Returns safe diagnostic status for Wi-Fi Direct.
    pub async fn wifi_direct_status(&self) -> WifiDirectStatus {
        self.connectivity.wifi_direct_status().await
    }

    /// Returns temporary credentials solely for Wi-Fi QR code generation while active.
    pub async fn wifi_direct_credentials(&self) -> Result<WifiDirectCredentials, String> {
        self.connectivity
            .wifi_direct_credentials()
            .await
            .map_err(|err| err.to_string())
    }

    /// Returns a safe, credential-free snapshot of the Wi-Fi Direct connection.
    pub async fn connection_snapshot(&self) -> ConnectionSnapshot {
        let (running, port) = {
            let inner = self.inner.lock().await;
            (inner.state == ServerState::Running, inner.port)
        };
        self.connectivity.snapshot(running, port).await
    }

    async fn build_status_snapshot(&self, inner: &ServerInner) -> ServerStatus {
        let wd = self.connectivity.wifi_direct_status().await;
        let primary_ip = wd.ip;
        let url = primary_ip
            .as_deref()
            .map(|ip| build_server_url(ip, inner.port));

        let pairing_token = if inner.state == ServerState::Running {
            self.pairing.current_token().await
        } else {
            None
        };

        let pairing_url = match (primary_ip.as_deref(), pairing_token.as_deref()) {
            (Some(ip), Some(token)) => Some(build_pairing_url(ip, inner.port, token)),
            _ => None,
        };

        let connected_count = if inner.state == ServerState::Running {
            self.pairing.list_connections().await.len()
        } else {
            0
        };

        ServerStatus {
            state: inner.state,
            port: inner.port,
            bind_address: format!("{}:{}", Ipv4Addr::UNSPECIFIED, inner.port),
            primary_ip,
            interface_name: wd.interface_name,
            ssid: wd.ssid,
            url,
            pairing_token,
            pairing_url,
            connected_count,
            error: inner.last_error.clone(),
        }
    }
}

fn map_bind_error(port: u16, err: io::Error) -> ServerError {
    match err.kind() {
        io::ErrorKind::AddrInUse => ServerError::PortInUse { port },
        io::ErrorKind::PermissionDenied => ServerError::PermissionDenied { port },
        _ => ServerError::BindFailed {
            port,
            reason: err.to_string(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpStream;

    #[test]
    fn default_config_uses_wildcard_and_default_port() {
        let cfg = ServerConfig::default();
        assert_eq!(cfg.bind_ip, Ipv4Addr::UNSPECIFIED);
        assert_eq!(cfg.port, DEFAULT_PORT);
        assert_eq!(
            cfg.socket_addr(),
            SocketAddr::from(([0, 0, 0, 0], DEFAULT_PORT))
        );
    }

    #[test]
    fn validate_port_enforces_unprivileged_range() {
        assert!(validate_port(0).is_err());
        assert!(validate_port(80).is_err());
        assert!(validate_port(1023).is_err());
        assert_eq!(validate_port(1024).expect("1024 should be valid"), 1024);
        assert_eq!(
            validate_port(DEFAULT_PORT).expect("default should be valid"),
            DEFAULT_PORT
        );
        assert_eq!(validate_port(65535).expect("65535 should be valid"), 65535);
    }

    #[tokio::test]
    async fn start_rejects_duplicate_and_stops_cleanly() {
        let blocker = TcpListener::bind((Ipv4Addr::UNSPECIFIED, 0))
            .await
            .expect("failed to pick ephemeral port");
        let port = blocker.local_addr().expect("no local addr").port();
        drop(blocker);

        let manager = ServerManager::new();

        let started = manager.start(port).await.expect("server should start");
        assert_eq!(started.state, ServerState::Running);
        assert_eq!(started.port, port);
        assert_eq!(started.bind_address, format!("0.0.0.0:{port}"));
        assert!(started.pairing_token.is_some());

        // Duplicate start must fail.
        let dup = manager.start(port).await;
        assert!(matches!(dup, Err(ServerError::AlreadyRunning { .. })));

        // Verify /health responds over TCP.
        let mut stream = TcpStream::connect(("127.0.0.1", port))
            .await
            .expect("failed to connect to server");
        stream
            .write_all(b"GET /health HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
            .await
            .expect("failed to write request");
        let mut response = String::new();
        stream
            .read_to_string(&mut response)
            .await
            .expect("failed to read response");
        assert!(
            response.contains("200 OK"),
            "unexpected response: {response}"
        );
        assert!(
            response.contains("\"status\":\"ok\""),
            "unexpected body: {response}"
        );

        let stopped = manager.stop().await.expect("server should stop");
        assert_eq!(stopped.state, ServerState::Stopped);
        assert!(stopped.pairing_token.is_none());
        assert!(stopped.pairing_url.is_none());
        assert!(stopped.error.is_none());

        // Stopping again is a safe no-op.
        let stopped_again = manager.stop().await.expect("stop should be idempotent");
        assert_eq!(stopped_again.state, ServerState::Stopped);
    }

    #[tokio::test]
    async fn restart_rotates_pairing_token_and_clears_connections() {
        let blocker = TcpListener::bind((Ipv4Addr::UNSPECIFIED, 0))
            .await
            .expect("failed to pick ephemeral port");
        let port = blocker.local_addr().expect("no local addr").port();
        drop(blocker);

        let manager = ServerManager::new();
        let first = manager.start(port).await.expect("first start failed");
        let first_token = first.pairing_token.expect("token should exist");

        let _ = manager
            .pairing
            .pair_device(&first_token, Some("phone-1"), Some("Android Chrome"))
            .await
            .expect("pairing failed");
        assert_eq!(manager.connected_devices().await.len(), 1);

        let _ = manager.stop().await.expect("stop failed");
        assert!(manager.connected_devices().await.is_empty());

        let second = manager.start(port).await.expect("second start failed");
        let second_token = second.pairing_token.expect("token should exist");
        assert_ne!(first_token, second_token);
        assert!(manager.connected_devices().await.is_empty());

        let _ = manager.stop().await;
    }

    #[tokio::test]
    async fn start_reports_port_conflict() {
        let blocker = TcpListener::bind((Ipv4Addr::UNSPECIFIED, 0))
            .await
            .expect("failed to bind blocker");
        let port = blocker.local_addr().expect("no local addr").port();

        let manager = ServerManager::new();
        let result = manager.start(port).await;
        assert!(matches!(result, Err(ServerError::PortInUse { port: p }) if p == port));

        let status = manager.status().await;
        assert_eq!(status.state, ServerState::Error);
        assert!(status.pairing_token.is_none());
        assert!(status.error.is_some());

        drop(blocker);
    }
}
