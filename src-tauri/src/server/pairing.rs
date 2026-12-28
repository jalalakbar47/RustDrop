use std::collections::{HashMap, HashSet};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use subtle::ConstantTimeEq;
use thiserror::Error;
use tokio::sync::RwLock;

/// Number of random bytes used for pairing and session tokens (256 bits).
const TOKEN_BYTES: usize = 32;

/// Expected hex string length for a generated token.
const TOKEN_HEX_LEN: usize = TOKEN_BYTES * 2;

/// Maximum accepted length for a client-supplied device identifier.
pub const MAX_DEVICE_ID_LEN: usize = 64;

/// Maximum accepted length for a client-supplied device label.
pub const MAX_DEVICE_LABEL_LEN: usize = 64;

/// Interval (in milliseconds) suggested to mobile clients for heartbeats.
pub const HEARTBEAT_INTERVAL_MS: u64 = 8_000;

/// Connections do not auto-expire by default; devices remain connected until
/// explicitly disconnected, revoked, or the server stops.
pub const STALE_TIMEOUT: Option<Duration> = None;

/// Public device metadata returned to the desktop dashboard and authenticated clients.
///
/// Intentionally excludes the device's `session_token`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectedDeviceInfo {
    pub device_id: String,
    pub device_label: String,
    pub connected_at_ms: u64,
    pub last_seen_ms: u64,
    pub seconds_since_seen: u64,
    pub status: String,
}

/// Result returned to a client after a successful `POST /api/pair`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PairSuccess {
    pub session_token: String,
    pub device_id: String,
    pub device_label: String,
    pub heartbeat_interval_ms: u64,
}

/// Errors produced by pairing and session operations.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum PairingError {
    #[error("Pairing is unavailable because the server is not accepting connections.")]
    PairingInactive,

    #[error("Invalid or expired pairing token. Scan the current QR code on RustDrop.")]
    InvalidToken,

    #[error("Invalid pairing request: {0}")]
    BadRequest(String),

    #[error("This device has been revoked by the desktop user.")]
    DeviceRevoked,

    #[error("Session token is missing, invalid, or expired.")]
    UnauthorizedSession,

    #[error("Failed to generate a secure random token.")]
    RandomUnavailable,
}

struct DeviceSession {
    device_id: String,
    device_label: String,
    session_token: String,
    connected_at_ms: u64,
    last_seen_ms: u64,
}

#[derive(Default)]
struct PairingState {
    pairing_token: Option<String>,
    sessions: HashMap<String, DeviceSession>,
    revoked_devices: HashSet<String>,
}

/// In-memory, thread-safe pairing token and device session store.
///
/// Uses `RwLock` so frequent read-only connection queries do not block one another.
pub struct PairingStore {
    state: RwLock<PairingState>,
    stale_timeout: Option<Duration>,
}

impl Default for PairingStore {
    fn default() -> Self {
        Self::new()
    }
}

impl PairingStore {
    pub fn new() -> Self {
        Self {
            state: RwLock::new(PairingState::default()),
            stale_timeout: STALE_TIMEOUT,
        }
    }

    pub fn with_stale_timeout(stale_timeout: Duration) -> Self {
        Self {
            state: RwLock::new(PairingState::default()),
            stale_timeout: Some(stale_timeout),
        }
    }

    /// Generates a fresh pairing token and invalidates all previous device sessions.
    pub async fn start_session(&self) -> Result<String, PairingError> {
        let token = generate_secure_token()?;
        let mut state = self.state.write().await;
        state.sessions.clear();
        state.pairing_token = Some(token.clone());
        Ok(token)
    }

    /// Clears the active pairing token and all paired device sessions.
    pub async fn clear_session(&self) {
        let mut state = self.state.write().await;
        state.pairing_token = None;
        state.sessions.clear();
    }

    /// Returns the currently active pairing token, if the server is running.
    pub async fn current_token(&self) -> Option<String> {
        let state = self.state.read().await;
        state.pairing_token.clone()
    }

