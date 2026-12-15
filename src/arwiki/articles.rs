//! Siteinfo and article metadata (refs, langlinks, images, categories).

use serde::Deserialize;
use std::collections::HashMap;
use std::time::Duration;

use crate::model::{ArticleMeta, ArticleStatus};

use super::{ApiResult, ArwikiClient};

/// One metadata fetch: `pages` for titles that still exist and `missing` for
/// the page ids the API answered with `pageid: null` (deleted pages).
#[derive(Debug, Default)]
pub struct ArticleMetaBatch {
    pub pages: HashMap<i64, ArticleMeta>,
    pub missing: Vec<i64>,
}

impl ArwikiClient {
    /// Cheap connectivity check: one `siteinfo` round trip.
    pub async fn siteinfo(&self) -> Result<General, reqwest::Error> {
        let mut params = base_params();
        params.extend([
            ("action", "query"),
            ("meta", "siteinfo"),
            ("siprop", "general"),
        ]);
        let response = self
            .http
            .get(super::API_URL)
            .query(&params)
            .send()
            .await?
            .error_for_status()?
            .json::<SiteInfoResponse>()
            .await?;
        Ok(response.query.general)
    }

    /// One `prop=info` query per ≤50 pages to classify each created page as
    /// live, redirected, or deleted. Matching is by normalized title: a page
    /// moved away leaves a redirect at the original title with a different id.
    pub async fn article_statuses(
        &self,
        pages: &[(i64, String)],
    ) -> ApiResult<HashMap<i64, ArticleStatus>> {
        let mut out = HashMap::new();
        for chunk in pages.chunks(50) {
            let titles = chunk
                .iter()
                .map(|(_, title)| title.as_str())
                .collect::<Vec<_>>()
                .join("|");
            let params = [
                ("action", "query"),
                ("prop", "info"),
                ("titles", titles.as_str()),
                ("format", "json"),
                ("formatversion", "2"),
                ("maxlag", "5"),
            ];
            let response: RevisionsResponse = self.json(&params).await?;
            collect_statuses(response, chunk, &mut out);
            tokio::time::sleep(Duration::from_millis(150)).await;
        }
        Ok(out)
    }

    /// One query per ≤50 pages: wikitext plus langlinks, images and categories.
    ///
    /// `maxlag=5` and the 150 ms pause match the rest of the client. A page
    /// without a revision (deleted, missing, redirect in another namespace)
    /// reports no refs and no infobox but still yields its list counts.
    pub async fn article_metadata(&self, pages: &[(i64, String)]) -> ApiResult<ArticleMetaBatch> {
        let mut out = ArticleMetaBatch::default();
        for chunk in pages.chunks(50) {
            let titles = chunk
                .iter()
                .map(|(_, title)| title.as_str())
                .collect::<Vec<_>>()
                .join("|");
            let params = [
                ("action", "query"),
                ("prop", "info|revisions|langlinks|images|categories"),
                ("rvprop", "content|timestamp"),
                ("rvslots", "main"),
                ("lllimit", "max"),
                ("imlimit", "max"),
                ("cllimit", "max"),
                ("titles", titles.as_str()),
                ("format", "json"),
                ("formatversion", "2"),
                ("maxlag", "5"),
            ];
            let response: RevisionsResponse = self.json(&params).await?;
            let (found, missing_titles) = collect_meta(response);
            out.pages.extend(found);
            out.missing.extend(missing_ids(chunk, &missing_titles));
            tokio::time::sleep(Duration::from_millis(150)).await;
        }
        Ok(out)
    }
}

/// Keep only pages that have a real, positive page id. A page deleted between
/// the replica pass and this query is returned with `pageid: null`; one such
/// page must not drop the metadata of the whole batch. Missing titles are
/// returned so the caller can tombstone their page ids.
fn collect_meta(response: RevisionsResponse) -> (HashMap<i64, ArticleMeta>, Vec<String>) {
    let mut out = HashMap::new();
    let mut missing = Vec::new();
    for page in response.query.pages {
        let title = page.title.clone();
        match page.pageid.filter(|page_id| *page_id > 0) {
            Some(page_id) => {
                out.insert(page_id, page_meta(page));
            }
            None => missing.push(title),
        }
    }
    (out, missing)
}

