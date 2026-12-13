use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

use axum::extract::{Request, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use tower_http::compression::{CompressionLayer, CompressionLevel};
use tracing_subscriber::EnvFilter;

/// Bodies smaller than this are cheaper to send raw than to compress.
const COMPRESSION_MIN_BYTES: u64 = 512;
/// Pages and JSON embed the 5-minute snapshot; always revalidate them.
const SNAPSHOT_CACHE_CONTROL: &str = "no-cache";

/// Compress gzip/brotli responses that are large enough and safe to encode.
#[derive(Clone, Copy)]
struct Compressible;

/// Marker for responses that must never be encoded, such as the health probe.
#[derive(Clone, Copy)]
struct NeverCompress;

impl tower_http::compression::predicate::Predicate for Compressible {
    fn should_compress<B>(&self, response: &Response<B>) -> bool
    where
        B: axum::body::HttpBody,
    {
        let headers = response.headers();
        // Never re-encode an already encoded body, and honour path-level opt-outs.
        if headers.contains_key(header::CONTENT_ENCODING)
            || response.extensions().get::<NeverCompress>().is_some()
        {
            return false;
        }
        if let Some(content_type) = headers
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
        {
            // Incrementally flushed streams and pre-compressed media stay untouched.
            if content_type.starts_with("text/event-stream")
                || content_type.starts_with("application/grpc")
                || content_type.starts_with("image/")
            {
                return false;
            }
        }
        if !response.status().is_success() {
            return false;
        }
        // The handler body is still intact here (axum empties HEAD afterwards), so
        // this sees the real size for both GET and HEAD.
        match response.body().size_hint().exact() {
            Some(bytes) => bytes >= COMPRESSION_MIN_BYTES,
            None => true,
        }
    }
}

/// Pages whose HTML is a pure function of the snapshot and the request URI.
/// `/status` is excluded because its refresh-run cards change independently.
const REVALIDATED_PAGES: [&str; 7] = [
    "/",
    "/overview",
    "/monitor",
    "/articles",
    "/users",
    "/indices",
    "/compare",
];

fn has_rolling_articles_range(query: Option<&str>) -> bool {
    let Some(query) = query else { return false };
    query.split('&').any(|pair| {
        let Some(value) = pair.strip_prefix("range=") else {
            return false;
        };
        matches!(
            value,
            "1h" | "6h" | "12h" | "1d" | "2d" | "3d" | "1w" | "2w" | "1m" | "3m"
        )
    })
}

/// Answer `If-None-Match` for snapshot pages before rendering them. The ETag
/// covers the process nonce, snapshot generation and full URI, so query-shaped
/// pages (e.g. `/articles?q=…`) never share a validator.
async fn page_etag(
    State(state): State<kwwiki::web::AppState>,
    request: Request,
    next: Next,
) -> Response {
    if request.method() != axum::http::Method::GET && request.method() != axum::http::Method::HEAD {
        return next.run(request).await;
    }
    let path = request.uri().path();
    if !REVALIDATED_PAGES.contains(&path) {
        return next.run(request).await;
    }
    // `/articles` filters rolling windows against wall-clock time, so its HTML
    // can change without a new snapshot. Leave those requests unvalidated;
    // fixed windows (`yesterday`/`all`) still get an ETag.
    if path == "/articles" && has_rolling_articles_range(request.uri().query()) {
        return next.run(request).await;
    }
    let snapshot = state.cache.get();
    let mut hasher = DefaultHasher::new();
    env!("KW_BUILD_FINGERPRINT").hash(&mut hasher);
    snapshot.generated_at.hash(&mut hasher);
    request
        .uri()
        .path_and_query()
        .map(|p| p.as_str())
        .hash(&mut hasher);
    let etag = format!("\"{:016x}\"", hasher.finish());
    if request
        .headers()
        .get(header::IF_NONE_MATCH)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value.split(',').any(|tag| tag.trim() == etag))
    {
        return (
            StatusCode::NOT_MODIFIED,
            [(header::ETAG, HeaderValue::from_str(&etag).unwrap())],
        )
            .into_response();
    }
    let mut response = next.run(request).await;
    if response.status().is_success() {
        if let Ok(value) = HeaderValue::from_str(&etag) {
            response.headers_mut().insert(header::ETAG, value);
        }
    }
    response
}

