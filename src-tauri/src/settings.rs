use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::history::HistoryStore;
use crate::server::{DEFAULT_PORT, MIN_PORT};

/// Settings key stored inside SQLite `app_settings`.
const SETTINGS_KEY: &str = "app_settings_v1";

/// Theme preference persisted for the desktop application.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemePreference {
    System,
    Light,
    Dark,
}

/// Persistent desktop application settings (no secrets or auth tokens).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    pub theme: ThemePreference,
    pub auto_start_server: bool,
    pub minimize_to_tray: bool,
    pub notify_on_complete: bool,
    pub notify_on_fail: bool,
    pub notify_on_device: bool,
    pub confirm_close_active: bool,
    pub preferred_port: u16,
    pub auto_fallback_port: bool,
    pub default_destination: Option<String>,
    pub max_concurrent_transfers: usize,
    pub history_retention_days: Option<u32>,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            theme: ThemePreference::System,
            auto_start_server: false,
            minimize_to_tray: true,
            notify_on_complete: true,
            notify_on_fail: true,
            notify_on_device: true,
            confirm_close_active: true,
            preferred_port: DEFAULT_PORT,
            auto_fallback_port: true,
            default_destination: None,
            max_concurrent_transfers: 4,
            history_retention_days: None,
        }
    }
}

/// Errors produced by settings validation or persistence.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum SettingsError {
    #[error("Preferred port must be between {MIN_PORT} and 65535.")]
    InvalidPort,

    #[error("Maximum concurrent transfers must be between 1 and 16.")]
    InvalidConcurrency,

    #[error("History retention must be between 1 and 3650 days (or disabled).")]
    InvalidRetention,

    #[error("Failed to persist settings: {0}")]
    Storage(String),
}

impl AppSettings {
    /// Validates user-supplied settings before persisting them.
    pub fn validate(&self) -> Result<(), SettingsError> {
        if self.preferred_port < MIN_PORT {
            return Err(SettingsError::InvalidPort);
        }
        if self.max_concurrent_transfers == 0 || self.max_concurrent_transfers > 16 {
            return Err(SettingsError::InvalidConcurrency);
        }
        if let Some(days) = self.history_retention_days {
            if days == 0 || days > 3650 {
                return Err(SettingsError::InvalidRetention);
            }
        }
        Ok(())
    }
}

/// Loads persisted settings from SQLite, falling back safely to defaults when
/// missing or corrupted.
pub fn load_settings(store: &HistoryStore) -> AppSettings {
    let raw = match store.get_raw_setting(SETTINGS_KEY) {
        Ok(Some(json)) => json,
        _ => return AppSettings::default(),
    };

    match serde_json::from_str::<AppSettings>(&raw) {
        Ok(settings) if settings.validate().is_ok() => settings,
        _ => AppSettings::default(),
    }
}

/// Validates and saves settings into SQLite.
pub fn save_settings(store: &HistoryStore, settings: &AppSettings) -> Result<(), SettingsError> {
    settings.validate()?;
    let json =
        serde_json::to_string(settings).map_err(|err| SettingsError::Storage(err.to_string()))?;
    store
        .set_raw_setting(SETTINGS_KEY, &json)
        .map_err(|err| SettingsError::Storage(err.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_valid() {
        let defaults = AppSettings::default();
        assert!(defaults.validate().is_ok());
        assert_eq!(defaults.theme, ThemePreference::System);
        assert_eq!(defaults.preferred_port, DEFAULT_PORT);
        assert!(defaults.minimize_to_tray);
        assert!(defaults.confirm_close_active);
        assert!(!defaults.auto_start_server);
    }

    #[test]
    fn rejects_invalid_settings_values() {
        let bad_port = AppSettings {
            preferred_port: 80,
            ..Default::default()
        };
        assert_eq!(bad_port.validate(), Err(SettingsError::InvalidPort));

        let zero_concurrency = AppSettings {
            max_concurrent_transfers: 0,
            ..Default::default()
        };
        assert_eq!(
            zero_concurrency.validate(),
            Err(SettingsError::InvalidConcurrency)
        );
        let too_high_concurrency = AppSettings {
            max_concurrent_transfers: 99,
            ..Default::default()
        };
        assert_eq!(
            too_high_concurrency.validate(),
            Err(SettingsError::InvalidConcurrency)
        );

        let bad_retention = AppSettings {
            history_retention_days: Some(0),
            ..Default::default()
        };
        assert_eq!(
            bad_retention.validate(),
            Err(SettingsError::InvalidRetention)
        );
    }

    #[test]
    fn persists_and_recovers_from_corrupted_json() {
        let store = HistoryStore::in_memory().expect("in_memory failed");
        assert_eq!(load_settings(&store), AppSettings::default());

        let custom = AppSettings {
            theme: ThemePreference::Dark,
            auto_start_server: true,
            preferred_port: 40000,
            history_retention_days: Some(30),
            ..AppSettings::default()
        };
        save_settings(&store, &custom).expect("save failed");
        assert_eq!(load_settings(&store), custom);

        // Simulate corrupted JSON in storage — must fall back safely without panicking.
        store
            .set_raw_setting(SETTINGS_KEY, "{not-valid-json")
            .unwrap();
        assert_eq!(load_settings(&store), AppSettings::default());
    }
}