/// Map the titles the API reported as missing back to the page ids the worker
/// asked for. Titles are compared with underscores folded to spaces because
/// the API may normalize them.
fn collect_statuses(
    response: RevisionsResponse,
    chunk: &[(i64, String)],
    out: &mut HashMap<i64, ArticleStatus>,
) {
    let wanted: HashMap<String, i64> = chunk
        .iter()
        .map(|(page_id, title)| (title_key(title), *page_id))
        .collect();
    for page in response.query.pages {
        let Some(page_id) = wanted.get(&title_key(&page.title)).copied() else {
            continue;
        };
        let returned_id = page.pageid.filter(|id| *id > 0);
        let status = if page.missing || returned_id.is_none() {
            ArticleStatus::Deleted
        } else if page.redirect {
            // A redirect at the old title (typically after a move) means the
            // created article is no longer a live article at that title.
            ArticleStatus::Redirected
        } else if returned_id == Some(page_id) {
            ArticleStatus::Live
        } else {
            // The original page id vanished and the title was recreated as a
            // different page: the participant's creation was deleted.
            ArticleStatus::Deleted
        };
        out.insert(page_id, status);
    }
}

fn missing_ids(chunk: &[(i64, String)], titles: &[String]) -> Vec<i64> {
    if titles.is_empty() {
        return Vec::new();
    }
    let wanted: HashMap<String, i64> = chunk
        .iter()
        .map(|(page_id, title)| (title_key(title), *page_id))
        .collect();
    titles
        .iter()
        .filter_map(|title| wanted.get(&title_key(title)).copied())
        .collect()
}

fn title_key(title: &str) -> String {
    title.trim().replace('_', " ")
}

/// Turn one `prop=revisions|langlinks|images|categories` page into metadata.
fn page_meta(page: ApiPage) -> ArticleMeta {
    let ApiPage {
        revisions,
        langlinks,
        images,
        categories,
        redirect,
        ..
    } = page;
    let content = revisions
        .and_then(|revisions| revisions.into_iter().next())
        .and_then(|revision| revision.slots)
        .and_then(|slots| slots.main)
        .map(|slot| slot.content);
    let infobox = content.as_deref().map(has_infobox);
    let refs = content.as_deref().map(count_refs);
    ArticleMeta {
        refs,
        langlinks: Some(langlinks.len() as i64),
        images: Some(images.len() as i64),
        categories: Some(categories.len() as i64),
        infobox,
        status: if redirect {
            ArticleStatus::Redirected
        } else {
            ArticleStatus::Live
        },
    }
}

/// `<ref>`, `<ref name=…>` and `<ref/>` open a citation; `<references/>` (or
/// `<references>`) is the list placeholder and must not count. Matching the
/// tag boundary is stricter than counting `<ref` substrings.
fn count_refs(wikitext: &str) -> i64 {
    wikitext
        .match_indices("<ref")
        .filter(|(index, _)| {
            matches!(
                wikitext[index + 4..].chars().next(),
                Some('>' | '/' | ' ' | '\t' | '\n' | '\r') | None
            )
        })
        .count() as i64
}

/// `{{معلومات` (Arabic infobox), `{{Infobox`, or `{{infobox`.
fn has_infobox(wikitext: &str) -> bool {
    wikitext.contains("{{معلومات")
        || wikitext.contains("{{Infobox")
        || wikitext.contains("{{infobox")
}

fn base_params() -> Vec<(&'static str, &'static str)> {
    vec![("format", "json"), ("formatversion", "2"), ("maxlag", "5")]
}

#[derive(Debug, Deserialize)]
struct SiteInfoResponse {
    query: SiteInfoQuery,
}

#[derive(Debug, Deserialize)]
struct SiteInfoQuery {
    general: General,
}

