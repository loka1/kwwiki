use super::super::{router, AppState, SnapshotCache};
use crate::model::{ArticleStatus, Snapshot, UserRow};
use axum::body::Body;
use axum::http::{Request, StatusCode};
use tower::ServiceExt;

pub(super) fn test_state() -> AppState {
    let db = crate::db::Db::in_memory().unwrap();
    let cache = SnapshotCache::new(&db);
    AppState { db, cache }
}

pub(super) fn test_user(name: &str) -> UserRow {
    UserRow {
        name: name.into(),
        status: "مقبول".into(),
        group: "accepted".into(),
        registered: String::new(),
        editcount: 0,
        bot: false,
        admin: false,
        reviewer: false,
        wiki_groups: Vec::new(),
        edits_total: 3,
        articles_total: 1,
        bytes_total: 300,
        net_total: 300,
        edits_today: 2,
        articles_today: 1,
        bytes_today: 200,
        net_today: 200,
        edits_yesterday: 1,
        articles_yesterday: 0,
        bytes_yesterday: 100,
        net_yesterday: 100,
        edits_1h: 0,
        edits_6h: 0,
        edits_24h: 2,
        edits_72h: 3,
        edits_7d: 3,
        edits_month: 3,
        edits_prev_24h: 1,
        articles_1h: 0,
        articles_6h: 0,
        articles_24h: 1,
        articles_7d: 1,
        first_ts: Some(1),
        last_ts: Some(2),
        avg_gap_s: Some(1),
        avg_article_gap_s: None,
        moving_7d: 0.4,
        change_24h: 100,
        share_24h: 100,
    }
}

pub(super) fn live_state() -> AppState {
    state_with_articles(12)
}

pub(super) fn test_event(
    rev_id: i64,
    user: &str,
    ts: i64,
    creation: bool,
    delta: i64,
) -> crate::model::Event {
    crate::model::Event {
        rev_id,
        user: user.into(),
        ts,
        page_id: 10,
        title: "t".into(),
        parent_id: 0,
        size: 0,
        prev_size: 0,
        delta,
        creation,
        minor: false,
    }
}

pub(super) fn state_with_articles(count: usize) -> AppState {
    let state = test_state();
    let articles = (0..count as i64)
        .map(|i| crate::model::ArticleRow {
            page_id: 100 + i,
            title: format!("مقالة رقم {i}"),
            creator: "Alpha".into(),
            created_ts: 1_000 - i,
            created: "2026-12-11".into(),
            bytes: 4_000 + i,
            edits: 1,
            refs: Some(3),
            ..Default::default()
        })
        .collect();
    let snapshot = Snapshot {
        generated_at: 1_000,
        source: "replica+api".into(),
        window_start: 0,
        window_end: 2_000,
        participants_total: 1,
        accepted_total: 1,
        new_total: 0,
        users: vec![test_user("Alpha")],
        articles,
        daily: vec![crate::model::DailyRow {
            day: "2026-12-11".into(),
            edits: 3,
            articles: 1,
            editors: 1,
            bytes: 300,
        }],
        daily_top: Vec::new(),
        groups: Vec::new(),
    };
    state.db.save_snapshot(&snapshot).unwrap();
    state
}

/// Four articles that differ in creator, creation time, size and refs.
pub(super) fn seeded_articles_state() -> AppState {
    let state = test_state();
    let articles = vec![
        crate::model::ArticleRow {
            page_id: 1,
            title: "مقدمة ألفا".into(),
            creator: "Gamma".into(),
            created_ts: 300,
            created: "2026-12-11".into(),
            bytes: 100,
            edits: 2,
            refs: Some(1),
            langlinks: Some(41),
            images: Some(13),
            categories: Some(27),
            infobox: Some(true),
            prev_gap_s: None,
            status: ArticleStatus::Live,
        },
        crate::model::ArticleRow {
            page_id: 2,
            title: "كتاب باءا".into(),
            creator: "Alpha".into(),
            created_ts: 100,
            created: "2026-12-10".into(),
            bytes: 900,
            edits: 5,
            refs: Some(10),
            langlinks: Some(3),
            images: None,
            categories: Some(2),
            infobox: Some(false),
            prev_gap_s: Some(1_800),
            status: ArticleStatus::Redirected,
        },
        crate::model::ArticleRow {
            page_id: 3,
            title: "صفحة جيما".into(),
            creator: "Beta".into(),
            created_ts: 200,
            created: "2026-12-11".into(),
            bytes: 500,
            edits: 3,
            refs: None,
            langlinks: None,
            images: None,
            categories: None,
            infobox: None,
            prev_gap_s: Some(7_200),
            status: ArticleStatus::Deleted,
        },
        crate::model::ArticleRow {
            page_id: 4,
            title: "قسم دالتا".into(),
            creator: "alpha".into(),
            created_ts: 400,
            created: "2026-12-12".into(),
            bytes: 700,
            edits: 1,
            refs: Some(5),
            langlinks: Some(2),
            images: Some(5),
            categories: None,
            infobox: Some(true),
            prev_gap_s: Some(90_000),
            status: ArticleStatus::Live,
        },
    ];
    let snapshot = Snapshot {
        generated_at: 1_000,
        source: "replica+api".into(),
        window_start: 0,
        window_end: 2_000,
        participants_total: 4,
        accepted_total: 4,
        new_total: 0,
        users: vec![test_user("Alpha")],
        articles,
        daily: Vec::new(),
        daily_top: Vec::new(),
        groups: Vec::new(),
    };
    state.db.save_snapshot(&snapshot).unwrap();
    state
}

