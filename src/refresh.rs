//! The five-minute refresh job.
//!
//! Flow: Action API (participants + account metadata + article metadata) and
//! the Wiki Replica (revision rows) -> SQLite -> one immutable snapshot. Web
//! requests only read SQLite.

use std::collections::{HashMap, HashSet};

use crate::arwiki::ArwikiClient;
use crate::db::Db;
use crate::model::{build_snapshot, ArticleMeta, Snapshot, COMPETITION_END, COMPETITION_START};
use crate::replica::Replica;
use crate::time;

pub type RefreshResult<T> = Result<T, Box<dyn std::error::Error + Send + Sync>>;

#[derive(Debug)]
pub struct RefreshReport {
    pub participants: usize,
    pub events: usize,
    pub articles: usize,
    pub refs: usize,
    pub source: String,
}

pub async fn run(db: &Db) -> RefreshResult<RefreshReport> {
    let started = time::now();
    let start = COMPETITION_START;
    let end = started.min(COMPETITION_END);

    let api = ArwikiClient::new()?;
    let participants = api.participants().await?;
    if participants.is_empty() {
        return Err("participant list came back empty".into());
    }
    let names: Vec<String> = participants.iter().map(|p| p.name.clone()).collect();
    let meta = match api.users_info(&names).await {
        Ok(meta) => meta,
        Err(error) => {
            tracing::warn!(%error, "account metadata failed; continuing without groups");
            HashMap::new()
        }
    };

    let replica_names = names.clone();
    let (mw_start, mw_end) = replica_window(start, end);
    let events = tokio::task::spawn_blocking(move || {
        let replica = Replica::connect()?;
        replica.events(&replica_names, &mw_start, &mw_end)
    })
    .await??;
    let event_count = db.upsert_events(&events)?;

    let stored = db.events_window(start, end, None)?;
    let creations: Vec<(i64, String)> = stored
        .iter()
        .filter(|event| event.creation)
        .map(|event| (event.page_id, event.title.clone()))
        .collect::<HashMap<_, _>>()
        .into_iter()
        .collect();

    if !creations.is_empty() {
        match api.article_statuses(&creations).await {
            Ok(statuses) => db.save_article_statuses(&statuses, started)?,
            Err(error) => {
                tracing::warn!(%error, "article status fetch failed; keeping cached statuses");
            }
        }
    }
    let mut articles_meta = db.metadata_map()?;
    let mut needed = db.metadata_needed(&creations, started)?;
    // Rows that were never filled and dropped out of the article list would
    // otherwise never be retried; the API decides whether they still exist.
    let current: HashSet<i64> = creations.iter().map(|(page_id, _)| *page_id).collect();
    needed.extend(db.stale_orphan_refs(&current, started)?);
    let mut refs_count = 0;
    if !needed.is_empty() {
        match api.article_metadata(&needed).await {
            Ok(batch) => {
                for (page_id, meta) in batch.pages {
                    if meta.refs.is_some() {
                        refs_count += 1;
                    }
                    db.save_metadata(page_id, &meta, started)?;
                    articles_meta.insert(page_id, meta);
                }
                db.mark_missing(&batch.missing, started)?;
                prune_missing(&mut articles_meta, &batch.missing);
            }
            Err(error) => {
                tracing::warn!(%error, "article metadata fetch failed; keeping cached values");
            }
        }
    }

    let snapshot = finish_snapshot(
        build_snapshot(end, &participants, &meta, &stored, &articles_meta),
        started,
        "replica+api",
    );
    db.save_snapshot(&snapshot)?;
    db.record_refresh_run(
        started,
        "ok",
        &snapshot.source,
        &format!(
            "participants={} events={} stored={} articles={} refs={}",
            participants.len(),
            event_count,
            stored.len(),
            snapshot.articles.len(),
            refs_count
        ),
    )?;

    Ok(RefreshReport {
        participants: participants.len(),
        events: event_count,
        articles: snapshot.articles.len(),
        refs: refs_count,
        source: snapshot.source,
    })
}

/// Separate window math from freshness: the snapshot's window ends at the
/// competition-clamped `end` (built by `build_snapshot`), while `generated_at`
/// is the run start so the dashboard does not freeze as stale after the deadline.
fn finish_snapshot(mut snapshot: Snapshot, started: i64, source: &str) -> Snapshot {
    snapshot.generated_at = started;
    snapshot.source = source.to_string();
    snapshot
}

