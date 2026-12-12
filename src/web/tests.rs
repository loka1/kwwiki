use super::format::{humanize_gap, CSV_HEADERS};
use super::meta::{SITEMAP_PATHS, SITE_ORIGIN, STATUS_STALE_AFTER_S};
use super::*;
use crate::articles;
use crate::model::{RangeKey, Snapshot, UserRow};
use crate::time;
use axum::body::Body;
use axum::http::{header, Request, StatusCode};
use tower::ServiceExt;

fn test_state() -> AppState {
    let db = crate::db::Db::in_memory().unwrap();
    let cache = SnapshotCache::new(&db);
    AppState {
        db,
        arwiki: crate::arwiki::ArwikiClient::new().unwrap(),
        cache,
    }
}

fn test_user(name: &str) -> UserRow {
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

fn live_state() -> AppState {
    state_with_articles(12)
}

fn test_event(rev_id: i64, user: &str, ts: i64, creation: bool, delta: i64) -> crate::model::Event {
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

fn state_with_articles(count: usize) -> AppState {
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
        groups: Vec::new(),
    };
    state.db.save_snapshot(&snapshot).unwrap();
    state
}

/// Four articles that differ in creator, creation time, size and refs.
fn seeded_articles_state() -> AppState {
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
        groups: Vec::new(),
    };
    state.db.save_snapshot(&snapshot).unwrap();
    state
}

/// 150 articles whose quality metadata alternates: even positions carry
/// every marker, odd positions carry none (langlinks is an explicit 0).
fn quality_articles_state() -> AppState {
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
        groups: Vec::new(),
    };
    state.db.save_snapshot(&snapshot).unwrap();
    state
}

fn position(html: &str, needle: &str) -> usize {
    html.find(needle)
        .unwrap_or_else(|| panic!("missing {needle:?} in page"))
}

/// The `<tr>` that carries an article title, so per-row cells can be
/// asserted without depending on other rows.
fn article_row<'a>(html: &'a str, title: &str) -> &'a str {
    let start = position(html, title);
    let end = start + html[start..].find("</tr>").expect("row closes");
    &html[start..end]
}

