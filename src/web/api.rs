//! Lazy JSON endpoints served from the snapshot cache and the database.

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};

use axum::extract::rejection::QueryRejection;
use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::response::Json;

use crate::db::Db;
use crate::model::{ArticleStatus, RangeKey, UserRow, COMPETITION_START};
use crate::series::{SeriesResponse, DEFAULT_SERIES_COUNT};
use crate::time;

use super::format::{parse_article_status, query_value};
use super::meta::status_data;
use super::{snapshot_stale, AppState, RangeQuery, SeriesQuery, SymbolQuery};

/// Hours of stored activity the home chart asks for. `Db::hourly_activity`
/// caps the window at a week independently.
const HOME_ACTIVITY_HOURS: i64 = 48;

/// Intervals the series store knows how to bucket.
const SERIES_INTERVALS: [&str; 9] = ["1m", "5m", "10m", "15m", "1h", "2h", "1d", "1w", "1M"];

/// Bounds of the explicit `count` parameter. One point cannot form a candle,
/// and the ceiling keeps a single response (and its cache entry) bounded.
const SERIES_MIN_COUNT: i64 = 2;
const SERIES_MAX_COUNT: i64 = 2_000;

/// Metrics a single participant's candles can show.
const USER_METRICS: [&str; 7] = [
    "edits",
    "articles",
    "bytes",
    "net",
    "creationShare",
    "avgBytes",
    "perArticle",
];

/// The whole-site index adds metrics that are meaningless per participant.
const INDEX_METRICS: [&str; 11] = [
    "edits",
    "articles",
    "bytes",
    "net",
    "creationShare",
    "avgBytes",
    "perArticle",
    "existing",
    "editors",
    "newEditors",
    "articlesPerEditor",
];

/// JSON shape every API failure uses, so a malformed query never escapes as
/// axum's text/plain rejection.
type ApiError = (StatusCode, Json<serde_json::Value>);

fn bad_request() -> ApiError {
    (
        StatusCode::BAD_REQUEST,
        Json(serde_json::json!({ "error": "bad_request" })),
    )
}

/// Unwrap a query extractor, turning axum's rejection (duplicate or malformed
/// parameters) into the API's JSON 400.
fn query_or_bad_request<T>(query: Result<Query<T>, QueryRejection>) -> Result<T, ApiError> {
    query.map(|Query(query)| query).map_err(|_| bad_request())
}

