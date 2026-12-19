//! The web surface: Arabic overview, monitoring table, article list, CSV
//! export of that list, lazy JSON endpoints, the stock-style chart pages and
//! the crawl surface (`/robots.txt`, `/sitemap.xml`).
//!
//! Handlers live in [`pages`], [`api`] and [`meta`]; formatting helpers live in
//! [`format`]. Everything a sibling module or the tests need is re-exported
//! here, so `kwwiki::web::…` paths stay stable.

use axum::extract::{Query, Request, State};
use axum::http::{header, HeaderName, HeaderValue, Method, StatusCode, Uri};
use axum::middleware::{self, Next};
use axum::response::IntoResponse;
use axum::response::Response;
use axum::routing::get;
use axum::Router;
use serde::Deserialize;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::db::Db;
use crate::i18n::{self, Locale, Messages};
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
    status: Option<String>,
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
    lang: Option<String>,
}

#[derive(Deserialize)]
pub struct RangeQuery {
    range: Option<String>,
    /// `all` (default), `live`, `redirected` or `deleted`.
    status: Option<String>,
    /// `1`/`true` returns only the requested range statistics (monitor uses it
    /// to fill rolling window counts without re-sending the whole snapshot).
    stats_only: Option<String>,
    /// `users` returns only participant rows; `user-articles` returns one
    /// participant's creations (with `u`). The users/indices page uses both to
    /// avoid downloading the full snapshot and every article row up front.
    view: Option<String>,
    /// Participant name for `view=user-articles`.
    u: Option<String>,
    lang: Option<String>,
}

#[derive(Deserialize)]
pub struct SymbolQuery {
    u: Option<String>,
    status: Option<String>,
    lang: Option<String>,
}

#[derive(Deserialize)]
pub struct CompareQuery {
    mode: Option<String>,
    a: Option<String>,
    b: Option<String>,
    i: Option<String>,
    m: Option<String>,
    status: Option<String>,
    lang: Option<String>,
}

#[derive(Deserialize)]
pub struct SeriesQuery {
    mode: Option<String>,
    symbol: Option<String>,
    interval: Option<String>,
    metric: Option<String>,
    /// `all` (default), `live`, `redirected` or `deleted`.
    status: Option<String>,
    /// Window end in Unix seconds; defaults to now and is clamped to it.
    to: Option<i64>,
    /// Number of buckets, 2–2000; defaults to
    /// [`crate::series::DEFAULT_SERIES_COUNT`].
    count: Option<i64>,
}

/// Shared process state. Pages and lazy endpoints read the immutable snapshot;
/// only the refresh job writes it.
#[derive(Clone)]
pub struct AppState {
    pub db: Db,
    pub cache: SnapshotCache,
}

/// How long a version check is trusted before the next one. Pages may therefore
/// point at a snapshot version up to a second older than the stored row; that
/// costs nothing visible because the data itself is only rewritten every five
/// minutes, while it removes one integer query per request.
const VERSION_REVALIDATE_EVERY: Duration = Duration::from_secs(1);

/// The cached snapshot plus the instant its version was last checked against
/// the database. Kept in one structure so a check and the reload it triggers
/// cannot interleave with another reader.
struct CachedSnapshot {
    version: i64,
    snapshot: Arc<Snapshot>,
    /// `None` means nothing has been verified yet: the next read queries the
    /// stored version instead of trusting the window. Set when the cache is
    /// born without a snapshot, and by tests that need to force a check.
    checked_at: Option<Instant>,
}

#[derive(Clone)]
pub struct SnapshotCache {
    db: Db,
    cached: Arc<Mutex<CachedSnapshot>>,
}

