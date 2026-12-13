//! Crawl surface (`/robots.txt`, `/sitemap.xml`), health probe, the 404
//! fallback, the status page with its shared data, and the debug reload
//! version.

use askama::Template;
use askama_web::WebTemplate;
use axum::extract::{OriginalUri, State};
use axum::http::{header, Method, StatusCode};
use axum::response::{IntoResponse, Json, Response};

use crate::content::HomeContent;
use crate::db::Db;
use crate::model::Snapshot;
use crate::time;
use crate::time::arabic_count;

use super::pages::page_content;
use super::{meta_status, AppState, MetaStatus};

/// Rendered for any unmatched path or method. It reuses the site shell so a
/// mistyped link still lands on a full page with working navigation.
#[derive(Template, WebTemplate)]
#[template(path = "404.html")]
pub struct NotFoundTemplate {
    pub css: &'static str,
    pub live_reload: bool,
    pub content: HomeContent,
    pub meta: MetaStatus,
    pub active_tab: &'static str,
    /// Attempted request path, already percent-decoded; the template escapes it.
    pub path: String,
}

/// Freshness window of the status surface. Deliberately shorter than the
/// shell's window: an operator checking status should see a missed run sooner.
pub(super) const STATUS_STALE_AFTER_S: i64 = 5 * 60;

/// Last `refresh_runs` row, without its free-form detail: that text is for the
/// logs, and the status surface must not leak paths or error internals.
#[derive(Clone)]
pub struct RefreshRunView {
    pub finished_at: Option<i64>,
    pub status: String,
    pub duration_s: Option<i64>,
}

/// Machine-readable status, shared by `/api/status` and `/status` so the JSON
/// and the page can never disagree about freshness.
pub struct StatusData {
    pub now: i64,
    pub has_snapshot: bool,
    pub generated_at: Option<i64>,
    /// Snapshot freshness: `now - generated_at`, clamped at zero.
    pub age_s: Option<i64>,
    pub stale: bool,
    /// Newest stored revision: how far the replica ingestion got.
    pub latest_revision_at: Option<i64>,
    /// Ingestion lag: `generated_at - latest_revision_at`, clamped at zero.
    /// `None` without a snapshot or without any stored revision.
    pub replica_lag_s: Option<i64>,
    pub articles_total: usize,
    pub participants_total: usize,
    pub schema_version: Option<String>,
    pub refresh: Option<RefreshRunView>,
}

impl StatusData {
    pub(super) fn json(&self) -> serde_json::Value {
        serde_json::json!({
            "now": self.now,
            "generated_at": self.generated_at,
            "age_s": self.age_s,
            "stale": self.stale,
            "latest_revision_at": self.latest_revision_at,
            "replica_lag_s": self.replica_lag_s,
            "articles_total": self.articles_total,
            "participants_total": self.participants_total,
            "schema_version": self.schema_version,
            "refresh": self.refresh.as_ref().map(|run| serde_json::json!({
                "finished_at": run.finished_at,
                "status": run.status,
                "duration_s": run.duration_s,
            })),
        })
    }
}

/// Values the status page renders server-side; the page script re-renders the
/// same cards from `/api/status` every minute.
pub struct StatusView {
    pub has_snapshot: bool,
    pub generated_epoch: i64,
    pub chip_text: String,
    pub chip_class: &'static str,
    pub age: String,
    pub generated: String,
    pub latest_revision: String,
    pub replica_lag: String,
    pub articles: String,
    pub participants: String,
    pub schema_version: String,
    pub refresh_status: String,
    pub refresh_status_class: &'static str,
    pub refresh_time: String,
    pub refresh_duration: String,
}

#[derive(Template, WebTemplate)]
#[template(path = "status.html")]
pub struct StatusTemplate {
    pub css: &'static str,
    pub live_reload: bool,
    pub content: HomeContent,
    pub meta: MetaStatus,
    pub active_tab: &'static str,
    pub status: StatusView,
}

/// Read the last refresh run directly: the existing helper selects only
/// `started_at`, and the status surface needs the finish time for its duration.
pub(super) fn last_refresh_run(db: &Db) -> Option<RefreshRunView> {
    let conn = db.conn();
    let mut stmt = conn
        .prepare(
            "SELECT started_at, finished_at, status FROM refresh_runs ORDER BY id DESC LIMIT 1",
        )
        .ok()?;
    let mut rows = stmt.query([]).ok()?;
    let row = rows.next().ok()??;
    let started_at: i64 = row.get(0).ok()?;
    let finished_at: Option<i64> = row.get(1).ok()?;
    let status: String = row.get(2).ok()?;
    let duration_s = finished_at
        .filter(|finished| *finished >= started_at)
        .map(|finished| finished - started_at);
    Some(RefreshRunView {
        finished_at,
        status,
        duration_s,
    })
}

