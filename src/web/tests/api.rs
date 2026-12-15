use super::super::STALE_AFTER_S;
use super::support::{
    get_full, get_json, get_with_state, live_state, test_event, test_state, test_user,
};
use crate::model::{RangeKey, Snapshot};
use axum::http::header::CONTENT_TYPE;
use axum::http::StatusCode;

/// A rejected API query must stay JSON: status, content type and body shape.
fn assert_bad_request(status: StatusCode, headers: &axum::http::HeaderMap, body: &str, path: &str) {
    assert_eq!(status, StatusCode::BAD_REQUEST, "{path}");
    assert_eq!(
        headers
            .get(CONTENT_TYPE)
            .and_then(|value| value.to_str().ok()),
        Some("application/json"),
        "{path}"
    );
    assert_eq!(body, "{\"error\":\"bad_request\"}", "{path}");
}

#[tokio::test]
async fn api_reads_a_saved_snapshot() {
    let state = test_state();
    let snapshot = Snapshot {
        generated_at: 100,
        source: "replica+api".into(),
        participants_total: 1,
        users: vec![test_user("Alpha")],
        ..Snapshot::default()
    };
    state.db.save_snapshot(&snapshot).unwrap();

    let (status, body) = get_with_state(state, "/api/home").await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.contains("\"Alpha\""));
    assert!(body.contains("replica+api"));
}

#[tokio::test]
async fn api_meta_reports_fresh_and_stale_snapshots() {
    let state = test_state();
    let article = crate::model::ArticleRow {
        page_id: 1,
        title: "مقالة".into(),
        creator: "Alpha".into(),
        created_ts: 0,
        created: "2026-12-11".into(),
        bytes: 100,
        edits: 1,
        refs: None,
        ..Default::default()
    };
    let fresh = Snapshot {
        generated_at: crate::time::now() - 60,
        source: "replica+api".into(),
        participants_total: 2,
        articles: vec![article],
        ..Snapshot::default()
    };
    state.db.save_snapshot(&fresh).unwrap();

    let (status, meta) = get_json(state.clone(), "/api/meta").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(meta["generated_at"].as_i64(), Some(fresh.generated_at));
    assert_eq!(meta["source"].as_str(), Some("replica+api"));
    assert_eq!(meta["participants_total"].as_i64(), Some(2));
    assert_eq!(meta["articles_total"].as_i64(), Some(1));
    assert_eq!(meta["stale"].as_bool(), Some(false));

    let stale = Snapshot {
        generated_at: crate::time::now() - STALE_AFTER_S - 1,
        ..fresh
    };
    state.db.save_snapshot(&stale).unwrap();
    state.cache.expire_revalidation();

    let (status, meta) = get_json(state, "/api/meta").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(meta["generated_at"].as_i64(), Some(stale.generated_at));
    assert_eq!(meta["stale"].as_bool(), Some(true));
}

#[tokio::test]
async fn api_meta_without_snapshot_is_stale() {
    let (status, meta) = get_json(test_state(), "/api/meta").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(meta["generated_at"].as_i64(), Some(0));
    assert_eq!(meta["source"].as_str(), Some(""));
    assert_eq!(meta["participants_total"].as_i64(), Some(0));
    assert_eq!(meta["articles_total"].as_i64(), Some(0));
    assert_eq!(meta["stale"].as_bool(), Some(true));
}

