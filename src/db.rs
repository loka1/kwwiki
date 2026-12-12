//! SQLite store: one connection behind a mutex, NFS-safe pragmas.
//!
//! The refresh job writes revisions, article refs and one snapshot row. Web
//! requests only read the snapshot (and, for lazy charts, the revision rows).

use rusqlite::{params, Connection};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use crate::model::{ArticleMeta, Event, HourRow, RangeActivity, RangeUser, Snapshot};

pub type DbResult<T> = Result<T, Box<dyn std::error::Error + Send + Sync>>;

pub const SCHEMA_VERSION: &str = "4";
pub const REFS_MAX_AGE_S: i64 = 6 * 3_600;
/// A tombstone older than this is retried once: the page may have been
/// restored, or the API may have reported it missing transiently.
pub const MISSING_RETRY_S: i64 = 7 * 24 * 3_600;
/// A never-filled `article_refs` row that dropped out of the snapshot's
/// article set is retried after this long; the API then decides whether the
/// page still exists.
pub const ORPHAN_RETRY_S: i64 = 24 * 3_600;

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
        migrate_article_refs(&conn)?;
        conn.execute(
            "INSERT INTO meta(key, value) VALUES('schema_version', ?1)
             ON CONFLICT(key) DO UPDATE SET value=excluded.value",
            [SCHEMA_VERSION],
        )?;
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    pub fn conn(&self) -> MutexGuard<'_, Connection> {
        self.conn.lock().expect("sqlite mutex poisoned")
    }

    pub fn schema_version(&self) -> rusqlite::Result<String> {
        self.conn().query_row(
            "SELECT value FROM meta WHERE key = 'schema_version'",
            [],
            |row| row.get(0),
        )
    }

    /// Insert or update revisions. Old rows outside the competition window are
    /// kept: they are tiny and make the series query independent of the fetch.
    pub fn upsert_events(&self, events: &[Event]) -> DbResult<usize> {
        if events.is_empty() {
            return Ok(0);
        }
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        {
            let mut stmt = tx.prepare(
                "INSERT INTO revisions
                 (rev_id, user, ts, page_id, title, parent_id, size, prev_size, delta, creation, minor)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
                 ON CONFLICT(rev_id) DO UPDATE SET
                   user=excluded.user, ts=excluded.ts, page_id=excluded.page_id,
                   title=excluded.title, parent_id=excluded.parent_id, size=excluded.size,
                   prev_size=excluded.prev_size, delta=excluded.delta,
                   creation=excluded.creation, minor=excluded.minor",
            )?;
            for event in events {
                stmt.execute(params![
                    event.rev_id,
                    event.user,
                    event.ts,
                    event.page_id,
                    event.title,
                    event.parent_id,
                    event.size,
                    event.prev_size,
                    event.delta,
                    i64::from(event.creation),
                    i64::from(event.minor),
                ])?;
            }
        }
        tx.commit()?;
        Ok(events.len())
    }

    pub fn events_window(&self, start: i64, end: i64, user: Option<&str>) -> DbResult<Vec<Event>> {
        let conn = self.conn();
        let map_row = |row: &rusqlite::Row<'_>| -> rusqlite::Result<Event> {
            Ok(Event {
                rev_id: row.get(0)?,
                user: row.get(1)?,
                ts: row.get(2)?,
                page_id: row.get(3)?,
                title: row.get(4)?,
                parent_id: row.get(5)?,
                size: row.get(6)?,
                prev_size: row.get(7)?,
                delta: row.get(8)?,
                creation: row.get::<_, i64>(9)? != 0,
                minor: row.get::<_, i64>(10)? != 0,
            })
        };
        let mut events = Vec::new();
        if let Some(user) = user {
            let mut stmt = conn.prepare(
                "SELECT rev_id,user,ts,page_id,title,parent_id,size,prev_size,delta,creation,minor
                 FROM revisions WHERE ts >= ?1 AND ts <= ?2 AND user = ?3 ORDER BY ts, rev_id",
            )?;
            let rows = stmt.query_map(params![start, end, user], map_row)?;
            for row in rows {
                events.push(row?);
            }
        } else {
            let mut stmt = conn.prepare(
                "SELECT rev_id,user,ts,page_id,title,parent_id,size,prev_size,delta,creation,minor
                 FROM revisions WHERE ts >= ?1 AND ts <= ?2 ORDER BY ts, rev_id",
            )?;
            let rows = stmt.query_map(params![start, end], map_row)?;
            for row in rows {
                events.push(row?);
            }
        }
        Ok(events)
    }

    /// Stored activity per UTC hour for the window ending at `now`.
    ///
    /// One range scan on `revisions_ts` plus a GROUP BY over the window; hours
    /// without revisions are zero-filled in memory so the chart always gets a
    /// fixed grid. Callers pass the window length (48 for the home chart) and
    /// it is capped at one week so a request can never ask for a year of rows.
    pub fn hourly_activity(&self, now: i64, hours: i64) -> DbResult<Vec<HourRow>> {
        let hours = hours.clamp(1, 24 * 7);
        let current = now.div_euclid(3_600) * 3_600;
        let start = current - (hours - 1) * 3_600;
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT ts - ts % 3600 AS hour_start,
                    COUNT(*),
                    COALESCE(SUM(CASE WHEN creation = 1 THEN 1 ELSE 0 END), 0),
                    COUNT(DISTINCT user)
             FROM revisions
             WHERE ts >= ?1 AND ts <= ?2
             GROUP BY hour_start
             ORDER BY hour_start",
        )?;
        let mut buckets: BTreeMap<i64, HourRow> = BTreeMap::new();
        let rows = stmt.query_map(params![start, now], |row| {
            Ok(HourRow {
                t: row.get(0)?,
                edits: row.get(1)?,
                articles: row.get(2)?,
                editors: row.get(3)?,
            })
        })?;
        for row in rows {
            let row = row?;
            buckets.insert(row.t, row);
        }
        Ok((0..hours)
            .map(|offset| {
                let t = start + offset * 3_600;
                buckets.remove(&t).unwrap_or(HourRow {
                    t,
                    ..HourRow::default()
                })
            })
            .collect())
    }

    /// Per-user activity inside an inclusive UTC window: one indexed scan on
    /// `revisions_ts` and a GROUP BY over it. Totals are the sums of the
    /// returned rows, so a range header and its table can never disagree.
    pub fn range_activity(&self, since: i64, until: i64) -> DbResult<RangeActivity> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT user,
                    COUNT(*),
                    COALESCE(SUM(CASE WHEN creation = 1 THEN 1 ELSE 0 END), 0),
                    COALESCE(SUM(CASE WHEN delta > 0 THEN delta ELSE 0 END), 0),
                    COALESCE(SUM(delta), 0)
             FROM revisions
             WHERE ts >= ?1 AND ts <= ?2
             GROUP BY user
             ORDER BY COUNT(*) DESC, user",
        )?;
        let rows = stmt.query_map(params![since, until], |row| {
            Ok(RangeUser {
                name: row.get(0)?,
                edits: row.get(1)?,
                articles: row.get(2)?,
                bytes: row.get(3)?,
                net: row.get(4)?,
            })
        })?;
        let mut activity = RangeActivity::default();
        for row in rows {
            let row = row?;
            activity.totals.edits += row.edits;
            activity.totals.articles += row.articles;
            activity.totals.bytes += row.bytes;
            activity.totals.net += row.net;
            activity.users.push(row);
        }
        Ok(activity)
    }

    /// Per-user edit counts in `[since, until]`, the reusable window count
    /// behind the monitor's fixed 72-hour and yesterday columns.
    pub fn edits_by_user(&self, since: i64, until: i64) -> DbResult<HashMap<String, i64>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT user, COUNT(*) FROM revisions
             WHERE ts >= ?1 AND ts <= ?2
             GROUP BY user",
        )?;
        let rows = stmt.query_map(params![since, until], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
        })?;
        let mut counts = HashMap::new();
        for row in rows {
            let (user, count) = row?;
            counts.insert(user, count);
        }
        Ok(counts)
    }

    /// First stored event, the start of the `all` range.
    pub fn first_event_ts(&self) -> DbResult<Option<i64>> {
        Ok(self
            .conn()
            .query_row("SELECT MIN(ts) FROM revisions", [], |row| row.get(0))?)
    }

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
        self.conn()
            .query_row("SELECT version FROM snapshot WHERE id = 1", [], |row| {
                row.get(0)
            })
            .unwrap_or(0)
    }

    /// Pages whose metadata row is missing, still has NULL metadata columns
    /// (rows written before schema v3), or is older than `max_age_s`.
    ///
    /// Rows with `missing_at` set are tombstones for pages the API reported as
    /// deleted; they are skipped until `missing_at` is older than
    /// `MISSING_RETRY_S`, at which point one retry may clear them.
    pub fn metadata_needed(
        &self,
        pages: &[(i64, String)],
        now: i64,
    ) -> DbResult<Vec<(i64, String)>> {
        type Row = (
            i64,
            Option<i64>,
            Option<i64>,
            Option<i64>,
            Option<i64>,
            Option<i64>,
        );
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT updated_at, langlinks, images, categories, infobox, missing_at
             FROM article_refs WHERE page_id = ?1",
        )?;
        let mut needed = Vec::new();
        for (page_id, title) in pages {
            let row: Option<Row> = stmt
                .query_row(params![page_id], |row| {
                    Ok((
                        row.get(0)?,
                        row.get(1)?,
                        row.get(2)?,
                        row.get(3)?,
                        row.get(4)?,
                        row.get(5)?,
                    ))
                })
                .ok();
            let absent_or_incomplete = match row {
                None => true,
                Some((updated_at, langlinks, images, categories, infobox, missing_at)) => {
                    match missing_at {
                        Some(missing_at) => now - missing_at > MISSING_RETRY_S,
                        None => {
                            langlinks.is_none()
                                || images.is_none()
                                || categories.is_none()
                                || infobox.is_none()
                                || now - updated_at > REFS_MAX_AGE_S
                        }
                    }
                }
            };
            if absent_or_incomplete {
                needed.push((*page_id, title.clone()));
            }
        }
        Ok(needed)
    }

    /// Never-filled rows that fell out of the snapshot's article set are
    /// otherwise never retried (`metadata_needed` only sees current articles).
    /// Once such a row is older than `ORPHAN_RETRY_S`, return it with its last
    /// stored title so the refresh can ask the API again: a live page is
    /// refilled, a deleted one is tombstoned by `mark_missing`. Rows without a
    /// stored title cannot be looked up and are left alone.
    pub fn stale_orphan_refs(
        &self,
        current: &HashSet<i64>,
        now: i64,
    ) -> DbResult<Vec<(i64, String)>> {
        let cutoff = now - ORPHAN_RETRY_S;
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT a.page_id,
                    (SELECT r.title FROM revisions r WHERE r.page_id = a.page_id
                     ORDER BY r.ts DESC, r.rev_id DESC LIMIT 1)
             FROM article_refs a
             WHERE a.missing_at IS NULL
               AND (a.refs IS NULL OR a.langlinks IS NULL OR a.images IS NULL
                    OR a.categories IS NULL OR a.infobox IS NULL)
               AND a.updated_at <= ?1",
        )?;
        let rows = stmt.query_map(params![cutoff], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, Option<String>>(1)?))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (page_id, title) = row?;
            if current.contains(&page_id) {
                continue;
            }
            if let Some(title) = title.filter(|title| !title.is_empty()) {
                out.push((page_id, title));
            }
        }
        Ok(out)
    }

    /// Tombstone pages the API reported with `pageid: null` (deleted between
    /// the replica pass and the metadata query) so the five-minute refresh
    /// stops asking for them. Any cached metadata is cleared with them.
    pub fn mark_missing(&self, page_ids: &[i64], now: i64) -> DbResult<()> {
        if page_ids.is_empty() {
            return Ok(());
        }
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        {
            let mut stmt = tx.prepare(
                "INSERT INTO article_refs(page_id, missing_at, updated_at)
                 VALUES(?1, ?2, ?2)
                 ON CONFLICT(page_id) DO UPDATE SET
                   missing_at=excluded.missing_at, updated_at=excluded.updated_at,
                   refs=NULL, langlinks=NULL, images=NULL, categories=NULL, infobox=NULL",
            )?;
            for page_id in page_ids {
                stmt.execute(params![page_id, now])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// Save a page's metadata. A page that reappears after its tombstone is
    /// restored here: the conflict branch clears `missing_at`.
    pub fn save_metadata(&self, page_id: i64, meta: &ArticleMeta, now: i64) -> DbResult<()> {
        self.conn().execute(
            "INSERT INTO article_refs
             (page_id, refs, langlinks, images, categories, infobox, updated_at)
             VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT(page_id) DO UPDATE SET
               missing_at=NULL,
               refs=excluded.refs, langlinks=excluded.langlinks, images=excluded.images,
               categories=excluded.categories, infobox=excluded.infobox,
               updated_at=excluded.updated_at",
            params![
                page_id,
                meta.refs,
                meta.langlinks,
                meta.images,
                meta.categories,
                meta.infobox,
                now
            ],
        )?;
        Ok(())
    }

    pub fn metadata_map(&self) -> DbResult<HashMap<i64, ArticleMeta>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT page_id, refs, langlinks, images, categories, infobox
             FROM article_refs WHERE missing_at IS NULL",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                ArticleMeta {
                    refs: row.get(1)?,
                    langlinks: row.get(2)?,
                    images: row.get(3)?,
                    categories: row.get(4)?,
                    infobox: row.get::<_, Option<i64>>(5)?.map(|value| value != 0),
                },
            ))
        })?;
        let mut map = HashMap::new();
        for row in rows {
            let (page_id, meta) = row?;
            map.insert(page_id, meta);
        }
        Ok(map)
    }

    pub fn record_refresh_run(
        &self,
        started_at: i64,
        status: &str,
        source: &str,
        detail: &str,
    ) -> DbResult<()> {
        self.conn().execute(
            "INSERT INTO refresh_runs(started_at, finished_at, status, source, detail)
             VALUES(?1, ?2, ?3, ?4, ?5)",
            params![started_at, crate::time::now(), status, source, detail],
        )?;
        Ok(())
    }

    pub fn last_refresh_run(&self) -> DbResult<Option<(i64, String, String)>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT started_at, status, detail FROM refresh_runs ORDER BY id DESC LIMIT 1",
        )?;
        let mut rows = stmt.query([])?;
        if let Some(row) = rows.next()? {
            Ok(Some((row.get(0)?, row.get(1)?, row.get(2)?)))
        } else {
            Ok(None)
        }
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

    fn event(rev_id: i64, user: &str, ts: i64) -> Event {
        Event {
            rev_id,
            user: user.into(),
            ts,
            page_id: 10,
            title: "عنوان".into(),
            parent_id: 0,
            size: 5_000,
            prev_size: 0,
            delta: 5_000,
            creation: true,
            minor: false,
        }
    }

    fn plain_event(rev_id: i64, user: &str, ts: i64) -> Event {
        Event {
            creation: false,
            ..event(rev_id, user, ts)
        }
    }

    fn needed_ids(db: &Db, pages: &[(i64, String)], now: i64) -> Vec<i64> {
        db.metadata_needed(pages, now)
            .unwrap()
            .into_iter()
            .map(|(page_id, _)| page_id)
            .collect()
    }

    fn full_meta() -> ArticleMeta {
        ArticleMeta {
            refs: Some(3),
            langlinks: Some(0),
            images: Some(1),
            categories: Some(2),
            infobox: Some(false),
        }
    }

    #[test]
    fn missing_pages_are_tombstoned_until_they_return() {
        let db = Db::in_memory().unwrap();
        let now = 10_000;
        let pages = vec![
            (1, "A".to_string()),
            (2, "B".to_string()),
            (3, "C".to_string()),
        ];
        let meta = full_meta();
        db.save_metadata(1, &meta, now).unwrap();
        db.save_metadata(2, &meta, now).unwrap();
        // Page 3 was deleted before it ever got metadata.
        db.mark_missing(&[2, 3], now).unwrap();

        let missing_at: Option<i64> = db
            .conn()
            .query_row(
                "SELECT missing_at FROM article_refs WHERE page_id = 2",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(missing_at, Some(now));
        // Tombstones hide cached metadata and are never refetched, not even
        // after the six-hour TTL; the live page still is.
        assert!(!db.metadata_map().unwrap().contains_key(&2));
        assert!(!db.metadata_map().unwrap().contains_key(&3));
        assert_eq!(needed_ids(&db, &pages, now + REFS_MAX_AGE_S + 1), [1]);

        // A page that reappears is saved again and its tombstone is cleared.
        db.save_metadata(2, &meta, now).unwrap();
        assert_eq!(needed_ids(&db, &pages, now + REFS_MAX_AGE_S + 1), [1, 2]);
        assert_eq!(db.metadata_map().unwrap().get(&2), Some(&meta));
    }

    #[test]
    fn tombstones_retry_after_the_window() {
        let db = Db::in_memory().unwrap();
        let now = 10_000;
        let pages = vec![(7, "Gone".to_string())];
        db.mark_missing(&[7], now).unwrap();

        // Fresh tombstones are not refetched, so the five-minute refresh is quiet.
        assert_eq!(needed_ids(&db, &pages, now + 3_600), Vec::<i64>::new());
        assert_eq!(
            needed_ids(&db, &pages, now + MISSING_RETRY_S - 1),
            Vec::<i64>::new()
        );
        // Eight days later the page is retried once.
        let retry_at = now + 8 * 86_400;
        assert_eq!(needed_ids(&db, &pages, retry_at), [7]);

        // A page that came back is saved and stops being needed.
        db.save_metadata(7, &full_meta(), retry_at).unwrap();
        assert_eq!(needed_ids(&db, &pages, retry_at), Vec::<i64>::new());
        assert_eq!(db.metadata_map().unwrap().get(&7), Some(&full_meta()));
    }

    #[test]
    fn stale_orphan_rows_are_retried_and_live_pages_never_tombstoned() {
        let db = Db::in_memory().unwrap();
        let now = 100 * 86_400;
        let stale = now - ORPHAN_RETRY_S - 3_600;
        let revision = |rev_id: i64, page_id: i64, title: &str, ts: i64| {
            db.upsert_events(&[Event {
                rev_id,
                page_id,
                title: title.into(),
                ts,
                ..event(rev_id, "Alpha", ts)
            }])
            .unwrap();
        };
        db.save_metadata(1, &full_meta(), now).unwrap();
        for (page_id, updated_at) in [(2, stale), (3, now - 3_600), (4, stale), (5, stale)] {
            db.conn()
                .execute(
                    "INSERT INTO article_refs(page_id, updated_at) VALUES(?1, ?2)",
                    params![page_id, updated_at],
                )
                .unwrap();
        }
        db.mark_missing(&[5], stale).unwrap();
        revision(200, 2, "ب-قديم", stale - 3_600);
        revision(201, 2, "ب-محدث", stale - 1_800);
        revision(202, 3, "ج", stale);
        revision(203, 4, "د", stale);

        // 2 is absent and stale; 3 is fresh; 4 is a current article; 5 is
        // tombstoned already.
        let current: HashSet<i64> = [1, 4].into_iter().collect();
        assert_eq!(
            db.stale_orphan_refs(&current, now).unwrap(),
            [(2, "ب-محدث".to_string())]
        );
        // The current but still incomplete row stays with metadata_needed.
        assert_eq!(needed_ids(&db, &[(4, "د".to_string())], now), [4]);
        // Sweeping only queues the row: it is never tombstoned without the API.
        let missing_at: Option<i64> = db
            .conn()
            .query_row(
                "SELECT missing_at FROM article_refs WHERE page_id = 2",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(missing_at, None);

        // A live page confirmed by the API is saved and leaves the sweep.
        db.save_metadata(2, &full_meta(), now).unwrap();
        assert!(db.stale_orphan_refs(&current, now).unwrap().is_empty());
        // A row with no stored title cannot be looked up: skipped, not killed.
        db.conn()
            .execute(
                "INSERT INTO article_refs(page_id, updated_at) VALUES(6, ?1)",
                params![stale],
            )
            .unwrap();
        assert!(db.stale_orphan_refs(&current, now).unwrap().is_empty());
    }

    #[test]
    fn range_activity_uses_inclusive_bounds_and_sums_rows() {
        let db = Db::in_memory().unwrap();
        let since = 1_000_000;
        let until = since + 100;
        let at = |rev_id: i64, user: &str, ts: i64, creation: bool, delta: i64| Event {
            rev_id,
            user: user.into(),
            ts,
            page_id: 10,
            title: "ع".into(),
            parent_id: 0,
            size: 0,
            prev_size: 0,
            delta,
            creation,
            minor: false,
        };
        db.upsert_events(&[
            at(1, "Alpha", since - 1, true, 900),
            at(2, "Alpha", since, true, 400),
            at(3, "Alpha", until, false, -100),
            at(4, "Beta", since + 50, false, 250),
            at(5, "Beta", until + 1, true, 700),
        ])
        .unwrap();

        // Both ends are included: `since` and `until` count, their neighbours
        // do not. Creations are a subset of edits, bytes only grow, net signs.
        let activity = db.range_activity(since, until).unwrap();
        assert_eq!(activity.users.len(), 2);
        let alpha = &activity.users[0];
        assert_eq!(alpha.name, "Alpha");
        assert_eq!(
            (alpha.edits, alpha.articles, alpha.bytes, alpha.net),
            (2, 1, 400, 300)
        );
        let beta = &activity.users[1];
        assert_eq!(
            (beta.edits, beta.articles, beta.bytes, beta.net),
            (1, 0, 250, 250)
        );
        assert_eq!(activity.totals.edits, 3);
        assert_eq!(activity.totals.articles, 1);
        assert_eq!(activity.totals.bytes, 650);
        assert_eq!(activity.totals.net, 550);
        assert_eq!(
            activity.totals.edits,
            activity.users.iter().map(|user| user.edits).sum::<i64>()
        );

        assert_eq!(db.first_event_ts().unwrap(), Some(since - 1));
        let counts = db.edits_by_user(since, until).unwrap();
        assert_eq!(counts.get("Alpha"), Some(&2));
        assert_eq!(counts.get("Beta"), Some(&1));
        assert!(db
            .range_activity(until + 2, until + 3)
            .unwrap()
            .users
            .is_empty());
        assert_eq!(Db::in_memory().unwrap().first_event_ts().unwrap(), None);
    }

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
        };
        db.save_metadata(8, &rich, 1_000).unwrap();
        drop(db);

        // Reopening runs the migration again; it must be a no-op and keep rows.
        let db = Db::open(&path).unwrap();
        let map = db.metadata_map().unwrap();
        assert_eq!(map.get(&7).unwrap().refs, Some(12));
        assert_eq!(map.get(&8), Some(&rich));
    }

    #[test]
    fn metadata_needed_backfills_null_columns_after_v3() {
        let db = Db::in_memory().unwrap();
        let now = 10_000;
        let full = ArticleMeta {
            refs: Some(2),
            langlinks: Some(1),
            images: Some(0),
            categories: Some(3),
            infobox: Some(false),
        };
        db.save_metadata(1, &full, now).unwrap();
        // A v2 row: fresh updated_at, metadata columns NULL.
        db.conn()
            .execute(
                "INSERT INTO article_refs(page_id, refs, updated_at) VALUES(2, 5, ?1)",
                params![now],
            )
            .unwrap();

        let pages = vec![
            (1, "Full".to_string()),
            (2, "Legacy".to_string()),
            (3, "Missing".to_string()),
        ];
        let needed: Vec<i64> = db
            .metadata_needed(&pages, now)
            .unwrap()
            .into_iter()
            .map(|(page_id, _)| page_id)
            .collect();
        assert_eq!(needed, [2, 3]);

        // Populated rows still refresh once the TTL expires.
        let all: Vec<i64> = db
            .metadata_needed(&pages, now + REFS_MAX_AGE_S + 1)
            .unwrap()
            .into_iter()
            .map(|(page_id, _)| page_id)
            .collect();
        assert_eq!(all, [1, 2, 3]);
    }

    #[test]
    fn events_round_trip_and_replace() {
        let db = Db::in_memory().unwrap();
        db.upsert_events(&[event(1, "Alpha", 100), event(2, "Beta", 200)])
            .unwrap();
        assert_eq!(db.events_window(0, 1_000, None).unwrap().len(), 2);
        assert_eq!(db.events_window(0, 1_000, Some("Alpha")).unwrap().len(), 1);
        db.upsert_events(&[event(1, "Alpha", 300)]).unwrap();
        let events = db.events_window(0, 1_000, Some("Alpha")).unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].ts, 300);
    }

    #[test]
    fn hourly_activity_fills_every_bucket_in_the_window() {
        let db = Db::in_memory().unwrap();
        let now = 1_800_000_100; // 100 s into a UTC hour
        let current = now / 3_600 * 3_600;
        db.upsert_events(&[
            plain_event(1, "Alpha", current + 10),
            event(2, "Beta", current + 20), // creation
            plain_event(3, "Alpha", current - 3_600 + 5),
            event(4, "Alpha", current - 3_600 + 6), // creation, same hour and user
            plain_event(5, "Beta", current - 3 * 3_600),
            plain_event(6, "Gamma", current - 50 * 3_600), // outside the 48 h window
        ])
        .unwrap();

        let hours = db.hourly_activity(now, 48).unwrap();
        assert_eq!(hours.len(), 48);
        assert_eq!(hours[0].t, current - 47 * 3_600);
        assert_eq!(hours[47].t, current);
        assert!(hours.windows(2).all(|pair| pair[1].t - pair[0].t == 3_600));

        let bucket = |t: i64| hours.iter().find(|row| row.t == t).unwrap();
        assert_eq!(
            bucket(current),
            &HourRow {
                t: current,
                edits: 2,
                articles: 1,
                editors: 2,
            }
        );
        assert_eq!(
            bucket(current - 3_600),
            &HourRow {
                t: current - 3_600,
                edits: 2,
                articles: 1,
                editors: 1,
            }
        );
        assert_eq!(bucket(current - 3 * 3_600).edits, 1);
        assert_eq!(bucket(current - 3 * 3_600).articles, 0);
        assert_eq!(bucket(current - 47 * 3_600).edits, 0);

        let total: i64 = hours.iter().map(|row| row.edits).sum();
        assert_eq!(total, 5); // the 50-hour-old row is excluded
        assert_eq!(hours.iter().map(|row| row.articles).sum::<i64>(), 2);

        // The window length is capped so one request cannot ask for a year.
        assert_eq!(db.hourly_activity(now, 100_000).unwrap().len(), 168);
    }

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
