//! SQLite store: one connection behind a mutex, NFS-safe pragmas.
//!
//! The refresh job writes revisions, article refs and one snapshot row. Web
//! requests only read the snapshot (and, for lazy charts, the revision rows).

mod events;
mod metadata;
mod ranges;
mod schema;
mod snapshots;
#[cfg(test)]
mod test_support;

use rusqlite::Connection;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

pub use metadata::{MISSING_RETRY_S, ORPHAN_RETRY_S, REFS_MAX_AGE_S};
pub use schema::SCHEMA_VERSION;

pub type DbResult<T> = Result<T, Box<dyn std::error::Error + Send + Sync>>;

/// Shared handle to the SQLite connection. Clone is cheap; all clones use the
/// same connection, so callers must not hold the guard across an `.await`.
#[derive(Clone)]
pub struct Db {
    conn: Arc<Mutex<Connection>>,
}

impl Db {
    pub fn open(path: &Path) -> DbResult<Self> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        Self::prepare(Connection::open(path)?)
    }

    pub fn in_memory() -> DbResult<Self> {
        Self::prepare(Connection::open_in_memory()?)
    }

    pub fn open_with_retry(path: &Path, attempts: u32) -> DbResult<Self> {
        let mut last = None;
        for attempt in 1..=attempts {
            match Self::open(path) {
                Ok(db) => return Ok(db),
                Err(error) => {
                    tracing::warn!(attempt, path = %path.display(), %error, "sqlite open failed");
                    last = Some(error);
                    std::thread::sleep(Duration::from_millis(250 * u64::from(attempt)));
                }
            }
        }
        Err(last.expect("attempts must be at least 1"))
    }

    fn prepare(conn: Connection) -> DbResult<Self> {
        conn.busy_timeout(Duration::from_secs(5))?;
        schema::init(&conn)?;
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    pub fn conn(&self) -> MutexGuard<'_, Connection> {
        self.conn.lock().expect("sqlite mutex poisoned")
    }
}

/// `DB_PATH` wins; on Toolforge store under `$TOOL_DATA_DIR/kwwiki/`; locally
/// fall back to `data/kwwiki.db` (ignored by git).
pub fn path_from_env() -> PathBuf {
    if let Some(path) = std::env::var_os("DB_PATH") {
        return PathBuf::from(path);
    }
    if let Some(root) = std::env::var_os("TOOL_DATA_DIR") {
        return PathBuf::from(root).join("kwwiki").join("kwwiki.sqlite3");
    }
    PathBuf::from("data").join("kwwiki.db")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opens_nested_path_and_applies_nfs_pragmas() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nested").join("kwwiki.db");
        let db = Db::open(&path).unwrap();

        assert!(path.exists());
        assert_eq!(db.schema_version().unwrap(), SCHEMA_VERSION);

        let conn = db.conn();
        let mode: String = conn
            .query_row("PRAGMA journal_mode", [], |row| row.get(0))
            .unwrap();
        assert_eq!(mode.to_lowercase(), "truncate");
        let foreign_keys: i64 = conn
            .query_row("PRAGMA foreign_keys", [], |row| row.get(0))
            .unwrap();
        assert_eq!(foreign_keys, 1);
    }

    #[test]
    fn reopening_keeps_the_schema_version() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("kwwiki.db");
        drop(Db::open(&path).unwrap());
        let db = Db::open(&path).unwrap();
        assert_eq!(db.schema_version().unwrap(), SCHEMA_VERSION);
    }
}