/// Snapshot pages and JSON must be revalidated; the health probe is left untouched.
async fn cache_control(request: Request, next: Next) -> Response {
    let path = request.uri().path().to_owned();
    let mut response = next.run(request).await;
    if path == "/healthz" {
        response.extensions_mut().insert(NeverCompress);
        return response;
    }
    if !response.headers().contains_key(header::CACHE_CONTROL) {
        response.headers_mut().insert(
            header::CACHE_CONTROL,
            header::HeaderValue::from_static(SNAPSHOT_CACHE_CONTROL),
        );
    }
    response
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()))
        .init();

    // `kwwiki backup [db] [dest]`: verified copy, then prune. Runs before the
    // database is opened so a missing file is an error, not a fresh empty DB.
    if std::env::args().nth(1).as_deref() == Some("backup") {
        let mut args = std::env::args().skip(2);
        let db_path = args
            .next()
            .map(std::path::PathBuf::from)
            .unwrap_or_else(kwwiki::db::path_from_env);
        let dest = args
            .next()
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| std::path::PathBuf::from("backups"));
        let archive = kwwiki::backup::run(&db_path, &dest, kwwiki::backup::DEFAULT_KEEP)?;
        println!("{}", archive.display());
        return Ok(());
    }

    let port: u16 = std::env::var("PORT")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(8000);
    let bind = std::env::var("BIND").unwrap_or_else(|_| format!("0.0.0.0:{port}"));

    // Fail fast on a malformed data/home.json instead of panicking per request.
    let _ = kwwiki::content::home();

    let db_path = kwwiki::db::path_from_env();
    let db = kwwiki::db::Db::open_with_retry(&db_path, 5)?;
    tracing::info!(path = %db_path.display(), version = %db.schema_version()?, "sqlite ready");

    if std::env::args().nth(1).as_deref() == Some("refresh") {
        let started = kwwiki::time::now();
        match kwwiki::refresh::run(&db).await {
            Ok(report) => {
                tracing::info!(
                    participants = report.participants,
                    events = report.events,
                    articles = report.articles,
                    refs = report.refs,
                    source = %report.source,
                    "refresh finished"
                );
                return Ok(());
            }
            Err(error) => {
                let _ = db.record_refresh_run(started, "error", "replica+api", &error.to_string());
                tracing::error!(%error, "refresh failed");
                return Err(error);
            }
        }
    }

    if std::env::var("ARWIKI_PROBE").as_deref() == Ok("1") {
        match kwwiki::arwiki::ArwikiClient::new() {
            Ok(client) => match client.siteinfo().await {
                Ok(general) => {
                    tracing::info!(site = %general.sitename, generator = %general.generator, "arwiki connected")
                }
                Err(error) => tracing::warn!(error = ?error, "arwiki probe failed"),
            },
            Err(error) => {
                tracing::warn!(error = ?error, "arwiki client unavailable; probe skipped")
            }
        }
    }

    let cache = kwwiki::web::SnapshotCache::new(&db);
    let state = kwwiki::web::AppState { db, cache };

    let listener = tokio::net::TcpListener::bind(&bind).await?;
    tracing::info!("listening on {bind}");

    let app = kwwiki::web::router(state.clone())
        .layer(middleware::from_fn_with_state(state, page_etag))
        .layer(middleware::from_fn(cache_control))
        .layer(
            CompressionLayer::new()
                .quality(CompressionLevel::Precise(6))
                .compress_when(Compressible),
        );

    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await?;

    Ok(())
}

async fn shutdown_signal() {
    let _ = tokio::signal::ctrl_c().await;
    tracing::info!("shutting down");
}
