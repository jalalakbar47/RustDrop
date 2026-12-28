use std::collections::HashSet;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use thiserror::Error;
use tokio::sync::Mutex;

use crate::server::network::discover_private_ipv4_addresses;

/// Bounded wait time for Windows to bring up the virtual Wi-Fi Direct adapter and assign IPv4.
const DISCOVERY_TIMEOUT: Duration = Duration::from_secs(12);

/// Polling interval while waiting for IPv4 assignment on the virtual adapter.
const DISCOVERY_POLL_INTERVAL: Duration = Duration::from_millis(400);

/// Lifecycle state of the Wi-Fi Direct Autonomous Group Owner prototype.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WifiDirectPublisherState {
    #[default]
    Stopped,
    Starting,
    Running,
    Aborted,
    Error,
}

/// Safe diagnostic status returned to the desktop backend/IPC.
///
/// Intentionally never contains the temporary WPA2 passphrase.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WifiDirectStatus {
    pub state: WifiDirectPublisherState,
    pub publisher_status: Option<String>,
    pub ssid: Option<String>,
    pub interface_name: Option<String>,
    pub ip: Option<String>,
    pub startup_duration_ms: Option<u64>,
    pub error: Option<String>,
}

/// Temporary in-memory credentials returned only via the dedicated QR pairing command
/// while a Wi-Fi Direct Group Owner session is actively running.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WifiDirectCredentials {
    pub ssid: String,
    pub passphrase: String,
}

/// Errors produced by Wi-Fi Direct Group Owner operations.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum WifiDirectError {
    #[error("Wi-Fi Direct Group Owner is only supported on Windows.")]
    UnsupportedPlatform,

    #[error("Wi-Fi Direct Group Owner is already running.")]
    AlreadyRunning,

    #[error("No active Wi-Fi Direct session is running.")]
    NotRunning,

    #[error("Failed to generate secure temporary credentials.")]
    CredentialGenerationFailed,

    #[error("Failed to start Wi-Fi Direct publisher: {0}")]
    StartFailed(String),

    #[error("Wi-Fi Direct advertisement was aborted by Windows: {0}")]
    Aborted(String),

    #[error(
        "Timed out waiting for Windows to assign an IPv4 address to the Wi-Fi Direct adapter."
    )]
    IpDiscoveryTimeout,
}

/// Generates a unique Windows-compatible Wi-Fi Direct Legacy SSID (`DIRECT-XX-XXXX`).
pub fn generate_ssid() -> Result<String, WifiDirectError> {
    let mut bytes = [0u8; 3];
    getrandom::fill(&mut bytes).map_err(|_| WifiDirectError::CredentialGenerationFailed)?;
    Ok(format!(
        "DIRECT-RD-{:02X}{:02X}{:02X}",
        bytes[0], bytes[1], bytes[2]
    ))
}

/// Generates a 16-character cryptographically random WPA2-PSK passphrase.
///
/// Never logged or persisted to disk.
pub fn generate_passphrase() -> Result<String, WifiDirectError> {
    const ALPHABET: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz23456789";
    let mut random_bytes = [0u8; 16];
    getrandom::fill(&mut random_bytes).map_err(|_| WifiDirectError::CredentialGenerationFailed)?;
    let mut out = String::with_capacity(16);
    for b in random_bytes {
        let idx = (b as usize) % ALPHABET.len();
        out.push(ALPHABET[idx] as char);
    }
    Ok(out)
}

/// Validates a WPA2-PSK passphrase (8–63 printable ASCII characters).
pub fn validate_passphrase(passphrase: &str) -> bool {
    let len = passphrase.len();
    (8..=63).contains(&len) && passphrase.bytes().all(|b| (0x20..=0x7e).contains(&b))
}

/// Overwrites and clears a sensitive string from memory.
fn clear_secret(secret: &mut Option<String>) {
    if let Some(mut s) = secret.take() {
        // Safety: we immediately drop `s` after zeroing its backing bytes.
        unsafe {
            for b in s.as_bytes_mut() {
                std::ptr::write_volatile(b, 0);
            }
        }
    }
}