pub(super) async fn api_home(
    State(state): State<AppState>,
    query: Result<Query<RangeQuery>, QueryRejection>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let query = query_or_bad_request(query)?;
    let now = time::now();
    let stats_only = matches!(query.stats_only.as_deref(), Some("1") | Some("true"));
    let users_view = matches!(query.view.as_deref(), Some("users"));
    let user_articles_view = matches!(query.view.as_deref(), Some("user-articles"));
    match query.view.as_deref() {
        None | Some("users") | Some("user-articles") => {}
        Some(_) => return Err(bad_request()),
    }
    if stats_only && (users_view || user_articles_view) {
        return Err(bad_request());
    }
    let status_filter = parse_article_status(&query.status).map_err(|_| bad_request())?;
    let key = RangeKey::parse(query_value(&query.range));
    if stats_only && key.is_none() {
        return Err(bad_request());
    }
    // Snapshot reads, range SQL and JSON assembly all run on a blocking
    // thread: /api/home is the hottest endpoint and must not hold a Tokio
    // worker while SQLite/NFS serves the payload.
    let value = tokio::task::spawn_blocking(move || -> Result<serde_json::Value, ApiError> {
        let snapshot = state.cache.get();
        if user_articles_view {
            let name = query_value(&query.u).unwrap_or("");
            let articles: Vec<_> = if name.is_empty() {
                Vec::new()
            } else {
                snapshot
                    .articles
                    .iter()
                    .filter(|article| {
                        article.creator == name
                            && status_filter.is_none_or(|status| article.status == status)
                    })
                    .cloned()
                    .collect()
            };
            return Ok(serde_json::json!({
                "generated_at": snapshot.generated_at,
                "source": snapshot.source,
                "articles": articles,
            }));
        }
        if users_view {
            let status_counts: HashMap<&str, i64> = match status_filter {
                Some(status) => {
                    let mut counts = HashMap::new();
                    for article in &snapshot.articles {
                        if article.status == status {
                            *counts.entry(article.creator.as_str()).or_insert(0) += 1;
                        }
                    }
                    counts
                }
                None => HashMap::new(),
            };
            // The sidebar only needs these four columns; projecting here keeps
            // the lean view small even though UserRow has ~30 fields.
            let users: Vec<_> = snapshot
                .users
                .iter()
                .map(|user| {
                    let articles_total = if status_filter.is_some() {
                        status_counts.get(user.name.as_str()).copied().unwrap_or(0)
                    } else {
                        user.articles_total
                    };
                    serde_json::json!({
                        "name": user.name,
                        "articles_total": articles_total,
                        "edits_total": user.edits_total,
                        "edits_today": user.edits_today,
                    })
                })
                .collect();
            return Ok(serde_json::json!({
                "generated_at": snapshot.generated_at,
                "source": snapshot.source,
                "users": users,
            }));
        }
        if stats_only {
            let key = key.ok_or_else(bad_request)?;
            return Ok(serde_json::json!({
                "generated_at": snapshot.generated_at,
                "range": key.key(),
                "range_stats": range_stats(&state, key, now, status_filter)?,
            }));
        }
        let hours = state
            .db
            .hourly_activity(now, HOME_ACTIVITY_HOURS)
            .unwrap_or_else(|error| {
                tracing::warn!(%error, "hourly activity query failed");
                Vec::new()
            });
        let articles: Vec<_> = snapshot
            .articles
            .iter()
            .filter(|article| status_filter.is_none_or(|status| article.status == status))
            .collect();
        let count_status = |status: ArticleStatus| {
            snapshot
                .articles
                .iter()
                .filter(|article| article.status == status)
                .count()
        };
        let mut value = serde_json::json!({
            "generated_at": snapshot.generated_at,
            "source": snapshot.source,
            "window_start": snapshot.window_start,
            "window_end": snapshot.window_end,
            "participants_total": snapshot.participants_total,
            "users": snapshot.users,
            "groups": snapshot.groups,
            "daily": snapshot.daily,
            "daily_top": snapshot.daily_top,
            "articles": articles,
            "article_status_counts": {
                "all": snapshot.articles.len(),
                "live": count_status(ArticleStatus::Live),
                "redirected": count_status(ArticleStatus::Redirected),
                "deleted": count_status(ArticleStatus::Deleted),
            },
            "hours": hours,
        });
        // An absent, `today` or unknown `range` keeps the payload above exactly
        // as before: the home page's current numbers are the default view.
        if let Some(key) = key {
            value["range"] = serde_json::Value::String(key.key().into());
            value["range_stats"] = range_stats(&state, key, now, status_filter)?;
        }
        Ok(value)
    })
    .await
    .map_err(|error| {
        tracing::error!(%error, "home payload task failed");
        internal_error()
    })??;
    Ok(Json(value))
}

/// The request-time statistics for one window, shared by the full and the
/// stats-only `/api/home` responses.
fn range_stats(
    state: &AppState,
    key: RangeKey,
    now: i64,
    status: Option<ArticleStatus>,
) -> Result<serde_json::Value, ApiError> {
    let first_ts = if key == RangeKey::All {
        state.db.first_event_ts().map_err(|error| {
            tracing::warn!(%error, "first event query failed");
            internal_error()
        })?
    } else {
        None
    };
    let (since, until) = key.bounds(now, first_ts);
    let activity = state
        .db
        .range_activity_filtered(since, until, status)
        .map_err(|error| {
            tracing::warn!(%error, "range activity query failed");
            internal_error()
        })?;
    Ok(serde_json::json!({
        "key": key.key(),
        "since": since,
        "until": until,
        "totals": activity.totals,
        "users": activity.users,
    }))
}

