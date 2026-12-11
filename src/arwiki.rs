//! MediaWiki Action API client for ar.wikipedia.org.
//!
//! The refresh worker uses this for the participant list, account metadata and
//! (when a page has no cached value) reference counts. The replica supplies the
//! revision rows.

use serde::Deserialize;
use std::collections::HashMap;
use std::time::Duration;

use crate::model::{ArticleMeta, Participant, UserMeta};

pub const API_URL: &str = "https://ar.wikipedia.org/w/api.php";
const USER_AGENT: &str = "kwwiki/0.1 (competition analysis; contact: lokashafeek7755@gmail.com)";

#[derive(Clone)]
pub struct ArwikiClient {
    http: reqwest::Client,
}

pub type ApiResult<T> = Result<T, Box<dyn std::error::Error + Send + Sync>>;

/// One metadata fetch: `pages` for titles that still exist and `missing` for
/// the page ids the API answered with `pageid: null` (deleted pages).
#[derive(Debug, Default)]
pub struct ArticleMetaBatch {
    pub pages: HashMap<i64, ArticleMeta>,
    pub missing: Vec<i64>,
}

impl ArwikiClient {
    pub fn new() -> Result<Self, reqwest::Error> {
        // reqwest is built with `rustls-tls-no-provider`; install ring first.
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
        let http = reqwest::Client::builder()
            .user_agent(USER_AGENT)
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(30))
            .build()?;
        Ok(Self { http })
    }

    async fn json<T: for<'de> Deserialize<'de>>(&self, params: &[(&str, &str)]) -> ApiResult<T> {
        let response = self
            .http
            .get(API_URL)
            .query(params)
            .send()
            .await?
            .error_for_status()?
            .json::<T>()
            .await?;
        Ok(response)
    }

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
            .get(API_URL)
            .query(&params)
            .send()
            .await?
            .error_for_status()?
            .json::<SiteInfoResponse>()
            .await?;
        Ok(response.query.general)
    }

    pub async fn participants(&self) -> ApiResult<Vec<Participant>> {
        let params = [
            ("action", "parse"),
            (
                "page",
                "ويكيبيديا:مسابقة ويكيبيديا العربية الكبرى/المشاركون",
            ),
            ("prop", "wikitext"),
            ("format", "json"),
            ("formatversion", "2"),
            ("maxlag", "5"),
        ];
        let response: ParseResponse = self.json(&params).await?;
        Ok(parse_participants(&response.parse.wikitext))
    }

    pub async fn users_info(&self, names: &[String]) -> ApiResult<HashMap<String, UserMeta>> {
        let mut out = HashMap::new();
        for chunk in names.chunks(50) {
            let joined = chunk.join("|");
            let params = [
                ("action", "query"),
                ("list", "users"),
                ("ususers", joined.as_str()),
                ("usprop", "editcount|registration|groups"),
                ("format", "json"),
                ("formatversion", "2"),
                ("maxlag", "5"),
            ];
            let response: UsersResponse = self.json(&params).await?;
            for (requested, user) in chunk.iter().zip(response.query.users) {
                out.insert(
                    requested.clone(),
                    UserMeta {
                        registered: user.registration.unwrap_or_default(),
                        editcount: user.editcount.unwrap_or(0),
                        groups: user.groups.unwrap_or_default(),
                    },
                );
            }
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
                ("prop", "revisions|langlinks|images|categories"),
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
        ..
    } = page;
    let content = revisions
        .and_then(|revisions| revisions.into_iter().next())
        .and_then(|revision| revision.slots)
        .and_then(|slots| slots.main)
        .map(|slot| slot.content);
    let infobox = content.as_deref().map(has_infobox);
    let refs = content
        .as_deref()
        .map(|text| text.matches("<ref").count() as i64);
    ArticleMeta {
        refs,
        langlinks: Some(langlinks.len() as i64),
        images: Some(images.len() as i64),
        categories: Some(categories.len() as i64),
        infobox,
    }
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

/// Parse rows like `{{.../مشارك|المستخدم=Name|الحالة=مقبول}}`.
///
/// The two documentation rows are skipped, bidi marks are trimmed, and names
/// are deduplicated in list order.
pub fn parse_participants(wikitext: &str) -> Vec<Participant> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for line in wikitext.lines() {
        let Some(marker) = line.find("المستخدم=") else {
            continue;
        };
        let rest = &line[marker + "المستخدم=".len()..];
        let name = rest
            .split(['|', '}'])
            .next()
            .unwrap_or("")
            .trim()
            .trim_matches('\u{200e}')
            .trim_matches('\u{200f}')
            .trim()
            .to_string();
        if name.is_empty() || name == "اسم المستخدم" || name == "مثال" {
            continue;
        }
        let status = line
            .split("الحالة=")
            .nth(1)
            .and_then(|rest| rest.split(['|', '}']).next())
            .unwrap_or("")
            .trim()
            .trim_matches('\u{200e}')
            .trim_matches('\u{200f}')
            .to_string();
        if !seen.insert(name.clone()) {
            continue;
        }
        out.push(Participant {
            name,
            status: if status.is_empty() {
                "جديد".into()
            } else {
                status
            },
        });
    }
    out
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
struct ParseResponse {
    parse: ParseBody,
}

#[derive(Debug, Deserialize)]
struct ParseBody {
    wikitext: String,
}

#[derive(Debug, Deserialize)]
struct UsersResponse {
    query: UsersQuery,
}

#[derive(Debug, Deserialize)]
struct UsersQuery {
    #[serde(default)]
    users: Vec<ApiUser>,
}

#[derive(Debug, Deserialize)]
struct ApiUser {
    #[serde(default)]
    editcount: Option<i64>,
    #[serde(default)]
    registration: Option<String>,
    #[serde(default)]
    groups: Option<Vec<String>>,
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
    fn detects_both_infobox_markers() {
        assert!(has_infobox("{{معلومات لاعب"));
        assert!(has_infobox("{{Infobox settlement"));
        assert!(has_infobox("{{infobox book"));
        assert!(!has_infobox("{{مصدر|تاريخ=ديسمبر 2026}}"));
    }

    #[test]
    fn parses_participants_and_skips_examples() {
        let text = r#"
<!-- {{وب:مسابقة ويكيبيديا العربية الكبرى/مشارك|المستخدم=اسم المستخدم|الحالة=جديد }} -->
{{وب:مسابقة ويكيبيديا العربية الكبرى/مشارك|المستخدم=مثال|الحالة=جديد }}
{{وب:مسابقة ويكيبيديا العربية الكبرى/مشارك|المستخدم=Alpha|الحالة=مقبول}}
{{وب:مسابقة ويكيبيديا العربية الكبرى/مشارك|المستخدم=Beta|الحالة=جديد}}
{{وب:مسابقة ويكيبيديا العربية الكبرى/مشارك|المستخدم=Alpha|الحالة=مقبول}}
"#;
        let rows = parse_participants(text);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].name, "Alpha");
        assert_eq!(rows[0].status, "مقبول");
        assert_eq!(rows[1].name, "Beta");
    }
}
