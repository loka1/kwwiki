//! `article_refs`: cached per-page metadata with TTL and tombstones.

use rusqlite::params;
use std::collections::{HashMap, HashSet};

use crate::model::{ArticleMeta, ArticleStatus};

use super::{Db, DbResult};

pub const REFS_MAX_AGE_S: i64 = 6 * 3_600;
/// A tombstone older than this is retried once: the page may have been
/// restored, or the API may have reported it missing transiently.
pub const MISSING_RETRY_S: i64 = 7 * 24 * 3_600;
/// A never-filled `article_refs` row that dropped out of the snapshot's
/// article set is retried after this long; the API then decides whether the
/// page still exists.
pub const ORPHAN_RETRY_S: i64 = 24 * 3_600;

impl Db {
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

    /// Save the status pass for pages created during the competition. Live
    /// and redirected rows keep their metadata freshness; a new row waits for
    /// the next metadata fill. Deleted pages become tombstones without
    /// refreshing an existing tombstone's retry timestamp.
    pub fn save_article_statuses(
        &self,
        statuses: &HashMap<i64, ArticleStatus>,
        now: i64,
    ) -> DbResult<()> {
        if statuses.is_empty() {
            return Ok(());
        }
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        {
            let mut deleted = tx.prepare(
                "INSERT INTO article_refs(page_id, missing_at, updated_at)
                 VALUES(?1, ?2, ?2)
                 ON CONFLICT(page_id) DO UPDATE SET
                   missing_at=excluded.missing_at,
                   updated_at=excluded.updated_at,
                   redirected=NULL,
                   refs=NULL, langlinks=NULL, images=NULL, categories=NULL, infobox=NULL
                 WHERE article_refs.missing_at IS NULL",
            )?;
            let mut present = tx.prepare(
                "INSERT INTO article_refs(page_id, redirected, updated_at)
                 VALUES(?1, ?2, 0)
                 ON CONFLICT(page_id) DO UPDATE SET
                   redirected=excluded.redirected,
                   missing_at=NULL
                 WHERE article_refs.missing_at IS NOT NULL
                    OR COALESCE(article_refs.redirected, 0) != excluded.redirected",
            )?;
            for (page_id, status) in statuses {
                match status {
                    ArticleStatus::Deleted => {
                        deleted.execute(params![page_id, now])?;
                    }
                    ArticleStatus::Live | ArticleStatus::Redirected => {
                        let redirected = i64::from(*status == ArticleStatus::Redirected);
                        present.execute(params![page_id, redirected])?;
                    }
                }
            }
        }
        tx.commit()?;
        Ok(())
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
                   redirected=NULL,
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
        let redirected = i64::from(meta.status == ArticleStatus::Redirected);
        self.conn().execute(
            "INSERT INTO article_refs
             (page_id, refs, langlinks, images, categories, infobox, redirected, updated_at)
             VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT(page_id) DO UPDATE SET
                missing_at=NULL,
                refs=excluded.refs, langlinks=excluded.langlinks, images=excluded.images,
                categories=excluded.categories, infobox=excluded.infobox,
                redirected=excluded.redirected,
                updated_at=excluded.updated_at",
            params![
                page_id,
                meta.refs,
                meta.langlinks,
                meta.images,
                meta.categories,
                meta.infobox,
                redirected,
                now
            ],
        )?;
        Ok(())
    }