    /// Validates `provided_token` in constant time and registers (or updates) the device.
    pub async fn pair_device(
        &self,
        provided_token: &str,
        device_id: Option<&str>,
        device_label: Option<&str>,
    ) -> Result<PairSuccess, PairingError> {
        let trimmed_token = provided_token.trim();
        if trimmed_token.is_empty() || trimmed_token.len() > TOKEN_HEX_LEN * 2 {
            return Err(PairingError::InvalidToken);
        }

        let clean_id = match device_id.map(str::trim).filter(|id| !id.is_empty()) {
            Some(id) => validate_device_id(id)?,
            None => generate_secure_token()?,
        };
        let clean_label = sanitize_device_label(device_label);

        let now_ms = current_time_ms();
        let new_session_token = generate_secure_token()?;

        let mut state = self.state.write().await;
        let expected_token = state
            .pairing_token
            .as_deref()
            .ok_or(PairingError::PairingInactive)?;

        if !constant_time_eq_str(trimmed_token, expected_token) {
            return Err(PairingError::InvalidToken);
        }

        if state.revoked_devices.contains(&clean_id) {
            return Err(PairingError::DeviceRevoked);
        }

        if let Some(timeout) = self.stale_timeout {
            prune_stale_locked(&mut state.sessions, now_ms, timeout);
        }

        let connected_at_ms = state
            .sessions
            .get(&clean_id)
            .map(|existing| existing.connected_at_ms)
            .unwrap_or(now_ms);

        state.sessions.insert(
            clean_id.clone(),
            DeviceSession {
                device_id: clean_id.clone(),
                device_label: clean_label.clone(),
                session_token: new_session_token.clone(),
                connected_at_ms,
                last_seen_ms: now_ms,
            },
        );

        Ok(PairSuccess {
            session_token: new_session_token,
            device_id: clean_id,
            device_label: clean_label,
            heartbeat_interval_ms: HEARTBEAT_INTERVAL_MS,
        })
    }

    /// Validates a paired device's session token and refreshes its `last_seen` timestamp.
    pub async fn record_heartbeat(&self, session_token: &str) -> Result<u64, PairingError> {
        let trimmed = session_token.trim();
        if trimmed.is_empty() || trimmed.len() > TOKEN_HEX_LEN * 2 {
            return Err(PairingError::UnauthorizedSession);
        }

        let now_ms = current_time_ms();
        let mut state = self.state.write().await;
        if state.pairing_token.is_none() {
            return Err(PairingError::UnauthorizedSession);
        }

        if let Some(timeout) = self.stale_timeout {
            prune_stale_locked(&mut state.sessions, now_ms, timeout);
        }

        let matched_key = find_session_key_constant_time(&state.sessions, trimmed);
        match matched_key {
            Some(key) => {
                if let Some(session) = state.sessions.get_mut(&key) {
                    session.last_seen_ms = now_ms;
                }
                Ok(now_ms)
            }
            None => Err(PairingError::UnauthorizedSession),
        }
    }

    /// Checks whether a session token corresponds to an active, non-stale device.
    pub async fn is_valid_session(&self, session_token: &str) -> bool {
        self.session_device(session_token).await.is_some()
    }

    /// Resolves `(device_id, device_label)` for an active, non-stale session token.
    ///
    /// Uses constant-time token comparison and avoids returning the secret token.
    pub async fn session_device(&self, session_token: &str) -> Option<(String, String)> {
        let trimmed = session_token.trim();
        if trimmed.is_empty() || trimmed.len() > TOKEN_HEX_LEN * 2 {
            return None;
        }

        let now_ms = current_time_ms();
        let state = self.state.read().await;
        state.pairing_token.as_ref()?;

        let timeout_ms = self.stale_timeout.map(|d| d.as_millis() as u64);
        let mut matched: Option<(String, String)> = None;
        for session in state.sessions.values() {
            let is_fresh = match timeout_ms {
                Some(limit) => now_ms.saturating_sub(session.last_seen_ms) <= limit,
                None => true,
            };
            if is_fresh && constant_time_eq_str(trimmed, &session.session_token) {
                matched = Some((session.device_id.clone(), session.device_label.clone()));
            }
        }
        matched
    }

