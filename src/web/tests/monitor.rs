use super::support::{get_full, get_html, live_state};
use axum::http::{header, StatusCode};

#[tokio::test]
async fn monitor_page_renders_with_tabs() {
    let (status, html) = get_html("/monitor").await;
    assert_eq!(status, StatusCode::OK);
    assert!(html.contains("مراقبة المسابقة"));
    assert!(html.contains(">التعديلات</th>"));
    assert!(html.contains(">المقالات</th>"));
    assert!(html.contains("منذ البداية"));
    assert!(html.contains("المتوسط المتحرك"));
    assert!(html.contains("id=\"m-search\""));
    assert!(html.contains("id=\"m-status\""));
    assert!(html.contains("حالة المقالات"));
    assert!(html.contains("href=\"/overview\""));
}

#[tokio::test]
async fn monitor_page_renders_english_locale() {
    let (status, headers, body) = get_full(live_state(), "/monitor?lang=en").await;
    assert_eq!(status, StatusCode::OK);
    let set_cookie = headers
        .get(header::SET_COOKIE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    assert!(set_cookie.contains("lang=en"));
    assert!(body.contains(r#"<html lang="en" dir="ltr">"#));
    assert!(body.contains("Competition monitor"));
}

#[tokio::test]
async fn monitor_page_renders_french_locale() {
    let (status, headers, body) = get_full(live_state(), "/monitor?lang=fr").await;
    assert_eq!(status, StatusCode::OK);
    let set_cookie = headers
        .get(header::SET_COOKIE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    assert!(set_cookie.contains("lang=fr"));
    assert!(body.contains(r#"<html lang="fr" dir="ltr">"#));
}

#[tokio::test]
async fn monitor_page_renders_german_locale() {
    let (status, headers, body) = get_full(live_state(), "/monitor?lang=de").await;
    assert_eq!(status, StatusCode::OK);
    let set_cookie = headers
        .get(header::SET_COOKIE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    assert!(set_cookie.contains("lang=de"));
    assert!(body.contains(r#"<html lang="de" dir="ltr">"#));
}
