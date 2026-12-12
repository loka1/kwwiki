//! Lazy JSON endpoints served from the snapshot cache and the database.

use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::response::Json;

use crate::model::{RangeKey, UserRow};
use crate::time;

use super::format::query_value;
use super::meta::status_data;
use super::{snapshot_stale, AppState, RangeQuery, SeriesQuery, SymbolQuery};

/// Hours of stored activity the home chart asks for. `Db::hourly_activity`
/// caps the window at a week independently.
const HOME_ACTIVITY_HOURS: i64 = 48;

pub(super) async fn api_home(
    State(state): State<AppState>,
    Query(query): Query<RangeQuery>,
) -> Json<serde_json::Value> {
    let snapshot = state.cache.get();
    let now = time::now();
    let hours = state
        .db
        .hourly_activity(now, HOME_ACTIVITY_HOURS)
        .unwrap_or_else(|error| {
            tracing::warn!(%error, "hourly activity query failed");
            Vec::new()
        });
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
        "articles": snapshot.articles,
        "hours": hours,
    });
    // An absent, `today` or unknown `range` keeps the payload above exactly
    // as before: the home page's current numbers are the default view.
    if let Some(key) = RangeKey::parse(query_value(&query.range)) {
        let first_ts = if key == RangeKey::All {
            state.db.first_event_ts().unwrap_or_else(|error| {
                tracing::warn!(%error, "first event query failed");
                None
            })
        } else {
            None
        };
        let (since, until) = key.bounds(now, first_ts);
        let activity = state
            .db
            .range_activity(since, until)
            .unwrap_or_else(|error| {
                tracing::warn!(%error, "range activity query failed");
                Default::default()
            });
        value["range"] = serde_json::Value::String(key.key().into());
        value["range_stats"] = serde_json::json!({
            "key": key.key(),
            "since": since,
            "until": until,
            "totals": activity.totals,
            "users": activity.users,
        });
    }
    Json(value)
}

pub(super) async fn api_monitor(State(state): State<AppState>) -> Json<serde_json::Value> {
    let snapshot = state.cache.get();
    let rows: Vec<&UserRow> = snapshot.users.iter().collect();
    Json(serde_json::json!({
        "generated_at": snapshot.generated_at,
        "source": snapshot.source,
        "rows": rows,
    }))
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
pub(super) async fn api_status(State(state): State<AppState>) -> Json<serde_json::Value> {
    let snapshot = state.cache.get();
    Json(status_data(&state, &snapshot).json())
}

pub(super) async fn api_user(
    State(state): State<AppState>,
    Query(query): Query<SymbolQuery>,
) -> Result<Json<UserRow>, StatusCode> {
    let snapshot = state.cache.get();
    let name = query.u.unwrap_or_default();
    snapshot
        .users
        .iter()
        .find(|user| user.name == name)
        .cloned()
        .map(Json)
        .ok_or(StatusCode::NOT_FOUND)
}

pub(super) async fn api_series(
    State(state): State<AppState>,
    Query(query): Query<SeriesQuery>,
) -> Result<Json<crate::series::SeriesResponse>, (StatusCode, String)> {
    let mode = query.mode.unwrap_or_else(|| "user".into());
    let symbol = query.symbol.unwrap_or_default();
    let interval = query.interval.unwrap_or_else(|| "1m".into());
    let metric = query.metric.unwrap_or_else(|| "articles".into());
    crate::series::compute(&state.db, &mode, &symbol, &interval, &metric)
        .map(Json)
        .map_err(|error| (StatusCode::INTERNAL_SERVER_ERROR, error.to_string()))
}