    /// Disconnects a currently connected device temporarily.
    ///
    /// Its active session token is invalidated immediately, but it may re-pair
    /// by scanning the current QR code.
    pub async fn disconnect_device(&self, device_id: &str) -> bool {
        let mut state = self.state.write().await;
        state.sessions.remove(device_id).is_some()
    }

    /// Revokes a device's pairing authorization.
    ///
    /// Invalidates its active session immediately and blocks re-pairing until
    /// explicitly allowed again by the desktop user.
    pub async fn revoke_device(&self, device_id: &str) -> bool {
        let mut state = self.state.write().await;
        let removed = state.sessions.remove(device_id).is_some();
        let inserted = state.revoked_devices.insert(device_id.to_string());
        removed || inserted
    }

    /// Removes a device from the revoked list so it may pair again.
    pub async fn unrevoke_device(&self, device_id: &str) -> bool {
        let mut state = self.state.write().await;
        state.revoked_devices.remove(device_id)
    }

    /// Returns currently revoked device IDs.
    pub async fn list_revoked_devices(&self) -> Vec<String> {
        let state = self.state.read().await;
        let mut list: Vec<String> = state.revoked_devices.iter().cloned().collect();
        list.sort();
        list
    }

    /// Prunes stale connections and returns the currently active connected devices.
    pub async fn list_connections(&self) -> Vec<ConnectedDeviceInfo> {
        let now_ms = current_time_ms();
        if let Some(timeout) = self.stale_timeout {
            let timeout_ms = timeout.as_millis() as u64;
            let has_stale = {
                let state = self.state.read().await;
                state
                    .sessions
                    .values()
                    .any(|s| now_ms.saturating_sub(s.last_seen_ms) > timeout_ms)
            };

            if has_stale {
                let mut state = self.state.write().await;
                prune_stale_locked(&mut state.sessions, now_ms, timeout);
            }
        }

        let state = self.state.read().await;
        let mut devices: Vec<ConnectedDeviceInfo> = state
            .sessions
            .values()
            .map(|session| {
                let elapsed_ms = now_ms.saturating_sub(session.last_seen_ms);
                ConnectedDeviceInfo {
                    device_id: session.device_id.clone(),
                    device_label: session.device_label.clone(),
                    connected_at_ms: session.connected_at_ms,
                    last_seen_ms: session.last_seen_ms,
                    seconds_since_seen: elapsed_ms / 1000,
                    status: "connected".to_string(),
                }
            })
            .collect();

        devices.sort_by(|a, b| {
            b.last_seen_ms
                .cmp(&a.last_seen_ms)
                .then_with(|| a.device_label.cmp(&b.device_label))
        });

        devices
    }
}

/// Builds the fragment-based pairing URL so the token is never sent in a query string.
pub fn build_pairing_url(ip: &str, port: u16, token: &str) -> String {
    format!("http://{ip}:{port}/connect#token={token}")
}

/// Generates a 256-bit cryptographically random hex token using the OS CSPRNG.
pub fn generate_secure_token() -> Result<String, PairingError> {
    let mut bytes = [0u8; TOKEN_BYTES];
    getrandom::fill(&mut bytes).map_err(|_| PairingError::RandomUnavailable)?;
    Ok(encode_hex(&bytes))
}

fn encode_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

fn constant_time_eq_str(a: &str, b: &str) -> bool {
    a.as_bytes().ct_eq(b.as_bytes()).into()
}