#[tokio::test]
async fn api_user_returns_one_row() {
    let state = live_state();
    let (status, body) = get_with_state(state.clone(), "/api/user?u=Alpha").await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.contains("\"Alpha\""));
    assert!(body.contains("\"bytes_total\":300"));
    let (status, _) = get_with_state(state, "/api/user?u=Nope").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn api_home_reports_hourly_activity() {
    let state = test_state();
    let now = crate::time::now();
    let current = now.div_euclid(3_600) * 3_600;
    let event = |rev_id: i64, user: &str, ts: i64, creation: bool| crate::model::Event {
        rev_id,
        user: user.into(),
        ts,
        page_id: 7,
        title: "t".into(),
        parent_id: 0,
        size: 1_000,
        prev_size: 0,
        delta: 1_000,
        creation,
        minor: false,
    };
    state
        .db
        .upsert_events(&[
            event(21, "Alpha", now, true),
            event(22, "Beta", now, false),
            event(23, "Alpha", current, true),
        ])
        .unwrap();

    let (status, body) = get_with_state(state, "/api/home").await;
    assert_eq!(status, StatusCode::OK);
    let value: serde_json::Value = serde_json::from_str(&body).unwrap();
    let hours = value["hours"].as_array().expect("hours array");
    assert_eq!(hours.len(), 48);
    assert!(hours
        .windows(2)
        .all(|pair| { pair[1]["t"].as_i64().unwrap() - pair[0]["t"].as_i64().unwrap() == 3_600 }));

    let sum = |field: &str| -> i64 { hours.iter().map(|row| row[field].as_i64().unwrap()).sum() };
    assert_eq!(sum("edits"), 3);
    assert_eq!(sum("articles"), 2);

    // The bucket holding the captured `now` holds all three revisions:
    // one new page by Alpha, one plain edit by Beta, one creation by Alpha.
    let bucket = hours
        .iter()
        .find(|row| {
            let t = row["t"].as_i64().unwrap();
            t <= now && now < t + 3_600
        })
        .expect("bucket containing now");
    assert_eq!(bucket["edits"].as_i64(), Some(3));
    assert_eq!(bucket["articles"].as_i64(), Some(2));
    assert_eq!(bucket["editors"].as_i64(), Some(2));
}

#[test]
fn range_bounds_are_utc_aligned() {
    // 2026-12-12T12:34:56Z, so rolling and calendar windows differ.
    let now: i64 = 1_797_078_896;
    let midnight = now.div_euclid(86_400) * 86_400;
    assert_eq!(RangeKey::Hour1.bounds(now, None), (now - 3_600, now));
    assert_eq!(RangeKey::Hour6.bounds(now, None), (now - 21_600, now));
    assert_eq!(RangeKey::Hour12.bounds(now, None), (now - 43_200, now));
    assert_eq!(RangeKey::Day1.bounds(now, None), (now - 86_400, now));
    assert_eq!(RangeKey::Day2.bounds(now, None), (now - 2 * 86_400, now));
    assert_eq!(RangeKey::Day3.bounds(now, None), (now - 3 * 86_400, now));
    assert_eq!(RangeKey::Week1.bounds(now, None), (now - 7 * 86_400, now));
    assert_eq!(RangeKey::Week2.bounds(now, None), (now - 14 * 86_400, now));
    assert_eq!(RangeKey::Month1.bounds(now, None), (now - 30 * 86_400, now));
    assert_eq!(RangeKey::Month3.bounds(now, None), (now - 90 * 86_400, now));
    assert_eq!(
        RangeKey::Yesterday.bounds(now, None),
        (midnight - 86_400, midnight - 1)
    );
    assert_eq!(RangeKey::All.bounds(now, Some(42)), (42, now));
    assert_eq!(RangeKey::All.bounds(now, None), (now, now));

    for key in [
        RangeKey::Hour1,
        RangeKey::Hour6,
        RangeKey::Hour12,
        RangeKey::Day1,
        RangeKey::Day2,
        RangeKey::Day3,
        RangeKey::Yesterday,
        RangeKey::Week1,
        RangeKey::Week2,
        RangeKey::Month1,
        RangeKey::Month3,
        RangeKey::All,
    ] {
        assert_eq!(RangeKey::parse(Some(key.key())), Some(key));
        assert_eq!(
            RangeKey::parse(Some(&format!(" {} ", key.key()))),
            Some(key)
        );
    }
    // Unset, `today` and unknown values all keep the surface default.
    for raw in [
        None,
        Some(""),
        Some("today"),
        Some("72h"),
        Some("14d"),
        Some("2m"),
        Some("0h"),
    ] {
        assert_eq!(RangeKey::parse(raw), None);
    }
    // Each key also round-trips through its canonical spelling.
    assert_eq!(RangeKey::parse(Some("12h")).map(RangeKey::key), Some("12h"));
    assert_eq!(RangeKey::parse(Some("2d")).map(RangeKey::key), Some("2d"));
    assert_eq!(RangeKey::parse(Some("2w")).map(RangeKey::key), Some("2w"));
    assert_eq!(RangeKey::parse(Some("3m")).map(RangeKey::key), Some("3m"));
}

