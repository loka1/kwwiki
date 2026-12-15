//! Range aggregates over stored revisions.

use rusqlite::params;

use crate::model::{ArticleStatus, RangeActivity, RangeUser};

use super::{Db, DbResult};

impl Db {
    /// Per-user activity inside an inclusive UTC window: one indexed scan on
    /// `revisions_ts` and a GROUP BY over it. Totals are the sums of the
    /// returned rows, so a range header and its table can never disagree.
    pub fn range_activity(&self, since: i64, until: i64) -> DbResult<RangeActivity> {
        self.range_activity_filtered(since, until, None)
    }

    /// Same aggregate restricted to revisions whose page currently has the
    /// requested article status. Pages without a cached metadata row count as
    /// live, matching the snapshot's default.
    pub fn range_activity_filtered(
        &self,
        since: i64,
        until: i64,
        status: Option<ArticleStatus>,
    ) -> DbResult<RangeActivity> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT r.user,
                    COUNT(*),
                    COALESCE(SUM(CASE WHEN r.creation = 1 THEN 1 ELSE 0 END), 0),
                    COALESCE(SUM(CASE WHEN r.delta > 0 THEN r.delta ELSE 0 END), 0),
                    COALESCE(SUM(r.delta), 0)
             FROM revisions r
             LEFT JOIN article_refs a ON a.page_id = r.page_id
             WHERE r.ts >= ?1 AND r.ts <= ?2
               AND (?3 IS NULL OR
                    CASE
                      WHEN a.missing_at IS NOT NULL THEN 'deleted'
                      WHEN COALESCE(a.redirected, 0) != 0 THEN 'redirected'
                      ELSE 'live'
                    END = ?3)
             GROUP BY r.user
             ORDER BY COUNT(*) DESC, r.user",
        )?;
        let status_key = status.map(ArticleStatus::key);
        let rows = stmt.query_map(params![since, until, status_key], |row| {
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

    /// First stored event, the start of the `all` range.
    pub fn first_event_ts(&self) -> DbResult<Option<i64>> {
        Ok(self
            .conn()
            .query_row("SELECT MIN(ts) FROM revisions", [], |row| row.get(0))?)
    }

    /// Newest stored event: the frontier the replica has been ingested up to.
    /// `MAX(ts)` is served by the `revisions_ts` index, so this stays cheap
    /// enough to call on every status read.
    pub fn latest_event_ts(&self) -> DbResult<Option<i64>> {
        Ok(self
            .conn()
            .query_row("SELECT MAX(ts) FROM revisions", [], |row| row.get(0))?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Event;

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
        assert_eq!(db.latest_event_ts().unwrap(), Some(until + 1));
        assert!(db
            .range_activity(until + 2, until + 3)
            .unwrap()
            .users
            .is_empty());
        assert_eq!(Db::in_memory().unwrap().first_event_ts().unwrap(), None);
        assert_eq!(Db::in_memory().unwrap().latest_event_ts().unwrap(), None);
    }

    #[test]
    fn range_activity_filters_by_article_status() {
        let db = Db::in_memory().unwrap();
        let since = 1_000_000;
        let until = since + 100;
        let at = |rev_id: i64, user: &str, page_id: i64, creation: bool| Event {
            rev_id,
            user: user.into(),
            ts: since + rev_id,
            page_id,
            title: format!("ص{page_id}"),
            parent_id: 0,
            size: 0,
            prev_size: 0,
            delta: 100,
            creation,
            minor: false,
        };
        db.upsert_events(&[
            at(1, "Alpha", 10, true),
            at(2, "Alpha", 11, true),
            at(3, "Beta", 12, true),
        ])
        .unwrap();
        db.save_article_statuses(
            &std::collections::HashMap::from([
                (10, ArticleStatus::Live),
                (11, ArticleStatus::Redirected),
                (12, ArticleStatus::Deleted),
            ]),
            until,
        )
        .unwrap();

        let live = db
            .range_activity_filtered(since, until, Some(ArticleStatus::Live))
            .unwrap();
        assert_eq!(live.users.len(), 1);
        assert_eq!(live.users[0].name, "Alpha");
        assert_eq!(live.users[0].articles, 1);
        let redirected = db
            .range_activity_filtered(since, until, Some(ArticleStatus::Redirected))
            .unwrap();
        assert_eq!(redirected.totals.articles, 1);
        assert_eq!(redirected.users[0].name, "Alpha");
        let deleted = db
            .range_activity_filtered(since, until, Some(ArticleStatus::Deleted))
            .unwrap();
        assert_eq!(deleted.users[0].name, "Beta");
        assert_eq!(db.range_activity(since, until).unwrap().totals.edits, 3);
    }
}
