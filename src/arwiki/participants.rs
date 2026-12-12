//! Participant list and account metadata queries.

use serde::Deserialize;
use std::collections::HashMap;
use std::time::Duration;

use crate::model::{Participant, UserMeta};

use super::{ApiResult, ArwikiClient};

impl ArwikiClient {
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