#[derive(Debug, Deserialize)]
pub struct General {
    pub sitename: String,
    pub generator: String,
}

#[derive(Debug, Deserialize)]
struct RevisionsResponse {
    query: RevisionsQuery,
}

#[derive(Debug, Deserialize)]
struct RevisionsQuery {
    #[serde(default)]
    pages: Vec<ApiPage>,
}

#[derive(Debug, Deserialize)]
struct ApiPage {
    /// Deleted/missing pages come back without a page id (`pageid: null`).
    #[serde(default)]
    pageid: Option<i64>,
    /// Echoed back by the API; used to tie a missing page to the requested id.
    #[serde(default)]
    title: String,
    #[serde(default)]
    redirect: bool,
    #[serde(default)]
    missing: bool,
    #[serde(default)]
    revisions: Option<Vec<ApiRevision>>,
    /// List props are counted only; their item shape is not modelled.
    #[serde(default)]
    langlinks: Vec<serde_json::Value>,
    #[serde(default)]
    images: Vec<serde_json::Value>,
    #[serde(default)]
    categories: Vec<serde_json::Value>,
}

#[derive(Debug, Deserialize)]
struct ApiRevision {
    #[serde(default)]
    slots: Option<ApiSlots>,
}

#[derive(Debug, Deserialize)]
struct ApiSlots {
    #[serde(default)]
    main: Option<ApiSlot>,
}