/// Replica window for `[start, end]` in the replica's `YYYYMMDDHHMMSS` format.
///
/// The replica query is half-open (`ts >= end` excluded) while the stored
/// window includes both ends, so the exclusive bound is one second past `end`:
/// a revision written at exactly the last second of the competition must still
/// be fetched.
fn replica_window(start: i64, end: i64) -> (String, String) {
    (
        time::format_mw(start),
        time::format_mw(end.saturating_add(1)),
    )
}

/// Mark pages the metadata pass reports as missing in the in-memory map, so a
/// tombstoned page cannot publish stale refs/categories/images and still shows
/// its deleted state in the snapshot.
fn prune_missing(articles_meta: &mut HashMap<i64, ArticleMeta>, missing: &[i64]) {
    for page_id in missing {
        articles_meta.insert(
            *page_id,
            ArticleMeta {
                status: crate::model::ArticleStatus::Deleted,
                ..Default::default()
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Event, Participant};

    fn event(rev_id: i64, user: &str, ts: i64, page_id: i64, creation: bool) -> Event {
        Event {
            rev_id,
            user: user.into(),
            ts,
            page_id,
            title: format!("article-{page_id}"),
            parent_id: if creation { 0 } else { rev_id - 1 },
            size: 5_000,
            prev_size: 0,
            delta: 5_000,
            creation,
            minor: false,
        }
    }

    fn synthetic() -> (Vec<Participant>, Vec<Event>) {
        let participants = vec![Participant {
            name: "Alpha".into(),
            status: "مقبول".into(),
        }];
        let events = vec![event(1, "Alpha", COMPETITION_START + 3_600, 10, true)];
        (participants, events)
    }

    #[test]
    fn replica_window_keeps_the_inclusive_end() {
        // The stored window is inclusive, so a revision at 23:59:59 must be
        // fetched: the replica's exclusive bound is the next second.
        assert_eq!(
            replica_window(COMPETITION_START, COMPETITION_END),
            ("20261210000000".to_string(), "20270131000000".to_string())
        );
        // Any other end is simply the next second too.
        assert_eq!(
            replica_window(COMPETITION_START, COMPETITION_START),
            ("20261210000000".to_string(), "20261210000001".to_string())
        );
    }

    #[test]
    fn pruning_missing_pages_drops_stale_metadata() {
        let mut articles_meta = HashMap::new();
        articles_meta.insert(
            1,
            ArticleMeta {
                refs: Some(26),
                categories: Some(9),
                ..Default::default()
            },
        );
        articles_meta.insert(2, ArticleMeta::default());

        // Unknown ids are ignored; missing pages stay in the map as deleted
        // placeholders, while live pages survive.
        prune_missing(&mut articles_meta, &[1, 3]);
        assert_eq!(
            articles_meta.get(&1).unwrap().status,
            crate::model::ArticleStatus::Deleted
        );
        assert_eq!(articles_meta.get(&1).unwrap().refs, None);
        assert!(articles_meta.contains_key(&2));
        assert_eq!(
            articles_meta.get(&3).unwrap().status,
            crate::model::ArticleStatus::Deleted
        );
        assert_eq!(articles_meta.len(), 3);
    }

    #[test]
    fn finish_snapshot_after_deadline_stamps_run_time_but_clamps_the_window() {
        let started = COMPETITION_END + 86_400;
        let (participants, events) = synthetic();
        let built = build_snapshot(
            COMPETITION_END,
            &participants,
            &HashMap::new(),
            &events,
            &HashMap::new(),
        );
        // Sanity: the window math already ends at the competition boundary.
        assert_eq!(built.window_start, COMPETITION_START);
        assert_eq!(built.window_end, COMPETITION_END);

        let snapshot = finish_snapshot(built, started, "replica+api");

        assert_eq!(snapshot.generated_at, started);
        assert_eq!(snapshot.window_start, COMPETITION_START);
        assert_eq!(snapshot.window_end, COMPETITION_END);
        assert_eq!(snapshot.source, "replica+api");
    }

    #[test]
    fn finish_snapshot_during_competition_keeps_window_at_run_time() {
        let started = COMPETITION_START + 5 * 86_400;
        let (participants, events) = synthetic();
        let snapshot = finish_snapshot(
            build_snapshot(
                started,
                &participants,
                &HashMap::new(),
                &events,
                &HashMap::new(),
            ),
            started,
            "replica+api",
        );

        assert_eq!(snapshot.generated_at, started);
        assert_eq!(snapshot.window_start, COMPETITION_START);
        assert_eq!(snapshot.window_end, started);
        assert_eq!(snapshot.source, "replica+api");
    }
}