pub(super) fn status_data(state: &AppState, snapshot: &Snapshot) -> StatusData {
    let now = time::now();
    let has_snapshot = snapshot.is_live();
    let generated_at = has_snapshot.then_some(snapshot.generated_at);
    let age_s = generated_at.map(|generated| now.saturating_sub(generated).max(0));
    let stale = match age_s {
        Some(age) => age >= STATUS_STALE_AFTER_S,
        None => true,
    };
    let latest_revision_at = state.db.latest_event_ts().unwrap_or_else(|error| {
        tracing::warn!(%error, "latest revision query failed");
        None
    });
    let replica_lag_s = generated_at
        .zip(latest_revision_at)
        .map(|(generated, latest)| generated.saturating_sub(latest).max(0));
    StatusData {
        now,
        has_snapshot,
        generated_at,
        age_s,
        stale,
        latest_revision_at,
        replica_lag_s,
        articles_total: snapshot.articles.len(),
        participants_total: snapshot.participants_total,
        schema_version: state.db.schema_version().ok(),
        refresh: last_refresh_run(&state.db),
    }
}

/// Two minutes of clock/commit skew is treated as caught up.
const REPLICA_SYNC_TOLERANCE_S: i64 = 2 * 60;
const SECONDS_PER_HOUR: i64 = 3_600;
const SECONDS_PER_DAY: i64 = 86_400;

/// Arabic phrase for a measured lag: «متزامن» within the commit/clock-skew
/// tolerance, then minutes, hours with minutes, or days with hours. Non-zero
/// remainders are appended as a second counted noun; zero remainders are
/// dropped.
pub(super) fn replica_lag_phrase(lag_s: i64) -> String {
    if lag_s <= REPLICA_SYNC_TOLERANCE_S {
        return "متزامن".into();
    }
    if lag_s < SECONDS_PER_HOUR {
        return format!("متأخر {}", minutes_phrase(lag_s / 60));
    }
    if lag_s < SECONDS_PER_DAY {
        let hours = lag_s / SECONDS_PER_HOUR;
        let minutes = (lag_s % SECONDS_PER_HOUR) / 60;
        let hours = hours_phrase(hours);
        return match minutes {
            0 => format!("متأخر {hours}"),
            _ => format!("متأخر {hours} و{}", minutes_phrase(minutes)),
        };
    }
    let days = lag_s / SECONDS_PER_DAY;
    let hours = (lag_s % SECONDS_PER_DAY) / SECONDS_PER_HOUR;
    let days = days_phrase(days);
    match hours {
        0 => format!("متأخر {days}"),
        _ => format!("متأخر {days} و{}", hours_phrase(hours)),
    }
}

/// «متزامن» inside the tolerance, otherwise `replica_lag_phrase`; `—` when
/// there is no snapshot or no stored revision, so the page never implies a lag
/// it cannot measure.
pub(super) fn replica_lag_label(lag_s: Option<i64>) -> String {
    match lag_s {
        None => "—".into(),
        Some(lag) => replica_lag_phrase(lag),
    }
}

fn minutes_phrase(value: i64) -> String {
    arabic_count(value, "دقيقة واحدة", "دقيقتان", "دقائق", "دقيقة")
}

fn hours_phrase(value: i64) -> String {
    arabic_count(value, "ساعة واحدة", "ساعتان", "ساعات", "ساعة")
}

fn days_phrase(value: i64) -> String {
    arabic_count(value, "يوم واحد", "يومان", "أيام", "يومًا")
}

/// Arabic duration from seconds up, matching the site's counted-noun style.
pub(super) fn human_seconds(seconds: i64) -> String {
    let seconds = seconds.max(0);
    if seconds < 60 {
        return arabic_count(seconds, "ثانية واحدة", "ثانيتان", "ثوانٍ", "ثانية");
    }
    let minutes = seconds / 60;
    if minutes < 60 {
        return arabic_count(minutes, "دقيقة واحدة", "دقيقتان", "دقائق", "دقيقة");
    }
    let hours = minutes / 60;
    if hours < 24 {
        return arabic_count(hours, "ساعة واحدة", "ساعتان", "ساعات", "ساعة");
    }
    arabic_count(hours / 24, "يوم واحد", "يومان", "أيام", "يومًا")
}

