use super::super::format::humanize_gap;
use super::super::{AppState, CSV_MAX_ROWS};
use super::support::{
    article_row, get_full, get_html, get_with_state, live_state, position, quality_articles_state,
    seeded_articles_state, state_with_articles, test_state, test_user,
};
use crate::articles;
use crate::model::Snapshot;
use axum::http::{header, StatusCode};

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

    assert!(html.contains("<th scope=\"col\" class=\"num\">ويكيات أخرى</th>"));
    assert!(html.contains("<th scope=\"col\" class=\"num\">صور</th>"));
    assert!(html.contains("<th scope=\"col\" class=\"num\">تصنيفات</th>"));
    assert!(html.contains("<th scope=\"col\">معلومات</th>"));
    assert!(html.contains("<th scope=\"col\">الفاصل عن المقالة السابقة</th>"));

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
    // The invalid min_images value is preserved only in the lang-switcher URL (raw query),
    // not as an accepted filter value.
    assert!(!html.contains("value=\"-2\""));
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
    let t = crate::i18n::messages(crate::i18n::Locale::Ar);
    assert_eq!(humanize_gap(None, t), "أول مقالة");
    assert_eq!(humanize_gap(Some(59), t), "أقل من دقيقة");
    assert_eq!(humanize_gap(Some(60), t), "دقيقة واحدة");
    assert_eq!(humanize_gap(Some(3 * 60), t), "3 دقائق");
    assert_eq!(humanize_gap(Some(60 * 60), t), "ساعة واحدة");
    assert_eq!(humanize_gap(Some(2 * 60 * 60), t), "ساعتان");
    assert_eq!(humanize_gap(Some(11 * 60 * 60), t), "11 ساعة");
    assert_eq!(humanize_gap(Some(24 * 60 * 60), t), "يوم واحد");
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
    // Invalid per_page is not accepted as the active control value (lang switcher may keep raw URL).
    assert!(!invalid.contains("name=\"per_page\" value=\"150\""));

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
    let t = crate::i18n::messages(crate::i18n::Locale::Ar);
    assert_eq!(header_line, t.csv_headers.join(","));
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
    assert!(csv.contains("مقالة عادية,قائمة,Alpha,"));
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
        "status=redirected",
        "status=deleted",
    ] {
        let (status, _, csv) = get_full(state.clone(), &format!("/articles.csv?{filter}")).await;
        assert_eq!(status, StatusCode::OK, "{filter}");
        let (status, html) = get_with_state(state.clone(), &format!("/articles?{filter}")).await;
        assert_eq!(status, StatusCode::OK, "{filter}");
        assert_eq!(
            csv.lines().count() - 1,
            html.matches("<th scope=\"row\"><a href=\"https://ar.wikipedia.org/wiki/")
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
async fn articles_status_filter_selects_live_redirected_and_deleted() {
    let state = seeded_articles_state();

    let (status, html) = get_with_state(state.clone(), "/articles?status=redirected").await;
    assert_eq!(status, StatusCode::OK);
    assert!(html.contains("كتاب باءا"));
    assert!(!html.contains("مقدمة ألفا"));
    assert!(!html.contains("صفحة جيما"));
    assert!(!html.contains("قسم دالتا"));
    assert!(html.contains("class=\"article-status is-redirected\">محوّلة</span>"));
    assert!(html.contains("value=\"redirected\" selected"));
    assert!(html.contains(">الحالة</span>"));
    assert!(html.contains("href=\"/articles.csv?status=redirected\" download"));

    let (status, html) = get_with_state(state.clone(), "/articles?status=deleted").await;
    assert_eq!(status, StatusCode::OK);
    assert!(html.contains("صفحة جيما"));
    assert!(html.contains("class=\"article-status is-deleted\">محذوفة</span>"));
    assert!(!html.contains("كتاب باءا"));
    assert_eq!(html.matches("article-status is-").count(), 1);

    let (status, html) = get_with_state(state.clone(), "/articles?status=live").await;
    assert_eq!(status, StatusCode::OK);
    assert!(html.contains("مقدمة ألفا"));
    assert!(html.contains("قسم دالتا"));
    assert!(!html.contains("كتاب باءا"));
    assert!(!html.contains("صفحة جيما"));
    assert_eq!(html.matches("article-status is-live").count(), 2);

    // Unknown status falls back to all, and is not echoed as active.
    let (status, html) = get_with_state(state, "/articles?status=bogus").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(html.matches("article-status is-").count(), 4);
    assert!(!html.contains("value=\"bogus\""));
}

#[tokio::test]
async fn articles_status_filter_applies_to_csv_export() {
    let state = seeded_articles_state();
    let (status, headers, csv) = get_full(state.clone(), "/articles.csv?status=deleted").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers.get("x-total-rows").unwrap().to_str().unwrap(), "1");
    let lines: Vec<&str> = csv.lines().collect();
    assert_eq!(lines.len(), 2);
    assert!(lines[0].contains("العنوان,الحالة,المنشئ"));
    assert!(lines[1].starts_with("صفحة جيما,محذوفة,"));
    assert!(!csv.contains("كتاب باءا"));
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
        daily_top: Vec::new(),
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
            html.matches("<th scope=\"row\"><a href=\"https://ar.wikipedia.org/wiki/")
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
async fn articles_page_renders_english_locale() {
    let (status, headers, body) = get_full(live_state(), "/articles?lang=en").await;
    assert_eq!(status, StatusCode::OK);
    let set_cookie = headers
        .get(header::SET_COOKIE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    assert!(set_cookie.contains("lang=en"));
    assert!(body.contains(r#"<html lang="en" dir="ltr">"#));
    assert!(body.contains("Articles"));
}

#[tokio::test]
async fn articles_page_renders_french_locale() {
    let (status, headers, body) = get_full(live_state(), "/articles?lang=fr").await;
    assert_eq!(status, StatusCode::OK);
    let set_cookie = headers
        .get(header::SET_COOKIE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    assert!(set_cookie.contains("lang=fr"));
    assert!(body.contains(r#"<html lang="fr" dir="ltr">"#));
}

#[tokio::test]
async fn articles_page_renders_german_locale() {
    let (status, headers, body) = get_full(live_state(), "/articles?lang=de").await;
    assert_eq!(status, StatusCode::OK);
    let set_cookie = headers
        .get(header::SET_COOKIE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    assert!(set_cookie.contains("lang=de"));
    assert!(body.contains(r#"<html lang="de" dir="ltr">"#));
}