#[tokio::test]
async fn api_home_range_stats_sum_users_and_match_db() {
    let state = test_state();
    let now = crate::time::now();
    state
        .db
        .upsert_events(&[
            test_event(1, "Alpha", now - 3_600, true, 400),
            test_event(2, "Alpha", now - 7_200, false, -100),
            test_event(3, "Beta", now - 2 * 86_400, false, 500),
            test_event(4, "Beta", now - 10 * 86_400, true, 900),
        ])
        .unwrap();

    // The default payload keeps every existing field and adds no range.
    let (status, default) = get_json(state.clone(), "/api/home").await;
    assert_eq!(status, StatusCode::OK);
    assert!(default.get("range").is_none());
    assert!(default.get("range_stats").is_none());
    assert!(default["hours"].is_array());

    let (status, value) = get_json(state.clone(), "/api/home?range=3d").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(value["range"], "3d");
    let stats = &value["range_stats"];
    assert_eq!(stats["key"], "3d");
    let since = stats["since"].as_i64().unwrap();
    let until = stats["until"].as_i64().unwrap();
    assert_eq!(since, until - 3 * 86_400);
    assert!((until - now).abs() <= 5);
    // 30 days back excludes the creation 10 days ago.
    assert_eq!(stats["totals"]["edits"].as_i64(), Some(3));
    assert_eq!(stats["totals"]["articles"].as_i64(), Some(1));
    assert_eq!(stats["totals"]["bytes"].as_i64(), Some(900));
    assert_eq!(stats["totals"]["net"].as_i64(), Some(800));

    let users = stats["users"].as_array().unwrap();
    assert_eq!(users.len(), 2);
    for field in ["edits", "articles", "bytes", "net"] {
        let sum: i64 = users.iter().map(|row| row[field].as_i64().unwrap()).sum();
        assert_eq!(stats["totals"][field].as_i64(), Some(sum), "{field}");
    }

    // The same window read straight from SQLite agrees with the payload.
    let activity = state.db.range_activity(since, until).unwrap();
    assert_eq!(activity.totals.edits, 3);
    assert_eq!(activity.totals.articles, 1);
    assert_eq!(activity.totals.bytes, 900);
    assert_eq!(activity.totals.net, 800);

    // `all` starts at the first stored event, one handler call later.
    let (_, all) = get_json(state.clone(), "/api/home?range=all").await;
    assert_eq!(all["range"], "all");
    assert_eq!(all["range_stats"]["totals"]["edits"].as_i64(), Some(4));
    assert_eq!(
        all["range_stats"]["since"].as_i64(),
        Some(now - 10 * 86_400)
    );

    // `today` and unknown values are the default view, not a window.
    for path in ["/api/home?range=today", "/api/home?range=72h"] {
        let (status, value) = get_json(state.clone(), path).await;
        assert_eq!(status, StatusCode::OK);
        assert!(value.get("range_stats").is_none(), "{path}");
    }
}

#[tokio::test]
async fn api_monitor_exposes_window_counts() {
    let (status, value) = get_json(live_state(), "/api/monitor").await;
    assert_eq!(status, StatusCode::OK);
    let row = &value["rows"][0];
    assert_eq!(row["edits_72h"], 3);
    assert_eq!(row["edits_yesterday"], 1);
}

