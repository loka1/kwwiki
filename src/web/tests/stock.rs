use super::support::{get_with_state, live_state};
use axum::http::StatusCode;

#[tokio::test]
async fn stock_pages_render() {
    let (status, users) = get_with_state(live_state(), "/users").await;
    assert_eq!(status, StatusCode::OK);
    assert!(users.contains("data-mode=\"user\""));
    assert!(users.contains("Alpha"));
    assert!(users.contains("lightweight-charts@4.2.0"));
    assert!(users.contains("id=\"candle-chart\""));
    assert!(users.contains("SMA 9"));
    assert!(users.contains("تعديلات/مقالة"));
    assert!(users.contains("البايتات المضافة"));
    assert!(users.contains("id=\"stock-filter\""));
    assert!(users.contains("id=\"article-status-select\""));
    assert!(users.contains("value=\"all\" selected"));
    assert!(users.contains("متوسط الفاصل بين التعديلات"));

    let (status, indices) = get_with_state(live_state(), "/indices").await;
    assert_eq!(status, StatusCode::OK);
    assert!(indices.contains("data-mode=\"index\""));
    assert!(indices.contains("إنشاء المقالات"));
    assert!(indices.contains("حجم الإضافات"));
    assert!(indices.contains("مقالات لكل مساهم"));
    assert!(indices.contains("data-key=\"bytes\""));
    assert!(indices.contains("مساهمون جدد"));
    assert!(indices.contains("data-key=\"newEditors\""));
    assert!(indices.contains("id=\"article-status-select\""));

    let (status, redirected) =
        get_with_state(live_state(), "/indices?u=articles&status=redirected").await;
    assert_eq!(status, StatusCode::OK);
    assert!(redirected.contains("value=\"redirected\" selected"));
}
