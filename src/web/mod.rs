//! The web surface: Arabic overview, monitoring table, article list, CSV
//! export of that list, lazy JSON endpoints, the stock-style chart pages and
//! the crawl surface (`/robots.txt`, `/sitemap.xml`).
//!
//! Handlers live in [`pages`], [`api`] and [`meta`]; formatting helpers live in
//! [`format`]. Everything a sibling module or the tests need is re-exported
//! here, so `kwwiki::web::…` paths stay stable.

use axum::routing::get;
use axum::Router;
use serde::Deserialize;
use std::sync::{Arc, Mutex};

use crate::db::Db;
use crate::model::Snapshot;
use crate::time;

mod api;
mod format;
mod meta;
mod pages;

#[cfg(test)]
mod tests;

pub use meta::{NotFoundTemplate, RefreshRunView, StatusData, StatusTemplate, StatusView};
pub use pages::{
    ArticlesSummary, ArticlesTemplate, CompareItem, CompareRow, CompareTemplate, HomeTemplate,
    MonitorTemplate, PageLink, RowView, StockItem, StockMetric, StockTemplate,
};

/// Largest CSV export. A filter that matches more rows than this is served
/// truncated and says so through `X-Truncated: 1`.
pub const CSV_MAX_ROWS: usize = 10_000;

#[derive(Deserialize)]
pub struct PageQuery {
    page: Option<String>,
    q: Option<String>,
    creator: Option<String>,
    range: Option<String>,
    min_bytes: Option<String>,
    min_refs: Option<String>,
    has_langlinks: Option<String>,
    has_infobox: Option<String>,
    has_refs: Option<String>,
    min_images: Option<String>,
    min_categories: Option<String>,
    sort: Option<String>,
    dir: Option<String>,
    per_page: Option<String>,
}

#[derive(Deserialize)]
pub struct RangeQuery {
    range: Option<String>,
}

#[derive(Deserialize)]
pub struct SymbolQuery {
    u: Option<String>,
}

#[derive(Deserialize)]
pub struct CompareQuery {
    mode: Option<String>,
    a: Option<String>,
    b: Option<String>,
    i: Option<String>,
    m: Option<String>,
}

#[derive(Deserialize)]
pub struct SeriesQuery {
    mode: Option<String>,
    symbol: Option<String>,
    interval: Option<String>,
    metric: Option<String>,
}

/// Shared process state. Pages and lazy endpoints read the immutable snapshot;
/// only the refresh job writes it.
#[derive(Clone)]
pub struct AppState {
    pub db: Db,
    pub arwiki: crate::arwiki::ArwikiClient,
    pub cache: SnapshotCache,
}

#[derive(Clone)]
pub struct SnapshotCache {
    db: Db,
    inner: Arc<Mutex<(i64, Arc<Snapshot>)>>,
}

impl SnapshotCache {
    pub fn new(db: &Db) -> Self {
        let version = match db.try_snapshot_version() {
            Ok(Some(version)) => version,
            Ok(None) => 0,
            Err(error) => {
                tracing::warn!(%error, "snapshot version read failed; starting empty");
                0
            }
        };
        let snapshot = match db.load_snapshot() {
            Ok(Some((_, snapshot))) => Arc::new(snapshot),
            Ok(None) => Arc::default(),
            Err(error) => {
                tracing::warn!(%error, "snapshot load failed; starting empty");
                Arc::default()
            }
        };
        Self {
            db: db.clone(),
            inner: Arc::new(Mutex::new((version, snapshot))),
        }
    }

    /// Read the snapshot for one request. One integer read normally; the JSON
    /// is deserialized only when the refresh job has written a new version.
    /// A failed read keeps the last good snapshot: a transient database error
    /// must not blank the site until the next refresh.
    pub fn get(&self) -> Arc<Snapshot> {
        let version = match self.db.try_snapshot_version() {
            Ok(Some(version)) => version,
            Ok(None) => 0,
            Err(error) => {
                tracing::warn!(%error, "snapshot version read failed; serving cached snapshot");
                return self
                    .inner
                    .lock()
                    .expect("snapshot mutex poisoned")
                    .1
                    .clone();
            }
        };
        let mut guard = self.inner.lock().expect("snapshot mutex poisoned");
        if guard.0 != version {
            match self.db.load_snapshot() {
                Ok(Some((new_version, snapshot))) => *guard = (new_version, Arc::new(snapshot)),
                // The row is gone: there is no snapshot to serve.
                Ok(None) => *guard = (version, Arc::default()),
                Err(error) => {
                    tracing::warn!(%error, version, "snapshot reload failed; keeping last good snapshot");
                }
            }
        }
        guard.1.clone()
    }
}

