use std::path::Path;
use std::sync::Mutex;

use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Maximum page size allowed for history queries to keep UI rendering fast.
pub const MAX_PAGE_SIZE: usize = 100;

/// Current SQLite schema version.
const CURRENT_SCHEMA_VERSION: i64 = 2;

/// Direction of a transfer relative to the Windows desktop.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HistoryDirection {
    Incoming,
    Outgoing,
}

impl HistoryDirection {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Incoming => "incoming",
            Self::Outgoing => "outgoing",
        }
    }

    fn from_db(raw: &str) -> Self {
        match raw {
            "incoming" => Self::Incoming,
            _ => Self::Outgoing,
        }
    }
}

/// Persisted lifecycle status of a transfer record.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HistoryStatus {
    Active,
    Completed,
    Failed,
    Cancelled,
    Interrupted,
}

impl HistoryStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Completed => "completed",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
            Self::Interrupted => "interrupted",
        }
    }

    fn from_db(raw: &str) -> Self {
        match raw {
            "active" => Self::Active,
            "completed" => Self::Completed,
            "failed" => Self::Failed,
            "cancelled" => Self::Cancelled,
            "interrupted" => Self::Interrupted,
            _ => Self::Failed,
        }
    }
}

/// Single persisted transfer history item.
///
/// Intentionally omits file contents, auth tokens, and local filesystem paths.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryRecord {
    pub id: String,
    pub filename: String,
    pub file_size: u64,
    pub direction: HistoryDirection,
    pub device_name: String,
    pub started_at_ms: u64,
    pub completed_at_ms: Option<u64>,
    pub status: HistoryStatus,
    pub avg_speed_bps: Option<u64>,
    pub error: Option<String>,
}

/// Query parameters for searching, filtering, sorting, and paginating history.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryQuery {
    pub search: Option<String>,
    pub direction: Option<HistoryDirection>,
    pub status: Option<HistoryStatus>,
    pub sort: Option<String>,
    pub limit: Option<usize>,
    pub offset: Option<usize>,
}

/// Paginated history query result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryPage {
    pub items: Vec<HistoryRecord>,
    pub total: u64,
}

/// Aggregate statistics derived strictly from local SQLite history records.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OverviewStats {
    pub total_completed: u64,
    pub total_incoming: u64,
    pub total_outgoing: u64,
    pub total_bytes_transferred: u64,
    pub connected_devices: usize,
}

/// Errors produced by local SQLite persistence operations.
#[derive(Debug, Error)]
pub enum HistoryError {
    #[error("Database error: {0}")]
    Sqlite(#[from] rusqlite::Error),

    #[error("Failed to create database directory: {0}")]
    Io(#[from] std::io::Error),

    #[error("Database lock poisoned.")]
    LockPoisoned,
}

/// Thread-safe local SQLite store for persistent transfer history.
pub struct HistoryStore {
    conn: Mutex<Connection>,
}

impl HistoryStore {
    /// Opens (or creates) the local SQLite database at `path` and runs migrations.
    pub fn open(path: &Path) -> Result<Self, HistoryError> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(path)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "busy_timeout", 3000)?;
        let store = Self {
            conn: Mutex::new(conn),
        };
        store.run_migrations()?;
        Ok(store)
    }

    /// Creates an ephemeral in-memory SQLite store (useful for unit tests and fallbacks).
    pub fn in_memory() -> Result<Self, HistoryError> {
        let conn = Connection::open_in_memory()?;
        let store = Self {
            conn: Mutex::new(conn),
        };
        store.run_migrations()?;
        Ok(store)
    }

    /// Runs idempotent schema migrations inside a SQL transaction.
    fn run_migrations(&self) -> Result<(), HistoryError> {
        let mut conn = self.conn.lock().map_err(|_| HistoryError::LockPoisoned)?;
        let tx = conn.transaction()?;

        tx.execute_batch(
            "CREATE TABLE IF NOT EXISTS schema_migrations (
                version INTEGER PRIMARY KEY,
                applied_at_ms INTEGER NOT NULL
            );",
        )?;