pub(super) async fn api_monitor(
    State(state): State<AppState>,
    query: Result<Query<RangeQuery>, QueryRejection>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let query = query_or_bad_request(query)?;
    let status_filter = parse_article_status(&query.status).map_err(|_| bad_request())?;
    let snapshot = state.cache.get();
    let rows: Vec<UserRow> = match status_filter {
        None => snapshot.users.clone(),
        Some(status) => {
            let now = snapshot.window_end;
            let today = time::midnight(now);
            let yesterday = today - 86_400;
            snapshot
                .users
                .iter()
                .filter_map(|user| {
                    let articles: Vec<_> = snapshot
                        .articles
                        .iter()
                        .filter(|article| article.creator == user.name && article.status == status)
                        .collect();
                    if articles.is_empty() {
                        return None;
                    }
                    let mut row = user.clone();
                    row.articles_total = articles.len() as i64;
                    row.articles_today = articles
                        .iter()
                        .filter(|article| article.created_ts >= today && article.created_ts <= now)
                        .count() as i64;
                    row.articles_yesterday = articles
                        .iter()
                        .filter(|article| {
                            article.created_ts >= yesterday && article.created_ts < today
                        })
                        .count() as i64;
                    row.articles_1h = articles
                        .iter()
                        .filter(|article| article.created_ts >= now - 3_600)
                        .count() as i64;
                    row.articles_6h = articles
                        .iter()
                        .filter(|article| article.created_ts >= now - 6 * 3_600)
                        .count() as i64;
                    row.articles_24h = articles
                        .iter()
                        .filter(|article| article.created_ts >= now - 86_400)
                        .count() as i64;
                    row.articles_7d = articles
                        .iter()
                        .filter(|article| article.created_ts >= now - 7 * 86_400)
                        .count() as i64;
                    Some(row)
                })
                .collect()
        }
    };
    Ok(Json(serde_json::json!({
        "generated_at": snapshot.generated_at,
        "source": snapshot.source,
        "rows": rows,
    })))
}

/// Snapshot freshness for the shell: one cache read, no database query.
pub(super) async fn api_meta(State(state): State<AppState>) -> Json<serde_json::Value> {
    let snapshot = state.cache.get();
    Json(serde_json::json!({
        "generated_at": snapshot.generated_at,
        "source": snapshot.source,
        "participants_total": snapshot.participants_total,
        "articles_total": snapshot.articles.len(),
        "stale": snapshot_stale(&snapshot),
    }))
}

/// Read-only health of the data pipeline: snapshot age, stored counts, schema
/// version and the last recorded refresh run.
pub(super) async fn api_status(
    State(state): State<AppState>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let snapshot = state.cache.get();
    let task_state = state.clone();
    let task_snapshot = snapshot.clone();
    match tokio::task::spawn_blocking(move || status_data(&task_state, &task_snapshot).json()).await
    {
        Ok(value) => Ok(Json(value)),
        Err(error) => {
            tracing::error!(%error, "status task failed");
            Err(internal_error())
        }
    }
}

pub(super) async fn api_user(
    State(state): State<AppState>,
    query: Result<Query<SymbolQuery>, QueryRejection>,
) -> Result<Json<UserRow>, ApiError> {
    let query = query_or_bad_request(query)?;
    let snapshot = state.cache.get();
    let status_filter = parse_article_status(&query.status).map_err(|_| bad_request())?;
    let name = query.u.unwrap_or_default();
    snapshot
        .users
        .iter()
        .find(|user| user.name == name)
        .cloned()
        .map(|mut user| {
            if let Some(status) = status_filter {
                user.articles_total = snapshot
                    .articles
                    .iter()
                    .filter(|article| article.creator == user.name && article.status == status)
                    .count() as i64;
            }
            Json(user)
        })
        .ok_or_else(|| {
            (
                StatusCode::NOT_FOUND,
                Json(serde_json::json!({ "error": "not_found" })),
            )
        })
}

