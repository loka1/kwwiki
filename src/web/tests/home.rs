use super::support::{
    get_full, get_html, get_with_state, live_state, state_with_articles, test_state,
};
use crate::model::Snapshot;
use axum::http::{header, StatusCode};

#[tokio::test]
async fn home_renders_content_and_tabs() {
    let (status, html) = get_with_state(live_state(), "/overview").await;
    assert_eq!(status, StatusCode::OK);

    assert!(html.contains("lang=\"ar\""));
    assert!(html.contains("dir=\"rtl\""));
    assert!(html.contains("Alpha"));
    assert!(html.contains("3 تعديلات"));
    assert!(html.contains("تُحدَّث الأرقام كل خمس دقائق"));
    assert!(html.contains("نشاط المسابقة اليومي"));
    assert!(html.contains("نشاط الساعة"));
    assert!(html.contains("id=\"activity-chart\""));
    assert!(html.contains("id=\"activity-data-body\""));
    assert!(html.contains("جودة المقالات"));
    assert!(html.contains("أحدث المقالات المنشأة"));
    assert!(html.contains("الأكثر إضافة للبايتات"));
    assert!(html.contains("rank-bytes"));

    assert!(html.contains("نظرة عامة"));
    assert!(html.contains("href=\"/monitor\""));
    assert!(html.contains("خريطة الحرارة"));
    assert!(html.contains("نبض المجموعات"));
    assert!(html.contains("مشاركة المستخدمين"));
    assert!(html.contains("أكثر المنشئين للمقالات"));
    assert!(html.contains("أكثر المحررين تعديلًا"));
    assert!(html.contains("الأكثر نشاطًا اليوم"));
    assert!(html.contains("أقسام الموقع"));
    assert!(html.contains("href=\"/indices\""));
    assert!(html.contains("مقالات منشأة"));
    assert!(html.contains("كل المستخدمين"));
    assert!(html.contains("حسب القواعد"));
    assert!(html.contains("حجم نسبي"));
    assert!(html.contains("type=\"checkbox\""));
    assert!(html.contains("apexcharts@4"));
    assert!(html.contains("id=\"overview-status\""));
    assert!(html.contains("حالة المقالات"));
    assert!(!html.contains("heat-download"));
    // Language switcher is present (multi-language UI contract).
    assert!(html.contains("lang-switcher"));
    assert!(html.contains("?lang=en"));
    // Theme switcher is present with all four options and dark default.
    assert!(html.contains("theme-switcher"));
    assert!(html.contains("kwwiki.theme"));
    assert!(html.contains("data-theme-option=\"dark\" aria-pressed=\"true\""));
    assert!(html.contains("data-theme-option=\"light\""));
    assert!(html.contains("data-theme-option=\"sepia\""));
    assert!(html.contains("data-theme-option=\"contrast\""));
    assert!(html.contains("id=\"meta-theme-color\""));

    #[cfg(debug_assertions)]
    assert!(html.contains("/__dev/version"));
}

#[tokio::test]
async fn overview_status_filter_echoes_the_selected_state() {
    let (status, html) = get_with_state(live_state(), "/overview?status=deleted").await;
    assert_eq!(status, StatusCode::OK);
    assert!(html.contains("value=\"deleted\" selected"));
    assert!(html.contains("value=\"redirected\""));
    // Unknown status falls back to the default option.
    let (status, html) = get_with_state(live_state(), "/overview?status=bogus").await;
    assert_eq!(status, StatusCode::OK);
    assert!(html.contains("value=\"all\" selected"));
}

#[tokio::test]
async fn home_without_snapshot_shows_placeholders() {
    let (status, html) = get_html("/overview").await;
    assert_eq!(status, StatusCode::OK);
    assert!(html.contains("بانتظار أول تحديث"));
    assert!(html.contains("—"));
    assert!(!html.contains("8,540"));
}

#[tokio::test]
async fn shell_renders_snapshot_status() {
    // No snapshot: waiting text, no update line, no chip.
    let (status, html) = get_html("/").await;
    assert_eq!(status, StatusCode::OK);
    assert!(html.contains("id=\"meta-wait\">بانتظار أول تحديث"));
    assert!(html.contains("id=\"meta-updated\" hidden"));
    assert!(html.contains("id=\"meta-chip\" hidden"));
    assert!(html.contains(
        "id=\"meta-countdown\" data-generated-at=\"0\" data-has-snapshot=\"false\">بانتظار أول تحديث"
    ));

    // An old snapshot shows its time and source, plus the warning chip; its
    // countdown is already overdue.
    let (status, html) = get_with_state(state_with_articles(1), "/monitor").await;
    assert_eq!(status, StatusCode::OK);
    assert!(html.contains("آخر تحديث: <span class=\"meta-time\" id=\"meta-time\" dir=\"ltr\">1970-01-01T00:16:40Z</span>"));
    assert!(html.contains(
        "المصدر: <span id=\"meta-source\">قاعدة بيانات المسابقة وواجهة ويكيبيديا</span>"
    ));
    assert!(html.contains("id=\"meta-chip\">بيانات قديمة"));
    assert!(html.contains("id=\"meta-wait\" hidden"));
    assert!(html.contains(
        "id=\"meta-countdown\" data-generated-at=\"1000\" data-has-snapshot=\"true\">جارٍ التحديث…"
    ));

    // A fresh snapshot keeps the chip out of the page.
    let state = test_state();
    state
        .db
        .save_snapshot(&Snapshot {
            generated_at: crate::time::now(),
            source: "replica+api".into(),
            ..Snapshot::default()
        })
        .unwrap();
    let (status, html) = get_with_state(state, "/articles").await;
    assert_eq!(status, StatusCode::OK);
    assert!(html.contains("id=\"meta-chip\" hidden"));
    assert!(html.contains("id=\"meta-updated\">"));
    assert!(html.contains("data-has-snapshot=\"true\">التحديث القادم بعد 0"));
}

