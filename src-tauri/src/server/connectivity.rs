use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::server::network::build_server_url;
use crate::server::wifi_direct::{
    WifiDirectCredentials, WifiDirectError, WifiDirectGoProvider, WifiDirectPublisherState,
    WifiDirectStatus,
};

/// High-level Wi-Fi Direct connection state reported to the desktop UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConnectionState {
    #[default]
    Stopped,
    Starting,
    Running,
    Error,
}

/// Safe, credential-free snapshot of the Wi-Fi Direct connection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionSnapshot {
    pub state: ConnectionState,
    pub wifi_direct_available: bool,
    pub interface_name: Option<String>,
    pub ip: Option<String>,
    pub port: u16,
    pub url: Option<String>,
    pub ssid: Option<String>,
    pub publisher_status: Option<String>,
    pub startup_duration_ms: Option<u64>,
    pub error: Option<String>,
}

/// Errors produced by Wi-Fi Direct connection management.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum ConnectivityError {
    #[error(transparent)]
    WifiDirect(#[from] WifiDirectError),
}

/// Manages the single supported connectivity mode: Windows Wi-Fi Direct Group Owner.
pub struct ConnectionManager {
    wifi_direct: WifiDirectGoProvider,
}

impl Default for ConnectionManager {
    fn default() -> Self {
        Self::new()
    }
}

impl ConnectionManager {
    pub fn new() -> Self {
        Self {
            wifi_direct: WifiDirectGoProvider::new(),
        }
    }

    /// Starts the Windows Wi-Fi Direct Group Owner and returns safe status.
    pub async fn start_wifi_direct(&self, port: u16) -> Result<WifiDirectStatus, WifiDirectError> {
        self.wifi_direct.start(port).await
    }

    /// Stops the Wi-Fi Direct Group Owner and clears temporary credentials.
    pub async fn stop_wifi_direct(&self) -> WifiDirectStatus {
        self.wifi_direct.stop().await
    }

    /// Returns safe diagnostic status for Wi-Fi Direct.
    pub async fn wifi_direct_status(&self) -> WifiDirectStatus {
        self.wifi_direct.status().await
    }

    /// Returns temporary credentials solely for QR code generation while active.
    pub async fn wifi_direct_credentials(&self) -> Result<WifiDirectCredentials, WifiDirectError> {
        self.wifi_direct.active_credentials().await
    }

    /// Stops Wi-Fi Direct cleanly on shutdown.
    pub async fn deactivate(&self) {
        let _ = self.wifi_direct.stop().await;
    }

    /// Builds a safe, credential-free snapshot of the Wi-Fi Direct connection.
    pub async fn snapshot(&self, server_running: bool, port: u16) -> ConnectionSnapshot {
        let wd = self.wifi_direct.status().await;

        let state = if !server_running {
            ConnectionState::Stopped
        } else {
            match wd.state {
                WifiDirectPublisherState::Running => ConnectionState::Running,
                WifiDirectPublisherState::Starting => ConnectionState::Starting,
                WifiDirectPublisherState::Aborted | WifiDirectPublisherState::Error => {
                    ConnectionState::Error
                }
                WifiDirectPublisherState::Stopped => ConnectionState::Stopped,
            }
        };

        let url = wd.ip.as_deref().map(|addr| build_server_url(addr, port));

        ConnectionSnapshot {
            state,
            wifi_direct_available: cfg!(target_os = "windows"),
            interface_name: wd.interface_name,
            ip: wd.ip,
            port,
            url,
            ssid: wd.ssid,
            publisher_status: wd.publisher_status,
            startup_duration_ms: wd.startup_duration_ms,
            error: wd.error,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn connection_state_serializes_cleanly() {
        assert_eq!(
            serde_json::to_string(&ConnectionState::Stopped).unwrap(),
            "\"stopped\""
        );
        assert_eq!(
            serde_json::to_string(&ConnectionState::Running).unwrap(),
            "\"running\""
        );
    }

    #[tokio::test]
    async fn snapshot_never_exposes_credentials() {
        let manager = ConnectionManager::new();
        let snap = manager.snapshot(false, 38471).await;
        assert_eq!(snap.state, ConnectionState::Stopped);
        let json = serde_json::to_string(&snap).unwrap();
        assert!(!json.contains("passphrase"));
        assert!(!json.contains("password"));
    }
}
