//! MediaWiki Action API client for ar.wikipedia.org.
//!
//! The refresh worker uses this for the participant list, account metadata and
//! (when a page has no cached value) reference counts. The replica supplies the
//! revision rows.

use serde::Deserialize;
use std::collections::HashMap;
use std::time::Duration;

use crate::model::{Participant, UserMeta};

pub const API_URL: &str = "https://ar.wikipedia.org/w/api.php";
const USER_AGENT: &str = "kwwiki/0.1 (competition analysis; contact: lokashafeek7755@gmail.com)";

#[derive(Clone)]
pub struct ArwikiClient {
    http: reqwest::Client,
}

pub type ApiResult<T> = Result<T, Box<dyn std::error::Error + Send + Sync>>;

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

    /// Count `<ref` occurrences for pages whose cached value is stale.
    pub async fn article_refs(
        &self,
        pages: &[(i64, String)],
    ) -> ApiResult<HashMap<i64, Option<i64>>> {
        let mut out = HashMap::new();
        for chunk in pages.chunks(50) {
            let titles = chunk
                .iter()
                .map(|(_, title)| title.as_str())
                .collect::<Vec<_>>()
                .join("|");
            let params = [
                ("action", "query"),
                ("prop", "revisions"),
                ("rvprop", "ids|content"),
                ("rvslots", "main"),
                ("titles", titles.as_str()),
                ("format", "json"),
                ("formatversion", "2"),
                ("maxlag", "5"),
            ];
            let response: RevisionsResponse = self.json(&params).await?;
            for page in response.query.pages {
                let refs = page
                    .revisions
                    .and_then(|revisions| revisions.into_iter().next())
                    .and_then(|revision| revision.slots)
                    .and_then(|slots| slots.main)
                    .map(|slot| slot.content.matches("<ref").count() as i64);
                out.insert(page.pageid, refs);
            }
            tokio::time::sleep(Duration::from_millis(150)).await;
        }
        Ok(out)
    }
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
    #[serde(default)]
    pageid: i64,
    #[serde(default)]
    revisions: Option<Vec<ApiRevision>>,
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