fn find_session_key_constant_time(
    sessions: &HashMap<String, DeviceSession>,
    provided_token: &str,
) -> Option<String> {
    let mut matched: Option<String> = None;
    for (key, session) in sessions {
        if constant_time_eq_str(provided_token, &session.session_token) {
            matched = Some(key.clone());
        }
    }
    matched
}

fn prune_stale_locked(
    sessions: &mut HashMap<String, DeviceSession>,
    now_ms: u64,
    stale_timeout: Duration,
) {
    let timeout_ms = stale_timeout.as_millis() as u64;
    sessions.retain(|_, session| now_ms.saturating_sub(session.last_seen_ms) <= timeout_ms);
}

fn validate_device_id(id: &str) -> Result<String, PairingError> {
    if id.len() > MAX_DEVICE_ID_LEN {
        return Err(PairingError::BadRequest(format!(
            "deviceId exceeds maximum length of {MAX_DEVICE_ID_LEN} characters."
        )));
    }
    if !id
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err(PairingError::BadRequest(
            "deviceId may only contain letters, digits, hyphens, and underscores.".to_string(),
        ));
    }
    Ok(id.to_string())
}

fn sanitize_device_label(raw: Option<&str>) -> String {
    let candidate = raw.map(str::trim).unwrap_or("");
    let cleaned: String = candidate
        .chars()
        .filter(|c| !c.is_control())
        .take(MAX_DEVICE_LABEL_LEN)
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        "Mobile Browser".to_string()
    } else {
        trimmed.to_string()
    }
}

