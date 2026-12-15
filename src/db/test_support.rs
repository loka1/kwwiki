//! Shared fixtures for the `db` unit tests.

use crate::model::{ArticleMeta, Event};

use super::Db;

pub(super) fn event(rev_id: i64, user: &str, ts: i64) -> Event {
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

pub(super) fn plain_event(rev_id: i64, user: &str, ts: i64) -> Event {
    Event {
        creation: false,
        ..event(rev_id, user, ts)
    }
}

pub(super) fn needed_ids(db: &Db, pages: &[(i64, String)], now: i64) -> Vec<i64> {
    db.metadata_needed(pages, now)
        .unwrap()
        .into_iter()
        .map(|(page_id, _)| page_id)
        .collect()
}

pub(super) fn full_meta() -> ArticleMeta {
    ArticleMeta {
        refs: Some(3),
        langlinks: Some(0),
        images: Some(1),
        categories: Some(2),
        infobox: Some(false),
        ..Default::default()
    }
}
