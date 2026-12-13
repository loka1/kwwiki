//! Shared request/JSON plumbing for the Action API client.
//!
//! Transient failures are retried up to three attempts total: HTTP 429/503 and
//! MediaWiki `maxlag`/`ratelimited` errors. A `Retry-After` of at most five
//! seconds is honoured; otherwise the delay is 500 ms then 1000 ms. Other
//! statuses, decode errors and transport errors return as before.

use std::time::Duration;

use reqwest::header::RETRY_AFTER;
use reqwest::StatusCode;
use serde::Deserialize;
use serde_json::Value;

use super::{ApiResult, ArwikiClient, API_URL};

const ATTEMPTS: u32 = 3;
const RETRY_AFTER_CAP: Duration = Duration::from_secs(5);

impl ArwikiClient {
    pub(super) async fn json<T: for<'de> Deserialize<'de>>(
        &self,
        params: &[(&str, &str)],
    ) -> ApiResult<T> {
        let mut attempt = 0;
        loop {
            attempt += 1;
            let response = self.http.get(API_URL).query(params).send().await?;
            let status = response.status();
            let retry_after = parse_retry_after(
                response
                    .headers()
                    .get(RETRY_AFTER)
                    .and_then(|value| value.to_str().ok()),
            );

            if !status.is_success() {
                // Non-retryable statuses keep the original `error_for_status`
                // error; a retryable one is retried while attempts remain.
                if is_retryable_status(status) && attempt < ATTEMPTS {
                    let delay = retry_delay(attempt, retry_after);
                    tracing::warn!(
                        attempt,
                        status = status.as_u16(),
                        retry_after_ms = delay.as_millis() as u64,
                        "retrying Action API request after transient status"
                    );
                    tokio::time::sleep(delay).await;
                    continue;
                }
                return Err(response.error_for_status().unwrap_err().into());
            }

            let body = response.bytes().await?;
            let value: Value = match serde_json::from_slice(&body) {
                Ok(value) => value,
                // A malformed body is a decode failure, never retried.
                Err(error) => return Err(error.into()),
            };

            if let Some(code) = error_code(&value) {
                if is_retryable_code(code) && attempt < ATTEMPTS {
                    let delay = retry_delay(attempt, retry_after);
                    tracing::warn!(
                        attempt,
                        code,
                        retry_after_ms = delay.as_millis() as u64,
                        "retrying Action API request after transient MediaWiki error"
                    );
                    tokio::time::sleep(delay).await;
                    continue;
                }
                // Out of attempts or a non-transient error: surface the same
                // decode error the caller saw before retries existed.
                return Ok(serde_json::from_value(value)?);
            }

            return Ok(serde_json::from_value(value)?);
        }
    }
}

fn is_retryable_status(status: StatusCode) -> bool {
    matches!(status.as_u16(), 429 | 503)
}

fn is_retryable_code(code: &str) -> bool {
    matches!(code, "maxlag" | "ratelimited")
}

/// The `error.code` of a MediaWiki error envelope, if present.
fn error_code(value: &Value) -> Option<&str> {
    value.get("error")?.get("code")?.as_str()
}

/// Parses a `Retry-After` seconds value, capping it at five seconds.
///
/// Missing, non-numeric or larger-than-cap values yield `None` so the caller
/// falls back to the fixed backoff. HTTP-date forms are ignored.
fn parse_retry_after(value: Option<&str>) -> Option<Duration> {
    let seconds: u64 = value?.trim().parse().ok()?;
    let delay = Duration::from_secs(seconds);
    (delay <= RETRY_AFTER_CAP).then_some(delay)
}

/// Delay before the next attempt: `Retry-After` when usable, else 500 ms then
/// 1000 ms for attempts 1 and 2.
fn retry_delay(attempt: u32, retry_after: Option<Duration>) -> Duration {
    retry_after.unwrap_or(Duration::from_millis(500) * attempt)
}

#[cfg(test)]
mod tests {
    use super::*;
    use reqwest::header::HeaderMap;

    #[test]
    fn retries_only_429_and_503_statuses() {
        assert!(is_retryable_status(StatusCode::TOO_MANY_REQUESTS));
        assert!(is_retryable_status(StatusCode::SERVICE_UNAVAILABLE));
        assert!(!is_retryable_status(StatusCode::BAD_REQUEST));
        assert!(!is_retryable_status(StatusCode::OK));
        assert!(!is_retryable_status(StatusCode::INTERNAL_SERVER_ERROR));
    }

    #[test]
    fn retries_only_transient_mediawiki_error_codes() {
        assert!(is_retryable_code("maxlag"));
        assert!(is_retryable_code("ratelimited"));
        assert!(!is_retryable_code("badvalue"));

        let maxlag: Value =
            serde_json::from_str(r#"{"error":{"code":"maxlag","info":"Waiting for db"}}"#).unwrap();
        assert_eq!(error_code(&maxlag), Some("maxlag"));

        let ratelimited: Value =
            serde_json::from_str(r#"{"error":{"code":"ratelimited"}}"#).unwrap();
        assert_eq!(error_code(&ratelimited), Some("ratelimited"));

        let success: Value = serde_json::from_str(r#"{"batchcomplete":true}"#).unwrap();
        assert_eq!(error_code(&success), None);
    }

    #[test]
    fn parses_and_caps_retry_after() {
        assert_eq!(parse_retry_after(Some("2")), Some(Duration::from_secs(2)));
        assert_eq!(parse_retry_after(Some("5")), Some(Duration::from_secs(5)));
        assert_eq!(parse_retry_after(Some("6")), None);
        assert_eq!(parse_retry_after(Some("0")), Some(Duration::ZERO));
        assert_eq!(parse_retry_after(Some("soon")), None);
        assert_eq!(parse_retry_after(None), None);
    }

    #[test]
    fn backs_off_half_then_full_second() {
        assert_eq!(retry_delay(1, None), Duration::from_millis(500));
        assert_eq!(retry_delay(2, None), Duration::from_millis(1000));
        assert_eq!(
            retry_delay(1, Some(Duration::from_secs(2))),
            Duration::from_secs(2)
        );
    }

    #[test]
    fn retry_after_is_read_from_headers() {
        let mut headers = HeaderMap::new();
        headers.insert(RETRY_AFTER, "3".parse().unwrap());
        let parsed = parse_retry_after(headers.get(RETRY_AFTER).and_then(|v| v.to_str().ok()));
        assert_eq!(parsed, Some(Duration::from_secs(3)));
    }
}