pub fn current_time_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_unique_64_char_hex_tokens() {
        let first = generate_secure_token().expect("token 1 should succeed");
        let second = generate_secure_token().expect("token 2 should succeed");

        assert_eq!(first.len(), TOKEN_HEX_LEN);
        assert_eq!(second.len(), TOKEN_HEX_LEN);
        assert_ne!(first, second);
        assert!(first.chars().all(|c| c.is_ascii_hexdigit()));
    }

    #[test]
    fn builds_fragment_pairing_url_without_query_string() {
        let url = build_pairing_url("192.168.10.8", 38471, "abc123");
        assert_eq!(url, "http://192.168.10.8:38471/connect#token=abc123");
        assert!(!url.contains('?'));
    }

    #[tokio::test]
    async fn pair_succeeds_and_rejects_invalid_token() {
        let store = PairingStore::new();
        let token = store.start_session().await.expect("start_session failed");

        let bad = store
            .pair_device("wrong-token", Some("phone-1"), Some("Android Chrome"))
            .await;
        assert_eq!(bad, Err(PairingError::InvalidToken));

        let paired = store
            .pair_device(&token, Some("phone-1"), Some("Android Chrome"))
            .await
            .expect("valid pairing should succeed");
        assert_eq!(paired.device_id, "phone-1");
        assert_eq!(paired.device_label, "Android Chrome");
        assert_eq!(paired.session_token.len(), TOKEN_HEX_LEN);

        let devices = store.list_connections().await;
        assert_eq!(devices.len(), 1);
        assert_eq!(devices[0].device_label, "Android Chrome");
    }

    #[tokio::test]
    async fn duplicate_device_id_updates_existing_entry_and_rotates_session() {
        let store = PairingStore::new();
        let token = store.start_session().await.expect("start_session failed");

        let first = store
            .pair_device(&token, Some("browser-abc"), Some("Android Chrome"))
            .await
            .expect("first pair failed");
        let second = store
            .pair_device(&token, Some("browser-abc"), Some("Android Chrome Updated"))
            .await
            .expect("second pair failed");

        assert_ne!(first.session_token, second.session_token);
        assert!(!store.is_valid_session(&first.session_token).await);
        assert!(store.is_valid_session(&second.session_token).await);

        let devices = store.list_connections().await;
        assert_eq!(devices.len(), 1);
        assert_eq!(devices[0].device_label, "Android Chrome Updated");
    }

    #[tokio::test]
    async fn heartbeat_updates_and_stale_devices_expire() {
        let store = PairingStore::with_stale_timeout(Duration::from_millis(80));
        let token = store.start_session().await.expect("start_session failed");

        let paired = store
            .pair_device(&token, Some("phone-stale"), Some("Android Chrome"))
            .await
            .expect("pair failed");

        tokio::time::sleep(Duration::from_millis(45)).await;
        store
            .record_heartbeat(&paired.session_token)
            .await
            .expect("heartbeat should succeed while fresh");
        assert_eq!(store.list_connections().await.len(), 1);

        tokio::time::sleep(Duration::from_millis(120)).await;
        assert!(store.list_connections().await.is_empty());
        assert_eq!(
            store.record_heartbeat(&paired.session_token).await,
            Err(PairingError::UnauthorizedSession)
        );
    }

    #[tokio::test]
    async fn restart_session_invalidates_previous_token_and_sessions() {
        let store = PairingStore::new();
        let old_token = store.start_session().await.expect("start 1 failed");
        let paired = store
            .pair_device(&old_token, Some("phone-1"), Some("Android Chrome"))
            .await
            .expect("pair failed");

        let new_token = store.start_session().await.expect("start 2 failed");
        assert_ne!(old_token, new_token);

        assert_eq!(
            store
                .pair_device(&old_token, Some("phone-2"), Some("Android Chrome"))
                .await,
            Err(PairingError::InvalidToken)
        );
        assert_eq!(
            store.record_heartbeat(&paired.session_token).await,
            Err(PairingError::UnauthorizedSession)
        );
        assert!(store.list_connections().await.is_empty());
    }

    #[tokio::test]
    async fn validates_device_id_and_sanitizes_label() {
        let store = PairingStore::new();
        let token = store.start_session().await.expect("start failed");

        let bad_id = store
            .pair_device(&token, Some("bad id with spaces!"), Some("Phone"))
            .await;
        assert!(matches!(bad_id, Err(PairingError::BadRequest(_))));

        let overlong_id = "a".repeat(MAX_DEVICE_ID_LEN + 1);
        let too_long = store
            .pair_device(&token, Some(&overlong_id), Some("Phone"))
            .await;
        assert!(matches!(too_long, Err(PairingError::BadRequest(_))));

        let paired = store
            .pair_device(&token, Some("ok_id-1"), Some("  \n\t  "))
            .await
            .expect("blank label should fall back to default");
        assert_eq!(paired.device_label, "Mobile Browser");
    }

    #[tokio::test]
    async fn disconnect_allows_repair_while_revoke_blocks_device() {
        let store = PairingStore::new();
        let token = store.start_session().await.expect("start failed");

        let first = store
            .pair_device(&token, Some("phone-1"), Some("Android Chrome"))
            .await
            .expect("pair failed");

        // Temporary disconnect invalidates active session but allows re-pairing.
        assert!(store.disconnect_device("phone-1").await);
        assert!(!store.is_valid_session(&first.session_token).await);

        let second = store
            .pair_device(&token, Some("phone-1"), Some("Android Chrome"))
            .await
            .expect("re-pair after disconnect should succeed");
        assert!(store.is_valid_session(&second.session_token).await);

        // Revocation invalidates session AND blocks future pairing attempts.
        assert!(store.revoke_device("phone-1").await);
        assert!(!store.is_valid_session(&second.session_token).await);
        assert_eq!(
            store
                .pair_device(&token, Some("phone-1"), Some("Android Chrome"))
                .await,
            Err(PairingError::DeviceRevoked)
        );
        assert_eq!(store.list_revoked_devices().await, vec!["phone-1"]);

        // Explicit unrevoke restores ability to pair.
        assert!(store.unrevoke_device("phone-1").await);
        assert!(store
            .pair_device(&token, Some("phone-1"), Some("Android Chrome"))
            .await
            .is_ok());
    }
}
