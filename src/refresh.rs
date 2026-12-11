//! The five-minute refresh job.
//!
//! Flow: Action API (participants + account metadata + article metadata) and
//! the Wiki Replica (revision rows) -> SQLite -> one immutable snapshot. Web
//! requests only read SQLite.

use std::collections::HashMap;

use crate::arwiki::ArwikiClient;
use crate::db::Db;
use crate::model::{build_snapshot, COMPETITION_END, COMPETITION_START};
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
    let (mw_start, mw_end) = (time::format_mw(start), time::format_mw(end));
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

    let mut articles_meta = db.metadata_map()?;
    let needed = db.metadata_needed(&creations, started)?;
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
            }
            Err(error) => {
                tracing::warn!(%error, "article metadata fetch failed; keeping cached values");
            }
        }
    }

    let mut snapshot = build_snapshot(end, &participants, &meta, &stored, &articles_meta);
    snapshot.source = "replica+api".into();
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