/// Selects the newly created Wi-Fi Direct virtual interface from a fresh discovery snapshot.
///
/// Prefers interfaces that did not exist before the publisher started, or whose name
/// identifies a Windows Wi-Fi Direct / Local Area Connection* virtual adapter.
pub fn pick_wifi_direct_interface(
    before_ips: &HashSet<String>,
    _port: u16,
) -> Option<(String, String)> {
    let addresses = discover_private_ipv4_addresses();

    // 1. Prefer any newly appearing private IPv4 interface.
    if let Some(new_iface) = addresses
        .iter()
        .find(|entry| !before_ips.contains(&entry.ip))
    {
        return Some((new_iface.interface_name.clone(), new_iface.ip.clone()));
    }

    // 2. Fall back to a recognizable virtual Wi-Fi Direct adapter name.
    addresses
        .iter()
        .find(|entry| {
            let lower = entry.interface_name.to_ascii_lowercase();
            lower.contains("wi-fi direct") || lower.contains("local area connection*")
        })
        .map(|entry| (entry.interface_name.clone(), entry.ip.clone()))
}

#[derive(Default)]
struct ProviderInner {
    status: WifiDirectStatus,
    passphrase: Option<String>,
    #[cfg(target_os = "windows")]
    publisher: Option<windows::Devices::WiFiDirect::WiFiDirectAdvertisementPublisher>,
}

/// Windows Wi-Fi Direct Autonomous Group Owner prototype provider.
///
/// Uses WinRT `WiFiDirectAdvertisementPublisher` with `LegacySettings` enabled so
/// standard Wi-Fi clients (including Android 11) can connect without a router.
pub struct WifiDirectGoProvider {
    inner: Mutex<ProviderInner>,
}

// WinRT publisher objects are MTA-compatible reference-counted COM pointers.
unsafe impl Send for ProviderInner {}

impl Default for WifiDirectGoProvider {
    fn default() -> Self {
        Self::new()
    }
}

impl WifiDirectGoProvider {
    pub fn new() -> Self {
        Self {
            inner: Mutex::new(ProviderInner::default()),
        }
    }

    pub async fn status(&self) -> WifiDirectStatus {
        self.inner.lock().await.status.clone()
    }

    /// Returns temporary credentials solely for QR code generation while active.
    pub async fn active_credentials(&self) -> Result<WifiDirectCredentials, WifiDirectError> {
        let inner = self.inner.lock().await;
        if inner.status.state != WifiDirectPublisherState::Running {
            return Err(WifiDirectError::NotRunning);
        }
        match (inner.status.ssid.as_ref(), inner.passphrase.as_ref()) {
            (Some(ssid), Some(passphrase)) => Ok(WifiDirectCredentials {
                ssid: ssid.clone(),
                passphrase: passphrase.clone(),
            }),
            _ => Err(WifiDirectError::NotRunning),
        }
    }

    pub async fn start(&self, port: u16) -> Result<WifiDirectStatus, WifiDirectError> {
        #[cfg(not(target_os = "windows"))]
        {
            let _ = port;
            Err(WifiDirectError::UnsupportedPlatform)
        }

        #[cfg(target_os = "windows")]
        {
            self.start_windows(port).await
        }
    }

    pub async fn stop(&self) -> WifiDirectStatus {
        let mut inner = self.inner.lock().await;
        #[cfg(target_os = "windows")]
        if let Some(publisher) = inner.publisher.take() {
            let _ = publisher.Stop();
        }
        clear_secret(&mut inner.passphrase);
        inner.status = WifiDirectStatus {
            state: WifiDirectPublisherState::Stopped,
            publisher_status: Some("Stopped".to_string()),
            ssid: None,
            interface_name: None,
            ip: None,
            startup_duration_ms: None,
            error: None,
        };
        inner.status.clone()
    }