pub(super) fn refresh_label(status: &str) -> String {
    match status {
        "ok" => "ناجح".into(),
        "error" => "فاشل".into(),
        other => other.to_string(),
    }
}

impl StatusView {
    fn new(data: &StatusData) -> Self {
        let refresh = data.refresh.as_ref();
        let (chip_text, chip_class) = if !data.has_snapshot {
            ("بانتظار أول تحديث".to_string(), "wait")
        } else if data.stale {
            ("بيانات قديمة".to_string(), "stale")
        } else {
            ("بيانات حديثة".to_string(), "fresh")
        };
        let count = |value: usize| {
            if data.has_snapshot {
                time::format_num(value as i64)
            } else {
                "—".into()
            }
        };
        Self {
            has_snapshot: data.has_snapshot,
            generated_epoch: data.generated_at.unwrap_or(0),
            chip_text,
            chip_class,
            age: data.age_s.map(human_seconds).unwrap_or_else(|| "—".into()),
            generated: data
                .generated_at
                .map(time::format_iso)
                .unwrap_or_else(|| "—".into()),
            latest_revision: data
                .latest_revision_at
                .map(time::format_iso)
                .unwrap_or_else(|| "—".into()),
            replica_lag: replica_lag_label(data.replica_lag_s),
            articles: count(data.articles_total),
            participants: count(data.participants_total),
            schema_version: data.schema_version.clone().unwrap_or_else(|| "—".into()),
            refresh_status: refresh
                .map(|run| refresh_label(&run.status))
                .unwrap_or_else(|| "لا يوجد سجل تحديث".into()),
            refresh_status_class: refresh
                .map(|run| if run.status == "ok" { "ok" } else { "error" })
                .unwrap_or("none"),
            refresh_time: refresh
                .and_then(|run| run.finished_at)
                .map(time::format_iso)
                .unwrap_or_else(|| "—".into()),
            refresh_duration: refresh
                .and_then(|run| run.duration_s)
                .map(human_seconds)
                .unwrap_or_else(|| "—".into()),
        }
    }
}

/// Canonical origin for the crawl surface; the site is served from this host.
pub(super) const SITE_ORIGIN: &str = "https://quarry-documentation.toolforge.org";

/// Public pages that belong in the sitemap, in navigation order. API, export,
/// health and 404 routes are excluded: they are not indexable documents.
pub(super) const SITEMAP_PATHS: [&str; 7] = [
    "/",
    "/monitor",
    "/articles",
    "/users",
    "/indices",
    "/compare",
    "/status",
];

/// Pages stay crawlable; machine surfaces (`/api/*` JSON, the CSV export and
/// the health probe) are excluded so a search result never lands on them.
pub(super) async fn robots_txt() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/plain; charset=utf-8")],
        format!(
            "User-agent: *\nAllow: /\nDisallow: /api/\nDisallow: /articles.csv\nDisallow: /healthz\n\nSitemap: {SITE_ORIGIN}/sitemap.xml\n"
        ),
    )
}

/// One `<url>` per public page. `lastmod` carries the snapshot timestamp when a
/// live snapshot exists and is omitted otherwise, so a fresh deployment still
/// serves a valid sitemap. Every value written here is a constant or an integer
/// timestamp, so no XML escaping is required.
pub(super) async fn sitemap_xml(State(state): State<AppState>) -> impl IntoResponse {
    let snapshot = state.cache.get();
    let lastmod = snapshot
        .is_live()
        .then(|| time::format_iso(snapshot.generated_at));
    let mut xml = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">\n",
    );
    for path in SITEMAP_PATHS {
        xml.push_str("<url><loc>");
        xml.push_str(SITE_ORIGIN);
        xml.push_str(path);
        xml.push_str("</loc>");
        if let Some(lastmod) = &lastmod {
            xml.push_str("<lastmod>");
            xml.push_str(lastmod);
            xml.push_str("</lastmod>");
        }
        xml.push_str("</url>\n");
    }
    xml.push_str("</urlset>\n");
    (
        [(header::CONTENT_TYPE, "application/xml; charset=utf-8")],
        xml,
    )
}

pub(super) async fn healthz() -> &'static str {
    "ok"
}