/// The refresh job runs every five minutes; three missed runs mean the numbers
/// may no longer describe the wiki, not just that a browser is behind.
const STALE_AFTER_S: i64 = 15 * 60;

/// Cadence of the refresh job, used for the countdown in the header.
const REFRESH_INTERVAL_S: i64 = 5 * 60;

/// Snapshot description rendered in the shell and served by `/api/meta`.
#[derive(Clone, Default)]
pub struct MetaStatus {
    /// True when a real snapshot (not the empty placeholder) is loaded.
    pub has_snapshot: bool,
    /// Timestamp the countdown is anchored to.
    pub generated_at: i64,
    /// ISO timestamp of the snapshot; empty without one.
    pub updated_at: String,
    pub source: String,
    pub stale: bool,
    /// Initial countdown text, ticked client-side.
    pub countdown: String,
}

/// A snapshot is stale when it is absent or older than the freshness window.
fn snapshot_stale(snapshot: &Snapshot) -> bool {
    !snapshot.is_live() || time::now().saturating_sub(snapshot.generated_at) > STALE_AFTER_S
}

fn meta_status(snapshot: &Snapshot) -> MetaStatus {
    let live = snapshot.is_live();
    let remaining = (snapshot.generated_at + REFRESH_INTERVAL_S - time::now()).max(0);
    MetaStatus {
        has_snapshot: live,
        generated_at: snapshot.generated_at,
        updated_at: if live {
            time::format_iso(snapshot.generated_at)
        } else {
            String::new()
        },
        source: if live {
            snapshot.source.clone()
        } else {
            String::new()
        },
        stale: snapshot_stale(snapshot),
        countdown: if !live {
            "بانتظار أول تحديث".into()
        } else if remaining > 0 {
            format!(
                "التحديث القادم بعد {:02}:{:02}",
                remaining / 60,
                remaining % 60
            )
        } else {
            "جارٍ التحديث…".into()
        },
    }
}

pub fn router(state: AppState) -> Router {
    let router = Router::new()
        .route("/", get(pages::home))
        .route("/monitor", get(pages::monitor))
        .route("/articles", get(pages::article_list))
        .route("/articles.csv", get(pages::articles_csv))
        .route("/users", get(pages::users_page))
        .route("/indices", get(pages::indices_page))
        .route("/compare", get(pages::compare_page))
        .route("/status", get(meta::status_page))
        .route("/api/home", get(api::api_home))
        .route("/api/monitor", get(api::api_monitor))
        .route("/api/series", get(api::api_series))
        .route("/api/user", get(api::api_user))
        .route("/api/meta", get(api::api_meta))
        .route("/api/status", get(api::api_status))
        .route("/robots.txt", get(meta::robots_txt))
        .route("/sitemap.xml", get(meta::sitemap_xml))
        .route("/healthz", get(meta::healthz))
        .fallback(meta::not_found)
        .method_not_allowed_fallback(meta::not_found);
    #[cfg(debug_assertions)]
    let router = router.route("/__dev/version", get(meta::dev_version));
    router.with_state(state)
}

#[cfg(test)]
mod cache_tests {
    use super::*;

    fn snapshot(total: usize) -> Snapshot {
        Snapshot {
            generated_at: time::now(),
            source: "test".into(),
            participants_total: total,
            ..Snapshot::default()
        }
    }

    #[test]
    fn failed_reload_keeps_the_last_good_snapshot() {
        let db = Db::in_memory().unwrap();
        db.save_snapshot(&snapshot(7)).unwrap();
        let cache = SnapshotCache::new(&db);
        assert_eq!(cache.get().participants_total, 7);

        // A newer version whose payload cannot be deserialized must not
        // replace the good copy.
        db.conn()
            .execute(
                "UPDATE snapshot SET version = version + 1, payload = 'not json' WHERE id = 1",
                [],
            )
            .unwrap();
        assert_eq!(cache.get().participants_total, 7);

        // The next readable version is picked up normally.
        db.save_snapshot(&snapshot(9)).unwrap();
        assert_eq!(cache.get().participants_total, 9);
    }

    #[test]
    fn deleted_snapshot_row_serves_an_empty_snapshot() {
        let db = Db::in_memory().unwrap();
        db.save_snapshot(&snapshot(4)).unwrap();
        let cache = SnapshotCache::new(&db);
        assert_eq!(cache.get().participants_total, 4);

        db.conn().execute("DELETE FROM snapshot", []).unwrap();
        assert_eq!(cache.get().participants_total, 0);
    }
}