pub(super) async fn api_series(
    State(state): State<AppState>,
    query: Result<Query<SeriesQuery>, QueryRejection>,
) -> Result<Json<SeriesResponse>, ApiError> {
    let query = query_or_bad_request(query)?;
    let mode = match query.mode.as_deref().unwrap_or("user") {
        "user" => "user",
        "index" => "index",
        _ => return Err(bad_request()),
    };
    let interval = query.interval.unwrap_or_else(|| "1m".into());
    if !SERIES_INTERVALS.contains(&interval.as_str()) {
        return Err(bad_request());
    }
    let metric = query.metric.unwrap_or_else(|| "articles".into());
    let status = parse_article_status(&query.status).map_err(|_| bad_request())?;
    let metrics: &[&str] = if mode == "index" {
        &INDEX_METRICS
    } else {
        &USER_METRICS
    };
    if !metrics.contains(&metric.as_str()) {
        return Err(bad_request());
    }
    // The index is whole-site: any client-supplied symbol is dropped before
    // both the key and the computation, so junk symbols can neither trigger a
    // full-history recompute nor occupy cache entries of their own.
    let symbol = if mode == "index" {
        String::new()
    } else {
        query.symbol.unwrap_or_default()
    };
    // Validate `to`/`count` before the unknown-symbol shortcut returns an
    // empty series, so a malformed window is a 400 for every symbol.
    let (to, count) = series_window(query.to, query.count)?;
    // Everything below touches the snapshot cache, SQLite or the process
    // series cache, so keep it off the async workers. The blocking task also
    // serves cache hits, removing the version query/mutex from the request
    // path entirely.
    let computed = tokio::task::spawn_blocking(move || -> Result<Arc<SeriesResponse>, ApiError> {
        if mode == "user" {
            let snapshot = state.cache.get();
            // Unknown participants cannot have stored revisions. Answer with
            // an empty series instead of computing (or caching an arbitrary
            // key), so a client cycling fake names cannot force scans.
            if symbol.is_empty() || !snapshot.users.iter().any(|user| user.name == symbol) {
                return Ok(Arc::new(empty_series("user", &symbol, &interval, &metric)));
            }
        }
        // Round the cache key to the minute: callers send `to=now` on every
        // load, and the 60 s TTL already bounds how stale a payload may get.
        let cache_to = to.div_euclid(60) * 60;
        let spec = crate::series::SeriesSpec {
            mode,
            symbol: &symbol,
            interval: &interval,
            metric: &metric,
            status,
        };
        let key = series_key(&state.db, &spec, cache_to, count);
        if let Some(response) = cached_series(&key) {
            return Ok(response);
        }
        let _compute = SERIES_COMPUTE_LOCK
            .lock()
            .expect("series compute mutex poisoned");
        // A concurrent identical miss may have filled the cache while this
        // task waited for the compute lock; reuse it instead of scanning again.
        if let Some(response) = cached_series(&key) {
            return Ok(response);
        }
        let response = match crate::series::compute_window(&state.db, &spec, to, count) {
            Ok(response) => Arc::new(response),
            Err(error) => {
                tracing::error!(%error, %mode, %symbol, %interval, %metric, "series computation failed");
                return Err(internal_error());
            }
        };
        store_series(key, &state.db, Arc::clone(&response));
        Ok(response)
    })
    .await;
    match computed {
        Ok(Ok(response)) => Ok(Json((*response).clone())),
        Ok(Err(error)) => Err(error),
        Err(error) => {
            tracing::error!(%error, "series task failed");
            Err(internal_error())
        }
    }
}

fn series_window(to: Option<i64>, count: Option<i64>) -> Result<(i64, i64), ApiError> {
    let now = time::now();
    let to = match to {
        None => now,
        Some(to) if to <= 0 => return Err(bad_request()),
        Some(to) => to.min(now).max(COMPETITION_START),
    };
    let count = count.unwrap_or(DEFAULT_SERIES_COUNT);
    if !(SERIES_MIN_COUNT..=SERIES_MAX_COUNT).contains(&count) {
        return Err(bad_request());
    }
    Ok((to, count))
}

fn empty_series(mode: &str, symbol: &str, interval: &str, metric: &str) -> SeriesResponse {
    SeriesResponse {
        candles: Vec::new(),
        volume: Vec::new(),
        meta: crate::series::SeriesMeta {
            mode: mode.into(),
            symbol: symbol.into(),
            interval: interval.into(),
            metric: metric.into(),
            points: 0,
            generated_at: time::now(),
        },
    }
}

fn internal_error() -> (StatusCode, Json<serde_json::Value>) {
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        Json(serde_json::json!({ "error": "internal" })),
    )
}

/// Key of a computed series: the snapshot version changes on every refresh, so
/// a new snapshot invalidates old payloads, and the database identity keeps two
/// stores apart (the cache is process-wide because `AppState` is defined
/// outside this module). The resolved `to` and `count` are part of the key:
/// paging backwards or widening the window never reuses another window's
/// candles, and defaults are normalized into their resolved values before the
/// key is built.
type SeriesKey = (usize, i64, String, String, String, String, String, i64, i64);