/// 150 articles whose quality metadata alternates: even positions carry
/// every marker, odd positions carry none (langlinks is an explicit 0).
pub(super) fn quality_articles_state() -> AppState {
    let state = test_state();
    let articles = (0..150)
        .map(|i| {
            let even = i % 2 == 0;
            crate::model::ArticleRow {
                page_id: 500 + i,
                title: format!("مقالة جودة {i}"),
                creator: "Alpha".into(),
                created_ts: 10_000 - i,
                created: "2026-12-11".into(),
                bytes: 1_000 + i,
                edits: 1,
                refs: even.then_some(2),
                langlinks: even.then_some(2),
                images: even.then_some(4),
                categories: even.then_some(3),
                infobox: Some(even),
                prev_gap_s: None,
                status: ArticleStatus::Live,
            }
        })
        .collect();
    let snapshot = Snapshot {
        generated_at: 1_000,
        source: "replica+api".into(),
        window_start: 0,
        window_end: 2_000,
        participants_total: 1,
        accepted_total: 1,
        new_total: 0,
        users: vec![test_user("Alpha")],
        articles,
        daily: Vec::new(),
        daily_top: Vec::new(),
        groups: Vec::new(),
    };
    state.db.save_snapshot(&snapshot).unwrap();
    state
}

pub(super) fn position(html: &str, needle: &str) -> usize {
    html.find(needle)
        .unwrap_or_else(|| panic!("missing {needle:?} in page"))
}

/// The `<tr>` that carries an article title, so per-row cells can be
/// asserted without depending on other rows.
pub(super) fn article_row<'a>(html: &'a str, title: &str) -> &'a str {
    let start = position(html, title);
    let end = start + html[start..].find("</tr>").expect("row closes");
    &html[start..end]
}

pub(super) async fn get_html(path: &str) -> (StatusCode, String) {
    let res = router(test_state())
        .oneshot(Request::get(path).body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = res.status();
    let body = axum::body::to_bytes(res.into_body(), 512 * 1024)
        .await
        .unwrap();
    (status, String::from_utf8(body.to_vec()).unwrap())
}

pub(super) async fn get_with_state(state: AppState, path: &str) -> (StatusCode, String) {
    let res = router(state)
        .oneshot(Request::get(path).body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = res.status();
    let body = axum::body::to_bytes(res.into_body(), 512 * 1024)
        .await
        .unwrap();
    (status, String::from_utf8(body.to_vec()).unwrap())
}

pub(super) async fn get_json(state: AppState, path: &str) -> (StatusCode, serde_json::Value) {
    let (status, body) = get_with_state(state, path).await;
    let json = serde_json::from_str(&body).expect("endpoint must return JSON");
    (status, json)
}

/// Full response so export tests can assert headers as well as the body.
pub(super) async fn get_full(
    state: AppState,
    path: &str,
) -> (StatusCode, axum::http::HeaderMap, String) {
    let res = router(state)
        .oneshot(Request::get(path).body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = res.status();
    let headers = res.headers().clone();
    let body = axum::body::to_bytes(res.into_body(), 4 * 1024 * 1024)
        .await
        .unwrap();
    (status, headers, String::from_utf8(body.to_vec()).unwrap())
}
