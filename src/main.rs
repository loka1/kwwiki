use axum::extract::Request;
use axum::http::header;
use axum::middleware::{self, Next};
use axum::response::Response;
use tower_http::compression::CompressionLayer;
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()))
        .init();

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

    let arwiki = kwwiki::arwiki::ArwikiClient::new()?;
    if std::env::var("ARWIKI_PROBE").as_deref() == Ok("1") {
        match arwiki.siteinfo().await {
            Ok(general) => {
                tracing::info!(site = %general.sitename, generator = %general.generator, "arwiki connected")
            }
            Err(error) => tracing::warn!(error = ?error, "arwiki probe failed"),
        }
    }

    let cache = kwwiki::web::SnapshotCache::new(&db);
    let state = kwwiki::web::AppState { db, arwiki, cache };

    let listener = tokio::net::TcpListener::bind(&bind).await?;
    tracing::info!("listening on {bind}");

    let app = kwwiki::web::router(state)
        .layer(middleware::from_fn(cache_control))
        .layer(CompressionLayer::new().compress_when(Compressible));

    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await?;

    Ok(())
}

async fn shutdown_signal() {
    let _ = tokio::signal::ctrl_c().await;
    tracing::info!("shutting down");
}
