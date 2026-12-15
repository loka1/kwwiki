use super::support::get_html;
use axum::http::StatusCode;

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
