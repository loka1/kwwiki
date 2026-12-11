//! MediaWiki Action API client for ar.wikipedia.org.
//!
//! Connection plumbing only: no page reads this yet.

use serde::Deserialize;
use std::time::Duration;

pub const API_URL: &str = "https://ar.wikipedia.org/w/api.php";

#[derive(Clone)]
pub struct ArwikiClient {
    http: reqwest::Client,
}

impl ArwikiClient {
    pub fn new() -> Result<Self, reqwest::Error> {
        // reqwest is built with `rustls-tls-no-provider`; install ring first.
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
        let http = reqwest::Client::builder()
            .user_agent(concat!(
                "kwwiki/",
                env!("CARGO_PKG_VERSION"),
                " (https://github.com/loka1/kwwiki)"
            ))
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(15))
            .build()?;
        Ok(Self { http })
    }

    /// Cheap connectivity check: one `siteinfo` round trip.
    pub async fn siteinfo(&self) -> Result<General, reqwest::Error> {
        let response = self
            .http
            .get(API_URL)
            .query(&[
                ("action", "query"),
                ("meta", "siteinfo"),
                ("siprop", "general"),
                ("format", "json"),
                ("formatversion", "2"),
            ])
            .send()
            .await?
            .error_for_status()?
            .json::<SiteInfoResponse>()
            .await?;
        Ok(response.query.general)
    }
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
