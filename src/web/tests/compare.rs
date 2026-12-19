use super::super::AppState;
use super::support::{get_full, get_with_state, live_state, test_state, test_user};
use crate::model::Snapshot;
use axum::http::{header, StatusCode};

/// Two accepted participants with distinct totals, gaps, last edits and
/// article refs (Beta's name lowercased in its article to exercise the
/// case-insensitive creator match).
fn compare_state() -> AppState {
    let state = test_state();
    let mut alpha = test_user("Alpha");
    alpha.last_ts = Some(1_000);
    let mut beta = test_user("Beta");
    beta.edits_total = 10;
    beta.articles_total = 2;
    beta.bytes_total = 900;
    beta.avg_gap_s = Some(3_600);
    beta.last_ts = Some(5_000);
    let articles = vec![
        crate::model::ArticleRow {
            page_id: 1,
            title: "مقالة ألفا".into(),
            creator: "Alpha".into(),
            refs: Some(4),
            ..Default::default()
        },
        crate::model::ArticleRow {
            page_id: 2,
            title: "مقالة بيتا".into(),
            creator: "beta".into(),
            refs: Some(2),
            ..Default::default()
        },
    ];
    let snapshot = Snapshot {
        generated_at: 1_000,
        source: "replica+api".into(),
        window_end: 2_000,
        participants_total: 2,
        accepted_total: 2,
        users: vec![alpha, beta],
        articles,
        ..Snapshot::default()
    };
    state.db.save_snapshot(&snapshot).unwrap();
    state
}

#[tokio::test]
async fn compare_page_renders_with_defaults() {
    let (status, html) = get_with_state(compare_state(), "/compare").await;
    assert_eq!(status, StatusCode::OK);
    // First two accepted participants, stock defaults for metric/interval.
    assert!(html.contains("data-mode=\"user\""));
    assert!(html.contains("data-a=\"Alpha\""));
    assert!(html.contains("data-b=\"Beta\""));
    assert!(html.contains("data-metric=\"articles\""));
    assert!(html.contains("data-interval=\"5m\""));
    assert!(html.contains("data-status=\"all\""));
    assert!(html.contains("id=\"compare-status-select\""));
    assert!(!html.contains("data-insufficient=\"true\""));
    // Nav link is present on every page, and this page keeps its own tab.
    assert!(html.contains("href=\"/compare\""));
    assert!(html.contains(">مقارنة</a>"));
    assert!(html.contains("lightweight-charts@4.2.0"));
    assert!(html.contains("id=\"compare-chart\""));
    assert!(html.contains("id=\"series-summary\""));
    // Snapshot rows: refs are summed case-insensitively (4 and 2), delta is b-a.
    assert!(html.contains("ملخص المشاركين"));
    assert!(html.contains(">المراجع</th>"));
    assert!(html.contains(">4</td>"));
    assert!(html.contains("class=\"num down\">\u{200e}-2</td>"));
    assert!(html.contains("متوسط الفاصل بين التعديلات"));
    assert!(html.contains(">1 س</td>"));
}

#[tokio::test]
async fn compare_page_canonicalizes_unknown_sides() {
    // Unknown names never reach the rendered selection: both fall back to
    // the server defaults.
    let (status, html) = get_with_state(compare_state(), "/compare?a=ghost&b=ghost").await;
    assert_eq!(status, StatusCode::OK);
    assert!(html.contains("data-a=\"Alpha\""));
    assert!(html.contains("data-b=\"Beta\""));
    assert!(!html.contains("data-a=\"ghost\""));
    assert!(!html.contains("data-b=\"ghost\""));

    // The same symbol on both sides is impossible: the pair swaps instead.
    let (_, same) = get_with_state(compare_state(), "/compare?a=Beta&b=Beta").await;
    assert!(same.contains("data-a=\"Beta\""));
    assert!(same.contains("data-b=\"Alpha\""));

    // Names are matched case-insensitively and m/i survive canonicalization.
    let (_, loose) = get_with_state(compare_state(), "/compare?a=alpha&b=BETA&m=bytes&i=1h").await;
    assert!(loose.contains("data-a=\"Alpha\""));
    assert!(loose.contains("data-b=\"Beta\""));
    assert!(loose.contains("data-metric=\"bytes\""));
    assert!(loose.contains("data-interval=\"1h\""));

    // The article-status filter is echoed and carried by picker/swap links.
    let (_, filtered) = get_with_state(compare_state(), "/compare?status=redirected").await;
    assert!(filtered.contains("data-status=\"redirected\""));
    assert!(filtered.contains("value=\"redirected\" selected"));
    assert!(filtered.contains("&#38;status=redirected"));

    // Index mode defaults to the first two indices and has no user metric tabs.
    let (status, indices) = get_with_state(compare_state(), "/compare?mode=index").await;
    assert_eq!(status, StatusCode::OK);
    assert!(indices.contains("data-mode=\"index\""));
    assert!(indices.contains("data-a=\"articles\""));
    assert!(indices.contains("data-b=\"edits\""));
    assert!(indices.contains(">إنشاء المقالات</a>"));
    assert!(!indices.contains("id=\"metric-tabs\""));
}

#[tokio::test]
async fn compare_page_renders_english_locale() {
    let (status, headers, body) = get_full(live_state(), "/compare?lang=en").await;
    assert_eq!(status, StatusCode::OK);
    let set_cookie = headers
        .get(header::SET_COOKIE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    assert!(set_cookie.contains("lang=en"));
    assert!(body.contains(r#"<html lang="en" dir="ltr">"#));
    assert!(body.contains("Compare"));
}

#[tokio::test]
async fn compare_page_renders_french_locale() {
    let (status, headers, body) = get_full(live_state(), "/compare?lang=fr").await;
    assert_eq!(status, StatusCode::OK);
    let set_cookie = headers
        .get(header::SET_COOKIE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    assert!(set_cookie.contains("lang=fr"));
    assert!(body.contains(r#"<html lang="fr" dir="ltr">"#));
}

#[tokio::test]
async fn compare_page_renders_german_locale() {
    let (status, headers, body) = get_full(live_state(), "/compare?lang=de").await;
    assert_eq!(status, StatusCode::OK);
    let set_cookie = headers
        .get(header::SET_COOKIE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    assert!(set_cookie.contains("lang=de"));
    assert!(body.contains(r#"<html lang="de" dir="ltr">"#));
}