struct CachedSeries {
    stored_at: i64,
    response: Arc<SeriesResponse>,
    /// Keeps the database allocation alive so the address in the key cannot be
    /// reused by a different database while the entry exists.
    _db: Db,
}

/// How long a payload may be reused. Candles end at the requested window end
/// and a new snapshot invalidates the version in the key, so an entry that
/// outlived a refresh would freeze the chart at a stale endpoint.
const SERIES_CACHE_TTL_S: i64 = 60;

/// Retained payloads. The cap covers every index key (9 intervals × 11
/// metrics) so cycling them never evicts the whole map; explicit `to`/`count`
/// windows and user entries are evicted first, keeping the expensive
/// whole-site series warm.
const SERIES_CACHE_MAX: usize = 256;
/// Total candles retained across all responses. 2000-point windows are cheap
/// to build but not to keep, so memory is bounded independently of key count.
const SERIES_CACHE_MAX_POINTS: usize = 120_000;

/// Serializes full-history series computations on blocking threads, so a
/// burst of distinct windows cannot fan out into parallel table scans. Cache
/// hits return before taking it.
static SERIES_COMPUTE_LOCK: Mutex<()> = Mutex::new(());

static SERIES_CACHE: LazyLock<Mutex<HashMap<SeriesKey, CachedSeries>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

fn series_key(db: &Db, spec: &crate::series::SeriesSpec<'_>, to: i64, count: i64) -> SeriesKey {
    let version = db.try_snapshot_version().ok().flatten().unwrap_or(0);
    (
        db_identity(db),
        version,
        spec.mode.to_owned(),
        spec.symbol.to_owned(),
        spec.interval.to_owned(),
        spec.metric.to_owned(),
        spec.status
            .map(ArticleStatus::key)
            .unwrap_or("all")
            .to_owned(),
        to,
        count,
    )
}

/// Address of the shared SQLite connection. The guard is taken for one pointer
/// read: no statement runs and nothing is held across an `.await`.
fn db_identity(db: &Db) -> usize {
    let conn = db.conn();
    std::ptr::from_ref(&*conn) as usize
}

fn cached_series(key: &SeriesKey) -> Option<Arc<SeriesResponse>> {
    let now = time::now();
    let mut cache = SERIES_CACHE.lock().expect("series cache mutex poisoned");
    cache.retain(|_, entry| now.saturating_sub(entry.stored_at) <= SERIES_CACHE_TTL_S);
    cache.get(key).map(|entry| Arc::clone(&entry.response))
}

