//! Snapshot row: one serialized analysis payload and its version.

use rusqlite::params;

use crate::model::Snapshot;

use super::{Db, DbResult};

impl Db {
    pub fn save_snapshot(&self, snapshot: &Snapshot) -> DbResult<i64> {
        let payload = serde_json::to_string(snapshot)?;
        let previous = self.snapshot_version();
        let version = (crate::time::now() * 1_000).max(previous + 1);
        let conn = self.conn();
        conn.execute(
            "INSERT INTO snapshot(id, version, generated_at, source, payload)
             VALUES(1, ?1, ?2, ?3, ?4)
             ON CONFLICT(id) DO UPDATE SET
               version=excluded.version, generated_at=excluded.generated_at,
               source=excluded.source, payload=excluded.payload",
            params![version, snapshot.generated_at, snapshot.source, payload],
        )?;
        Ok(version)
    }

    pub fn load_snapshot(&self) -> DbResult<Option<(i64, Snapshot)>> {
        let conn = self.conn();
        let mut stmt = conn.prepare("SELECT version, payload FROM snapshot WHERE id = 1")?;
        let mut rows = stmt.query([])?;
        if let Some(row) = rows.next()? {
            let version: i64 = row.get(0)?;
            let payload: String = row.get(1)?;
            let snapshot: Snapshot = serde_json::from_str(&payload)?;
            Ok(Some((version, snapshot)))
        } else {
            Ok(None)
        }
    }

    pub fn snapshot_version(&self) -> i64 {
        self.try_snapshot_version().ok().flatten().unwrap_or(0)
    }

    /// Distinguishes "no snapshot yet" (`Ok(None)`) from a read failure, so a
    /// caller can keep serving its cached copy instead of assuming version 0.
    pub fn try_snapshot_version(&self) -> DbResult<Option<i64>> {
        match self
            .conn()
            .query_row("SELECT version FROM snapshot WHERE id = 1", [], |row| {
                row.get(0)
            }) {
            Ok(version) => Ok(Some(version)),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(error) => Err(error.into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshot_round_trips() {
        let db = Db::in_memory().unwrap();
        let snapshot = Snapshot {
            generated_at: 123,
            source: "replica+api".into(),
            participants_total: 7,
            ..Snapshot::default()
        };
        let version = db.save_snapshot(&snapshot).unwrap();
        let (loaded_version, loaded) = db.load_snapshot().unwrap().unwrap();
        assert_eq!(version, loaded_version);
        assert_eq!(loaded.participants_total, 7);
        assert_eq!(db.snapshot_version(), version);
    }
}