/// Catch-all for unknown paths and methods. `/api/*` stays machine-readable;
/// everything else gets the HTML page with a 404 status. HEAD keeps the status
/// but drops the body, as the method requires.
pub(super) async fn not_found(
    State(state): State<AppState>,
    OriginalUri(uri): OriginalUri,
    method: Method,
) -> Response {
    let head = method == Method::HEAD;
    let path = uri.path();
    if path == "/api" || path.starts_with("/api/") {
        let mut response = (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": "not_found" })),
        )
            .into_response();
        if head {
            *response.body_mut() = axum::body::Body::empty();
        }
        return response;
    }
    if head {
        return StatusCode::NOT_FOUND.into_response();
    }
    let snapshot = state.cache.get();
    let template = NotFoundTemplate {
        css: include_str!("../../static/app.css"),
        live_reload: cfg!(debug_assertions),
        content: page_content(&snapshot),
        meta: meta_status(&snapshot),
        active_tab: "",
        path: display_path(path),
    };
    (StatusCode::NOT_FOUND, template).into_response()
}

/// Percent-decode a request path for display, leaving malformed escapes as
/// literal text. The template HTML-escapes the result.
pub(super) fn display_path(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            let high = (bytes[index + 1] as char).to_digit(16);
            let low = (bytes[index + 2] as char).to_digit(16);
            if let (Some(high), Some(low)) = (high, low) {
                decoded.push((high * 16 + low) as u8);
                index += 3;
                continue;
            }
        }
        decoded.push(bytes[index]);
        index += 1;
    }
    String::from_utf8_lossy(&decoded).into_owned()
}

pub(super) async fn status_page(State(state): State<AppState>) -> StatusTemplate {
    let snapshot = state.cache.get();
    StatusTemplate {
        css: include_str!("../../static/app.css"),
        live_reload: cfg!(debug_assertions),
        content: page_content(&snapshot),
        meta: meta_status(&snapshot),
        active_tab: "",
        status: StatusView::new(&status_data(&state, &snapshot)),
    }
}

/// Process start time in milliseconds. It changes on every restart, which is
/// exactly when the browser needs to reload: templates and CSS are compiled in.
#[cfg(debug_assertions)]
pub(super) async fn dev_version() -> String {
    use std::sync::LazyLock;
    use std::time::{SystemTime, UNIX_EPOCH};

    static START: LazyLock<u128> = LazyLock::new(|| {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0)
    });
    START.to_string()
}

#[cfg(test)]
mod status_lag_tests {
    use super::*;
    use crate::model::{Event, Snapshot};
    use crate::web::{router, SnapshotCache};
    use axum::body::Body;
    use axum::http::{Request, StatusCode};
    use tower::ServiceExt;

    #[test]
    fn replica_lag_phrase_switches_units_at_exact_boundaries() {
        assert_eq!(replica_lag_label(None), "—");
        assert_eq!(replica_lag_label(Some(0)), "متزامن");
        assert_eq!(replica_lag_label(Some(120)), "متزامن");
        assert_eq!(replica_lag_label(Some(121)), "متأخر دقيقتان");
        assert_eq!(replica_lag_label(Some(59 * 60)), "متأخر 59 دقيقة");
        assert_eq!(replica_lag_label(Some(59 * 60 + 59)), "متأخر 59 دقيقة");
        // 60 minutes: hours tier with a zero-minute remainder dropped.
        assert_eq!(replica_lag_label(Some(60 * 60)), "متأخر ساعة واحدة");
        assert_eq!(
            replica_lag_label(Some(60 * 60 + 60)),
            "متأخر ساعة واحدة ودقيقة واحدة"
        );
        assert_eq!(replica_lag_label(Some(2 * 60 * 60)), "متأخر ساعتان");
        assert_eq!(replica_lag_label(Some(23 * 3600)), "متأخر 23 ساعة");
        assert_eq!(
            replica_lag_label(Some(23 * 3600 + 59 * 60)),
            "متأخر 23 ساعة و59 دقيقة"
        );
        // 24 hours: days tier with a zero-hour remainder dropped.
        assert_eq!(replica_lag_label(Some(24 * 3600)), "متأخر يوم واحد");
        assert_eq!(
            replica_lag_label(Some(24 * 3600 + 3600)),
            "متأخر يوم واحد وساعة واحدة"
        );
        assert_eq!(replica_lag_label(Some(3 * 86400)), "متأخر 3 أيام");
        assert_eq!(replica_lag_label(Some(2 * 86400)), "متأخر يومان");
        assert_eq!(
            replica_lag_label(Some(2 * 86400 + 2 * 3600)),
            "متأخر يومان وساعتان"
        );
        assert_eq!(replica_lag_label(Some(11 * 86400)), "متأخر 11 يومًا");
    }

