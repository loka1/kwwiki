//! MediaWiki Action API client for ar.wikipedia.org.
//!
//! The refresh worker uses this for the participant list, account metadata and
//! (when a page has no cached value) reference counts. The replica supplies the
//! revision rows.

mod articles;
mod http;
mod participants;

use std::time::Duration;

pub use articles::{ArticleMetaBatch, General};
pub use participants::parse_participants;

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
}