    pub fn metadata_map(&self) -> DbResult<HashMap<i64, ArticleMeta>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT page_id, refs, langlinks, images, categories, infobox,
                    missing_at, redirected
             FROM article_refs",
        )?;
        let rows = stmt.query_map([], |row| {
            let missing_at: Option<i64> = row.get(6)?;
            let redirected: Option<i64> = row.get(7)?;
            let deleted = missing_at.is_some();
            let status = if deleted {
                ArticleStatus::Deleted
            } else if redirected.unwrap_or(0) != 0 {
                ArticleStatus::Redirected
            } else {
                ArticleStatus::Live
            };
            let count = |index: usize| -> rusqlite::Result<Option<i64>> {
                if deleted {
                    Ok(None)
                } else {
                    row.get(index)
                }
            };
            Ok((
                row.get::<_, i64>(0)?,
                ArticleMeta {
                    refs: count(1)?,
                    langlinks: count(2)?,
                    images: count(3)?,
                    categories: count(4)?,
                    infobox: if deleted {
                        None
                    } else {
                        row.get::<_, Option<i64>>(5)?.map(|value| value != 0)
                    },
                    status,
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

    /// Current status for every row, used by chart and range queries that
    /// filter revisions by the page's current wiki state.
    pub fn article_status_map(&self) -> DbResult<HashMap<i64, ArticleStatus>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT page_id,
                    CASE
                      WHEN missing_at IS NOT NULL THEN 'deleted'
                      WHEN COALESCE(redirected, 0) != 0 THEN 'redirected'
                      ELSE 'live'
                    END
             FROM article_refs",
        )?;
        let rows = stmt.query_map([], |row| {
            let key: String = row.get(1)?;
            let status = match key.as_str() {
                "deleted" => ArticleStatus::Deleted,
                "redirected" => ArticleStatus::Redirected,
                _ => ArticleStatus::Live,
            };
            Ok((row.get::<_, i64>(0)?, status))
        })?;
        let mut map = HashMap::new();
        for row in rows {
            let (page_id, status) = row?;
            map.insert(page_id, status);
        }
        Ok(map)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::test_support::{event, full_meta, needed_ids};
    use crate::model::Event;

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
        // after the six-hour TTL; the live page still is. The map still
        // records the deleted status so snapshot pages can be filtered.
        let tombstoned = db.metadata_map().unwrap();
        assert_eq!(
            tombstoned.get(&2).unwrap().status,
            crate::model::ArticleStatus::Deleted
        );
        assert_eq!(tombstoned.get(&2).unwrap().refs, None);
        assert_eq!(
            tombstoned.get(&3).unwrap().status,
            crate::model::ArticleStatus::Deleted
        );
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
    fn status_pass_tracks_redirects_deleted_pages_and_metadata() {
        let db = Db::in_memory().unwrap();
        let now = 10_000;
        db.save_metadata(1, &full_meta(), now).unwrap();
        db.save_metadata(2, &full_meta(), now).unwrap();

        let statuses = HashMap::from([
            (1, ArticleStatus::Live),
            (2, ArticleStatus::Redirected),
            (3, ArticleStatus::Deleted),
        ]);
        db.save_article_statuses(&statuses, now + 1).unwrap();

        let map = db.metadata_map().unwrap();
        assert_eq!(map.get(&1).unwrap().status, ArticleStatus::Live);
        assert_eq!(map.get(&2).unwrap().status, ArticleStatus::Redirected);
        // Redirecting keeps the collected metadata available.
        assert_eq!(map.get(&2).unwrap().refs, Some(3));
        assert_eq!(map.get(&3).unwrap().status, ArticleStatus::Deleted);
        assert_eq!(map.get(&3).unwrap().refs, None);
        assert_eq!(
            db.article_status_map().unwrap().get(&2),
            Some(&ArticleStatus::Redirected)
        );
        assert_eq!(
            db.article_status_map().unwrap().get(&3),
            Some(&ArticleStatus::Deleted)
        );

        // A page that comes back is live again and needs its metadata filled.
        let restored = HashMap::from([(3, ArticleStatus::Live)]);
        db.save_article_statuses(&restored, now + 2).unwrap();
        let map = db.metadata_map().unwrap();
        assert_eq!(map.get(&3).unwrap().status, ArticleStatus::Live);
        assert_eq!(needed_ids(&db, &[(3, "C".to_string())], now + 2), [3]);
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
            ..Default::default()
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
}