        let applied_version: i64 = tx
            .query_row(
                "SELECT COALESCE(MAX(version), 0) FROM schema_migrations",
                [],
                |row| row.get(0),
            )
            .unwrap_or(0);

        if applied_version < 1 {
            tx.execute_batch(
                "CREATE TABLE IF NOT EXISTS transfer_history (
                    id TEXT PRIMARY KEY,
                    filename TEXT NOT NULL,
                    file_size INTEGER NOT NULL,
                    direction TEXT NOT NULL CHECK (direction IN ('incoming', 'outgoing')),
                    device_name TEXT NOT NULL,
                    started_at_ms INTEGER NOT NULL,
                    completed_at_ms INTEGER,
                    status TEXT NOT NULL CHECK (status IN ('active', 'completed', 'failed', 'cancelled', 'interrupted')),
                    avg_speed_bps INTEGER,
                    error TEXT
                );
                CREATE INDEX IF NOT EXISTS idx_history_started_at
                    ON transfer_history (started_at_ms DESC);
                CREATE INDEX IF NOT EXISTS idx_history_status
                    ON transfer_history (status);
                CREATE INDEX IF NOT EXISTS idx_history_direction
                    ON transfer_history (direction);",
            )?;

            tx.execute(
                "INSERT INTO schema_migrations (version, applied_at_ms) VALUES (?1, ?2)",
                params![1_i64, crate::server::pairing::current_time_ms() as i64],
            )?;
        }

        if applied_version < 2 {
            tx.execute_batch(
                "CREATE TABLE IF NOT EXISTS app_settings (
                    key TEXT PRIMARY KEY,
                    value TEXT NOT NULL
                );",
            )?;

            tx.execute(
                "INSERT INTO schema_migrations (version, applied_at_ms) VALUES (?1, ?2)",
                params![
                    CURRENT_SCHEMA_VERSION,
                    crate::server::pairing::current_time_ms() as i64
                ],
            )?;
        }

        tx.commit()?;
        Ok(())
    }

    /// Marks any unfinished `'active'` transfers as `'interrupted'` after an unclean restart.
    pub fn mark_unfinished_as_interrupted(&self) -> Result<usize, HistoryError> {
        let mut conn = self.conn.lock().map_err(|_| HistoryError::LockPoisoned)?;
        let tx = conn.transaction()?;
        let now_ms = crate::server::pairing::current_time_ms() as i64;
        let updated = tx.execute(
            "UPDATE transfer_history
             SET status = 'interrupted',
                 completed_at_ms = COALESCE(completed_at_ms, ?1),
                 error = COALESCE(error, 'Interrupted by application shutdown. Please restart the transfer.')
             WHERE status = 'active'",
            params![now_ms],
        )?;
        tx.commit()?;
        Ok(updated)
    }

    /// Records the start of a transfer (idempotent via `INSERT OR IGNORE`).
    pub fn record_start(
        &self,
        id: &str,
        filename: &str,
        file_size: u64,
        direction: HistoryDirection,
        device_name: &str,
        started_at_ms: u64,
    ) -> Result<(), HistoryError> {
        let conn = self.conn.lock().map_err(|_| HistoryError::LockPoisoned)?;
        conn.execute(
            "INSERT OR IGNORE INTO transfer_history
                (id, filename, file_size, direction, device_name, started_at_ms, status)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'active')",
            params![
                id,
                filename,
                file_size as i64,
                direction.as_str(),
                device_name,
                started_at_ms as i64,
            ],
        )?;
        Ok(())
    }

    /// Finalizes an `'active'` transfer record once, preventing duplicate completions.
    pub fn record_finish(
        &self,
        id: &str,
        status: HistoryStatus,
        completed_at_ms: u64,
        avg_speed_bps: Option<u64>,
        error: Option<&str>,
    ) -> Result<bool, HistoryError> {
        if status == HistoryStatus::Active {
            return Ok(false);
        }
        let conn = self.conn.lock().map_err(|_| HistoryError::LockPoisoned)?;
        let changed = conn.execute(
            "UPDATE transfer_history
             SET status = ?1,
                 completed_at_ms = ?2,
                 avg_speed_bps = ?3,
                 error = ?4
             WHERE id = ?5 AND status = 'active'",
            params![
                status.as_str(),
                completed_at_ms as i64,
                avg_speed_bps.map(|v| v as i64),
                error,
                id,
            ],
        )?;
        Ok(changed > 0)
    }

    /// Queries transfer history using parameterized filters, sorting, and pagination.
    pub fn query(&self, query: &HistoryQuery) -> Result<HistoryPage, HistoryError> {
        let conn = self.conn.lock().map_err(|_| HistoryError::LockPoisoned)?;

        let mut where_clauses: Vec<&'static str> = Vec::new();
        let mut owned_params: Vec<rusqlite::types::Value> = Vec::new();

        if let Some(search) = query
            .search
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            let escaped = escape_like(search);
            where_clauses.push("filename LIKE ? ESCAPE '\\'");
            owned_params.push(rusqlite::types::Value::Text(format!("%{escaped}%")));
        }

        if let Some(direction) = query.direction {
            where_clauses.push("direction = ?");
            owned_params.push(rusqlite::types::Value::Text(direction.as_str().to_string()));
        }

        if let Some(status) = query.status {
            where_clauses.push("status = ?");
            owned_params.push(rusqlite::types::Value::Text(status.as_str().to_string()));
        }

        let where_sql = if where_clauses.is_empty() {
            String::new()
        } else {
            format!("WHERE {}", where_clauses.join(" AND "))
        };

        let count_sql = format!("SELECT COUNT(*) FROM transfer_history {where_sql}");
        let total: i64 = conn.query_row(
            &count_sql,
            rusqlite::params_from_iter(owned_params.iter()),
            |row| row.get(0),
        )?;

        let order_sql = match query.sort.as_deref() {
            Some("oldest") => "ASC",
            _ => "DESC",
        };
        let limit = query.limit.unwrap_or(25).clamp(1, MAX_PAGE_SIZE) as i64;
        let offset = query.offset.unwrap_or(0) as i64;

        let list_sql = format!(
            "SELECT id, filename, file_size, direction, device_name,
                    started_at_ms, completed_at_ms, status, avg_speed_bps, error
             FROM transfer_history
             {where_sql}
             ORDER BY started_at_ms {order_sql}, rowid {order_sql}
             LIMIT ? OFFSET ?"
        );

        let mut list_params = owned_params;
        list_params.push(rusqlite::types::Value::Integer(limit));
        list_params.push(rusqlite::types::Value::Integer(offset));

        let mut stmt = conn.prepare(&list_sql)?;
        let rows = stmt.query_map(rusqlite::params_from_iter(list_params.iter()), |row| {
            let dir_str: String = row.get(3)?;
            let status_str: String = row.get(7)?;
            let file_size: i64 = row.get(2)?;
            let started_at_ms: i64 = row.get(5)?;
            let completed_at_ms: Option<i64> = row.get(6)?;
            let avg_speed_bps: Option<i64> = row.get(8)?;

            Ok(HistoryRecord {
                id: row.get(0)?,
                filename: row.get(1)?,
                file_size: file_size.max(0) as u64,
                direction: HistoryDirection::from_db(&dir_str),
                device_name: row.get(4)?,
                started_at_ms: started_at_ms.max(0) as u64,
                completed_at_ms: completed_at_ms.map(|v| v.max(0) as u64),
                status: HistoryStatus::from_db(&status_str),
                avg_speed_bps: avg_speed_bps.map(|v| v.max(0) as u64),
                error: row.get(9)?,
            })
        })?;

        let mut items = Vec::new();
        for row in rows {
            items.push(row?);
        }

        Ok(HistoryPage {
            items,
            total: total.max(0) as u64,
        })
    }

    /// Computes aggregate transfer statistics strictly from persisted records.
    pub fn stats(&self, connected_devices: usize) -> Result<OverviewStats, HistoryError> {
        let conn = self.conn.lock().map_err(|_| HistoryError::LockPoisoned)?;
        let (total_completed, total_incoming, total_outgoing, total_bytes): (i64, i64, i64, i64) =
            conn.query_row(
                "SELECT
                    COUNT(CASE WHEN status = 'completed' THEN 1 END),
                    COUNT(CASE WHEN direction = 'incoming' THEN 1 END),
                    COUNT(CASE WHEN direction = 'outgoing' THEN 1 END),
                    COALESCE(SUM(CASE WHEN status = 'completed' THEN file_size ELSE 0 END), 0)
                 FROM transfer_history",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )?;

        Ok(OverviewStats {
            total_completed: total_completed.max(0) as u64,
            total_incoming: total_incoming.max(0) as u64,
            total_outgoing: total_outgoing.max(0) as u64,
            total_bytes_transferred: total_bytes.max(0) as u64,
            connected_devices,
        })
    }

    /// Deletes specific history records by ID inside a transaction.
    ///
    /// Never touches actual user files on disk.
    pub fn delete_ids(&self, ids: &[String]) -> Result<usize, HistoryError> {
        if ids.is_empty() {
            return Ok(0);
        }
        let mut conn = self.conn.lock().map_err(|_| HistoryError::LockPoisoned)?;
        let tx = conn.transaction()?;
        let mut deleted = 0usize;
        {
            let mut stmt = tx.prepare("DELETE FROM transfer_history WHERE id = ?1")?;
            for id in ids {
                deleted += stmt.execute(params![id])?;
            }
        }
        tx.commit()?;
        Ok(deleted)
    }

    /// Clears all persisted transfer history records.
    ///
    /// Never touches actual user files on disk.
    pub fn clear_all(&self) -> Result<usize, HistoryError> {
        let conn = self.conn.lock().map_err(|_| HistoryError::LockPoisoned)?;
        let deleted = conn.execute("DELETE FROM transfer_history", [])?;
        Ok(deleted)
    }

    /// Reads a raw key-value entry from `app_settings`.
    pub fn get_raw_setting(&self, key: &str) -> Result<Option<String>, HistoryError> {
        let conn = self.conn.lock().map_err(|_| HistoryError::LockPoisoned)?;
        let mut stmt = conn.prepare("SELECT value FROM app_settings WHERE key = ?1")?;
        let mut rows = stmt.query(params![key])?;
        if let Some(row) = rows.next()? {
            Ok(Some(row.get(0)?))
        } else {
            Ok(None)
        }
    }

    /// Writes or updates a raw key-value entry in `app_settings`.
    pub fn set_raw_setting(&self, key: &str, value: &str) -> Result<(), HistoryError> {
        let conn = self.conn.lock().map_err(|_| HistoryError::LockPoisoned)?;
        conn.execute(
            "INSERT INTO app_settings (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    /// Deletes finished history records older than `retention_days`.
    ///
    /// Active records are never pruned.
    pub fn prune_older_than_days(&self, retention_days: u32) -> Result<usize, HistoryError> {
        let now_ms = crate::server::pairing::current_time_ms();
        let cutoff_ms = now_ms.saturating_sub((retention_days as u64) * 24 * 60 * 60 * 1000);
        let conn = self.conn.lock().map_err(|_| HistoryError::LockPoisoned)?;
        let deleted = conn.execute(
            "DELETE FROM transfer_history
             WHERE status != 'active' AND started_at_ms < ?1",
            params![cutoff_ms as i64],
        )?;
        Ok(deleted)
    }
}

fn escape_like(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for c in input.chars() {
        match c {
            '\\' | '%' | '_' => {
                out.push('\\');
                out.push(c);
            }
            _ => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn unique_temp_db(name: &str) -> PathBuf {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        std::env::temp_dir().join(format!("rustdrop_hist_{stamp}_{name}.db"))
    }

    #[test]
    fn persists_across_reopen_and_recovers_interrupted_transfers() {
        let db_path = unique_temp_db("restart");

        {
            let store = HistoryStore::open(&db_path).expect("open 1 failed");
            store
                .record_start(
                    "tx-done",
                    "photo.jpg",
                    1024,
                    HistoryDirection::Incoming,
                    "Infinix",
                    100,
                )
                .unwrap();
            assert!(store
                .record_finish("tx-done", HistoryStatus::Completed, 200, Some(10_240), None)
                .unwrap());
            // Duplicate completion must return false and not overwrite status.
            assert!(!store
                .record_finish("tx-done", HistoryStatus::Failed, 250, None, Some("late"))
                .unwrap());

            store
                .record_start(
                    "tx-crash",
                    "video.mp4",
                    5000,
                    HistoryDirection::Outgoing,
                    "Android Chrome",
                    300,
                )
                .unwrap();
        }

        // Simulate app restart by reopening the same SQLite file.
        let store = HistoryStore::open(&db_path).expect("open 2 failed");
        let recovered = store.mark_unfinished_as_interrupted().unwrap();
        assert_eq!(recovered, 1);

        let page = store.query(&HistoryQuery::default()).unwrap();
        assert_eq!(page.total, 2);
        assert_eq!(page.items[0].id, "tx-crash");
        assert_eq!(page.items[0].status, HistoryStatus::Interrupted);
        assert_eq!(page.items[1].id, "tx-done");
        assert_eq!(page.items[1].status, HistoryStatus::Completed);

        let stats = store.stats(1).unwrap();
        assert_eq!(stats.total_completed, 1);
        assert_eq!(stats.total_incoming, 1);
        assert_eq!(stats.total_outgoing, 1);
        assert_eq!(stats.total_bytes_transferred, 1024);
        assert_eq!(stats.connected_devices, 1);

        let _ = std::fs::remove_file(&db_path);
        let _ = std::fs::remove_file(db_path.with_extension("db-wal"));
        let _ = std::fs::remove_file(db_path.with_extension("db-shm"));
    }

    #[test]
    fn filters_searches_sorts_and_deletes_records() {
        let store = HistoryStore::in_memory().unwrap();
        store
            .record_start(
                "1",
                "alpha.pdf",
                100,
                HistoryDirection::Incoming,
                "Phone",
                10,
            )
            .unwrap();
        store
            .record_finish("1", HistoryStatus::Completed, 20, Some(500), None)
            .unwrap();
        store
            .record_start(
                "2",
                "beta.zip",
                200,
                HistoryDirection::Outgoing,
                "Phone",
                20,
            )
            .unwrap();
        store
            .record_finish("2", HistoryStatus::Cancelled, 25, None, Some("Cancelled"))
            .unwrap();
        store
            .record_start(
                "3",
                "gamma_100%.txt",
                300,
                HistoryDirection::Outgoing,
                "Phone",
                30,
            )
            .unwrap();
        store
            .record_finish("3", HistoryStatus::Failed, 35, None, Some("IO error"))
            .unwrap();

        let search_like = store
            .query(&HistoryQuery {
                search: Some("100%".to_string()),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(search_like.total, 1);
        assert_eq!(search_like.items[0].id, "3");

        let outgoing = store
            .query(&HistoryQuery {
                direction: Some(HistoryDirection::Outgoing),
                sort: Some("oldest".to_string()),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(outgoing.total, 2);
        assert_eq!(outgoing.items[0].id, "2");

        let deleted = store.delete_ids(&["2".to_string()]).unwrap();
        assert_eq!(deleted, 1);
        assert_eq!(store.query(&HistoryQuery::default()).unwrap().total, 2);

        let cleared = store.clear_all().unwrap();
        assert_eq!(cleared, 2);
        assert_eq!(store.query(&HistoryQuery::default()).unwrap().total, 0);
    }
}