    #[cfg(target_os = "windows")]
    async fn start_windows(&self, port: u16) -> Result<WifiDirectStatus, WifiDirectError> {
        use windows::core::HSTRING;
        use windows::Devices::WiFiDirect::{
            WiFiDirectAdvertisementListenStateDiscoverability, WiFiDirectAdvertisementPublisher,
            WiFiDirectAdvertisementPublisherStatus,
        };
        use windows::Security::Credentials::PasswordCredential;

        let started_at = Instant::now();
        let before_ips: HashSet<String> = discover_private_ipv4_addresses()
            .into_iter()
            .map(|a| a.ip)
            .collect();

        let ssid = generate_ssid()?;
        let mut passphrase = Some(generate_passphrase()?);

        let publisher = {
            let mut inner = self.inner.lock().await;
            if matches!(
                inner.status.state,
                WifiDirectPublisherState::Starting | WifiDirectPublisherState::Running
            ) {
                clear_secret(&mut passphrase);
                return Err(WifiDirectError::AlreadyRunning);
            }

            inner.status = WifiDirectStatus {
                state: WifiDirectPublisherState::Starting,
                publisher_status: Some("Created".to_string()),
                ssid: Some(ssid.clone()),
                interface_name: None,
                ip: None,
                startup_duration_ms: None,
                error: None,
            };

            let publisher = WiFiDirectAdvertisementPublisher::new().map_err(|err| {
                clear_secret(&mut passphrase);
                let msg = format!("Could not create Wi-Fi Direct publisher: {err}");
                inner.status.state = WifiDirectPublisherState::Error;
                inner.status.error = Some(msg.clone());
                WifiDirectError::StartFailed(msg)
            })?;

            let adv = publisher.Advertisement().map_err(|err| {
                clear_secret(&mut passphrase);
                let msg = format!("Could not access advertisement config: {err}");
                inner.status.state = WifiDirectPublisherState::Error;
                inner.status.error = Some(msg.clone());
                WifiDirectError::StartFailed(msg)
            })?;

            adv.SetIsAutonomousGroupOwnerEnabled(true).map_err(|err| {
                clear_secret(&mut passphrase);
                let msg = format!("Could not enable Autonomous Group Owner: {err}");
                inner.status.state = WifiDirectPublisherState::Error;
                inner.status.error = Some(msg.clone());
                WifiDirectError::StartFailed(msg)
            })?;

            adv.SetListenStateDiscoverability(
                WiFiDirectAdvertisementListenStateDiscoverability::Normal,
            )
            .map_err(|err| {
                clear_secret(&mut passphrase);
                let msg = format!("Could not set discoverability: {err}");
                inner.status.state = WifiDirectPublisherState::Error;
                inner.status.error = Some(msg.clone());
                WifiDirectError::StartFailed(msg)
            })?;

            let legacy = adv.LegacySettings().map_err(|err| {
                clear_secret(&mut passphrase);
                let msg = format!("Could not access LegacySettings: {err}");
                inner.status.state = WifiDirectPublisherState::Error;
                inner.status.error = Some(msg.clone());
                WifiDirectError::StartFailed(msg)
            })?;

            legacy.SetIsEnabled(true).map_err(|err| {
                clear_secret(&mut passphrase);
                let msg = format!("Could not enable LegacySettings: {err}");
                inner.status.state = WifiDirectPublisherState::Error;
                inner.status.error = Some(msg.clone());
                WifiDirectError::StartFailed(msg)
            })?;

            legacy.SetSsid(&HSTRING::from(&ssid)).map_err(|err| {
                clear_secret(&mut passphrase);
                let msg = format!("Could not set Wi-Fi Direct SSID: {err}");
                inner.status.state = WifiDirectPublisherState::Error;
                inner.status.error = Some(msg.clone());
                WifiDirectError::StartFailed(msg)
            })?;

            let cred = PasswordCredential::new().map_err(|err| {
                clear_secret(&mut passphrase);
                let msg = format!("Could not create credential object: {err}");
                inner.status.state = WifiDirectPublisherState::Error;
                inner.status.error = Some(msg.clone());
                WifiDirectError::StartFailed(msg)
            })?;

            if let Some(ref pass) = passphrase {
                cred.SetPassword(&HSTRING::from(pass)).map_err(|err| {
                    clear_secret(&mut passphrase);
                    let msg = format!("Could not set temporary passphrase: {err}");
                    inner.status.state = WifiDirectPublisherState::Error;
                    inner.status.error = Some(msg.clone());
                    WifiDirectError::StartFailed(msg)
                })?;
            }

            legacy.SetPassphrase(&cred).map_err(|err| {
                clear_secret(&mut passphrase);
                let msg = format!("Could not apply LegacySettings passphrase: {err}");
                inner.status.state = WifiDirectPublisherState::Error;
                inner.status.error = Some(msg.clone());
                WifiDirectError::StartFailed(msg)
            })?;

            publisher.Start().map_err(|err| {
                clear_secret(&mut passphrase);
                let msg = format!("publisher.Start() failed: {err}");
                inner.status.state = WifiDirectPublisherState::Error;
                inner.status.error = Some(msg.clone());
                WifiDirectError::StartFailed(msg)
            })?;

            inner.passphrase = passphrase;
            inner.publisher = Some(publisher.clone());
            publisher
        };

        // Bounded polling for publisher status and virtual adapter IPv4 assignment.
        let deadline = Instant::now() + DISCOVERY_TIMEOUT;
        while Instant::now() < deadline {
            if let Ok(pub_status) = publisher.Status() {
                if pub_status == WiFiDirectAdvertisementPublisherStatus::Aborted {
                    let _ = publisher.Stop();
                    let mut inner = self.inner.lock().await;
                    inner.publisher = None;
                    clear_secret(&mut inner.passphrase);
                    let msg =
                        "Advertisement aborted (adapter may be busy or Mobile Hotspot active)."
                            .to_string();
                    inner.status.state = WifiDirectPublisherState::Aborted;
                    inner.status.publisher_status = Some("Aborted".to_string());
                    inner.status.error = Some(msg.clone());
                    return Err(WifiDirectError::Aborted(msg));
                }
            }

            if let Some((iface_name, ip)) = pick_wifi_direct_interface(&before_ips, port) {
                let elapsed_ms = started_at.elapsed().as_millis() as u64;
                let mut inner = self.inner.lock().await;
                inner.status = WifiDirectStatus {
                    state: WifiDirectPublisherState::Running,
                    publisher_status: Some("Started".to_string()),
                    ssid: Some(ssid),
                    interface_name: Some(iface_name),
                    ip: Some(ip),
                    startup_duration_ms: Some(elapsed_ms),
                    error: None,
                };
                return Ok(inner.status.clone());
            }

            tokio::time::sleep(DISCOVERY_POLL_INTERVAL).await;
        }

        // Cleanup publisher completely on timeout.
        let _ = publisher.Stop();
        let mut inner = self.inner.lock().await;
        inner.publisher = None;
        clear_secret(&mut inner.passphrase);
        inner.status.state = WifiDirectPublisherState::Error;
        inner.status.publisher_status = Some("Stopped".to_string());
        inner.status.error = Some(WifiDirectError::IpDiscoveryTimeout.to_string());
        Err(WifiDirectError::IpDiscoveryTimeout)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_valid_unique_ssid_and_passphrase() {
        let s1 = generate_ssid().expect("ssid 1 failed");
        let s2 = generate_ssid().expect("ssid 2 failed");
        assert!(s1.starts_with("DIRECT-RD-"));
        assert_eq!(s1.len(), 16);
        assert_ne!(s1, s2);

        let p1 = generate_passphrase().expect("passphrase 1 failed");
        let p2 = generate_passphrase().expect("passphrase 2 failed");
        assert!(validate_passphrase(&p1));
        assert!(validate_passphrase(&p2));
        assert_ne!(p1, p2);
    }

    #[test]
    fn validates_wpa2_passphrase_bounds() {
        assert!(!validate_passphrase("short"));
        assert!(validate_passphrase("12345678"));
        assert!(!validate_passphrase(&"a".repeat(64)));
        assert!(!validate_passphrase("bad\npassphrase"));
    }

    #[tokio::test]
    async fn provider_starts_stopped_and_stop_is_idempotent() {
        let provider = WifiDirectGoProvider::new();
        assert_eq!(
            provider.status().await.state,
            WifiDirectPublisherState::Stopped
        );
        assert_eq!(
            provider.active_credentials().await,
            Err(WifiDirectError::NotRunning)
        );
        let status_json = serde_json::to_string(&provider.status().await).unwrap();
        assert!(!status_json.contains("passphrase"));
        assert!(!status_json.contains("password"));

        let after_stop = provider.stop().await;
        assert_eq!(after_stop.state, WifiDirectPublisherState::Stopped);
        assert!(after_stop.ssid.is_none());
        assert!(after_stop.ip.is_none());
    }
}