#[tokio::test]
async fn contests_index_lists_competitions_and_a_disabled_add_button() {
    let (status, html) = get_html("/").await;
    assert_eq!(status, StatusCode::OK);

    assert!(html.contains("aria-labelledby=\"contests-title\""));
    assert!(html.contains("<h1 id=\"contests-title\">المسابقات</h1>"));
    assert!(html.contains("مسابقة ويكيبيديا العربية الكبرى"));
    assert!(html.contains("10 ديسمبر 2026 – 30 يناير 2027"));
    assert!(html.contains(">نشطة<"));
    assert!(html.contains("class=\"contest-card\" href=\"/overview\""));
    assert!(!html.contains("class=\"contest-pages\""));
    assert!(html.contains("id=\"contest-new-hint\""));
    assert!(html.contains("disabled aria-describedby=\"contest-new-hint\""));
    assert!(html.contains("https://ar.wikipedia.org/wiki/مستخدم:لوقا"));
    assert!(!html.contains("class=\"tabs\""));

    let (status, html) = get_html("/overview").await;
    assert_eq!(status, StatusCode::OK);
    assert!(html.contains("id=\"activity-chart\""));
    assert!(!html.contains("class=\"contests\""));
    assert!(html.contains("class=\"tab active\" href=\"/overview\" aria-current=\"page\""));
}

#[tokio::test]
async fn contests_page_renders_english_locale() {
    let (status, headers, body) = get_full(live_state(), "/?lang=en").await;
    assert_eq!(status, StatusCode::OK);
    let set_cookie = headers
        .get(header::SET_COOKIE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    assert!(set_cookie.contains("lang=en"));
    assert!(body.contains(r#"<html lang="en" dir="ltr">"#));
    assert!(body.contains("Contests"));
}

#[tokio::test]
async fn overview_page_renders_english_locale() {
    let (status, headers, body) = get_full(live_state(), "/overview?lang=en").await;
    assert_eq!(status, StatusCode::OK);
    let set_cookie = headers
        .get(header::SET_COOKIE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    assert!(set_cookie.contains("lang=en"));
    assert!(body.contains(r#"<html lang="en" dir="ltr">"#));
    assert!(body.contains("Overview"));
}

#[tokio::test]
async fn overview_page_renders_french_locale() {
    let (status, headers, body) = get_full(live_state(), "/overview?lang=fr").await;
    assert_eq!(status, StatusCode::OK);
    let set_cookie = headers
        .get(header::SET_COOKIE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    assert!(set_cookie.contains("lang=fr"));
    assert!(body.contains(r#"<html lang="fr" dir="ltr">"#));
    assert!(body.contains("Vue d’ensemble"));
}

#[tokio::test]
async fn overview_page_renders_german_locale() {
    let (status, headers, body) = get_full(live_state(), "/overview?lang=de").await;
    assert_eq!(status, StatusCode::OK);
    let set_cookie = headers
        .get(header::SET_COOKIE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    assert!(set_cookie.contains("lang=de"));
    assert!(body.contains(r#"<html lang="de" dir="ltr">"#));
    assert!(body.contains("Übersicht"));
}

#[tokio::test]
async fn contests_page_renders_french_locale() {
    let (status, headers, body) = get_full(live_state(), "/?lang=fr").await;
    assert_eq!(status, StatusCode::OK);
    let set_cookie = headers
        .get(header::SET_COOKIE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    assert!(set_cookie.contains("lang=fr"));
    assert!(body.contains(r#"<html lang="fr" dir="ltr">"#));
}

#[tokio::test]
async fn contests_page_renders_german_locale() {
    let (status, headers, body) = get_full(live_state(), "/?lang=de").await;
    assert_eq!(status, StatusCode::OK);
    let set_cookie = headers
        .get(header::SET_COOKIE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    assert!(set_cookie.contains("lang=de"));
    assert!(body.contains(r#"<html lang="de" dir="ltr">"#));
}