#[derive(Debug, Deserialize)]
struct ApiSlot {
    #[serde(default)]
    content: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Shape of `prop=revisions|langlinks|images|categories&formatversion=2`.
    const METADATA: &str = r#"{
        "batchcomplete": true,
        "query": { "pages": [
            {
                "pageid": 11,
                "ns": 0,
                "title": "ألف",
                "langlinks": [{"lang": "en", "title": "Alpha"}, {"lang": "fr", "title": "Alpha"}],
                "images": [{"ns": 6, "title": "ملف:One.svg"}],
                "categories": [
                    {"ns": 14, "title": "تصنيف:أ"},
                    {"ns": 14, "title": "تصنيف:ب"},
                    {"ns": 14, "title": "تصنيف:ج"}
                ],
                "revisions": [{"revid": 5, "timestamp": "2026-12-10T00:00:00Z",
                    "slots": {"main": {"content": "نص <ref name=\"a\"/><ref>b</ref> {{معلومات شخص|اسم=أ}}"}}}]
            },
            {
                "pageid": 12,
                "title": "باء",
                "langlinks": [],
                "images": [],
                "categories": [{"ns": 14, "title": "تصنيف:د"}],
                "revisions": [{"revid": 6, "slots": {"main": {"content": "{{Infobox writer}}\nبدون مراجع"}}}]
            },
            {"pageid": null, "title": "جيم", "missing": true}
        ]}
    }"#;

    #[test]
    fn references_tag_is_not_counted_as_a_ref() {
        // Only the citation list placeholder: not a citation.
        assert_eq!(count_refs("نص <references/>"), 0);
        assert_eq!(count_refs("نص <references>\n</references>"), 0);
        // Real citations are still counted, with the placeholder ignored.
        assert_eq!(count_refs("<ref name=\"a\"/><ref>b</ref><references/>"), 2);
        assert_eq!(count_refs("<ref\nname=\"a\">b</ref>"), 1);
    }

    #[test]
    fn parses_article_metadata_per_page() {
        let response: RevisionsResponse = serde_json::from_str(METADATA).unwrap();
        let mut pages = response.query.pages.into_iter();
        let first = page_meta(pages.next().unwrap());
        assert_eq!(first.refs, Some(2));
        assert_eq!(first.langlinks, Some(2));
        assert_eq!(first.images, Some(1));
        assert_eq!(first.categories, Some(3));
        assert_eq!(first.infobox, Some(true));

        let second = page_meta(pages.next().unwrap());
        assert_eq!(second.refs, Some(0));
        assert_eq!(second.langlinks, Some(0));
        assert_eq!(second.images, Some(0));
        assert_eq!(second.categories, Some(1));
        assert_eq!(second.infobox, Some(true));

        let missing = page_meta(pages.next().unwrap());
        assert_eq!(missing.refs, None);
        assert_eq!(missing.infobox, None);
        assert_eq!(missing.langlinks, Some(0));
    }

    #[test]
    fn deleted_pages_are_skipped_not_fatal() {
        let response: RevisionsResponse = serde_json::from_str(METADATA).unwrap();
        assert_eq!(response.query.pages.len(), 3);
        let (found, missing) = collect_meta(response);
        let mut ids: Vec<i64> = found.keys().copied().collect();
        ids.sort_unstable();
        assert_eq!(ids, [11, 12]);
        assert_eq!(missing, ["جيم"]);
    }

    #[test]
    fn maps_missing_titles_back_to_requested_page_ids() {
        let chunk = vec![
            (11, "ألف".to_string()),
            (12, "باء".to_string()),
            (13, "جيم".to_string()),
        ];
        assert_eq!(missing_ids(&chunk, &["جيم".to_string()]), [13]);
        // Missing pages the caller did not ask for are ignored.
        assert_eq!(missing_ids(&chunk, &["دال".to_string()]), Vec::<i64>::new());
        // API title normalization (underscores) still resolves.
        assert_eq!(
            missing_ids(&chunk, &["باء جديدة".to_string()]),
            Vec::<i64>::new()
        );
        let underscored = vec![(12, "باء_جديدة".to_string())];
        assert_eq!(missing_ids(&underscored, &["باء جديدة".to_string()]), [12]);
        assert!(missing_ids(&chunk, &[]).is_empty());
        assert_eq!(title_key(" ألف_باء "), "ألف باء");
    }

    #[test]
    fn classifies_live_redirected_and_deleted_pages() {
        let response: RevisionsResponse = serde_json::from_str(
            r#"{
                "query": { "pages": [
                    {"pageid": 11, "title": "ألف"},
                    {"pageid": 22, "title": "باء", "redirect": true},
                    {"pageid": null, "title": "جيم", "missing": true},
                    {"pageid": 25, "title": "راء"}
                ] }
            }"#,
        )
        .unwrap();
        let chunk = vec![
            (11, "ألف".to_string()),
            (12, "باء".to_string()),
            (13, "جيم".to_string()),
            (14, "دال".to_string()),
            (15, "راء".to_string()),
        ];
        let mut out = HashMap::new();
        collect_statuses(response, &chunk, &mut out);
        assert_eq!(out.get(&11), Some(&ArticleStatus::Live));
        assert_eq!(out.get(&12), Some(&ArticleStatus::Redirected));
        assert_eq!(out.get(&13), Some(&ArticleStatus::Deleted));
        // A title recreated under a different page id is a deleted creation.
        assert_eq!(out.get(&15), Some(&ArticleStatus::Deleted));
        // A title the API did not echo leaves the previous status untouched.
        assert!(!out.contains_key(&14));
    }

    #[test]
    fn metadata_marks_redirect_pages() {
        let response: RevisionsResponse = serde_json::from_str(
            r##"{"query":{"pages":[
                {"pageid":22,"title":"باء","redirect":true,
                 "revisions":[{"slots":{"main":{"content":"#تحويل [[ألف]]"}}}]}
            ]}}"##,
        )
        .unwrap();
        let page = response.query.pages.into_iter().next().unwrap();
        let meta = page_meta(page);
        assert_eq!(meta.status, ArticleStatus::Redirected);
        assert_eq!(meta.refs, Some(0));
    }

    #[test]
    fn detects_both_infobox_markers() {
        assert!(has_infobox("{{معلومات لاعب"));
        assert!(has_infobox("{{Infobox settlement"));
        assert!(has_infobox("{{infobox book"));
        assert!(!has_infobox("{{مصدر|تاريخ=ديسمبر 2026}}"));
    }
}