#[tokio::test]
async fn api_monitor_filters_rows_and_article_counts_by_status() {
    use crate::model::{ArticleRow, ArticleStatus};
    let state = test_state();
    let now = 1_797_000_000;
    state
        .db
        .save_snapshot(&Snapshot {
            generated_at: now,
            source: "replica+api".into(),
            window_end: now,
            participants_total: 2,
            users: vec![test_user("Alpha"), test_user("Beta")],
            articles: vec![
                ArticleRow {
                    page_id: 1,
                    title: "Live".into(),
                    creator: "Alpha".into(),
                    created_ts: now - 60,
                    status: ArticleStatus::Live,
                    ..Default::default()
                },
                ArticleRow {
                    page_id: 2,
                    title: "Redirect".into(),
                    creator: "Alpha".into(),
                    created_ts: now - 120,
                    status: ArticleStatus::Redirected,
                    ..Default::default()
                },
                ArticleRow {
                    page_id: 3,
                    title: "Deleted".into(),
                    creator: "Beta".into(),
                    created_ts: now - 180,
                    status: ArticleStatus::Deleted,
                    ..Default::default()
                },
                ArticleRow {
                    page_id: 4,
                    title: "Live Beta".into(),
                    creator: "Beta".into(),
                    created_ts: now - 240,
                    status: ArticleStatus::Live,
                    ..Default::default()
                },
            ],
            ..Snapshot::default()
        })
        .unwrap();

    let (status, value) = get_json(state.clone(), "/api/monitor?status=redirected").await;
    assert_eq!(status, StatusCode::OK);
    let rows = value["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["name"], "Alpha");
    assert_eq!(rows[0]["articles_total"], 1);
    assert_eq!(rows[0]["articles_1h"], 1);
    assert_eq!(rows[0]["articles_24h"], 1);
    assert_eq!(rows[0]["edits_72h"], 3);

    let (status, value) = get_json(state.clone(), "/api/monitor?status=deleted").await;
    assert_eq!(status, StatusCode::OK);
    let rows = value["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["name"], "Beta");
    assert_eq!(rows[0]["articles_total"], 1);

    let (status, value) = get_json(state.clone(), "/api/monitor?status=live").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(value["rows"].as_array().unwrap().len(), 2);

    let (status, value) = get_json(state, "/api/monitor?status=bogus").await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(value["error"], "bad_request");
}

#[tokio::test]
async fn api_series_reads_stored_events() {
    let state = test_state();
    let now = crate::time::now();
    state
        .db
        .upsert_events(&[crate::model::Event {
            rev_id: 1,
            user: "Alpha".into(),
            ts: now - 30,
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
    let (status, body) = get_with_state(
        state.clone(),
        "/api/series?mode=user&symbol=Alpha&interval=1h&metric=edits",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.contains("\"candles\""));
    assert!(body.contains("\"meta\""));

    // No metric parameter: the server default is created-article candles.
    let (status, body) =
        get_with_state(state, "/api/series?mode=user&symbol=Alpha&interval=1h").await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.contains("\"metric\":\"articles\""));
}

#[tokio::test]
async fn api_series_defaults_stay_valid() {
    let state = test_state();
    let now = crate::time::now();
    state
        .db
        .upsert_events(&[test_event(1, "Alpha", now - 30, true, 1_000)])
        .unwrap();

    let (status, value) = get_json(state, "/api/series").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(value["meta"]["mode"], "user");
    assert_eq!(value["meta"]["interval"], "1m");
    assert_eq!(value["meta"]["metric"], "articles");
    assert_eq!(value["meta"]["symbol"], "");
}

#[tokio::test]
async fn api_series_rejects_unknown_mode_interval_and_metric() {
    let state = test_state();
    for path in [
        "/api/series?mode=bogus",
        "/api/series?interval=3m",
        "/api/series?metric=bogus",
        "/api/series?mode=user&metric=editors",
        "/api/series?mode=index&metric=bogus",
        "/api/series?mode=INDEX",
    ] {
        let (status, headers, body) = get_full(state.clone(), path).await;
        assert_bad_request(status, &headers, &body, path);
    }
}

#[tokio::test]
async fn api_rejects_duplicate_query_parameters_with_json() {
    let state = test_state();
    for path in [
        "/api/series?mode=user&mode=index",
        "/api/series?interval=1h&interval=1d",
        "/api/home?range=1h&range=3d",
        "/api/user?u=Alpha&u=Beta",
    ] {
        let (status, headers, body) = get_full(state.clone(), path).await;
        assert_bad_request(status, &headers, &body, path);
    }
}

#[tokio::test]
async fn api_series_index_ignores_display_symbol_and_shares_cache() {
    let state = test_state();
    let now = crate::time::now();
    state
        .db
        .upsert_events(&[
            test_event(1, "Alpha", now - 60, true, 1_000),
            test_event(2, "Beta", now - 30, false, 500),
        ])
        .unwrap();

    let (status, first) = get_json(
        state.clone(),
        "/api/series?mode=index&symbol=Alpha&interval=1h&metric=articles",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(first["meta"]["symbol"], "");
    assert_eq!(first["meta"]["mode"], "index");
    assert!(!first["candles"].as_array().unwrap().is_empty());

    // A different symbol must reuse the normalized entry: breaking the table
    // would surface a 500 if the second request recomputed instead.
    state.db.conn().execute("DROP TABLE revisions", []).unwrap();
    let (status, second) = get_json(
        state.clone(),
        "/api/series?mode=index&symbol=NotAUser&interval=1h&metric=articles",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(second, first);

    // Another interval is a different entry, so the broken table is visible.
    let (status, _) = get_json(
        state,
        "/api/series?mode=index&symbol=Third&interval=1m&metric=articles",
    )
    .await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
}

#[tokio::test]
async fn api_home_stats_only_returns_just_the_window() {
    let state = test_state();

    let (status, value) = get_json(state.clone(), "/api/home?range=3d&stats_only=1").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(value["range"], "3d");
    assert_eq!(value["range_stats"]["key"], "3d");
    assert!(value.get("users").is_none());
    assert!(value.get("articles").is_none());
    assert!(value.get("hours").is_none());
    assert!(value.get("generated_at").is_some());

    let (status, headers, body) = get_full(state, "/api/home?stats_only=1").await;
    assert_bad_request(status, &headers, &body, "/api/home?stats_only=1");
}

#[tokio::test]
async fn api_series_default_count_is_96_and_explicit_count_caps_it() {
    let state = test_state();
    let now = crate::time::now();
    let to = now - 60;
    let events: Vec<_> = (1..=150)
        .map(|i| test_event(i, "Alpha", to - i * 60, false, 10))
        .collect();
    state.db.upsert_events(&events).unwrap();

    // No `count`: the legacy 96-bucket cap still applies.
    let path = format!("/api/series?mode=index&interval=1m&metric=edits&to={to}");
    let (status, value) = get_json(state.clone(), &path).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(value["candles"].as_array().unwrap().len(), 96);
    assert_eq!(value["meta"]["points"], 96);

    // An explicit count returns exactly that many buckets and ends at `to`.
    let path = format!("{path}&count=5");
    let (status, value) = get_json(state, &path).await;
    assert_eq!(status, StatusCode::OK);
    let candles = value["candles"].as_array().unwrap();
    assert_eq!(candles.len(), 5);
    assert_eq!(candles[4]["time"].as_i64(), Some(to - 60));
}

#[tokio::test]
async fn api_series_future_to_clamps_to_now() {
    let state = test_state();
    let now = crate::time::now();
    state
        .db
        .upsert_events(&[
            test_event(1, "Alpha", now - 30, false, 10),
            // Stored but in the future: only a clamped `to` keeps it out.
            test_event(2, "Alpha", now + 3_600, false, 10),
        ])
        .unwrap();

    let path = format!(
        "/api/series?mode=index&interval=1m&metric=edits&to={}&count=10",
        now + 86_400
    );
    let (status, value) = get_json(state, &path).await;
    assert_eq!(status, StatusCode::OK);
    let volume: f64 = value["volume"]
        .as_array()
        .unwrap()
        .iter()
        .map(|point| point["value"].as_f64().unwrap())
        .sum();
    assert_eq!(volume, 1.0);
    let last = value["candles"].as_array().unwrap().last().unwrap()["time"]
        .as_i64()
        .unwrap();
    assert!(last <= crate::time::now());
    assert!(volume < 2.0);
}

#[tokio::test]
async fn api_series_past_to_excludes_later_events() {
    let state = test_state();
    let now = crate::time::now();
    let to = now - 5 * 3_600;
    state
        .db
        .upsert_events(&[
            test_event(1, "Alpha", to - 120, false, 10),
            // Before `now` but after the requested window end: excluded.
            test_event(2, "Alpha", to + 3_600, false, 10),
        ])
        .unwrap();

    let path = format!("/api/series?mode=index&interval=1h&metric=edits&to={to}&count=10");
    let (status, value) = get_json(state, &path).await;
    assert_eq!(status, StatusCode::OK);
    let volume: f64 = value["volume"]
        .as_array()
        .unwrap()
        .iter()
        .map(|point| point["value"].as_f64().unwrap())
        .sum();
    assert_eq!(volume, 1.0);
    let last = value["candles"].as_array().unwrap().last().unwrap()["time"]
        .as_i64()
        .unwrap();
    assert!(last <= to);
    // `generated_at` is the server clock even when the window ends in the past.
    let generated_at = value["meta"]["generated_at"].as_i64().unwrap();
    assert!(generated_at > to);
    assert!(generated_at >= now - 60);
}

#[tokio::test]
async fn api_series_rejects_invalid_window_parameters() {
    let state = test_state();
    for path in [
        "/api/series?mode=index&to=0",
        "/api/series?mode=index&to=-1",
        "/api/series?mode=index&to=abc",
        "/api/series?mode=index&count=1",
        "/api/series?mode=index&count=2001",
        "/api/series?mode=index&count=abc",
        // An invalid window is a 400 even when the symbol would be empty.
        "/api/series?mode=user&symbol=NoSuchUser&count=1",
        "/api/series?mode=user&symbol=NoSuchUser&to=-5",
    ] {
        let (status, headers, body) = get_full(state.clone(), path).await;
        assert_bad_request(status, &headers, &body, path);
    }
}

#[tokio::test]
async fn api_series_cache_isolates_distinct_counts() {
    let state = test_state();
    let now = crate::time::now();
    let to = now - 3_600;
    state
        .db
        .upsert_events(&[
            test_event(1, "Alpha", to - 60, false, 10),
            test_event(2, "Alpha", to - 3_660, false, 10),
        ])
        .unwrap();

    let path = |count: i64| {
        format!("/api/series?mode=index&interval=1h&metric=edits&to={to}&count={count}")
    };
    let (status, value) = get_json(state.clone(), &path(2)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(value["candles"].as_array().unwrap().len(), 2);

    // A different count must not reuse the cached entry: with the table gone
    // the recompute fails, which the cache would hide.
    state.db.conn().execute("DROP TABLE revisions", []).unwrap();
    let (status, _) = get_json(state.clone(), &path(3)).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);

    // The same count is still served from its own entry.
    let (status, cached) = get_json(state, &path(2)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(cached, value);
}

#[tokio::test]
async fn api_home_users_view_and_user_articles_are_scoped() {
    let state = test_state();
    state
        .db
        .save_snapshot(&Snapshot {
            generated_at: 100,
            source: "replica+api".into(),
            participants_total: 1,
            users: vec![test_user("Alpha")],
            articles: vec![
                crate::model::ArticleRow {
                    page_id: 1,
                    title: "A".into(),
                    creator: "Alpha".into(),
                    created_ts: 10,
                    ..crate::model::ArticleRow::default()
                },
                crate::model::ArticleRow {
                    page_id: 2,
                    title: "B".into(),
                    creator: "Beta".into(),
                    created_ts: 20,
                    ..crate::model::ArticleRow::default()
                },
            ],
            ..Snapshot::default()
        })
        .unwrap();

    let (status, value) = get_json(state.clone(), "/api/home?view=users").await;
    assert_eq!(status, StatusCode::OK);
    let users = value["users"].as_array().unwrap();
    assert_eq!(users.len(), 1);
    assert_eq!(users[0]["name"], "Alpha");
    assert_eq!(users[0]["articles_total"], 1);
    assert_eq!(users[0]["edits_total"], 3);
    assert_eq!(users[0]["edits_today"], 2);
    assert!(users[0].get("wiki_groups").is_none());
    assert!(value.get("articles").is_none());
    assert!(value.get("groups").is_none());
    assert!(value.get("daily").is_none());
    assert!(value.get("hours").is_none());

    let (status, value) = get_json(state.clone(), "/api/home?view=user-articles&u=Alpha").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(value["articles"].as_array().unwrap().len(), 1);
    assert_eq!(value["articles"][0]["creator"], "Alpha");
    assert_eq!(value["articles"][0]["title"], "A");

    let (status, value) = get_json(state, "/api/home?view=bogus").await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(value["error"], "bad_request");
}

#[tokio::test]
async fn api_home_filters_articles_and_users_by_status() {
    use crate::model::{ArticleRow, ArticleStatus};
    let state = test_state();
    state
        .db
        .save_snapshot(&Snapshot {
            generated_at: 100,
            source: "replica+api".into(),
            participants_total: 2,
            users: vec![test_user("Alpha"), test_user("Beta")],
            articles: vec![
                ArticleRow {
                    page_id: 1,
                    title: "Live".into(),
                    creator: "Alpha".into(),
                    created_ts: 10,
                    status: ArticleStatus::Live,
                    ..Default::default()
                },
                ArticleRow {
                    page_id: 2,
                    title: "Redirect".into(),
                    creator: "Alpha".into(),
                    created_ts: 20,
                    status: ArticleStatus::Redirected,
                    ..Default::default()
                },
                ArticleRow {
                    page_id: 3,
                    title: "Deleted".into(),
                    creator: "Beta".into(),
                    created_ts: 30,
                    status: ArticleStatus::Deleted,
                    ..Default::default()
                },
            ],
            ..Snapshot::default()
        })
        .unwrap();

    let (status, value) = get_json(state.clone(), "/api/home?view=users&status=redirected").await;
    assert_eq!(status, StatusCode::OK);
    let users = value["users"].as_array().unwrap();
    assert_eq!(users[0]["articles_total"], 1);
    assert_eq!(users[1]["articles_total"], 0);

    let (status, value) = get_json(
        state.clone(),
        "/api/home?view=user-articles&u=Alpha&status=redirected",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let articles = value["articles"].as_array().unwrap();
    assert_eq!(articles.len(), 1);
    assert_eq!(articles[0]["title"], "Redirect");
    assert_eq!(articles[0]["status"], "redirected");

    let (status, value) = get_json(state.clone(), "/api/home?status=deleted").await;
    assert_eq!(status, StatusCode::OK);
    let articles = value["articles"].as_array().unwrap();
    assert_eq!(articles.len(), 1);
    assert_eq!(articles[0]["title"], "Deleted");
    assert_eq!(value["article_status_counts"]["all"], 3);
    assert_eq!(value["article_status_counts"]["deleted"], 1);
    assert_eq!(value["article_status_counts"]["redirected"], 1);
    assert_eq!(value["article_status_counts"]["live"], 1);

    let (status, value) = get_json(state.clone(), "/api/user?u=Alpha&status=redirected").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(value["articles_total"], 1);

    let (status, value) = get_json(state, "/api/home?status=bogus").await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(value["error"], "bad_request");
}