fn store_series(key: SeriesKey, db: &Db, response: Arc<SeriesResponse>) {
    let mut cache = SERIES_CACHE.lock().expect("series cache mutex poisoned");
    let stored_key = key.clone();
    cache.insert(
        key,
        CachedSeries {
            stored_at: time::now(),
            response,
            _db: db.clone(),
        },
    );
    while cache.len() > SERIES_CACHE_MAX
        || cache
            .values()
            .map(|entry| entry.response.meta.points)
            .sum::<usize>()
            > SERIES_CACHE_MAX_POINTS
    {
        let victim = cache
            .keys()
            .find(|cached| **cached != stored_key && cached.2 != "index")
            .cloned()
            .or_else(|| {
                cache
                    .iter()
                    .filter(|(cached, _)| **cached != stored_key)
                    .min_by_key(|(_, entry)| entry.stored_at)
                    .map(|(key, _)| key.clone())
            });
        match victim {
            Some(victim) => {
                cache.remove(&victim);
            }
            None => break,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::SnapshotCache;
    use super::*;
    use crate::db::Db;

    fn state(db: Db) -> AppState {
        let cache = SnapshotCache::new(&db);
        AppState { db, cache }
    }

    #[tokio::test]
    async fn missing_user_is_a_json_not_found() {
        let state = state(Db::in_memory().unwrap());
        let query = SymbolQuery {
            u: Some("Nope".into()),
            status: None,
            lang: None,
        };
        let (status, Json(body)) = api_user(State(state), Ok(Query(query)))
            .await
            .expect_err("an unknown user must not resolve");
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(body["error"], "not_found");
    }

    #[tokio::test]
    async fn series_is_served_from_cache_before_the_snapshot_changes() {
        let db = Db::in_memory().unwrap();
        db.upsert_events(&[crate::model::Event {
            rev_id: 1,
            user: "CacheProbe".into(),
            ts: time::now() - 30,
            page_id: 7,
            title: "t".into(),
            parent_id: 0,
            size: 1_000,
            prev_size: 0,
            delta: 1_000,
            creation: true,
            minor: false,
        }])
        .unwrap();
        let state = state(db.clone());
        let query = || SeriesQuery {
            mode: Some("index".into()),
            symbol: Some("CacheProbe".into()),
            interval: Some("1h".into()),
            metric: Some("edits".into()),
            status: None,
            to: None,
            count: None,
        };
        let Json(first) = api_series(State(state.clone()), Ok(Query(query())))
            .await
            .expect("the first request computes the series");
        assert!(!first.candles.is_empty());

        // Breaking the table proves the repeat request never reached SQLite:
        // the payload came from the response cache.
        db.conn().execute("DROP TABLE revisions", []).unwrap();
        let Json(second) = api_series(State(state), Ok(Query(query())))
            .await
            .expect("the cached series is served without a query");
        assert_eq!(second.candles.len(), first.candles.len());
        assert_eq!(second.meta.points, first.meta.points);
    }

    #[tokio::test]
    async fn series_cache_is_isolated_per_database() {
        let with_events = Db::in_memory().unwrap();
        with_events
            .upsert_events(&[crate::model::Event {
                rev_id: 1,
                user: "CacheIso".into(),
                ts: time::now() - 30,
                page_id: 7,
                title: "t".into(),
                parent_id: 0,
                size: 1_000,
                prev_size: 0,
                delta: 1_000,
                creation: true,
                minor: false,
            }])
            .unwrap();
        let query = || SeriesQuery {
            mode: Some("index".into()),
            symbol: Some("CacheIso".into()),
            interval: Some("1h".into()),
            metric: Some("edits".into()),
            status: None,
            to: None,
            count: None,
        };
        let Json(filled) = api_series(State(state(with_events)), Ok(Query(query())))
            .await
            .expect("stored events produce a series");
        assert!(!filled.candles.is_empty());

        // Same parameters, different (empty) database: the cached payload of
        // the first one must not leak.
        let Json(empty) = api_series(State(state(Db::in_memory().unwrap())), Ok(Query(query())))
            .await
            .expect("an empty database still answers");
        assert!(empty.candles.is_empty());
        assert_eq!(empty.meta.points, 0);
    }

    #[tokio::test]
    async fn unknown_user_series_is_empty_without_touching_revisions() {
        let db = Db::in_memory().unwrap();
        // No revisions table at all: an unknown user must answer empty without
        // computing, instead of returning a 500.
        db.conn().execute("DROP TABLE revisions", []).unwrap();
        let query = SeriesQuery {
            mode: Some("user".into()),
            symbol: Some("NoSuchUser".into()),
            interval: Some("1h".into()),
            metric: Some("edits".into()),
            status: None,
            to: None,
            count: None,
        };
        let Json(empty) = api_series(State(state(db)), Ok(Query(query)))
            .await
            .expect("an unknown user is an empty series");
        assert!(empty.candles.is_empty());
        assert_eq!(empty.meta.points, 0);
        assert_eq!(empty.meta.symbol, "NoSuchUser");
    }

    #[tokio::test]
    async fn series_failure_is_a_json_internal_error() {
        let db = Db::in_memory().unwrap();
        // Dropping the table makes the series query fail, as a broken
        // database would.
        db.conn().execute("DROP TABLE revisions", []).unwrap();
        let state = state(db);
        let query = SeriesQuery {
            mode: Some("index".into()),
            symbol: Some("Alpha".into()),
            interval: Some("1h".into()),
            metric: Some("edits".into()),
            status: None,
            to: None,
            count: None,
        };
        let (status, Json(body)) = api_series(State(state), Ok(Query(query)))
            .await
            .expect_err("a failed query must not resolve");
        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
        assert_eq!(body["error"], "internal");
    }
}