impl SnapshotCache {
    /// Loads the stored snapshot immediately, then starts the revalidation
    /// window; the first request inside that window already has real data.
    ///
    /// If no snapshot exists yet, the window starts expired: there is no
    /// version worth trusting, so the first request checks once and picks up a
    /// snapshot written between boot and first traffic instead of holding the
    /// empty placeholder for a second. The check is stamped like any other, so
    /// this still queries at most once per window.
    pub fn new(db: &Db) -> Self {
        let version = match db.try_snapshot_version() {
            Ok(Some(version)) => version,
            Ok(None) => 0,
            Err(error) => {
                tracing::warn!(%error, "snapshot version read failed; starting empty");
                0
            }
        };
        let (snapshot, checked_at) = match db.load_snapshot() {
            Ok(Some((_, snapshot))) => (Arc::new(snapshot), Some(Instant::now())),
            Ok(None) => (Arc::default(), None),
            Err(error) => {
                tracing::warn!(%error, "snapshot load failed; starting empty");
                (Arc::default(), None)
            }
        };
        Self {
            db: db.clone(),
            cached: Arc::new(Mutex::new(CachedSnapshot {
                version,
                snapshot,
                checked_at,
            })),
        }
    }

    /// Read the snapshot for one request. Within [`VERSION_REVALIDATE_EVERY`]
    /// of the last check this is a pure in-memory read; when the window expires
    /// the version is read once and, if it changed, the JSON is deserialized.
    /// A failed read keeps the last good snapshot: a transient database error
    /// must not blank the site until the next refresh.
    ///
    /// The lock covers at most one indexed integer read per second, plus the
    /// reload (as before) only on an actual version change.
    pub fn get(&self) -> Arc<Snapshot> {
        let mut cached = self.cached.lock().expect("snapshot mutex poisoned");
        if cached
            .checked_at
            .is_some_and(|checked_at| checked_at.elapsed() < VERSION_REVALIDATE_EVERY)
        {
            return cached.snapshot.clone();
        }
        // Stamp the attempt before querying: a database outage must not turn
        // every request into a retry, and the data is unchanged by definition.
        cached.checked_at = Some(Instant::now());
        let version = match self.db.try_snapshot_version() {
            Ok(Some(version)) => version,
            Ok(None) => 0,
            Err(error) => {
                tracing::warn!(%error, "snapshot version read failed; serving cached snapshot");
                return cached.snapshot.clone();
            }
        };
        if cached.version != version {
            match self.db.load_snapshot() {
                Ok(Some((new_version, snapshot))) => {
                    cached.version = new_version;
                    cached.snapshot = Arc::new(snapshot);
                }
                // The row is gone: there is no snapshot to serve.
                Ok(None) => {
                    cached.version = version;
                    cached.snapshot = Arc::default();
                }
                Err(error) => {
                    tracing::warn!(%error, version, "snapshot reload failed; keeping last good snapshot");
                }
            }
        }
        cached.snapshot.clone()
    }
}