async fn get_html(path: &str) -> (StatusCode, String) {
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

async fn get_with_state(state: AppState, path: &str) -> (StatusCode, String) {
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

async fn get_json(state: AppState, path: &str) -> (StatusCode, serde_json::Value) {
    let (status, body) = get_with_state(state, path).await;
    let json = serde_json::from_str(&body).expect("endpoint must return JSON");
    (status, json)
}

/// Full response so export tests can assert headers as well as the body.
async fn get_full(state: AppState, path: &str) -> (StatusCode, axum::http::HeaderMap, String) {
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
async fn healthz_is_ok() {
    let (status, body) = get_html("/healthz").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, "ok");
}

fn content_type(headers: &axum::http::HeaderMap) -> &str {
    headers
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .expect("content type header")
}

#[tokio::test]
async fn robots_txt_allows_pages_and_disallows_machine_surfaces() {
    let (status, headers, body) = get_full(test_state(), "/robots.txt").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(content_type(&headers), "text/plain; charset=utf-8");
    assert_eq!(
        body.lines().collect::<Vec<_>>(),
        [
            "User-agent: *",
            "Allow: /",
            "Disallow: /api/",
            "Disallow: /articles.csv",
            "Disallow: /healthz",
            "",
            "Sitemap: https://quarry-documentation.toolforge.org/sitemap.xml",
        ]
    );
    assert!(body.contains("Allow: /\n"));
    for disallow in ["/api/", "/articles.csv", "/healthz"] {
        assert_eq!(
            body.matches(&format!("Disallow: {disallow}\n")).count(),
            1,
            "{disallow}"
        );
    }
    assert_eq!(body.matches("Disallow:").count(), 3);
    assert!(body.ends_with("\n"));
}

#[tokio::test]
async fn sitemap_lists_the_seven_public_pages_with_a_snapshot_lastmod() {
    let (status, headers, body) = get_full(live_state(), "/sitemap.xml").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(content_type(&headers), "application/xml; charset=utf-8");
    assert!(body.starts_with("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n"));
    assert!(body.contains("<urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">"));
    assert!(body.trim_end().ends_with("</urlset>"));

    // Exactly the seven documents, each once.
    assert_eq!(body.matches("<url>").count(), SITEMAP_PATHS.len());
    assert_eq!(body.matches("</url>").count(), SITEMAP_PATHS.len());
    for path in SITEMAP_PATHS {
        let loc = format!("<loc>{SITE_ORIGIN}{path}</loc>");
        assert_eq!(body.matches(&loc).count(), 1, "{path}");
    }

    // `live_state` stores generated_at = 1_000.
    let lastmod = format!("<lastmod>{}</lastmod>", time::format_iso(1_000));
    assert_eq!(lastmod, "<lastmod>1970-01-01T00:16:40Z</lastmod>");
    assert_eq!(body.matches(&lastmod).count(), SITEMAP_PATHS.len());

    // Non-document routes stay out.
    for excluded in ["/api/", "/articles.csv", "/healthz", "/robots.txt"] {
        assert!(!body.contains(excluded), "{excluded}");
    }
}

#[tokio::test]
async fn sitemap_without_a_snapshot_is_valid_and_omits_lastmod() {
    let (status, _, body) = get_full(test_state(), "/sitemap.xml").await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.starts_with("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n"));
    assert!(body.trim_end().ends_with("</urlset>"));
    assert_eq!(body.matches("<url>").count(), SITEMAP_PATHS.len());
    assert_eq!(body.matches("<loc>").count(), SITEMAP_PATHS.len());
    assert!(!body.contains("<lastmod>"));
    assert!(body.contains("<loc>https://quarry-documentation.toolforge.org/</loc>"));
}

#[tokio::test]
async fn crawl_routes_are_head_safe_and_leave_existing_routes_alone() {
    for path in ["/robots.txt", "/sitemap.xml"] {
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

    for path in [
        "/",
        "/monitor",
        "/articles",
        "/users",
        "/indices",
        "/compare",
        "/status",
    ] {
        let (status, _) = get_html(path).await;
        assert_eq!(status, StatusCode::OK, "{path}");
    }
    let (status, _) = get_html("/no-such-page").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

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
    assert!(html.contains("href=\"/\""));
}

#[tokio::test]
async fn articles_page_paginates() {
    let total = 344;
    let state = state_with_articles(total);
    let page_size = articles::PAGE_SIZE;
    let total_pages = total.div_ceil(page_size);
    assert_eq!(total_pages, 4);

    let (status, first) = get_with_state(state.clone(), "/articles").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(first.matches("مقالة رقم ").count(), page_size);
    assert!(first.contains("مقالة رقم 0"));
    assert!(first.contains(&format!("مقالة رقم {}", page_size - 1)));
    assert!(!first.contains(&format!("مقالة رقم {page_size}")));
    assert!(first.contains(&format!("عرض 1–{page_size} من {total} مقالة")));

    // Page 2 starts with the 101st article when 100 rows fit on a page.
    let (status, second) = get_with_state(state.clone(), "/articles?page=2").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(second.matches("مقالة رقم ").count(), page_size);
    assert!(second.contains(&format!(
        "عرض {}–{} من {total} مقالة",
        page_size + 1,
        2 * page_size
    )));
    assert!(second.contains(&format!("<td class=\"num\">{}</td>", page_size + 1)));
    assert!(second.contains(&format!("مقالة رقم {page_size}")));
    assert!(!second.contains(&format!("مقالة رقم {}", 2 * page_size)));
    assert!(!second.contains(&format!("page={}", total_pages + 1)));

    // The last page holds only the remainder.
    let (status, last) = get_with_state(state.clone(), "/articles?page=4").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(last.matches("مقالة رقم ").count(), total - 3 * page_size);
    assert!(last.contains(&format!(
        "عرض {}–{total} من {total} مقالة",
        3 * page_size + 1
    )));

    // Out-of-range and non-numeric pages clamp to a real page.
    let (status, over) = get_with_state(state.clone(), "/articles?page=999").await;
    assert_eq!(status, StatusCode::OK);
    assert!(over.contains(&format!("عرض {}–{total}", 3 * page_size + 1)));

    let (status, zero) = get_with_state(state.clone(), "/articles?page=0").await;
    assert_eq!(status, StatusCode::OK);
    assert!(zero.contains(&format!("عرض 1–{page_size} من {total} مقالة")));

    let (status, bad) = get_with_state(state, "/articles?page=abc").await;
    assert_eq!(status, StatusCode::OK);
    assert!(bad.contains(&format!("عرض 1–{page_size} من {total} مقالة")));
}

#[tokio::test]
async fn articles_filters_search_creator_and_minima() {
    let state = seeded_articles_state();

    // Search is a case-insensitive substring over title and creator.
    let (status, html) = get_with_state(state.clone(), "/articles?q=ALPHA").await;
    assert_eq!(status, StatusCode::OK);
    assert!(html.contains("كتاب باءا"));
    assert!(html.contains("قسم دالتا"));
    assert!(!html.contains("مقدمة ألفا"));
    assert!(!html.contains("صفحة جيما"));
    assert!(html.contains("عرض 1–2 من مقالتين"));
    assert!(html.contains("value=\"ALPHA\""));

    let (status, html) = get_with_state(state.clone(), "/articles?q=دالتا").await;
    assert_eq!(status, StatusCode::OK);
    assert!(html.contains("قسم دالتا"));
    assert!(!html.contains("كتاب باءا"));
    assert!(html.contains("عرض 1–1 من مقالة واحدة"));

    let (status, html) = get_with_state(state.clone(), "/articles?creator=beta").await;
    assert_eq!(status, StatusCode::OK);
    assert!(html.contains("صفحة جيما"));
    assert!(!html.contains("مقدمة ألفا"));
    assert!(!html.contains("كتاب باءا"));
    assert!(!html.contains("قسم دالتا"));

    let (status, html) = get_with_state(state.clone(), "/articles?min_bytes=600").await;
    assert_eq!(status, StatusCode::OK);
    assert!(html.contains("كتاب باءا"));
    assert!(html.contains("قسم دالتا"));
    assert!(!html.contains("مقدمة ألفا"));
    assert!(!html.contains("صفحة جيما"));
    assert!(html.contains("عرض 1–2 من مقالتين"));

    // An unknown ref count (—) never satisfies a minimum.
    let (status, html) = get_with_state(state.clone(), "/articles?min_refs=5").await;
    assert_eq!(status, StatusCode::OK);
    assert!(html.contains("كتاب باءا"));
    assert!(html.contains("قسم دالتا"));
    assert!(!html.contains("صفحة جيما"));
    assert!(html.contains("عرض 1–2 من مقالتين"));

    // Invalid minima are ignored and not echoed back.
    let (status, html) = get_with_state(state, "/articles?min_bytes=abc&min_refs=-3").await;
    assert_eq!(status, StatusCode::OK);
    assert!(html.contains("عرض 1–4 من 4 مقالات"));
    assert!(html.contains("name=\"min_bytes\" min=\"1\" inputmode=\"numeric\" value=\"\""));
}

#[tokio::test]
async fn articles_metadata_columns_render() {
    let state = seeded_articles_state();
    let (status, html) = get_with_state(state, "/articles").await;
    assert_eq!(status, StatusCode::OK);

    assert!(html.contains("<th class=\"num\">ويكيات أخرى</th>"));
    assert!(html.contains("<th class=\"num\">صور</th>"));
    assert!(html.contains("<th class=\"num\">تصنيفات</th>"));
    assert!(html.contains("<th>معلومات</th>"));
    assert!(html.contains("<th>الفاصل عن المقالة السابقة</th>"));

    // First article of its creator: no previous gap to measure.
    let row = article_row(&html, "مقدمة ألفا");
    assert!(row.contains("<td class=\"num\">41</td>"));
    assert!(row.contains("<td class=\"num\">13</td>"));
    assert!(row.contains("<td class=\"num\">27</td>"));
    assert!(row.contains("<td>نعم</td>"));
    assert!(row.contains("<td>أول مقالة</td>"));

    // Missing image count, an explicitly absent infobox, and a 30-minute gap.
    let row = article_row(&html, "كتاب باءا");
    assert!(row.contains("<td class=\"num\">3</td>"));
    assert!(row.contains("<td class=\"num\">—</td>"));
    assert!(row.contains("<td class=\"num\">2</td>"));
    assert!(row.contains("<td>لا</td>"));
    assert!(row.contains("<td>30 دقيقة</td>"));

    // A snapshot from before the metadata existed: every new count is —.
    let row = article_row(&html, "صفحة جيما");
    assert_eq!(row.matches("<td class=\"num\">—</td>").count(), 4);
    assert!(row.contains("<td>—</td>"));
    assert!(row.contains("<td>ساعتان</td>"));

    let row = article_row(&html, "قسم دالتا");
    assert!(row.contains("<td class=\"num\">2</td>"));
    assert!(row.contains("<td class=\"num\">5</td>"));
    assert!(row.contains("<td class=\"num\">—</td>"));
    assert!(row.contains("<td>نعم</td>"));
    assert!(row.contains("<td>يوم واحد</td>"));
}

#[tokio::test]
async fn articles_quality_filters_narrow_the_list() {
    let state = seeded_articles_state();

    let (status, html) = get_with_state(state.clone(), "/articles?has_langlinks=1").await;
    assert_eq!(status, StatusCode::OK);
    assert!(html.contains("عرض 1–3 من 3 مقالات"));
    assert!(!html.contains("صفحة جيما"));
    assert!(html.contains("name=\"has_langlinks\" value=\"1\" checked"));

    let (status, html) = get_with_state(state.clone(), "/articles?has_infobox=1").await;
    assert_eq!(status, StatusCode::OK);
    assert!(html.contains("عرض 1–2 من مقالتين"));
    assert!(html.contains("مقدمة ألفا"));
    assert!(html.contains("قسم دالتا"));
    assert!(!html.contains("كتاب باءا"));
    assert!(!html.contains("صفحة جيما"));

    let (status, html) = get_with_state(state.clone(), "/articles?has_refs=1").await;
    assert_eq!(status, StatusCode::OK);
    assert!(html.contains("عرض 1–3 من 3 مقالات"));
    assert!(!html.contains("صفحة جيما"));

    // An unknown count («—») never satisfies a numeric minimum.
    let (status, html) = get_with_state(state.clone(), "/articles?min_images=10").await;
    assert_eq!(status, StatusCode::OK);
    assert!(html.contains("عرض 1–1 من مقالة واحدة"));
    assert!(html.contains("مقدمة ألفا"));
    assert!(html.contains("value=\"10\""));

    let (status, html) = get_with_state(state.clone(), "/articles?min_images=5").await;
    assert_eq!(status, StatusCode::OK);
    assert!(html.contains("عرض 1–2 من مقالتين"));
    assert!(html.contains("مقدمة ألفا"));
    assert!(html.contains("قسم دالتا"));

    let (status, html) = get_with_state(state.clone(), "/articles?min_categories=2").await;
    assert_eq!(status, StatusCode::OK);
    assert!(html.contains("عرض 1–2 من مقالتين"));
    assert!(html.contains("مقدمة ألفا"));
    assert!(html.contains("كتاب باءا"));
    assert!(!html.contains("قسم دالتا"));

    // Quality filters compose with the search box.
    let (status, html) = get_with_state(state, "/articles?q=alpha&has_langlinks=1").await;
    assert_eq!(status, StatusCode::OK);
    assert!(html.contains("عرض 1–2 من مقالتين"));
    assert!(html.contains("كتاب باءا"));
    assert!(html.contains("قسم دالتا"));
    assert!(!html.contains("مقدمة ألفا"));
}

#[tokio::test]
async fn articles_quality_filters_ignore_invalid_values() {
    let (status, html) = get_with_state(
        seeded_articles_state(),
        "/articles?has_langlinks=yes&has_infobox=true&has_refs=0\
         &min_images=-2&min_categories=abc&per_page=abc",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(html.contains("عرض 1–4 من 4 مقالات"));
    assert!(!html.contains("name=\"has_langlinks\" value=\"1\" checked"));
    assert!(!html.contains("name=\"has_infobox\" value=\"1\" checked"));
    assert!(!html.contains("<input type=\"hidden\" name=\"has_langlinks\""));
    assert!(!html.contains("<input type=\"hidden\" name=\"has_refs\""));
    assert!(html.contains("name=\"min_images\" min=\"1\" inputmode=\"numeric\" value=\"\""));
    assert!(html.contains("name=\"min_categories\" min=\"1\" inputmode=\"numeric\" value=\"\""));
    assert!(!html.contains("has_langlinks=1"));
    assert!(!html.contains("min_images="));
}

#[tokio::test]
async fn articles_sort_by_langlinks_keeps_missing_last() {
    let state = seeded_articles_state();

    let (status, html) = get_with_state(state.clone(), "/articles?sort=langlinks&dir=desc").await;
    assert_eq!(status, StatusCode::OK);
    assert!(position(&html, "مقدمة ألفا") < position(&html, "كتاب باءا"));
    assert!(position(&html, "كتاب باءا") < position(&html, "قسم دالتا"));
    assert!(position(&html, "قسم دالتا") < position(&html, "صفحة جيما"));
    assert!(html.contains("<option value=\"langlinks\" selected>"));

    let (status, html) = get_with_state(state, "/articles?sort=langlinks&dir=asc").await;
    assert_eq!(status, StatusCode::OK);
    assert!(position(&html, "قسم دالتا") < position(&html, "كتاب باءا"));
    assert!(position(&html, "كتاب باءا") < position(&html, "مقدمة ألفا"));
    assert!(position(&html, "مقدمة ألفا") < position(&html, "صفحة جيما"));
}

#[tokio::test]
async fn articles_quality_filters_survive_pagination() {
    let state = quality_articles_state();
    let filters = "q=Alpha&has_langlinks=1&has_infobox=1&min_images=1\
                   &min_categories=1&has_refs=1&min_refs=2&per_page=25";
    let suffix = "&q=Alpha&min_refs=2&has_langlinks=1&has_infobox=1&min_images=1\
                  &min_categories=1&has_refs=1&per_page=25";

    let (status, first) = get_with_state(state.clone(), &format!("/articles?{filters}")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(first.matches("مقالة جودة ").count(), 25);
    assert!(first.contains("عرض 1–25 من 75 مقالة"));
    assert!(first.contains("الصفحة 1 من 3"));
    assert!(first.contains(&format!("href=\"/articles?page=2{suffix}\" rel=\"next\"")));
    assert!(first.contains("<input type=\"hidden\" name=\"q\" value=\"Alpha\">"));
    assert!(first.contains("<input type=\"hidden\" name=\"has_langlinks\" value=\"1\">"));
    assert!(first.contains("<input type=\"hidden\" name=\"has_infobox\" value=\"1\">"));
    assert!(first.contains("<input type=\"hidden\" name=\"has_refs\" value=\"1\">"));
    assert!(first.contains("<input type=\"hidden\" name=\"min_images\" value=\"1\">"));
    assert!(first.contains("<input type=\"hidden\" name=\"min_categories\" value=\"1\">"));
    assert!(first.contains("<input type=\"hidden\" name=\"per_page\" value=\"25\">"));
    assert!(first.contains("name=\"has_langlinks\" value=\"1\" checked"));

    let (status, second) = get_with_state(state, &format!("/articles?page=2&{filters}")).await;
    assert_eq!(status, StatusCode::OK);
    assert!(second.contains("عرض 26–50 من 75 مقالة"));
    assert!(second.contains("الصفحة 2 من 3"));
    assert!(second.contains(&format!("href=\"/articles?page=1{suffix}\"")));
    assert!(!second.contains("href=\"/articles?page=4"));
}

#[test]
fn gap_phrases_use_arabic_plurals() {
    assert_eq!(humanize_gap(None), "أول مقالة");
    assert_eq!(humanize_gap(Some(59)), "أقل من دقيقة");
    assert_eq!(humanize_gap(Some(60)), "دقيقة واحدة");
    assert_eq!(humanize_gap(Some(3 * 60)), "3 دقائق");
    assert_eq!(humanize_gap(Some(60 * 60)), "ساعة واحدة");
    assert_eq!(humanize_gap(Some(2 * 60 * 60)), "ساعتان");
    assert_eq!(humanize_gap(Some(11 * 60 * 60)), "11 ساعة");
    assert_eq!(humanize_gap(Some(24 * 60 * 60)), "يوم واحد");
}

#[tokio::test]
async fn articles_sort_bytes_and_invalid_fallback() {
    let state = seeded_articles_state();

    let (status, html) = get_with_state(state.clone(), "/articles?sort=bytes&dir=desc").await;
    assert_eq!(status, StatusCode::OK);
    assert!(position(&html, "كتاب باءا") < position(&html, "قسم دالتا"));
    assert!(position(&html, "قسم دالتا") < position(&html, "صفحة جيما"));
    assert!(position(&html, "صفحة جيما") < position(&html, "مقدمة ألفا"));

    let (status, html) = get_with_state(state.clone(), "/articles?sort=bytes&dir=asc").await;
    assert_eq!(status, StatusCode::OK);
    assert!(position(&html, "مقدمة ألفا") < position(&html, "صفحة جيما"));
    assert!(position(&html, "صفحة جيما") < position(&html, "قسم دالتا"));
    assert!(position(&html, "قسم دالتا") < position(&html, "كتاب باءا"));

    // Unknown sort/direction fall back to creation date, newest first.
    let (status, html) = get_with_state(state, "/articles?sort=weird&dir=sideways").await;
    assert_eq!(status, StatusCode::OK);
    assert!(position(&html, "قسم دالتا") < position(&html, "مقدمة ألفا"));
    assert!(position(&html, "مقدمة ألفا") < position(&html, "صفحة جيما"));
    assert!(position(&html, "صفحة جيما") < position(&html, "كتاب باءا"));
    assert!(html.contains("<option value=\"created\" selected>"));
    assert!(html.contains("<option value=\"desc\" selected>"));
}

#[tokio::test]
async fn articles_pager_links_keep_filters() {
    let state = state_with_articles(150);
    let suffix = "&q=Alpha&min_refs=3&sort=bytes&dir=asc";
    let path = "/articles?q=Alpha&min_refs=3&sort=bytes&dir=asc";

    let (status, first) = get_with_state(state.clone(), path).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(first.matches("مقالة رقم ").count(), articles::PAGE_SIZE);
    assert!(first.contains("عرض 1–100 من 150 مقالة"));
    assert!(first.contains(&format!("href=\"/articles?page=2{suffix}\" rel=\"next\"")));
    assert!(!first.contains(&format!("href=\"/articles?page=1{suffix}\"")));
    assert!(first.contains("<input type=\"hidden\" name=\"q\" value=\"Alpha\">"));
    assert!(first.contains("<input type=\"hidden\" name=\"min_refs\" value=\"3\">"));
    assert!(first.contains("<input type=\"hidden\" name=\"sort\" value=\"bytes\">"));
    assert!(first.contains("<input type=\"hidden\" name=\"dir\" value=\"asc\">"));

    let (status, second) = get_with_state(
        state,
        "/articles?page=2&q=Alpha&min_refs=3&sort=bytes&dir=asc",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        second.matches("مقالة رقم ").count(),
        150 - articles::PAGE_SIZE
    );
    assert!(second.contains("عرض 101–150 من 150 مقالة"));
    assert!(second.contains(&format!("href=\"/articles?page=1{suffix}\"")));
    assert!(!second.contains("href=\"/articles?page=3"));
}

#[tokio::test]
async fn articles_per_page_controls_size_and_links() {
    let state = state_with_articles(150);

    let (status, first) = get_with_state(state.clone(), "/articles?per_page=25").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(first.matches("مقالة رقم ").count(), 25);
    assert!(first.contains("عرض 1–25 من 150 مقالة"));
    assert!(first.contains("الصفحة 1 من 6"));
    assert!(first.contains("href=\"/articles?page=2&per_page=25\" rel=\"next\""));
    assert!(first.contains("<input type=\"hidden\" name=\"per_page\" value=\"25\">"));
    // The numbering is the global filtered position, not the page offset.
    assert!(first.contains("<td class=\"num\">25</td>"));
    assert!(!first.contains("<td class=\"num\">26</td>"));

    let (status, second) = get_with_state(state.clone(), "/articles?per_page=25&page=2").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(second.matches("مقالة رقم ").count(), 25);
    assert!(second.contains("عرض 26–50 من 150 مقالة"));
    assert!(second.contains("الصفحة 2 من 6"));
    assert!(second.contains("<td class=\"num\">26</td>"));

    // Values outside the four documented sizes fall back to 100 rows.
    let (status, invalid) = get_with_state(state.clone(), "/articles?per_page=150").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(invalid.matches("مقالة رقم ").count(), articles::PAGE_SIZE);
    assert!(invalid.contains("الصفحة 1 من 2"));
    assert!(!invalid.contains("per_page="));

    let (status, text) = get_with_state(state.clone(), "/articles?per_page=abc").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(text.matches("مقالة رقم ").count(), articles::PAGE_SIZE);

    // 200 rows per page fits a 150-row result set on a single page.
    let (status, wide) = get_with_state(state, "/articles?per_page=200").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(wide.matches("مقالة رقم ").count(), 150);
    assert!(wide.contains("عرض 1–150 من 150 مقالة"));
    assert!(wide.contains("الصفحة 1 من 1"));
    assert!(!wide.contains("class=\"pagination\""));
    assert!(wide.contains("<input type=\"hidden\" name=\"per_page\" value=\"200\">"));
}

#[tokio::test]
async fn articles_per_page_composes_with_filters() {
    let state = state_with_articles(150);
    let suffix = "&q=Alpha&min_refs=3&sort=bytes&dir=asc&per_page=25";

    let (status, first) = get_with_state(
        state.clone(),
        "/articles?q=Alpha&min_refs=3&sort=bytes&dir=asc&per_page=25",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(first.matches("مقالة رقم ").count(), 25);
    assert!(first.contains("عرض 1–25 من 150 مقالة"));
    assert!(first.contains(&format!("href=\"/articles?page=2{suffix}\" rel=\"next\"")));
    assert!(first.contains("<input type=\"hidden\" name=\"q\" value=\"Alpha\">"));
    assert!(first.contains("<input type=\"hidden\" name=\"per_page\" value=\"25\">"));

    let (status, second) = get_with_state(
        state,
        "/articles?page=2&q=Alpha&min_refs=3&sort=bytes&dir=asc&per_page=25",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(second.matches("مقالة رقم ").count(), 25);
    assert!(second.contains("عرض 26–50 من 150 مقالة"));
    assert!(second.contains(&format!("href=\"/articles?page=1{suffix}\"")));
    assert!(second.contains(&format!("href=\"/articles?page=6{suffix}\"")));
}

#[tokio::test]
async fn articles_empty_state_and_empty_result_differ() {
    let (status, empty) = get_html("/articles").await;
    assert_eq!(status, StatusCode::OK);
    assert!(empty.contains("لا مقالات بعد"));
    assert!(!empty.contains("لا نتائج مطابقة للتصفية"));

    let (status, none) = get_with_state(seeded_articles_state(), "/articles?q=zzz").await;
    assert_eq!(status, StatusCode::OK);
    assert!(none.contains("لا نتائج مطابقة للتصفية"));
    assert!(!none.contains("لا مقالات بعد"));
    assert!(none.contains("action=\"/articles\""));
    assert!(!none.contains("class=\"pagination\""));
    assert!(!none.contains("class=\"pager-jump\""));
}

/// BOM, CRLF and the Arabic header row are what make the file open cleanly
/// in Excel rather than as a single garbled column.
#[tokio::test]
async fn articles_csv_is_excel_ready() {
    let (status, headers, body) = get_full(seeded_articles_state(), "/articles.csv").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        headers.get(header::CONTENT_TYPE).unwrap().to_str().unwrap(),
        "text/csv; charset=utf-8"
    );
    let disposition = headers
        .get(header::CONTENT_DISPOSITION)
        .unwrap()
        .to_str()
        .unwrap();
    assert!(disposition.starts_with("attachment; filename=articles-"));
    assert!(disposition.ends_with(".csv"));
    assert_eq!(headers.get("x-truncated").unwrap().to_str().unwrap(), "0");
    assert_eq!(headers.get("x-total-rows").unwrap().to_str().unwrap(), "4");

    assert!(body.starts_with('\u{feff}'));
    assert!(body.ends_with("\r\n"));
    assert_eq!(body.matches('\n').count(), body.matches("\r\n").count());
    assert_eq!(body.lines().count(), 1 + 4);

    let header_line = body.lines().next().unwrap();
    let header_line = header_line.strip_prefix('\u{feff}').unwrap();
    assert_eq!(header_line, CSV_HEADERS.join(","));
    assert!(header_line.contains("المنشئ"));
    assert!(header_line.contains("الحجم (بايت)"));
    assert!(header_line.contains("الفاصل عن المقالة السابقة (ثانية)"));
    assert!(header_line.contains("الرابط"));
}

/// A title, username or date that starts like a formula must be exported as
/// text; otherwise Excel and Sheets evaluate it when the file opens.
#[tokio::test]
async fn articles_csv_neutralizes_formula_like_fields() {
    let state = test_state();
    let snapshot = Snapshot {
        articles: vec![
            crate::model::ArticleRow {
                page_id: 7,
                title: "=1+1".into(),
                creator: "+cmd".into(),
                created: "-2".into(),
                bytes: 10,
                edits: 1,
                ..Default::default()
            },
            crate::model::ArticleRow {
                page_id: 8,
                title: "@x".into(),
                creator: "Alpha".into(),
                created: "2026-12-11".into(),
                bytes: 20,
                edits: 1,
                ..Default::default()
            },
            crate::model::ArticleRow {
                page_id: 9,
                title: "مقالة عادية".into(),
                creator: "Alpha".into(),
                created: "2026-12-11".into(),
                bytes: 30,
                edits: 1,
                ..Default::default()
            },
        ],
        ..Snapshot::default()
    };
    state.db.save_snapshot(&snapshot).unwrap();

    let (status, _, csv) = get_full(state, "/articles.csv").await;
    assert_eq!(status, StatusCode::OK);
    // Guarded cells keep the apostrophe as their first content byte.
    assert!(csv.contains("\"'=1+1\","));
    assert!(csv.contains("\"'+cmd\","));
    assert!(csv.contains("\"'-2\","));
    assert!(csv.contains("\"'@x\","));
    // Ordinary text is untouched, and the URL column stays as it was.
    assert!(csv.contains("مقالة عادية,Alpha,"));
    assert!(!csv.contains("'مقالة عادية"));
    assert!(csv.contains("https://ar.wikipedia.org/wiki/%40x"));
}

/// Every filter and sort the HTML table accepts must select and order the
/// same rows in the export.
#[tokio::test]
async fn articles_csv_matches_article_filters() {
    let state = seeded_articles_state();
    for filter in [
        "",
        "q=alpha",
        "q=zzz",
        "creator=alpha",
        "min_bytes=600",
        "min_refs=5",
        "min_images=5",
        "min_categories=2",
        "has_langlinks=1",
        "has_infobox=1",
        "has_refs=1",
        "sort=title&dir=asc",
        "sort=bytes&dir=asc",
        "sort=langlinks&dir=asc",
    ] {
        let (status, _, csv) = get_full(state.clone(), &format!("/articles.csv?{filter}")).await;
        assert_eq!(status, StatusCode::OK, "{filter}");
        let (status, html) = get_with_state(state.clone(), &format!("/articles?{filter}")).await;
        assert_eq!(status, StatusCode::OK, "{filter}");
        assert_eq!(
            csv.lines().count() - 1,
            html.matches("<td><a href=\"https://ar.wikipedia.org/wiki/")
                .count(),
            "{filter}"
        );
    }

    let (_, _, creator) = get_full(state.clone(), "/articles.csv?creator=alpha").await;
    assert!(creator.contains("كتاب باءا"));
    assert!(creator.contains("قسم دالتا"));
    assert!(!creator.contains("مقدمة ألفا"));

    let (_, _, none) = get_full(state, "/articles.csv?q=zzz").await;
    assert_eq!(none.lines().count(), 1);
}

#[tokio::test]
async fn articles_csv_reports_truncation() {
    let state = state_with_articles(CSV_MAX_ROWS + 5);
    let (status, headers, body) = get_full(state, "/articles.csv").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers.get("x-truncated").unwrap().to_str().unwrap(), "1");
    assert_eq!(
        headers.get("x-total-rows").unwrap().to_str().unwrap(),
        (CSV_MAX_ROWS + 5).to_string()
    );
    assert_eq!(body.lines().count(), 1 + CSV_MAX_ROWS);
    let last = body.lines().nth(CSV_MAX_ROWS).unwrap();
    assert!(last.starts_with(&format!("مقالة رقم {}", CSV_MAX_ROWS - 1)));
    assert!(!body
        .lines()
        .any(|line| line.starts_with(&format!("مقالة رقم {CSV_MAX_ROWS},"))));
}

/// The strip must describe the whole filtered set, not the current page:
/// 100+900+500+700 bytes, refs 1/10/5, gaps 1800/7200/90000 seconds.
#[tokio::test]
async fn articles_summary_describes_the_filtered_set() {
    let state = seeded_articles_state();
    let (status, html) = get_with_state(state.clone(), "/articles").await;
    assert_eq!(status, StatusCode::OK);
    assert!(html.contains("ملخص النتائج المصفّاة"));
    assert!(html.contains("<strong class=\"summary-value\">4</strong>"));
    assert!(html.contains("<strong class=\"summary-value\">2,200</strong>"));
    assert!(html.contains("<strong class=\"summary-value\">5.3</strong>"));
    assert!(html.contains("<strong class=\"summary-value\">9 ساعات</strong>"));

    let (status, filtered) = get_with_state(state, "/articles?creator=alpha").await;
    assert_eq!(status, StatusCode::OK);
    assert!(filtered.contains("<strong class=\"summary-value\">2</strong>"));
    assert!(filtered.contains("<strong class=\"summary-value\">1,600</strong>"));
    assert!(filtered.contains("<strong class=\"summary-value\">7.5</strong>"));
    assert!(filtered.contains("<strong class=\"summary-value\">12 ساعة</strong>"));
}

#[tokio::test]
async fn articles_export_link_keeps_filters_and_sort() {
    let state = seeded_articles_state();
    let (status, html) = get_with_state(
        state.clone(),
        "/articles?q=Alpha&min_refs=1&has_infobox=1&sort=bytes&dir=asc&per_page=25",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(html.contains(
        "href=\"/articles.csv?q=Alpha&min_refs=1&has_infobox=1&sort=bytes&dir=asc&per_page=25\" download"
    ));
    assert!(html.contains("تصدير CSV"));
    assert!(html.contains("حتى 10,000"));

    let (status, plain) = get_with_state(state, "/articles").await;
    assert_eq!(status, StatusCode::OK);
    assert!(plain.contains("href=\"/articles.csv\" download"));
}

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
}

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
    let (status, html) = get_html("/").await;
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
    assert_eq!(RangeKey::Day1.bounds(now, None), (now - 86_400, now));
    assert_eq!(RangeKey::Day3.bounds(now, None), (now - 3 * 86_400, now));
    assert_eq!(RangeKey::Week1.bounds(now, None), (now - 7 * 86_400, now));
    assert_eq!(RangeKey::Month1.bounds(now, None), (now - 30 * 86_400, now));
    assert_eq!(
        RangeKey::Yesterday.bounds(now, None),
        (midnight - 86_400, midnight - 1)
    );
    assert_eq!(RangeKey::All.bounds(now, Some(42)), (42, now));
    assert_eq!(RangeKey::All.bounds(now, None), (now, now));

    for key in [
        RangeKey::Hour1,
        RangeKey::Hour6,
        RangeKey::Day1,
        RangeKey::Day3,
        RangeKey::Yesterday,
        RangeKey::Week1,
        RangeKey::Month1,
        RangeKey::All,
    ] {
        assert_eq!(RangeKey::parse(Some(key.key())), Some(key));
        assert_eq!(
            RangeKey::parse(Some(&format!(" {} ", key.key()))),
            Some(key)
        );
    }
    // Unset, `today` and unknown values all keep the surface default.
    for raw in [None, Some(""), Some("today"), Some("2d"), Some("72h")] {
        assert_eq!(RangeKey::parse(raw), None);
    }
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
    for path in ["/api/home?range=today", "/api/home?range=2d"] {
        let (status, value) = get_json(state.clone(), path).await;
        assert_eq!(status, StatusCode::OK);
        assert!(value.get("range_stats").is_none(), "{path}");
    }
}

/// Four creations spread over an hour, five hours, two days and ten days.
fn ranged_articles_state() -> AppState {
    let state = test_state();
    let now = crate::time::now();
    let article = |page_id: i64, title: &str, created_ts: i64| crate::model::ArticleRow {
        page_id,
        title: title.into(),
        creator: "Alpha".into(),
        created_ts,
        created: "2026-12-11".into(),
        bytes: 1_000,
        edits: 1,
        ..Default::default()
    };
    let snapshot = Snapshot {
        generated_at: now,
        source: "replica+api".into(),
        window_start: 0,
        window_end: now,
        participants_total: 1,
        accepted_total: 1,
        new_total: 0,
        users: vec![test_user("Alpha")],
        articles: vec![
            article(1, "أحدث مقالة", now - 60),
            article(2, "قبل خمس ساعات", now - 5 * 3_600),
            article(3, "قبل يومين", now - 2 * 86_400),
            article(4, "قبل عشرة أيام", now - 10 * 86_400),
        ],
        daily: Vec::new(),
        groups: Vec::new(),
    };
    state.db.save_snapshot(&snapshot).unwrap();
    state
}

#[tokio::test]
async fn articles_range_filters_creations_and_csv_matches() {
    let state = ranged_articles_state();
    for (range, count) in [
        ("1h", 1),
        ("1d", 2),
        ("3d", 3),
        ("1w", 3),
        ("1m", 4),
        ("all", 4),
        ("bogus", 4),
    ] {
        let (status, html) =
            get_with_state(state.clone(), &format!("/articles?range={range}")).await;
        assert_eq!(status, StatusCode::OK);
        let (status, _, csv) =
            get_full(state.clone(), &format!("/articles.csv?range={range}")).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(csv.lines().count() - 1, count, "csv {range}");
        assert_eq!(
            html.matches("<td><a href=\"https://ar.wikipedia.org/wiki/")
                .count(),
            count,
            "html {range}"
        );
    }

    // The export link carries the active window; `all` is the default and
    // adds nothing.
    let (_, html) = get_with_state(state.clone(), "/articles?range=1d&sort=bytes").await;
    assert!(html.contains("href=\"/articles.csv?range=1d&sort=bytes\" download"));
    let (_, plain) = get_with_state(state, "/articles?range=all").await;
    assert!(plain.contains("href=\"/articles.csv\" download"));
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

#[cfg(debug_assertions)]
#[tokio::test]
async fn dev_version_answers_with_digits() {
    let (status, text) = get_html("/__dev/version").await;
    assert_eq!(status, StatusCode::OK);
    assert!(!text.is_empty());
    assert!(text.chars().all(|c| c.is_ascii_digit()));
}

#[tokio::test]
async fn unknown_path_renders_arabic_404_page() {
    let (status, html) = get_html("/does-not-exist").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert!(html.contains("lang=\"ar\""));
    assert!(html.contains("dir=\"rtl\""));
    assert!(html.contains("<title>الصفحة غير موجودة</title>"));
    assert!(html.contains("الصفحة غير موجودة"));
    assert!(html.contains("/does-not-exist"));
    for href in [
        "href=\"/monitor\"",
        "href=\"/articles\"",
        "href=\"/users\"",
        "href=\"/indices\"",
        "href=\"/compare\"",
    ] {
        assert!(html.contains(href), "missing nav link {href}");
    }
}

#[tokio::test]
async fn unknown_path_is_percent_decoded_and_escaped() {
    let (status, html) = get_html("/x%3Cscript%3E%22").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert!(html.contains("x&#60;script&#62;&#34;"));
    assert!(!html.contains("x<script>"));
}

#[tokio::test]
async fn unknown_api_path_returns_json_404() {
    let res = router(test_state())
        .oneshot(
            Request::get("/api/does-not-exist")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NOT_FOUND);
    assert_eq!(res.headers()[header::CONTENT_TYPE], "application/json");
    let body = axum::body::to_bytes(res.into_body(), 4 * 1024)
        .await
        .unwrap();
    assert_eq!(&body[..], br#"{"error":"not_found"}"#);
}

#[tokio::test]
async fn unknown_path_head_has_no_body() {
    let res = router(test_state())
        .oneshot(
            Request::head("/does-not-exist")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NOT_FOUND);
    let body = axum::body::to_bytes(res.into_body(), 64 * 1024)
        .await
        .unwrap();
    assert!(body.is_empty());

    let res = router(test_state())
        .oneshot(
            Request::head("/api/does-not-exist")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NOT_FOUND);
    let body = axum::body::to_bytes(res.into_body(), 4 * 1024)
        .await
        .unwrap();
    assert!(body.is_empty());
}

#[tokio::test]
async fn unmatched_method_gets_the_404_page() {
    let res = router(test_state())
        .oneshot(Request::post("/").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NOT_FOUND);
    let body = axum::body::to_bytes(res.into_body(), 512 * 1024)
        .await
        .unwrap();
    let html = String::from_utf8(body.to_vec()).unwrap();
    assert!(html.contains("الصفحة غير موجودة"));
}
