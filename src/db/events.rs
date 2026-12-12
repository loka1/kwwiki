//! Revision rows: upserts, window scans, hourly buckets, refresh-run log.

use rusqlite::params;
use std::collections::BTreeMap;

use crate::model::{Event, HourRow};

use super::{Db, DbResult};

impl Db {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::test_support::{event, plain_event};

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
}