#[cfg(test)]
impl SnapshotCache {
    /// Test hook: drop the verified stamp so the next read queries the stored
    /// version, without waiting out [`VERSION_REVALIDATE_EVERY`].
    pub(crate) fn expire_revalidation(&self) {
        self.cached
            .lock()
            .expect("snapshot mutex poisoned")
            .checked_at = None;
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

/// Pages whose HTML is a pure function of the snapshot and the request URI.
/// `/status` is excluded because its refresh-run cards change independently.
const REVALIDATED_PAGES: [&str; 7] = [
    "/",
    "/overview",
    "/monitor",
    "/articles",
    "/users",
    "/indices",
    "/compare",
];

#[derive(serde::Deserialize)]
struct PageRangeQuery {
    range: Option<String>,
}

fn has_rolling_articles_range(uri: &Uri) -> bool {
    let Ok(Query(query)) = Query::<PageRangeQuery>::try_from_uri(uri) else {
        return false;
    };
    query.range.is_some_and(|range| {
        matches!(
            range.as_str(),
            "1h" | "6h" | "12h" | "1d" | "2d" | "3d" | "1w" | "2w" | "1m" | "3m"
        )
    })
}

fn query_lang(uri: &Uri) -> Option<String> {
    let query = uri.query()?;
    for pair in query.split('&') {
        let mut it = pair.splitn(2, '=');
        let key = it.next().unwrap_or("");
        let value = it.next().unwrap_or("");
        if key == "lang" {
            return Some(value.replace('+', " "));
        }
    }
    None
}

pub fn resolve_request_locale(
    query_lang: Option<&str>,
    headers: &axum::http::HeaderMap,
) -> (Locale, bool) {
    let cookie = headers.get(header::COOKIE).and_then(|v| v.to_str().ok());
    let locale = i18n::resolve_locale(query_lang, cookie);
    let set_cookie = query_lang.and_then(Locale::from_code).is_some();
    (locale, set_cookie)
}

pub fn attach_lang_cookie(response: &mut Response, locale: Locale, set_cookie: bool) {
    // Always vary cookie on localized pages so caches don't mix locales.
    if !response.headers().contains_key(header::VARY) {
        response
            .headers_mut()
            .insert(header::VARY, HeaderValue::from_static("cookie"));
    }
    if !set_cookie {
        return;
    }
    let value = format!(
        "lang={}; Path=/; Max-Age=31536000; SameSite=Lax",
        locale.code()
    );
    if let Ok(v) = HeaderValue::from_str(&value) {
        response.headers_mut().insert(header::SET_COOKIE, v);
    }
}

/// Answer `If-None-Match` for snapshot pages before rendering them. The ETag
/// covers the build fingerprint, snapshot generation/staleness, full URI and
/// resolved locale, so query-shaped pages (e.g. `/articles?q=…`) and
/// cookie-selected locales never share a validator.
pub async fn page_etag(State(state): State<AppState>, request: Request, next: Next) -> Response {
    if request.method() != Method::GET && request.method() != Method::HEAD {
        return next.run(request).await;
    }
    let path = request.uri().path();
    if !REVALIDATED_PAGES.contains(&path) {
        return next.run(request).await;
    }
    // `/articles` filters rolling windows against wall-clock time, so its HTML
    // can change without a new snapshot. Leave those requests unvalidated;
    // fixed windows (`yesterday`/`all`) still get an ETag.
    if path == "/articles" && has_rolling_articles_range(request.uri()) {
        return next.run(request).await;
    }
    let snapshot = state.cache.get();
    let cookie = request
        .headers()
        .get(header::COOKIE)
        .and_then(|v| v.to_str().ok());
    let locale = i18n::resolve_locale(query_lang(request.uri()).as_deref(), cookie);
    let mut hasher = DefaultHasher::new();
    env!("KW_BUILD_FINGERPRINT").hash(&mut hasher);
    snapshot.generated_at.hash(&mut hasher);
    snapshot_stale(&snapshot).hash(&mut hasher);
    locale.code().hash(&mut hasher);
    request
        .uri()
        .path_and_query()
        .map(|p| p.as_str())
        .hash(&mut hasher);
    let etag = format!("\"{:016x}\"", hasher.finish());
    if request
        .headers()
        .get(header::IF_NONE_MATCH)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value.split(',').any(|tag| tag.trim() == etag))
    {
        let mut response = (
            StatusCode::NOT_MODIFIED,
            [(header::ETAG, HeaderValue::from_str(&etag).unwrap())],
        )
            .into_response();
        response
            .headers_mut()
            .insert(header::VARY, HeaderValue::from_static("cookie"));
        return response;
    }
    let mut response = next.run(request).await;
    if response.status().is_success() {
        if let Ok(value) = HeaderValue::from_str(&etag) {
            response.headers_mut().insert(header::ETAG, value);
        }
        response
            .headers_mut()
            .insert(header::VARY, HeaderValue::from_static("cookie"));
    }
    response
}

/// A snapshot is stale when it is absent or older than the freshness window.
pub fn snapshot_stale(snapshot: &Snapshot) -> bool {
    !snapshot.is_live() || time::now().saturating_sub(snapshot.generated_at) > STALE_AFTER_S
}

fn meta_status(snapshot: &Snapshot, t: &Messages) -> MetaStatus {
    let live = snapshot.is_live();
    let remaining = (snapshot.generated_at + REFRESH_INTERVAL_S - time::now()).max(0);
    let source = if !live {
        String::new()
    } else if snapshot.source == "demo" {
        t.source_demo.to_string()
    } else {
        t.source_replica_api.to_string()
    };
    MetaStatus {
        has_snapshot: live,
        generated_at: snapshot.generated_at,
        updated_at: if live {
            time::format_iso(snapshot.generated_at)
        } else {
            String::new()
        },
        source,
        stale: snapshot_stale(snapshot),
        countdown: if !live {
            t.countdown_waiting.into()
        } else if remaining > 0 {
            format!(
                "{} {:02}:{:02}",
                t.countdown_next_prefix,
                remaining / 60,
                remaining % 60
            )
        } else {
            t.countdown_refreshing.into()
        },
    }
}

/// Conservative headers applied to every response the router produces,
/// including the JSON API, CSV export, crawl files, health probe and 404s.
///
/// Deliberately no Content-Security-Policy: pages inline their CSS and script
/// and load ApexCharts from a CDN. Deliberately no HSTS: Toolforge terminates
/// TLS in front of the app, so the scheme the process sees is not authoritative.
const SECURITY_HEADERS: [(&str, &str); 5] = [
    ("x-content-type-options", "nosniff"),
    ("referrer-policy", "strict-origin-when-cross-origin"),
    ("x-frame-options", "SAMEORIGIN"),
    (
        "permissions-policy",
        "camera=(), microphone=(), geolocation=()",
    ),
    ("cross-origin-opener-policy", "same-origin"),
];

/// Adds [`SECURITY_HEADERS`] without touching any header a handler already set.
async fn security_headers(request: Request, next: Next) -> Response {
    let mut response = next.run(request).await;
    let headers = response.headers_mut();
    for (name, value) in SECURITY_HEADERS {
        let name = HeaderName::from_static(name);
        if !headers.contains_key(&name) {
            headers.insert(name, HeaderValue::from_static(value));
        }
    }
    response
}

pub fn router(state: AppState) -> Router {
    let router = Router::new()
        .route("/", get(pages::home))
        .route("/overview", get(pages::overview))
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
    router
        .layer(middleware::from_fn_with_state(state.clone(), page_etag))
        .layer(middleware::from_fn(security_headers))
        .with_state(state)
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
    fn rapid_gets_reuse_the_cached_version_without_querying() {
        let db = Db::in_memory().unwrap();
        db.save_snapshot(&snapshot(7)).unwrap();
        let cache = SnapshotCache::new(&db);

        // The constructor already loaded the row. Deleting it is observable:
        // a request that queried the version would see no snapshot and swap
        // in the empty one, so 25 reads inside the window must all see 7.
        db.conn().execute("DELETE FROM snapshot", []).unwrap();
        for _ in 0..25 {
            assert_eq!(cache.get().participants_total, 7);
        }

        // Once the window is over the check runs and the missing row is
        // reflected like before.
        cache.expire_revalidation();
        assert_eq!(cache.get().participants_total, 0);
    }

    #[test]
    fn version_change_after_the_window_is_picked_up() {
        let db = Db::in_memory().unwrap();
        db.save_snapshot(&snapshot(3)).unwrap();
        let cache = SnapshotCache::new(&db);
        assert_eq!(cache.get().participants_total, 3);

        // A changed payload under the same version is not reloaded.
        let payload = serde_json::to_string(&snapshot(8)).unwrap();
        db.conn()
            .execute("UPDATE snapshot SET payload = ?1 WHERE id = 1", [&payload])
            .unwrap();
        cache.expire_revalidation();
        assert_eq!(cache.get().participants_total, 3);

        // A version bump after the window is applied by the next request.
        db.conn()
            .execute(
                "UPDATE snapshot SET version = version + 1, payload = ?1 WHERE id = 1",
                [&payload],
            )
            .unwrap();
        cache.expire_revalidation();
        assert_eq!(cache.get().participants_total, 8);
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
        cache.expire_revalidation();
        assert_eq!(cache.get().participants_total, 7);

        // The next readable version is picked up normally.
        db.save_snapshot(&snapshot(9)).unwrap();
        cache.expire_revalidation();
        assert_eq!(cache.get().participants_total, 9);
    }

    #[test]
    fn deleted_snapshot_row_serves_an_empty_snapshot() {
        let db = Db::in_memory().unwrap();
        db.save_snapshot(&snapshot(4)).unwrap();
        let cache = SnapshotCache::new(&db);
        assert_eq!(cache.get().participants_total, 4);

        db.conn().execute("DELETE FROM snapshot", []).unwrap();
        cache.expire_revalidation();
        assert_eq!(cache.get().participants_total, 0);
    }
}