    fn state() -> AppState {
        let db = Db::in_memory().unwrap();
        let cache = SnapshotCache::new(&db);
        AppState { db, cache }
    }

    fn event(rev_id: i64, ts: i64) -> Event {
        Event {
            rev_id,
            user: "Alpha".into(),
            ts,
            page_id: 10,
            title: "عنوان".into(),
            parent_id: 0,
            size: 5_000,
            prev_size: 0,
            delta: 5_000,
            creation: false,
            minor: false,
        }
    }

    async fn get(app: axum::Router, path: &str) -> (StatusCode, String) {
        let res = app
            .oneshot(Request::get(path).body(Body::empty()).unwrap())
            .await
            .unwrap();
        let status = res.status();
        let body = axum::body::to_bytes(res.into_body(), 512 * 1024)
            .await
            .unwrap();
        (status, String::from_utf8(body.to_vec()).unwrap())
    }

    #[tokio::test]
    async fn api_status_reports_ingestion_lag_and_clamps_at_zero() {
        let state = state();
        let generated = crate::time::now() - 30;
        state
            .db
            .save_snapshot(&Snapshot {
                generated_at: generated,
                source: "replica+api".into(),
                ..Snapshot::default()
            })
            .unwrap();
        state
            .db
            .upsert_events(&[event(2, generated - 900), event(1, generated - 600)])
            .unwrap();

        let (status, body) = get(router(state.clone()), "/api/status").await;
        assert_eq!(status, StatusCode::OK);
        let json: serde_json::Value = serde_json::from_str(&body).unwrap();
        assert_eq!(json["latest_revision_at"].as_i64(), Some(generated - 600));
        let lag = json["replica_lag_s"].as_i64().unwrap();
        assert!((590..=620).contains(&lag), "unexpected lag {lag}");

        // A revision newer than the snapshot (commit/clock skew) clamps to 0
        // instead of reporting a negative lag.
        state.db.upsert_events(&[event(3, generated + 60)]).unwrap();
        let (_, body) = get(router(state), "/api/status").await;
        let json: serde_json::Value = serde_json::from_str(&body).unwrap();
        assert_eq!(json["replica_lag_s"].as_i64(), Some(0));
    }

    #[tokio::test]
    async fn status_page_renders_the_import_labels_and_an_empty_placeholder() {
        let (status, html) = get(router(state()), "/status").await;
        assert_eq!(status, StatusCode::OK);
        assert!(html.contains("أحدث تعديل مستورد"));
        assert!(html.contains("تأخر النسخة"));
        // No revisions: neither a timestamp nor a lag is invented.
        assert!(html.contains("id=\"status-latest-revision\">—<"));
        assert!(html.contains("id=\"status-replica-lag\">—<"));
    }

    #[tokio::test]
    async fn status_page_labels_a_lagging_and_a_caught_up_replica() {
        let lagging = state();
        let generated = crate::time::now() - 30;
        lagging
            .db
            .save_snapshot(&Snapshot {
                generated_at: generated,
                source: "replica+api".into(),
                ..Snapshot::default()
            })
            .unwrap();
        lagging
            .db
            .upsert_events(&[event(1, generated - 600)])
            .unwrap();
        let (_, html) = get(router(lagging), "/status").await;
        assert!(
            html.contains("id=\"status-replica-lag\">متأخر "),
            "lag label missing"
        );

        let caught_up = state();
        caught_up
            .db
            .save_snapshot(&Snapshot {
                generated_at: generated,
                source: "replica+api".into(),
                ..Snapshot::default()
            })
            .unwrap();
        caught_up
            .db
            .upsert_events(&[event(1, generated - 60)])
            .unwrap();
        let (_, html) = get(router(caught_up), "/status").await;
        assert!(html.contains("id=\"status-replica-lag\">متزامن<"));

        // A snapshot with no revision rows must not imply any lag.
        let no_revisions = state();
        no_revisions
            .db
            .save_snapshot(&Snapshot {
                generated_at: generated,
                source: "replica+api".into(),
                ..Snapshot::default()
            })
            .unwrap();
        let (_, html) = get(router(no_revisions), "/status").await;
        assert!(html.contains("id=\"status-latest-revision\">—<"));
        assert!(html.contains("id=\"status-replica-lag\">—<"));
    }
}
