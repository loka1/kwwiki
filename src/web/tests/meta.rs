use super::super::meta::{SITEMAP_PATHS, SITE_ORIGIN};
use super::super::router;
use super::support::{get_full, get_html, live_state, test_state};
use crate::time;
use axum::body::Body;
use axum::http::{header, HeaderMap, Request, StatusCode};
use tower::ServiceExt;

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
async fn sitemap_lists_the_eight_public_pages_with_a_snapshot_lastmod() {
    let (status, headers, body) = get_full(live_state(), "/sitemap.xml").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(content_type(&headers), "application/xml; charset=utf-8");
    assert!(body.starts_with("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n"));
    assert!(body.contains("<urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">"));
    assert!(body.trim_end().ends_with("</urlset>"));

    // Exactly the eight documents, each once.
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
        "/overview",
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

/// Headers every router response must carry: conservative transport/framing
/// hardening only. No CSP (inline script/CSS and CDN assets) and no HSTS
/// (Toolforge terminates TLS).
const EXPECTED_SECURITY_HEADERS: [(&str, &str); 5] = [
    ("x-content-type-options", "nosniff"),
    ("referrer-policy", "strict-origin-when-cross-origin"),
    ("x-frame-options", "SAMEORIGIN"),
    (
        "permissions-policy",
        "camera=(), microphone=(), geolocation=()",
    ),
    ("cross-origin-opener-policy", "same-origin"),
];

fn assert_security_headers(headers: &HeaderMap) {
    for (name, value) in EXPECTED_SECURITY_HEADERS {
        assert_eq!(
            headers.get(name).and_then(|v| v.to_str().ok()),
            Some(value),
            "missing or wrong {name}"
        );
    }
    assert!(headers.get("content-security-policy").is_none());
    assert!(headers.get("strict-transport-security").is_none());
}

#[tokio::test]
async fn page_response_carries_security_headers_without_touching_content_type() {
    let (status, headers, body) = get_full(test_state(), "/").await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.contains("lang=\"ar\""));
    assert_security_headers(&headers);
    assert!(content_type(&headers).starts_with("text/html"));
}

#[tokio::test]
async fn json_api_response_carries_security_headers_without_touching_content_type() {
    let (status, headers, body) = get_full(test_state(), "/api/meta").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(content_type(&headers), "application/json");
    assert!(serde_json::from_str::<serde_json::Value>(&body).is_ok());
    assert_security_headers(&headers);
}

#[tokio::test]
async fn csv_export_carries_security_headers_without_touching_content_type() {
    let (status, headers, body) = get_full(live_state(), "/articles.csv").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(content_type(&headers), "text/csv; charset=utf-8");
    assert!(body.starts_with('\u{feff}'), "CSV keeps its BOM");
    assert_security_headers(&headers);
}

#[tokio::test]
async fn not_found_fallbacks_carry_security_headers_for_html_and_json() {
    for (path, expected) in [
        ("/does-not-exist", "text/html; charset=utf-8"),
        ("/api/does-not-exist", "application/json"),
    ] {
        let (status, headers, _) = get_full(test_state(), path).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{path}");
        assert_eq!(content_type(&headers), expected, "{path}");
        assert_security_headers(&headers);
    }
}

#[tokio::test]
async fn crawl_and_health_routes_carry_security_headers() {
    for (path, expected) in [
        ("/healthz", "text/plain; charset=utf-8"),
        ("/robots.txt", "text/plain; charset=utf-8"),
        ("/sitemap.xml", "application/xml; charset=utf-8"),
    ] {
        let (status, headers, _) = get_full(test_state(), path).await;
        assert_eq!(status, StatusCode::OK, "{path}");
        // healthz is a bare &str; axum defaults it to text/plain.
        assert_eq!(content_type(&headers), expected, "{path}");
        assert_security_headers(&headers);
    }
}

#[tokio::test]
async fn pages_have_unique_titles_and_matching_og_titles() {
    let pages = [
        ("/", "المسابقات"),
        ("/overview", "نظرة عامة — تحليل مساهمات المسابقة"),
        ("/monitor", "مراقبة المسابقة — تحليل مساهمات المسابقة"),
        ("/articles", "المقالات — تحليل مساهمات المسابقة"),
        ("/users", "المستخدمون — تحليل مساهمات المسابقة"),
        ("/indices", "المؤشرات — تحليل مساهمات المسابقة"),
        ("/compare", "مقارنة — تحليل مساهمات المسابقة"),
        ("/status", "حالة النظام"),
    ];
    let mut seen = std::collections::HashSet::new();
    for (path, title) in pages {
        let (status, html) = get_html(path).await;
        assert_eq!(status, StatusCode::OK, "{path}");
        assert!(html.contains(&format!("<title>{title}</title>")), "{path}");
        assert!(
            html.contains(&format!("<meta property=\"og:title\" content=\"{title}\">")),
            "{path} og:title"
        );
        assert!(seen.insert(title), "duplicate title {title}");
    }
}

#[tokio::test]
async fn head_404_keeps_the_get_content_type_without_a_body() {
    let res = router(test_state())
        .oneshot(Request::head("/no-such-page").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NOT_FOUND);
    assert!(content_type(res.headers()).starts_with("text/html"));
    let body = axum::body::to_bytes(res.into_body(), 64 * 1024)
        .await
        .unwrap();
    assert!(body.is_empty());
}

#[tokio::test]
async fn page_etag_answers_304_for_snapshot_pages_and_skips_rolling_articles() {
    let state = test_state();
    let app = router(state.clone()).layer(axum::middleware::from_fn_with_state(
        state,
        crate::web::page_etag,
    ));

    let first = app
        .clone()
        .oneshot(Request::get("/overview").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(first.status(), StatusCode::OK);
    let etag = first
        .headers()
        .get(header::ETAG)
        .expect("snapshot page must carry an ETag")
        .clone();

    let second = app
        .clone()
        .oneshot(
            Request::get("/overview")
                .header(header::IF_NONE_MATCH, etag.clone())
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(second.status(), StatusCode::NOT_MODIFIED);
    assert_eq!(second.headers().get(header::ETAG), Some(&etag));
    let body = axum::body::to_bytes(second.into_body(), 1024)
        .await
        .unwrap();
    assert!(body.is_empty());

    for path in ["/articles?range=1h", "/articles?range=%31h"] {
        let res = app
            .clone()
            .oneshot(Request::get(path).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        assert!(res.headers().get(header::ETAG).is_none(), "{path}");
    }

    for path in ["/articles?range=all", "/articles?range=yesterday"] {
        let res = app
            .clone()
            .oneshot(Request::get(path).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        assert!(res.headers().get(header::ETAG).is_some(), "{path}");
    }

    let status = app
        .oneshot(Request::get("/status").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(status.status(), StatusCode::OK);
    assert!(status.headers().get(header::ETAG).is_none());
}

#[tokio::test]
async fn locale_query_selects_language_sets_cookie_and_varies() {
    let state = live_state();
    let res = router(state)
        .oneshot(Request::get("/status?lang=en").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let headers = res.headers().clone();
    let vary = headers
        .get(header::VARY)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    assert!(vary.to_ascii_lowercase().contains("cookie"));
    let set_cookie = headers
        .get(header::SET_COOKIE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    assert!(set_cookie.contains("lang=en"));
    assert!(set_cookie.contains("Path=/"));
    let body = String::from_utf8(
        axum::body::to_bytes(res.into_body(), 512 * 1024)
            .await
            .unwrap()
            .to_vec(),
    )
    .unwrap();
    assert!(body.contains("<html lang=\"en\" dir=\"ltr\">"));
    assert!(body.contains("System status"));
    assert!(body.contains("lang-switcher"));
    assert!(body.contains("theme-switcher"));
    assert!(body.contains("High contrast"));
    assert!(body.contains("data-theme-option=\"dark\" aria-pressed=\"true\""));
}

#[tokio::test]
async fn invalid_locale_falls_back_to_default_arabic() {
    let (status, headers, body) = get_full(live_state(), "/status?lang=xx").await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.contains("<html lang=\"ar\" dir=\"rtl\">"));
    assert!(body.contains("حالة النظام"));
    // Invalid explicit lang should not be persisted.
    assert!(headers.get(header::SET_COOKIE).is_none());
}

#[tokio::test]
async fn locale_cookie_is_used_when_query_missing() {
    let state = live_state();
    let res = router(state)
        .oneshot(
            Request::get("/status")
                .header(header::COOKIE, "lang=fr")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let headers = res.headers().clone();
    let body = String::from_utf8(
        axum::body::to_bytes(res.into_body(), 512 * 1024)
            .await
            .unwrap()
            .to_vec(),
    )
    .unwrap();
    assert!(body.contains("<html lang=\"fr\" dir=\"ltr\">"));
    assert!(body.contains("État du système"));
    // No explicit query -> no set-cookie.
    assert!(headers.get(header::SET_COOKIE).is_none());
}

#[tokio::test]
async fn locale_query_overrides_cookie() {
    let state = live_state();
    let res = router(state)
        .oneshot(
            Request::get("/status?lang=de")
                .header(header::COOKIE, "lang=fr")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body = String::from_utf8(
        axum::body::to_bytes(res.into_body(), 512 * 1024)
            .await
            .unwrap()
            .to_vec(),
    )
    .unwrap();
    assert!(body.contains("<html lang=\"de\" dir=\"ltr\">"));
    assert!(body.contains("Systemstatus"));
}

#[tokio::test]
async fn page_etag_varies_by_locale() {
    let state = live_state();
    let (status_ar, h_ar, _) = get_full(state.clone(), "/?lang=ar").await;
    let (status_en, h_en, _) = get_full(state, "/?lang=en").await;
    assert_eq!(status_ar, StatusCode::OK);
    assert_eq!(status_en, StatusCode::OK);
    let etag_ar = h_ar
        .get(header::ETAG)
        .and_then(|v| v.to_str().ok())
        .expect("ar etag");
    let etag_en = h_en
        .get(header::ETAG)
        .and_then(|v| v.to_str().ok())
        .expect("en etag");
    assert_ne!(etag_ar, etag_en);
}

#[tokio::test]
async fn not_found_page_renders_english_locale() {
    let (status, headers, body) = get_full(live_state(), "/no-such-page?lang=en").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let set_cookie = headers
        .get(header::SET_COOKIE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    assert!(set_cookie.contains("lang=en"));
    assert!(body.contains(r#"<html lang="en" dir="ltr">"#));
    assert!(body.contains("Page not found"));
}

#[tokio::test]
async fn not_found_page_renders_french_locale() {
    let (status, headers, body) = get_full(live_state(), "/no-such-page?lang=fr").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let set_cookie = headers
        .get(header::SET_COOKIE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    assert!(set_cookie.contains("lang=fr"));
    assert!(body.contains(r#"<html lang="fr" dir="ltr">"#));
}

#[tokio::test]
async fn not_found_page_renders_german_locale() {
    let (status, headers, body) = get_full(live_state(), "/no-such-page?lang=de").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let set_cookie = headers
        .get(header::SET_COOKIE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    assert!(set_cookie.contains("lang=de"));
    assert!(body.contains(r#"<html lang="de" dir="ltr">"#));
}
