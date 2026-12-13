use super::super::meta::STATUS_STALE_AFTER_S;
use super::super::router;
use super::support::{get_html, get_json, get_with_state, test_state};
use crate::model::Snapshot;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use tower::ServiceExt;

#[tokio::test]
async fn api_status_without_snapshot_is_stale() {
    let (status, json) = get_json(test_state(), "/api/status").await;
    assert_eq!(status, StatusCode::OK);
    assert!(json["now"].as_i64().unwrap() > 0);
    assert!(json["generated_at"].is_null());
    assert!(json["age_s"].is_null());
    assert_eq!(json["stale"].as_bool(), Some(true));
    assert_eq!(json["articles_total"].as_i64(), Some(0));
    assert_eq!(json["participants_total"].as_i64(), Some(0));
    assert!(json["schema_version"]
        .as_str()
        .is_some_and(|version| !version.is_empty()));
    assert!(json["refresh"].is_null());
}

#[tokio::test]
async fn api_status_marks_a_snapshot_stale_after_five_minutes() {
    let state = test_state();
    let fresh = Snapshot {
        generated_at: crate::time::now() - 60,
        source: "replica+api".into(),
        participants_total: 7,
        articles: (0..3).map(|_| Default::default()).collect(),
        ..Snapshot::default()
    };
    state.db.save_snapshot(&fresh).unwrap();

    let (status, json) = get_json(state.clone(), "/api/status").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json["generated_at"].as_i64(), Some(fresh.generated_at));
    let age = json["age_s"].as_i64().unwrap();
    assert!((55..=70).contains(&age), "unexpected age {age}");
    assert_eq!(json["stale"].as_bool(), Some(false));
    assert_eq!(json["participants_total"].as_i64(), Some(7));
    assert_eq!(json["articles_total"].as_i64(), Some(3));

    let old = Snapshot {
        generated_at: crate::time::now() - STATUS_STALE_AFTER_S - 1,
        ..fresh
    };
    state.db.save_snapshot(&old).unwrap();
    state.cache.expire_revalidation();

    let (_, json) = get_json(state, "/api/status").await;
    let age = json["age_s"].as_i64().unwrap();
    assert!(age >= STATUS_STALE_AFTER_S, "unexpected age {age}");
    assert_eq!(json["stale"].as_bool(), Some(true));
}

#[tokio::test]
async fn api_status_reports_the_last_refresh_run_without_its_detail() {
    let state = test_state();
    let started = crate::time::now() - 42;
    state
        .db
        .record_refresh_run(started, "ok", "replica+api", "participants=7")
        .unwrap();
    let (status, json) = get_json(state, "/api/status").await;
    assert_eq!(status, StatusCode::OK);
    let run = &json["refresh"];
    assert_eq!(run["status"].as_str(), Some("ok"));
    let finished = run["finished_at"].as_i64().unwrap();
    let duration = run["duration_s"].as_i64().unwrap();
    assert!(finished >= started, "finished before started");
    assert!(
        (42..=45).contains(&duration),
        "unexpected duration {duration}"
    );
    assert!(!json.to_string().contains("participants=7"));
}

#[tokio::test]
async fn status_page_renders_the_empty_state() {
    let (status, html) = get_html("/status").await;
    assert_eq!(status, StatusCode::OK);
    assert!(html.contains("lang=\"ar\""));
    assert!(html.contains("dir=\"rtl\""));
    assert!(html.contains("<title>حالة النظام</title>"));
    assert!(html.contains("بانتظار أول تحديث"));
    assert!(html.contains("href=\"/healthz\""));
    assert!(html.contains("إصدار المخطط"));
    assert!(html.contains("id=\"status-countdown\""));
    assert!(
        !html.contains("class=\"tab active\""),
        "status must stay out of the main nav"
    );
}

#[tokio::test]
async fn status_page_shows_fresh_counts_and_the_last_failed_run() {
    let state = test_state();
    let snapshot = Snapshot {
        generated_at: crate::time::now() - 30,
        source: "replica+api".into(),
        participants_total: 9,
        articles: (0..4).map(|_| Default::default()).collect(),
        ..Snapshot::default()
    };
    state.db.save_snapshot(&snapshot).unwrap();
    state
        .db
        .record_refresh_run(crate::time::now() - 12, "error", "replica+api", "boom")
        .unwrap();

    let (status, html) = get_with_state(state, "/status").await;
    assert_eq!(status, StatusCode::OK);
    assert!(html.contains("بيانات حديثة"));
    assert!(html.contains("id=\"status-participants\">9<"));
    assert!(html.contains("id=\"status-articles\">4<"));
    assert!(html.contains("status-badge error"));
    assert!(html.contains("فاشل"));
}

#[tokio::test]
async fn status_routes_are_head_safe() {
    for path in ["/status", "/api/status"] {
        let res = router(test_state())
            .oneshot(Request::head(path).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK, "{path}");
        let body = axum::body::to_bytes(res.into_body(), 64 * 1024)
            .await
            .unwrap();
        assert!(body.is_empty(), "{path}");
    }
}

#[tokio::test]
async fn status_is_not_in_the_main_nav_and_existing_routes_still_work() {
    let (status, html) = get_html("/overview").await;
    assert_eq!(status, StatusCode::OK);
    let nav_start = html.find("<nav class=\"tabs\"").expect("tabs nav");
    let nav_end = html[nav_start..].find("</nav>").expect("tabs nav end") + nav_start;
    assert!(!html[nav_start..nav_end].contains("href=\"/status\""));
    assert!(html.contains("<a class=\"footer-status\" href=\"/status\">حالة النظام</a>"));
    for path in ["/monitor", "/articles", "/healthz", "/api/meta"] {
        let (status, _) = get_html(path).await;
        assert_eq!(status, StatusCode::OK, "{path}");
    }
}
