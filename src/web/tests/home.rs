use super::support::{get_html, get_with_state, live_state, state_with_articles, test_state};
use crate::model::Snapshot;
use axum::http::StatusCode;

#[tokio::test]
async fn home_renders_content_and_tabs() {
    let (status, html) = get_with_state(live_state(), "/").await;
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
    assert!(!html.contains("heat-download"));
    assert!(!html.contains("?lang="));

    #[cfg(debug_assertions)]
    assert!(html.contains("/__dev/version"));
}

#[tokio::test]
async fn home_without_snapshot_shows_placeholders() {
    let (status, html) = get_html("/").await;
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
async fn home_renders_contest_registry_and_disabled_add_card() {
    let (status, html) = get_html("/").await;
    assert_eq!(status, StatusCode::OK);

    let panel_start = html.find("class=\"contests\"").expect("contests panel");
    let panel_end = html[panel_start..]
        .find("</section>")
        .map(|offset| panel_start + offset)
        .expect("contests panel end");
    let panel = &html[panel_start..panel_end];

    assert!(panel.contains("aria-labelledby=\"contests-title\""));
    assert!(panel.contains("مسابقة ويكيبيديا العربية الكبرى"));
    assert!(panel.contains("10 ديسمبر 2026 – 30 يناير 2027"));
    assert!(panel.contains(">نشطة<"));
    assert!(panel.contains("class=\"contest-pages\""));
    for href in [
        "/",
        "/monitor",
        "/articles",
        "/users",
        "/indices",
        "/compare",
    ] {
        assert!(
            panel.contains(&format!("href=\"{href}\"")),
            "missing {href} in contests panel"
        );
    }
    assert!(panel.contains("id=\"contest-new-hint\""));
    assert!(panel.contains("disabled aria-describedby=\"contest-new-hint\""));
    assert!(panel.contains("https://ar.wikipedia.org/wiki/مستخدم:لوقا"));
}
