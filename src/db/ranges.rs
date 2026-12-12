//! Range aggregates over stored revisions.

use rusqlite::params;
use std::collections::HashMap;

use crate::model::{RangeActivity, RangeUser};

use super::{Db, DbResult};

impl Db {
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
}
