//! Schema DDL and in-place migrations.

use rusqlite::Connection;

use super::Db;

pub const SCHEMA_VERSION: &str = "5";

pub(super) fn init(conn: &Connection) -> rusqlite::Result<()> {
    // TRUNCATE, never WAL: Toolforge NFS does not reliably provide the
    // shared memory WAL needs.
    conn.execute_batch(
        "PRAGMA journal_mode=TRUNCATE;
             PRAGMA synchronous=FULL;
             PRAGMA foreign_keys=ON;
             CREATE TABLE IF NOT EXISTS meta (
                 key TEXT PRIMARY KEY,
                 value TEXT NOT NULL
             );
             CREATE TABLE IF NOT EXISTS revisions (
                 rev_id INTEGER PRIMARY KEY,
                 user TEXT NOT NULL,
                 ts INTEGER NOT NULL,
                 page_id INTEGER NOT NULL,
                 title TEXT NOT NULL,
                 parent_id INTEGER NOT NULL,
                 size INTEGER NOT NULL,
                 prev_size INTEGER NOT NULL,
                 delta INTEGER NOT NULL,
                 creation INTEGER NOT NULL,
                 minor INTEGER NOT NULL
             );
             CREATE INDEX IF NOT EXISTS revisions_user_ts ON revisions(user, ts);
             CREATE INDEX IF NOT EXISTS revisions_ts ON revisions(ts);
             CREATE INDEX IF NOT EXISTS revisions_page ON revisions(page_id);
             CREATE TABLE IF NOT EXISTS article_refs (
                 page_id INTEGER PRIMARY KEY,
                 refs INTEGER,
                 langlinks INTEGER,
                 images INTEGER,
                 categories INTEGER,
                 infobox INTEGER,
                 missing_at INTEGER,
                 redirected INTEGER,
                 updated_at INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS snapshot (
                 id INTEGER PRIMARY KEY CHECK (id = 1),
                 version INTEGER NOT NULL,
                 generated_at INTEGER NOT NULL,
                 source TEXT NOT NULL,
                 payload TEXT NOT NULL
             );
             CREATE TABLE IF NOT EXISTS refresh_runs (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 started_at INTEGER NOT NULL,
                 finished_at INTEGER,
                 status TEXT NOT NULL,
                 source TEXT NOT NULL,
                 detail TEXT NOT NULL DEFAULT ''
             );",
    )?;
    // Existing databases get the newer article_refs columns before the
    // version is stamped; a fresh table already has them.
    migrate_article_refs(conn)?;
    conn.execute(
        "INSERT INTO meta(key, value) VALUES('schema_version', ?1)
             ON CONFLICT(key) DO UPDATE SET value=excluded.value",
        [SCHEMA_VERSION],
    )?;
    Ok(())
}

impl Db {
    pub fn schema_version(&self) -> rusqlite::Result<String> {
        self.conn().query_row(
            "SELECT value FROM meta WHERE key = 'schema_version'",
            [],
            |row| row.get(0),
        )
    }
}

/// Columns added to `article_refs` after schema version 2: the version-3
/// metadata counts and the version-4 tombstone.
const ARTICLE_META_COLUMNS: &[(&str, &str)] = &[
    ("langlinks", "INTEGER"),
    ("images", "INTEGER"),
    ("categories", "INTEGER"),
    ("infobox", "INTEGER"),
    ("missing_at", "INTEGER"),
    ("redirected", "INTEGER"),
];

/// Widen an older `article_refs` table in place. `CREATE TABLE IF NOT EXISTS`
/// cannot add columns to an existing table, so each column is checked first;
/// running this again is a no-op.
fn migrate_article_refs(conn: &Connection) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare("PRAGMA table_info(article_refs)")?;
    let existing: Vec<String> = stmt
        .query_map([], |row| row.get(1))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    for (name, kind) in ARTICLE_META_COLUMNS {
        if !existing.iter().any(|column| column == name) {
            conn.execute(
                &format!("ALTER TABLE article_refs ADD COLUMN {name} {kind}"),
                [],
            )?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::test_support::needed_ids;
    use crate::model::ArticleMeta;

    #[test]
    fn migration_adds_missing_at_without_tombstoning_rows() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("v3.db");
        // A version-3 database: article_refs without the tombstone column.
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(
                "CREATE TABLE meta (
                     key TEXT PRIMARY KEY,
                     value TEXT NOT NULL
                 );
                 INSERT INTO meta(key, value) VALUES('schema_version', '3');
                 CREATE TABLE article_refs (
                     page_id INTEGER PRIMARY KEY,
                     refs INTEGER,
                     langlinks INTEGER,
                     images INTEGER,
                     categories INTEGER,
                     infobox INTEGER,
                     updated_at INTEGER NOT NULL
                 );
                 INSERT INTO article_refs
                 VALUES(5, 1, 2, 3, 4, 0, 900);",
            )
            .unwrap();
        }

        let db = Db::open(&path).unwrap();
        assert_eq!(db.schema_version().unwrap(), SCHEMA_VERSION);
        let columns: Vec<String> = {
            let conn = db.conn();
            let mut stmt = conn.prepare("PRAGMA table_info(article_refs)").unwrap();
            stmt.query_map([], |row| row.get::<_, String>(1))
                .unwrap()
                .collect::<rusqlite::Result<Vec<_>>>()
                .unwrap()
        };
        assert!(columns.iter().any(|column| column == "missing_at"));
        // The old row is fresh and complete, so it is not a tombstone.
        assert_eq!(
            needed_ids(&db, &[(5, "Old".to_string())], 1_000),
            Vec::<i64>::new()
        );
        assert_eq!(db.metadata_map().unwrap().get(&5).unwrap().refs, Some(1));
    }

    #[test]
    fn migrates_article_refs_to_metadata_columns() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("v2.db");
        // A version-2 database: article_refs without the metadata columns.
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(
                "CREATE TABLE meta (
                     key TEXT PRIMARY KEY,
                     value TEXT NOT NULL
                 );
                 INSERT INTO meta(key, value) VALUES('schema_version', '2');
                 CREATE TABLE article_refs (
                     page_id INTEGER PRIMARY KEY,
                     refs INTEGER,
                     updated_at INTEGER NOT NULL
                 );
                 INSERT INTO article_refs(page_id, refs, updated_at) VALUES(7, 12, 999);",
            )
            .unwrap();
        }

        let db = Db::open(&path).unwrap();
        assert_eq!(db.schema_version().unwrap(), SCHEMA_VERSION);
        let map = db.metadata_map().unwrap();
        let kept = map.get(&7).unwrap();
        assert_eq!(kept.refs, Some(12));
        assert_eq!(kept.langlinks, None);
        assert_eq!(kept.images, None);
        assert_eq!(kept.categories, None);
        assert_eq!(kept.infobox, None);

        let rich = ArticleMeta {
            refs: Some(1),
            langlinks: Some(2),
            images: Some(3),
            categories: Some(4),
            infobox: Some(false),
            ..Default::default()
        };
        db.save_metadata(8, &rich, 1_000).unwrap();
        drop(db);

        // Reopening runs the migration again; it must be a no-op and keep rows.
        let db = Db::open(&path).unwrap();
        let map = db.metadata_map().unwrap();
        assert_eq!(map.get(&7).unwrap().refs, Some(12));
        assert_eq!(map.get(&8), Some(&rich));
    }
}
