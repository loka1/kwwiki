//! The web surface: Arabic overview, monitoring table, article list, CSV
//! export of that list, lazy JSON endpoints, the stock-style chart pages and
//! the crawl surface (`/robots.txt`, `/sitemap.xml`).

use askama::Template;
use askama_web::WebTemplate;
use axum::extract::{OriginalUri, Query, State};
use axum::http::{header, Method, StatusCode};
use axum::response::{IntoResponse, Json, Response};
use axum::routing::get;
use axum::Router;
use serde::Deserialize;
use std::sync::{Arc, Mutex};

use crate::articles;
use crate::content::{self, HomeContent};
use crate::db::Db;
use crate::model::{RangeKey, Snapshot, UserRow};
use crate::time;

#[derive(Template, WebTemplate)]
#[template(path = "home.html")]
pub struct HomeTemplate {
    pub css: &'static str,
    pub live_reload: bool,
    pub content: HomeContent,
    pub meta: MetaStatus,
    pub active_tab: &'static str,
}

#[derive(Template, WebTemplate)]
#[template(path = "monitor.html")]
pub struct MonitorTemplate {
    pub css: &'static str,
    pub live_reload: bool,
    pub content: HomeContent,
    pub meta: MetaStatus,
    pub active_tab: &'static str,
}

pub struct RowView {
    pub n: usize,
    pub title: String,
    pub creator: String,
    pub created: String,
    pub bytes: i64,
    pub edits: i64,
    pub refs: String,
    /// Other-language editions of the article; «—» when not collected.
    pub langlinks: String,
    pub images: String,
    pub categories: String,
    /// «نعم» only when the article has an infobox.
    pub infobox: String,
    /// Time since the same creator's previous article, in Arabic words.
    pub prev_gap: String,
}

pub struct PageLink {
    pub num: usize,
    pub active: bool,
}

/// Totals for the whole filtered set, rendered above the table so the numbers
/// describe every match rather than the visible page.
pub struct ArticlesSummary {
    pub articles: String,
    pub bytes: String,
    pub avg_refs: String,
    pub avg_gap: String,
}

#[derive(Template, WebTemplate)]
#[template(path = "articles.html")]
pub struct ArticlesTemplate {
    pub css: &'static str,
    pub live_reload: bool,
    pub content: HomeContent,
    pub meta: MetaStatus,
    pub active_tab: &'static str,
    pub rows: Vec<RowView>,
    pub page: usize,
    pub total_pages: usize,
    pub total: usize,
    /// `total` with Arabic counted-noun agreement: «مقالة واحدة»، «مقالتين»،
    /// «3 مقالات»، «344 مقالة».
    pub total_label: String,
    pub start_index: usize,
    pub end_index: usize,
    pub pages: Vec<PageLink>,
    /// Active filter values, echoed back into the form.
    pub q: String,
    pub creator: String,
    pub min_bytes: String,
    pub min_refs: String,
    /// Quality filters: 1 means "must be positive / present".
    pub has_langlinks: bool,
    pub has_infobox: bool,
    pub has_refs: bool,
    pub min_images: String,
    pub min_categories: String,
    pub sort: &'static str,
    pub dir: &'static str,
    /// Rows per page, one of 25/50/100/200.
    pub per_page: usize,
    /// `&key=value…` suffix (already percent-encoded) for pager links, empty
    /// when no filter is active.
    pub query: String,
    /// The same suffix shaped for the CSV export: `?key=value…`, or empty.
    pub csv_query: String,
    /// Totals over every filtered row, not just this page.
    pub summary: ArticlesSummary,
    /// Largest export, formatted for the note beside the button.
    pub csv_limit: String,
    /// True when the snapshot has articles but the filters matched none.
    pub no_results: bool,
}

/// Largest CSV export. A filter that matches more rows than this is served
/// truncated and says so through `X-Truncated: 1`.
pub const CSV_MAX_ROWS: usize = 10_000;

/// CSV columns, in order. Arabic headers so the file opens readably in Excel.
const CSV_HEADERS: [&str; 13] = [
    "العنوان",
    "المنشئ",
    "تاريخ الإنشاء",
    "الحجم (بايت)",
    "التعديلات",
    "المراجع",
    "الويكيات الأخرى",
    "الصور",
    "التصنيفات",
    "معلومات",
    "الفاصل عن المقالة السابقة (ثانية)",
    "معرف الصفحة",
    "الرابط",
];

pub struct StockItem {
    pub key: String,
    pub name: String,
    pub active: bool,
}

pub struct StockMetric {
    pub label: String,
    pub value: String,
}

#[derive(Template, WebTemplate)]
#[template(path = "stock.html")]
pub struct StockTemplate {
    pub css: &'static str,
    pub live_reload: bool,
    pub content: HomeContent,
    pub meta: MetaStatus,
    pub active_tab: &'static str,
    pub heading: &'static str,
    pub lead: &'static str,
    pub mode: &'static str,
    pub items: Vec<StockItem>,
    pub selected: String,
    pub selected_key: String,
    pub stats: Vec<StockMetric>,
}

pub struct CompareItem {
    pub key: String,
    pub name: String,
    pub active_a: bool,
    pub active_b: bool,
    /// Pre-canonicalized links: picking a side keeps the other side, and a
    /// candidate equal to the other side swaps the pair instead of comparing
    /// a symbol with itself.
    pub href_a: String,
    pub href_b: String,
}

pub struct CompareRow {
    pub label: &'static str,
    pub a: String,
    pub b: String,
    pub delta: String,
    /// `up`/`down` for signed count deltas, empty for neutral rows.
    pub delta_class: &'static str,
    /// Timestamp rows wrap instead of forcing horizontal scroll on phones.
    pub wide: bool,
}

#[derive(Template, WebTemplate)]
#[template(path = "compare.html")]
pub struct CompareTemplate {
    pub css: &'static str,
    pub live_reload: bool,
    pub content: HomeContent,
    pub meta: MetaStatus,
    pub active_tab: &'static str,
    pub mode: &'static str,
    pub items: Vec<CompareItem>,
    pub selected_a: String,
    pub selected_b: String,
    pub key_a: String,
    pub key_b: String,
    pub metric: &'static str,
    pub interval: &'static str,
    /// Snapshot-level rows for user comparisons; empty for index mode.
    pub rows: Vec<CompareRow>,
    /// True when the snapshot cannot supply two distinct sides.
    pub insufficient: bool,
}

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

#[derive(Deserialize)]
pub struct PageQuery {
    page: Option<String>,
    q: Option<String>,
    creator: Option<String>,
    range: Option<String>,
    min_bytes: Option<String>,
    min_refs: Option<String>,
    has_langlinks: Option<String>,
    has_infobox: Option<String>,
    has_refs: Option<String>,
    min_images: Option<String>,
    min_categories: Option<String>,
    sort: Option<String>,
    dir: Option<String>,
    per_page: Option<String>,
}

#[derive(Deserialize)]
pub struct RangeQuery {
    range: Option<String>,
}

#[derive(Deserialize)]
pub struct SymbolQuery {
    u: Option<String>,
}

#[derive(Deserialize)]
pub struct CompareQuery {
    mode: Option<String>,
    a: Option<String>,
    b: Option<String>,
    i: Option<String>,
    m: Option<String>,
}

#[derive(Deserialize)]
pub struct SeriesQuery {
    mode: Option<String>,
    symbol: Option<String>,
    interval: Option<String>,
    metric: Option<String>,
}

/// Shared process state. Pages and lazy endpoints read the immutable snapshot;
/// only the refresh job writes it.
#[derive(Clone)]
pub struct AppState {
    pub db: Db,
    pub arwiki: crate::arwiki::ArwikiClient,
    pub cache: SnapshotCache,
}

#[derive(Clone)]
pub struct SnapshotCache {
    db: Db,
    inner: Arc<Mutex<(i64, Arc<Snapshot>)>>,
}

impl SnapshotCache {
    pub fn new(db: &Db) -> Self {
        let version = db.snapshot_version();
        let snapshot = db
            .load_snapshot()
            .ok()
            .flatten()
            .map(|(_, snapshot)| Arc::new(snapshot))
            .unwrap_or_default();
        Self {
            db: db.clone(),
            inner: Arc::new(Mutex::new((version, snapshot))),
        }
    }

    /// Read the snapshot for one request. One integer read normally; the JSON
    /// is deserialized only when the refresh job has written a new version.
    pub fn get(&self) -> Arc<Snapshot> {
        let version = self.db.snapshot_version();
        let mut guard = self.inner.lock().expect("snapshot mutex poisoned");
        if guard.0 != version {
            if let Ok(Some((new_version, snapshot))) = self.db.load_snapshot() {
                *guard = (new_version, Arc::new(snapshot));
            } else {
                *guard = (version, Arc::new(Snapshot::default()));
            }
        }
        guard.1.clone()
    }
}

/// The refresh job runs every five minutes; three missed runs mean the numbers
/// may no longer describe the wiki, not just that a browser is behind.
const STALE_AFTER_S: i64 = 15 * 60;

/// Cadence of the refresh job, used for the countdown in the header.
const REFRESH_INTERVAL_S: i64 = 5 * 60;

/// Snapshot description rendered in the shell and served by `/api/meta`.
#[derive(Clone, Default)]
pub struct MetaStatus {
    /// True when a real snapshot (not the empty placeholder) is loaded.
    pub has_snapshot: bool,
    /// Timestamp the countdown is anchored to.
    pub generated_at: i64,
    /// ISO timestamp of the snapshot; empty without one.
    pub updated_at: String,
    pub source: String,
    pub stale: bool,
    /// Initial countdown text, ticked client-side.
    pub countdown: String,
}

/// A snapshot is stale when it is absent or older than the freshness window.
fn snapshot_stale(snapshot: &Snapshot) -> bool {
    !snapshot.is_live() || time::now().saturating_sub(snapshot.generated_at) > STALE_AFTER_S
}

fn meta_status(snapshot: &Snapshot) -> MetaStatus {
    let live = snapshot.is_live();
    let remaining = (snapshot.generated_at + REFRESH_INTERVAL_S - time::now()).max(0);
    MetaStatus {
        has_snapshot: live,
        generated_at: snapshot.generated_at,
        updated_at: if live {
            time::format_iso(snapshot.generated_at)
        } else {
            String::new()
        },
        source: if live {
            snapshot.source.clone()
        } else {
            String::new()
        },
        stale: snapshot_stale(snapshot),
        countdown: if !live {
            "بانتظار أول تحديث".into()
        } else if remaining > 0 {
            format!(
                "التحديث القادم بعد {:02}:{:02}",
                remaining / 60,
                remaining % 60
            )
        } else {
            "جارٍ التحديث…".into()
        },
    }
}

/// Freshness window of the status surface. Deliberately shorter than the
/// shell's window: an operator checking status should see a missed run sooner.
const STATUS_STALE_AFTER_S: i64 = 5 * 60;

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
    pub age_s: Option<i64>,
    pub stale: bool,
    pub articles_total: usize,
    pub participants_total: usize,
    pub schema_version: Option<String>,
    pub refresh: Option<RefreshRunView>,
}

impl StatusData {
    fn json(&self) -> serde_json::Value {
        serde_json::json!({
            "now": self.now,
            "generated_at": self.generated_at,
            "age_s": self.age_s,
            "stale": self.stale,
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
fn last_refresh_run(db: &Db) -> Option<RefreshRunView> {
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

fn status_data(state: &AppState, snapshot: &Snapshot) -> StatusData {
    let now = time::now();
    let has_snapshot = snapshot.is_live();
    let generated_at = has_snapshot.then_some(snapshot.generated_at);
    let age_s = generated_at.map(|generated| now.saturating_sub(generated).max(0));
    let stale = match age_s {
        Some(age) => age >= STATUS_STALE_AFTER_S,
        None => true,
    };
    StatusData {
        now,
        has_snapshot,
        generated_at,
        age_s,
        stale,
        articles_total: snapshot.articles.len(),
        participants_total: snapshot.participants_total,
        schema_version: state.db.schema_version().ok(),
        refresh: last_refresh_run(&state.db),
    }
}

/// Arabic duration from seconds up, matching the site's counted-noun style.
fn human_seconds(seconds: i64) -> String {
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

fn refresh_label(status: &str) -> String {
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

pub fn router(state: AppState) -> Router {
    let router = Router::new()
        .route("/", get(home))
        .route("/monitor", get(monitor))
        .route("/articles", get(article_list))
        .route("/articles.csv", get(articles_csv))
        .route("/users", get(users_page))
        .route("/indices", get(indices_page))
        .route("/compare", get(compare_page))
        .route("/status", get(status_page))
        .route("/api/home", get(api_home))
        .route("/api/monitor", get(api_monitor))
        .route("/api/series", get(api_series))
        .route("/api/user", get(api_user))
        .route("/api/meta", get(api_meta))
        .route("/api/status", get(api_status))
        .route("/robots.txt", get(robots_txt))
        .route("/sitemap.xml", get(sitemap_xml))
        .route("/healthz", get(healthz))
        .fallback(not_found)
        .method_not_allowed_fallback(not_found);
    #[cfg(debug_assertions)]
    let router = router.route("/__dev/version", get(dev_version));
    router.with_state(state)
}

/// Canonical origin for the crawl surface; the site is served from this host.
const SITE_ORIGIN: &str = "https://quarry-documentation.toolforge.org";

/// Public pages that belong in the sitemap, in navigation order. API, export,
/// health and 404 routes are excluded: they are not indexable documents.
const SITEMAP_PATHS: [&str; 7] = [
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
async fn robots_txt() -> impl IntoResponse {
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
async fn sitemap_xml(State(state): State<AppState>) -> impl IntoResponse {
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

fn page_content(snapshot: &Snapshot) -> HomeContent {
    if snapshot.is_live() {
        return snapshot.home_content();
    }
    // Without a snapshot, keep the editable labels but never show demo numbers.
    let mut content = content::home();
    content.updated_at.clear();
    content.source.clear();
    for stat in content
        .stats
        .iter_mut()
        .chain(content.today_stats.iter_mut())
    {
        stat.value = "—".into();
        stat.note = "بانتظار أول تحديث".into();
    }
    for index in content.indices.iter_mut() {
        index.value = "—".into();
        index.change = "—".into();
        index.dir = "flat".into();
        index.spark = "0,14 100,14".into();
    }
    content
}

async fn healthz() -> &'static str {
    "ok"
}

/// Catch-all for unknown paths and methods. `/api/*` stays machine-readable;
/// everything else gets the HTML page with a 404 status. HEAD keeps the status
/// but drops the body, as the method requires.
async fn not_found(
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
        css: include_str!("../static/app.css"),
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
fn display_path(raw: &str) -> String {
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

async fn home(State(state): State<AppState>) -> HomeTemplate {
    let snapshot = state.cache.get();
    HomeTemplate {
        css: include_str!("../static/app.css"),
        live_reload: cfg!(debug_assertions),
        content: page_content(&snapshot),
        meta: meta_status(&snapshot),
        active_tab: "overview",
    }
}

async fn monitor(State(state): State<AppState>) -> MonitorTemplate {
    let snapshot = state.cache.get();
    MonitorTemplate {
        css: include_str!("../static/app.css"),
        live_reload: cfg!(debug_assertions),
        content: page_content(&snapshot),
        meta: meta_status(&snapshot),
        active_tab: "monitor",
    }
}

/// Trimmed query-string value, treating blank as absent.
fn query_value(raw: &Option<String>) -> Option<&str> {
    raw.as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
}

/// Positive integer minimum; anything else means "no filter".
fn parse_minimum(raw: &Option<String>) -> Option<i64> {
    query_value(raw)
        .and_then(|value| value.parse::<i64>().ok())
        .filter(|value| *value > 0)
}

/// Presence flag: only the literal `1` turns the filter on, so a missing or
/// malformed value is the same as no filter.
fn parse_flag(raw: &Option<String>) -> bool {
    query_value(raw) == Some("1")
}

/// Order two optional metrics. Known values sort naturally; an uncollected
/// value («—») always lands last, in both directions.
fn optional_order(a: Option<i64>, b: Option<i64>, dir: &str) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    match (a, b) {
        (Some(a), Some(b)) => {
            let order = a.cmp(&b);
            if dir == "asc" {
                order
            } else {
                order.reverse()
            }
        }
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => Ordering::Equal,
    }
}

/// Percent-encode a query-string value. Kept local so the page does not need
/// another dependency; unreserved characters stay literal.
fn encode_query_value(value: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut out = String::with_capacity(value.len());
    for &byte in value.as_bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char);
            }
            b' ' => out.push('+'),
            _ => {
                out.push('%');
                out.push(HEX[(byte >> 4) as usize] as char);
                out.push(HEX[(byte & 0x0f) as usize] as char);
            }
        }
    }
    out
}

fn contains_ignore_case(haystack: &str, needle_lower: &str) -> bool {
    haystack.to_lowercase().contains(needle_lower)
}

/// Snapshot counts are optional: a snapshot taken before the metadata existed
/// has no value at all, which the table shows as «—» rather than zero.
fn count_or_dash(value: Option<i64>) -> String {
    match value {
        Some(value) => value.to_string(),
        None => "—".into(),
    }
}

/// Arabic counted phrase: 1 «دقيقة واحدة», 2 «دقيقتان», 3–10 «7 دقائق»,
/// 11 and above «40 دقيقة».
fn arabic_count(value: i64, one: &str, two: &str, few: &str, many: &str) -> String {
    match value {
        1 => one.to_string(),
        2 => two.to_string(),
        3..=10 => format!("{value} {few}"),
        _ => format!("{value} {many}"),
    }
}

/// The gap to the same creator's previous article in words, from minutes up.
fn humanize_gap(seconds: Option<i64>) -> String {
    let Some(seconds) = seconds else {
        return "أول مقالة".into();
    };
    let minutes = seconds.max(0) / 60;
    if minutes < 1 {
        return "أقل من دقيقة".into();
    }
    if minutes < 60 {
        return arabic_count(minutes, "دقيقة واحدة", "دقيقتان", "دقائق", "دقيقة");
    }
    let hours = minutes / 60;
    if hours < 24 {
        return arabic_count(hours, "ساعة واحدة", "ساعتان", "ساعات", "ساعة");
    }
    let days = hours / 24;
    arabic_count(days, "يوم واحد", "يومان", "أيام", "يومًا")
}

/// Compact gap used in the stock stats: `45 د` under an hour, then `3 س`.
fn compact_gap(seconds: Option<i64>) -> String {
    seconds
        .map(|seconds| {
            if seconds < 3600 {
                format!("{} د", (seconds / 60).max(1))
            } else {
                format!("{} س", seconds / 3600)
            }
        })
        .unwrap_or_else(|| "—".into())
}

/// Timestamp in «YYYY-MM-DD HH:MM UTC», the form the stock pages show.
fn format_last_edit(ts: Option<i64>) -> String {
    ts.map(|ts| {
        let iso = time::format_iso(ts);
        format!("{} UTC", iso[..16].replace('T', " "))
    })
    .unwrap_or_else(|| "—".into())
}

/// A signed count delta: `+12`, `-3` or `0`.
fn signed_number(delta: i64) -> String {
    match delta {
        0 => "0".into(),
        positive if positive > 0 => format!("\u{200e}+{}", time::format_num(positive)),
        negative => format!("\u{200e}-{}", time::format_num(negative.abs())),
    }
}

fn delta_class(delta: i64) -> &'static str {
    match delta {
        0 => "",
        positive if positive > 0 => "up",
        _ => "down",
    }
}

fn count_compare_row(label: &'static str, a: i64, b: i64) -> CompareRow {
    let delta = b - a;
    CompareRow {
        label,
        a: time::format_num(a),
        b: time::format_num(b),
        delta: signed_number(delta),
        delta_class: delta_class(delta),
        wide: false,
    }
}

fn optional_count_compare_row(label: &'static str, a: Option<i64>, b: Option<i64>) -> CompareRow {
    match (a, b) {
        (Some(a), Some(b)) => count_compare_row(label, a, b),
        _ => CompareRow {
            label,
            a: count_or_dash(a),
            b: count_or_dash(b),
            delta: "—".into(),
            delta_class: "",
            wide: false,
        },
    }
}

/// Refs across every stored article the participant created. Matches names
/// case-insensitively like the article filter does; `None` when no article of
/// theirs carries collected metadata, so the row can show «—» rather than 0.
fn refs_sum(snapshot: &Snapshot, name: &str) -> Option<i64> {
    let lower = name.to_lowercase();
    let mut total = 0i64;
    let mut collected = false;
    for article in &snapshot.articles {
        if article.creator.to_lowercase() != lower {
            continue;
        }
        if let Some(refs) = article.refs {
            total += refs;
            collected = true;
        }
    }
    collected.then_some(total)
}

/// Average inter-edit gap compared in words: «أطول بـ 5 دقائق».
fn gap_compare_row(a: Option<i64>, b: Option<i64>) -> CompareRow {
    let delta = match (a, b) {
        (Some(a), Some(b)) if b > a => format!("أطول بـ {}", humanize_gap(Some(b - a))),
        (Some(a), Some(b)) if b < a => format!("أقصر بـ {}", humanize_gap(Some(a - b))),
        (Some(_), Some(_)) => "متطابق".into(),
        _ => "—".into(),
    };
    CompareRow {
        label: "متوسط الفاصل بين التعديلات",
        a: compact_gap(a),
        b: compact_gap(b),
        delta,
        delta_class: "",
        wide: false,
    }
}

/// Last-edit row: absolute timestamps plus which side edited most recently.
fn last_edit_compare_row(a: Option<i64>, b: Option<i64>) -> CompareRow {
    let delta = match (a, b) {
        (Some(a), Some(b)) if b > a => format!("أحدث بـ {}", humanize_gap(Some(b - a))),
        (Some(a), Some(b)) if b < a => format!("أقدم بـ {}", humanize_gap(Some(a - b))),
        (Some(_), Some(_)) => "متطابق".into(),
        _ => "—".into(),
    };
    CompareRow {
        label: "آخر تعديل",
        a: format_last_edit(a),
        b: format_last_edit(b),
        delta,
        delta_class: "",
        wide: true,
    }
}

fn compare_rows(snapshot: &Snapshot, a: &UserRow, b: &UserRow) -> Vec<CompareRow> {
    vec![
        count_compare_row("المقالات", a.articles_total, b.articles_total),
        count_compare_row("التعديلات", a.edits_total, b.edits_total),
        count_compare_row("البايتات المضافة", a.bytes_total, b.bytes_total),
        optional_count_compare_row(
            "المراجع",
            refs_sum(snapshot, &a.name),
            refs_sum(snapshot, &b.name),
        ),
        gap_compare_row(a.avg_gap_s, b.avg_gap_s),
        last_edit_compare_row(a.last_ts, b.last_ts),
    ]
}

/// `a`/`b` are canonical keys or unknown values normalized to server defaults.
fn compare_href(mode: &str, a: &str, b: &str, metric: &str, interval: &str) -> String {
    let mut href = format!(
        "/compare?mode={mode}&a={}&b={}&i={interval}",
        encode_query_value(a),
        encode_query_value(b)
    );
    if mode == "user" {
        href.push_str("&m=");
        href.push_str(metric);
    }
    href
}

/// Exact key first, then a Unicode case-insensitive match, since MediaWiki
/// user names keep their capitalization but participants may be typed loosely.
fn resolve_compare_key(candidates: &[(String, String)], raw: Option<&str>) -> Option<String> {
    let raw = raw?.trim();
    if raw.is_empty() {
        return None;
    }
    if let Some((key, _)) = candidates.iter().find(|(key, _)| key == raw) {
        return Some(key.clone());
    }
    let lower = raw.to_lowercase();
    candidates
        .iter()
        .find(|(key, _)| key.to_lowercase() == lower)
        .map(|(key, _)| key.clone())
}

/// First two accepted participants, filled from the remaining list when the
/// snapshot has fewer than two accepted rows.
fn user_default_keys(users: &[UserRow]) -> Vec<String> {
    let mut defaults: Vec<String> = users
        .iter()
        .filter(|user| user.status == "مقبول")
        .map(|user| user.name.clone())
        .collect();
    for user in users {
        if defaults.len() >= 2 {
            break;
        }
        if !defaults.contains(&user.name) {
            defaults.push(user.name.clone());
        }
    }
    defaults.truncate(2);
    defaults
}

async fn compare_page(
    State(state): State<AppState>,
    Query(query): Query<CompareQuery>,
) -> CompareTemplate {
    let snapshot = state.cache.get();
    let mode = if query.mode.as_deref() == Some("index") {
        "index"
    } else {
        "user"
    };
    let candidates: Vec<(String, String)> = if mode == "user" {
        snapshot
            .users
            .iter()
            .map(|user| (user.name.clone(), user.name.clone()))
            .collect()
    } else {
        INDEXES
            .iter()
            .map(|(key, name, _)| ((*key).to_string(), (*name).to_string()))
            .collect()
    };
    let defaults: Vec<String> = if mode == "user" {
        user_default_keys(&snapshot.users)
    } else {
        INDEXES
            .iter()
            .take(2)
            .map(|(key, _, _)| (*key).to_string())
            .collect()
    };
    let default_a = defaults.first().cloned().unwrap_or_default();
    let default_b = defaults.get(1).cloned().unwrap_or_default();

    let mut key_a =
        resolve_compare_key(&candidates, query.a.as_deref()).unwrap_or(default_a.clone());
    let mut key_b =
        resolve_compare_key(&candidates, query.b.as_deref()).unwrap_or(default_b.clone());
    if key_a.is_empty() {
        key_a = candidates
            .first()
            .map(|(key, _)| key.clone())
            .unwrap_or_default();
    }
    if key_b.is_empty() || key_b == key_a {
        // Never render the same symbol on both sides: the other default comes
        // first, then any other candidate.
        key_b = std::iter::empty()
            .chain(std::iter::once(default_b.clone()))
            .chain(std::iter::once(default_a.clone()))
            .chain(candidates.iter().map(|(key, _)| key.clone()))
            .find(|key| !key.is_empty() && *key != key_a)
            .unwrap_or_default();
    }

    let metric: &'static str = if mode == "user" {
        match query.m.as_deref() {
            Some("edits") => "edits",
            Some("bytes") => "bytes",
            Some("net") => "net",
            _ => "articles",
        }
    } else {
        "articles"
    };
    let interval: &'static str = match query.i.as_deref() {
        Some("1m") => "1m",
        Some("10m") => "10m",
        Some("15m") => "15m",
        Some("1h") => "1h",
        Some("1d") => "1d",
        Some("1w") => "1w",
        Some("1M") => "1M",
        _ => "5m",
    };

    let name_of = |key: &str| {
        candidates
            .iter()
            .find(|(candidate, _)| candidate == key)
            .map(|(_, name)| name.clone())
            .unwrap_or_default()
    };
    let items: Vec<CompareItem> = candidates
        .iter()
        .map(|(key, name)| {
            let href_a = if key == &key_b {
                compare_href(mode, &key_b, &key_a, metric, interval)
            } else {
                compare_href(mode, key, &key_b, metric, interval)
            };
            let href_b = if key == &key_a {
                compare_href(mode, &key_b, &key_a, metric, interval)
            } else {
                compare_href(mode, &key_a, key, metric, interval)
            };
            CompareItem {
                key: key.clone(),
                name: name.clone(),
                active_a: key == &key_a,
                active_b: key == &key_b,
                href_a,
                href_b,
            }
        })
        .collect();

    let rows = if mode == "user" {
        match (
            snapshot.users.iter().find(|user| user.name == key_a),
            snapshot.users.iter().find(|user| user.name == key_b),
        ) {
            (Some(a), Some(b)) => compare_rows(&snapshot, a, b),
            _ => Vec::new(),
        }
    } else {
        Vec::new()
    };

    CompareTemplate {
        css: include_str!("../static/app.css"),
        live_reload: cfg!(debug_assertions),
        content: page_content(&snapshot),
        meta: meta_status(&snapshot),
        active_tab: "compare",
        mode,
        selected_a: name_of(&key_a),
        selected_b: name_of(&key_b),
        insufficient: key_a.is_empty() || key_b.is_empty(),
        key_a,
        key_b,
        metric,
        interval,
        rows,
        items,
    }
}

/// Parsed `/articles` query and the rows it matches, in display order. The HTML
/// table slices these rows into pages; `/articles.csv` takes them whole, so the
/// two surfaces cannot drift in what they select or how they order it.
struct ArticleSelection<'a> {
    q: Option<&'a str>,
    creator: Option<&'a str>,
    range: Option<RangeKey>,
    min_bytes: Option<i64>,
    min_refs: Option<i64>,
    has_langlinks: bool,
    has_infobox: bool,
    has_refs: bool,
    min_images: Option<i64>,
    min_categories: Option<i64>,
    sort: &'static str,
    dir: &'static str,
    rows: Vec<&'a crate::model::ArticleRow>,
}

impl ArticleSelection<'_> {
    /// Direction used when the query does not name one.
    fn default_dir(&self) -> &'static str {
        if self.sort == "title" {
            "asc"
        } else {
            "desc"
        }
    }

    /// `&key=value…` suffix (already percent-encoded) that reproduces this
    /// selection, empty when every value is the default. The pager appends it
    /// after `?page=N`; the CSV export prefixes it with `?`.
    fn query_suffix(&self, per_page: usize) -> String {
        let kept = [
            ("q", self.q.map(str::to_string)),
            ("creator", self.creator.map(str::to_string)),
            ("range", self.range.map(|key| key.key().to_string())),
            ("min_bytes", self.min_bytes.map(|value| value.to_string())),
            ("min_refs", self.min_refs.map(|value| value.to_string())),
            ("has_langlinks", self.has_langlinks.then(|| "1".to_string())),
            ("has_infobox", self.has_infobox.then(|| "1".to_string())),
            ("min_images", self.min_images.map(|value| value.to_string())),
            (
                "min_categories",
                self.min_categories.map(|value| value.to_string()),
            ),
            ("has_refs", self.has_refs.then(|| "1".to_string())),
            (
                "sort",
                (self.sort != "created").then(|| self.sort.to_string()),
            ),
            (
                "dir",
                (self.dir != self.default_dir()).then(|| self.dir.to_string()),
            ),
            (
                "per_page",
                (per_page != articles::PAGE_SIZE).then(|| per_page.to_string()),
            ),
        ];
        let mut suffix = String::new();
        for (key, value) in kept {
            if let Some(value) = value {
                suffix.push('&');
                suffix.push_str(key);
                suffix.push('=');
                suffix.push_str(&encode_query_value(&value));
            }
        }
        suffix
    }
}

/// Apply the `/articles` query to the snapshot. Unknown sort falls back to
/// creation date; direction falls back to the natural direction for the chosen
/// sort (newest first, titles A→Z).
fn select_articles<'a>(snapshot: &'a Snapshot, params: &'a PageQuery) -> ArticleSelection<'a> {
    let q = query_value(&params.q);
    let creator = query_value(&params.creator);
    // `all` is the article default, so it filters nothing; an unknown value
    // falls back to it through `RangeKey::parse`.
    let range = RangeKey::parse(query_value(&params.range)).filter(|key| *key != RangeKey::All);
    let range_bounds = range.map(|key| key.bounds(time::now(), None));
    let min_bytes = parse_minimum(&params.min_bytes);
    let min_refs = parse_minimum(&params.min_refs);
    let has_langlinks = parse_flag(&params.has_langlinks);
    let has_infobox = parse_flag(&params.has_infobox);
    let has_refs = parse_flag(&params.has_refs);
    let min_images = parse_minimum(&params.min_images);
    let min_categories = parse_minimum(&params.min_categories);

    let sort: &'static str = match params.sort.as_deref().map(str::trim) {
        Some("title") => "title",
        Some("bytes") => "bytes",
        Some("edits") => "edits",
        Some("refs") => "refs",
        Some("langlinks") => "langlinks",
        Some("images") => "images",
        Some("categories") => "categories",
        _ => "created",
    };
    let default_dir = if sort == "title" { "asc" } else { "desc" };
    let dir: &'static str = match params.dir.as_deref().map(str::trim) {
        Some("asc") => "asc",
        Some("desc") => "desc",
        _ => default_dir,
    };

    let q_lower = q.map(str::to_lowercase);
    let creator_lower = creator.map(str::to_lowercase);
    let mut rows: Vec<&crate::model::ArticleRow> = snapshot
        .articles
        .iter()
        .filter(|article| {
            let matches_q = match &q_lower {
                Some(needle) => {
                    contains_ignore_case(&article.title, needle)
                        || contains_ignore_case(&article.creator, needle)
                }
                None => true,
            };
            let matches_creator = match &creator_lower {
                Some(needle) => contains_ignore_case(&article.creator, needle),
                None => true,
            };
            matches_q
                && matches_creator
                && range_bounds.is_none_or(|(since, until)| {
                    article.created_ts >= since && article.created_ts <= until
                })
                && min_bytes.is_none_or(|minimum| article.bytes >= minimum)
                && min_refs.is_none_or(|minimum| article.refs.is_some_and(|refs| refs >= minimum))
                && (!has_langlinks || article.langlinks.is_some_and(|count| count > 0))
                && (!has_infobox || article.infobox == Some(true))
                && (!has_refs || article.refs.is_some_and(|count| count > 0))
                && min_images
                    .is_none_or(|minimum| article.images.is_some_and(|count| count >= minimum))
                && min_categories
                    .is_none_or(|minimum| article.categories.is_some_and(|count| count >= minimum))
        })
        .collect();

    let optional_sort = matches!(sort, "langlinks" | "images" | "categories");
    rows.sort_by(|a, b| {
        let order = match sort {
            "title" => a.title.cmp(&b.title),
            "bytes" => a.bytes.cmp(&b.bytes),
            "edits" => a.edits.cmp(&b.edits),
            "refs" => a.refs.unwrap_or(0).cmp(&b.refs.unwrap_or(0)),
            "langlinks" => optional_order(a.langlinks, b.langlinks, dir),
            "images" => optional_order(a.images, b.images, dir),
            "categories" => optional_order(a.categories, b.categories, dir),
            _ => a.created_ts.cmp(&b.created_ts),
        };
        // Optional metrics already applied the direction and keep «—» last.
        let order = if optional_sort || dir == "asc" {
            order
        } else {
            order.reverse()
        };
        order
            .then_with(|| a.title.cmp(&b.title))
            .then_with(|| a.page_id.cmp(&b.page_id))
    });

    ArticleSelection {
        q,
        creator,
        range,
        min_bytes,
        min_refs,
        has_langlinks,
        has_infobox,
        has_refs,
        min_images,
        min_categories,
        sort,
        dir,
        rows,
    }
}

/// Totals of the filtered set. Averages cover only rows whose metadata was
/// collected, so an empty denominator shows «—» instead of a misleading zero.
fn articles_summary(rows: &[&crate::model::ArticleRow]) -> ArticlesSummary {
    let bytes: i64 = rows.iter().map(|article| article.bytes).sum();
    let (refs_sum, refs_count) = rows
        .iter()
        .filter_map(|article| article.refs)
        .fold((0i64, 0usize), |(sum, count), refs| (sum + refs, count + 1));
    let (gap_sum, gap_count) = rows
        .iter()
        .filter_map(|article| article.prev_gap_s)
        .fold((0i64, 0usize), |(sum, count), gap| (sum + gap, count + 1));
    ArticlesSummary {
        articles: time::format_num(rows.len() as i64),
        bytes: time::format_num(bytes),
        avg_refs: average_text(refs_sum, refs_count),
        avg_gap: if gap_count == 0 {
            "—".into()
        } else {
            humanize_gap(Some((gap_sum as f64 / gap_count as f64).round() as i64))
        },
    }
}

/// Mean with one decimal when it is not whole, thousands-separated otherwise.
fn average_text(sum: i64, count: usize) -> String {
    if count == 0 {
        return "—".into();
    }
    let average = sum as f64 / count as f64;
    let rounded = average.round();
    if (average - rounded).abs() < 0.05 {
        time::format_num(rounded as i64)
    } else {
        format!("{average:.1}")
    }
}

/// `BOM + CRLF` CSV so Excel opens the Arabic headers without an import step.
fn csv_document(rows: &[&crate::model::ArticleRow]) -> String {
    let mut out = String::with_capacity(3 + rows.len() * 96);
    out.push('\u{feff}');
    out.push_str(&CSV_HEADERS.join(","));
    out.push_str("\r\n");
    for article in rows {
        push_csv_field(&mut out, &article.title);
        out.push(',');
        push_csv_field(&mut out, &article.creator);
        out.push(',');
        push_csv_field(&mut out, &article.created);
        out.push(',');
        push_csv_number(&mut out, article.bytes);
        out.push(',');
        push_csv_number(&mut out, article.edits);
        for count in [
            article.refs,
            article.langlinks,
            article.images,
            article.categories,
        ] {
            out.push(',');
            push_csv_optional(&mut out, count);
        }
        out.push(',');
        match article.infobox {
            Some(true) => out.push_str("نعم"),
            Some(false) => out.push_str("لا"),
            None => {}
        }
        out.push(',');
        push_csv_optional(&mut out, article.prev_gap_s);
        out.push(',');
        push_csv_number(&mut out, article.page_id);
        out.push(',');
        push_csv_field(
            &mut out,
            &format!(
                "https://ar.wikipedia.org/wiki/{}",
                encode_path(&article.title)
            ),
        );
        out.push_str("\r\n");
    }
    out
}

/// Quote a CSV field only when it contains a delimiter, quote or line break,
/// and prepend an apostrophe to anything a spreadsheet would evaluate as a
/// formula (`=`, `+`, `-`, `@`, tab, CR) so it lands as text.
fn push_csv_field(out: &mut String, value: &str) {
    let guarded = value.starts_with(['=', '+', '-', '@', '\t', '\r']);
    if guarded || value.contains([',', '"', '\n', '\r']) {
        out.push('"');
        if guarded {
            out.push('\'');
        }
        for ch in value.chars() {
            if ch == '"' {
                out.push('"');
            }
            out.push(ch);
        }
        out.push('"');
    } else {
        out.push_str(value);
    }
}

fn push_csv_number(out: &mut String, value: i64) {
    use std::fmt::Write as _;
    write!(out, "{value}").expect("writing to a String cannot fail");
}

/// A value the snapshot never collected stays blank rather than becoming `0`.
fn push_csv_optional(out: &mut String, value: Option<i64>) {
    if let Some(value) = value {
        push_csv_number(out, value);
    }
}

/// Percent-encode a title for a MediaWiki `/wiki/` path: spaces become `%20`,
/// unlike the query encoding the pager uses.
fn encode_path(value: &str) -> String {
    encode_query_value(value).replace('+', "%20")
}

/// `articles-YYYYMMDD-HHMM.csv` in UTC, so two exports in one day differ.
fn csv_filename(ts: i64) -> String {
    let (year, month, day) = time::civil_from_days(ts.div_euclid(86_400));
    let secs = ts.rem_euclid(86_400);
    format!(
        "articles-{year:04}{month:02}{day:02}-{:02}{:02}.csv",
        secs / 3600,
        (secs % 3600) / 60
    )
}

async fn articles_csv(State(state): State<AppState>, Query(params): Query<PageQuery>) -> Response {
    let snapshot = state.cache.get();
    let selection = select_articles(&snapshot, &params);
    let total = selection.rows.len();
    let body = csv_document(&selection.rows[..total.min(CSV_MAX_ROWS)]);
    let filename = csv_filename(time::now());
    Response::builder()
        .header(header::CONTENT_TYPE, "text/csv; charset=utf-8")
        .header(
            header::CONTENT_DISPOSITION,
            format!("attachment; filename={filename}"),
        )
        .header("x-truncated", if total > CSV_MAX_ROWS { "1" } else { "0" })
        .header("x-total-rows", total.to_string())
        .body(axum::body::Body::from(body))
        .expect("CSV response headers are valid")
}

async fn article_list(
    State(state): State<AppState>,
    Query(params): Query<PageQuery>,
) -> ArticlesTemplate {
    let snapshot = state.cache.get();

    let selection = select_articles(&snapshot, &params);

    // Only the four documented page sizes are accepted; anything else keeps
    // the 100-row default.
    let per_page = match params.per_page.as_deref().map(str::trim) {
        Some("25") => 25,
        Some("50") => 50,
        Some("200") => 200,
        _ => articles::PAGE_SIZE,
    };

    let total = selection.rows.len();
    let total_pages = total.div_ceil(per_page).max(1);
    let page = params
        .page
        .as_deref()
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(1)
        .clamp(1, total_pages);
    let start = (page - 1) * per_page;
    let end = (start + per_page).min(total);
    let rows = selection.rows[start..end]
        .iter()
        .enumerate()
        .map(|(offset, article)| RowView {
            n: start + offset + 1,
            title: article.title.clone(),
            creator: article.creator.clone(),
            created: article.created.clone(),
            bytes: article.bytes,
            edits: article.edits,
            refs: count_or_dash(article.refs),
            langlinks: count_or_dash(article.langlinks),
            images: count_or_dash(article.images),
            categories: count_or_dash(article.categories),
            infobox: match article.infobox {
                Some(true) => "نعم".into(),
                Some(false) => "لا".into(),
                None => "—".into(),
            },
            prev_gap: humanize_gap(article.prev_gap_s),
        })
        .collect();

    let query = selection.query_suffix(per_page);
    // The export keeps every active filter and sort but drops paging.
    let csv_query = if query.is_empty() {
        String::new()
    } else {
        format!("?{}", &query[1..])
    };

    ArticlesTemplate {
        css: include_str!("../static/app.css"),
        live_reload: cfg!(debug_assertions),
        content: page_content(&snapshot),
        meta: meta_status(&snapshot),
        active_tab: "articles",
        rows,
        page,
        total_pages,
        total,
        total_label: arabic_count(total as i64, "مقالة واحدة", "مقالتين", "مقالات", "مقالة"),
        start_index: if total == 0 { 0 } else { start + 1 },
        end_index: end,
        pages: (1..=total_pages)
            .map(|num| PageLink {
                num,
                active: num == page,
            })
            .collect(),
        q: selection.q.unwrap_or_default().to_string(),
        creator: selection.creator.unwrap_or_default().to_string(),
        min_bytes: selection
            .min_bytes
            .map(|value| value.to_string())
            .unwrap_or_default(),
        min_refs: selection
            .min_refs
            .map(|value| value.to_string())
            .unwrap_or_default(),
        has_langlinks: selection.has_langlinks,
        has_infobox: selection.has_infobox,
        has_refs: selection.has_refs,
        min_images: selection
            .min_images
            .map(|value| value.to_string())
            .unwrap_or_default(),
        min_categories: selection
            .min_categories
            .map(|value| value.to_string())
            .unwrap_or_default(),
        sort: selection.sort,
        dir: selection.dir,
        per_page,
        no_results: !snapshot.articles.is_empty() && total == 0,
        query,
        summary: articles_summary(&selection.rows),
        csv_query,
        csv_limit: time::format_num(CSV_MAX_ROWS as i64),
    }
}

async fn users_page(
    State(state): State<AppState>,
    Query(query): Query<SymbolQuery>,
) -> StockTemplate {
    let snapshot = state.cache.get();
    let mut items: Vec<StockItem> = snapshot
        .users
        .iter()
        .map(|user| StockItem {
            key: user.name.clone(),
            name: user.name.clone(),
            active: false,
        })
        .collect();
    if let Some(index) = query
        .u
        .as_deref()
        .and_then(|selected| items.iter().position(|item| item.key == selected))
        .or(if items.is_empty() { None } else { Some(0) })
    {
        items[index].active = true;
    }
    let selected_item = items.iter().find(|item| item.active);
    let selected_name = selected_item.map(|item| item.name.clone());
    let stats = selected_name
        .as_deref()
        .and_then(|name| snapshot.users.iter().find(|user| user.name == name))
        .map(user_stats)
        .unwrap_or_default();
    StockTemplate {
        css: include_str!("../static/app.css"),
        live_reload: cfg!(debug_assertions),
        content: page_content(&snapshot),
        meta: meta_status(&snapshot),
        active_tab: "users",
        heading: "المستخدمون",
        lead: "اختر مستخدمًا لعرض نشاطه كشموع يابانية حسب الفترة الزمنية.",
        mode: "user",
        selected: selected_item
            .map(|item| item.name.clone())
            .unwrap_or_default(),
        selected_key: selected_item
            .map(|item| item.key.clone())
            .unwrap_or_default(),
        items,
        stats,
    }
}

fn user_stats(user: &UserRow) -> Vec<StockMetric> {
    let gap = compact_gap(user.avg_gap_s);
    vec![
        StockMetric {
            label: "التعديلات".into(),
            value: crate::time::format_num(user.edits_total),
        },
        StockMetric {
            label: "المقالات".into(),
            value: crate::time::format_num(user.articles_total),
        },
        StockMetric {
            label: "البايتات المضافة".into(),
            value: crate::time::format_num(user.bytes_total),
        },
        StockMetric {
            label: "صافي البايتات".into(),
            value: crate::time::format_num(user.net_total),
        },
        StockMetric {
            label: "تعديلات اليوم".into(),
            value: crate::time::format_num(user.edits_today),
        },
        StockMetric {
            label: "متوسط الفاصل بين التعديلات".into(),
            value: gap,
        },
        StockMetric {
            label: "المتوسط المتحرك (7 أيام)".into(),
            value: format!("{:.1}", user.moving_7d),
        },
        StockMetric {
            label: "آخر تعديل".into(),
            value: format_last_edit(user.last_ts),
        },
    ]
}

const INDEXES: [(&str, &str, &str); 11] = [
    ("articles", "إنشاء المقالات", "عدد المقالات المنشأة تراكميًا"),
    ("edits", "التعديلات", "مجموع التعديلات تراكميًا"),
    (
        "existing",
        "تعديلات المقالات القائمة",
        "التعديلات على مقالات لم ينشئها المشاركون",
    ),
    (
        "editors",
        "مساهمو التعديلات",
        "عدد المساهمين الفريدين تراكميًا",
    ),
    ("bytes", "حجم الإضافات", "مجموع البايتات المضافة تراكميًا"),
    ("net", "صافي البايتات", "صافي فرق الحجم تراكميًا"),
    (
        "perArticle",
        "تعديلات لكل مقالة",
        "متوسط التعديلات لكل مقالة منشأة",
    ),
    (
        "articlesPerEditor",
        "مقالات لكل مساهم",
        "متوسط المقالات لكل مساهم فريد",
    ),
    (
        "newEditors",
        "مساهمون جدد",
        "عدد المحررين الفريدين الجدد تراكميًا",
    ),
    (
        "creationShare",
        "نسبة إنشاء المقالات",
        "نسبة المقالات المنشأة إلى التعديلات",
    ),
    (
        "avgBytes",
        "متوسط البايتات لكل تعديل",
        "متوسط البايتات المضافة في كل تعديل",
    ),
];

async fn indices_page(
    State(state): State<AppState>,
    Query(query): Query<SymbolQuery>,
) -> StockTemplate {
    let snapshot = state.cache.get();
    let mut items: Vec<StockItem> = INDEXES
        .iter()
        .map(|(key, name, _)| StockItem {
            key: (*key).into(),
            name: (*name).into(),
            active: false,
        })
        .collect();
    if let Some(index) = query
        .u
        .as_deref()
        .and_then(|selected| items.iter().position(|item| item.key == selected))
        .or(Some(0))
    {
        items[index].active = true;
    }
    let selected_item = items.iter().find(|item| item.active);
    StockTemplate {
        css: include_str!("../static/app.css"),
        live_reload: cfg!(debug_assertions),
        content: page_content(&snapshot),
        meta: meta_status(&snapshot),
        active_tab: "indices",
        heading: "المؤشرات",
        lead: "اختر مؤشرًا لعرض حركته كشموع يابانية حسب الفترة الزمنية.",
        mode: "index",
        selected: selected_item
            .map(|item| item.name.clone())
            .unwrap_or_default(),
        selected_key: selected_item
            .map(|item| item.key.clone())
            .unwrap_or_default(),
        items,
        stats: Vec::new(),
    }
}

/// Hours of stored activity the home chart asks for. `Db::hourly_activity`
/// caps the window at a week independently.
const HOME_ACTIVITY_HOURS: i64 = 48;

async fn api_home(
    State(state): State<AppState>,
    Query(query): Query<RangeQuery>,
) -> Json<serde_json::Value> {
    let snapshot = state.cache.get();
    let now = time::now();
    let hours = state
        .db
        .hourly_activity(now, HOME_ACTIVITY_HOURS)
        .unwrap_or_else(|error| {
            tracing::warn!(%error, "hourly activity query failed");
            Vec::new()
        });
    let mut value = serde_json::json!({
        "generated_at": snapshot.generated_at,
        "source": snapshot.source,
        "window_start": snapshot.window_start,
        "window_end": snapshot.window_end,
        "participants_total": snapshot.participants_total,
        "users": snapshot.users,
        "groups": snapshot.groups,
        "daily": snapshot.daily,
        "articles": snapshot.articles,
        "hours": hours,
    });
    // An absent, `today` or unknown `range` keeps the payload above exactly
    // as before: the home page's current numbers are the default view.
    if let Some(key) = RangeKey::parse(query_value(&query.range)) {
        let first_ts = if key == RangeKey::All {
            state.db.first_event_ts().unwrap_or_else(|error| {
                tracing::warn!(%error, "first event query failed");
                None
            })
        } else {
            None
        };
        let (since, until) = key.bounds(now, first_ts);
        let activity = state
            .db
            .range_activity(since, until)
            .unwrap_or_else(|error| {
                tracing::warn!(%error, "range activity query failed");
                Default::default()
            });
        value["range"] = serde_json::Value::String(key.key().into());
        value["range_stats"] = serde_json::json!({
            "key": key.key(),
            "since": since,
            "until": until,
            "totals": activity.totals,
            "users": activity.users,
        });
    }
    Json(value)
}

async fn api_monitor(State(state): State<AppState>) -> Json<serde_json::Value> {
    let snapshot = state.cache.get();
    let rows: Vec<&UserRow> = snapshot.users.iter().collect();
    Json(serde_json::json!({
        "generated_at": snapshot.generated_at,
        "source": snapshot.source,
        "rows": rows,
    }))
}

/// Snapshot freshness for the shell: one cache read, no database query.
async fn api_meta(State(state): State<AppState>) -> Json<serde_json::Value> {
    let snapshot = state.cache.get();
    Json(serde_json::json!({
        "generated_at": snapshot.generated_at,
        "source": snapshot.source,
        "participants_total": snapshot.participants_total,
        "articles_total": snapshot.articles.len(),
        "stale": snapshot_stale(&snapshot),
    }))
}

/// Read-only health of the data pipeline: snapshot age, stored counts, schema
/// version and the last recorded refresh run.
async fn api_status(State(state): State<AppState>) -> Json<serde_json::Value> {
    let snapshot = state.cache.get();
    Json(status_data(&state, &snapshot).json())
}

async fn status_page(State(state): State<AppState>) -> StatusTemplate {
    let snapshot = state.cache.get();
    StatusTemplate {
        css: include_str!("../static/app.css"),
        live_reload: cfg!(debug_assertions),
        content: page_content(&snapshot),
        meta: meta_status(&snapshot),
        active_tab: "",
        status: StatusView::new(&status_data(&state, &snapshot)),
    }
}

async fn api_user(
    State(state): State<AppState>,
    Query(query): Query<SymbolQuery>,
) -> Result<Json<UserRow>, StatusCode> {
    let snapshot = state.cache.get();
    let name = query.u.unwrap_or_default();
    snapshot
        .users
        .iter()
        .find(|user| user.name == name)
        .cloned()
        .map(Json)
        .ok_or(StatusCode::NOT_FOUND)
}

async fn api_series(
    State(state): State<AppState>,
    Query(query): Query<SeriesQuery>,
) -> Result<Json<crate::series::SeriesResponse>, (StatusCode, String)> {
    let mode = query.mode.unwrap_or_else(|| "user".into());
    let symbol = query.symbol.unwrap_or_default();
    let interval = query.interval.unwrap_or_else(|| "1m".into());
    let metric = query.metric.unwrap_or_else(|| "articles".into());
    crate::series::compute(&state.db, &mode, &symbol, &interval, &metric)
        .map(Json)
        .map_err(|error| (StatusCode::INTERNAL_SERVER_ERROR, error.to_string()))
}

/// Process start time in milliseconds. It changes on every restart, which is
/// exactly when the browser needs to reload: templates and CSS are compiled in.
#[cfg(debug_assertions)]
async fn dev_version() -> String {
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
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::{Request, StatusCode};
    use tower::ServiceExt;

    fn test_state() -> AppState {
        let db = crate::db::Db::in_memory().unwrap();
        let cache = SnapshotCache::new(&db);
        AppState {
            db,
            arwiki: crate::arwiki::ArwikiClient::new().unwrap(),
            cache,
        }
    }

    fn test_user(name: &str) -> UserRow {
        UserRow {
            name: name.into(),
            status: "مقبول".into(),
            group: "accepted".into(),
            registered: String::new(),
            editcount: 0,
            bot: false,
            admin: false,
            reviewer: false,
            wiki_groups: Vec::new(),
            edits_total: 3,
            articles_total: 1,
            bytes_total: 300,
            net_total: 300,
            edits_today: 2,
            articles_today: 1,
            bytes_today: 200,
            net_today: 200,
            edits_yesterday: 1,
            articles_yesterday: 0,
            bytes_yesterday: 100,
            net_yesterday: 100,
            edits_1h: 0,
            edits_6h: 0,
            edits_24h: 2,
            edits_72h: 3,
            edits_7d: 3,
            edits_prev_24h: 1,
            articles_1h: 0,
            articles_6h: 0,
            articles_24h: 1,
            articles_7d: 1,
            first_ts: Some(1),
            last_ts: Some(2),
            avg_gap_s: Some(1),
            avg_article_gap_s: None,
            moving_7d: 0.4,
            change_24h: 100,
            share_24h: 100,
        }
    }

    fn live_state() -> AppState {
        state_with_articles(12)
    }

    fn test_event(
        rev_id: i64,
        user: &str,
        ts: i64,
        creation: bool,
        delta: i64,
    ) -> crate::model::Event {
        crate::model::Event {
            rev_id,
            user: user.into(),
            ts,
            page_id: 10,
            title: "t".into(),
            parent_id: 0,
            size: 0,
            prev_size: 0,
            delta,
            creation,
            minor: false,
        }
    }

    fn state_with_articles(count: usize) -> AppState {
        let state = test_state();
        let articles = (0..count as i64)
            .map(|i| crate::model::ArticleRow {
                page_id: 100 + i,
                title: format!("مقالة رقم {i}"),
                creator: "Alpha".into(),
                created_ts: 1_000 - i,
                created: "2026-12-11".into(),
                bytes: 4_000 + i,
                edits: 1,
                refs: Some(3),
                ..Default::default()
            })
            .collect();
        let snapshot = Snapshot {
            generated_at: 1_000,
            source: "replica+api".into(),
            window_start: 0,
            window_end: 2_000,
            participants_total: 1,
            accepted_total: 1,
            new_total: 0,
            users: vec![test_user("Alpha")],
            articles,
            daily: vec![crate::model::DailyRow {
                day: "2026-12-11".into(),
                edits: 3,
                articles: 1,
                editors: 1,
                bytes: 300,
            }],
            groups: Vec::new(),
        };
        state.db.save_snapshot(&snapshot).unwrap();
        state
    }

    /// Four articles that differ in creator, creation time, size and refs.
    fn seeded_articles_state() -> AppState {
        let state = test_state();
        let articles = vec![
            crate::model::ArticleRow {
                page_id: 1,
                title: "مقدمة ألفا".into(),
                creator: "Gamma".into(),
                created_ts: 300,
                created: "2026-12-11".into(),
                bytes: 100,
                edits: 2,
                refs: Some(1),
                langlinks: Some(41),
                images: Some(13),
                categories: Some(27),
                infobox: Some(true),
                prev_gap_s: None,
            },
            crate::model::ArticleRow {
                page_id: 2,
                title: "كتاب باءا".into(),
                creator: "Alpha".into(),
                created_ts: 100,
                created: "2026-12-10".into(),
                bytes: 900,
                edits: 5,
                refs: Some(10),
                langlinks: Some(3),
                images: None,
                categories: Some(2),
                infobox: Some(false),
                prev_gap_s: Some(1_800),
            },
            crate::model::ArticleRow {
                page_id: 3,
                title: "صفحة جيما".into(),
                creator: "Beta".into(),
                created_ts: 200,
                created: "2026-12-11".into(),
                bytes: 500,
                edits: 3,
                refs: None,
                langlinks: None,
                images: None,
                categories: None,
                infobox: None,
                prev_gap_s: Some(7_200),
            },
            crate::model::ArticleRow {
                page_id: 4,
                title: "قسم دالتا".into(),
                creator: "alpha".into(),
                created_ts: 400,
                created: "2026-12-12".into(),
                bytes: 700,
                edits: 1,
                refs: Some(5),
                langlinks: Some(2),
                images: Some(5),
                categories: None,
                infobox: Some(true),
                prev_gap_s: Some(90_000),
            },
        ];
        let snapshot = Snapshot {
            generated_at: 1_000,
            source: "replica+api".into(),
            window_start: 0,
            window_end: 2_000,
            participants_total: 4,
            accepted_total: 4,
            new_total: 0,
            users: vec![test_user("Alpha")],
            articles,
            daily: Vec::new(),
            groups: Vec::new(),
        };
        state.db.save_snapshot(&snapshot).unwrap();
        state
    }

    /// 150 articles whose quality metadata alternates: even positions carry
    /// every marker, odd positions carry none (langlinks is an explicit 0).
    fn quality_articles_state() -> AppState {
        let state = test_state();
        let articles = (0..150)
            .map(|i| {
                let even = i % 2 == 0;
                crate::model::ArticleRow {
                    page_id: 500 + i,
                    title: format!("مقالة جودة {i}"),
                    creator: "Alpha".into(),
                    created_ts: 10_000 - i,
                    created: "2026-12-11".into(),
                    bytes: 1_000 + i,
                    edits: 1,
                    refs: even.then_some(2),
                    langlinks: even.then_some(2),
                    images: even.then_some(4),
                    categories: even.then_some(3),
                    infobox: Some(even),
                    prev_gap_s: None,
                }
            })
            .collect();
        let snapshot = Snapshot {
            generated_at: 1_000,
            source: "replica+api".into(),
            window_start: 0,
            window_end: 2_000,
            participants_total: 1,
            accepted_total: 1,
            new_total: 0,
            users: vec![test_user("Alpha")],
            articles,
            daily: Vec::new(),
            groups: Vec::new(),
        };
        state.db.save_snapshot(&snapshot).unwrap();
        state
    }

    fn position(html: &str, needle: &str) -> usize {
        html.find(needle)
            .unwrap_or_else(|| panic!("missing {needle:?} in page"))
    }

    /// The `<tr>` that carries an article title, so per-row cells can be
    /// asserted without depending on other rows.
    fn article_row<'a>(html: &'a str, title: &str) -> &'a str {
        let start = position(html, title);
        let end = start + html[start..].find("</tr>").expect("row closes");
        &html[start..end]
    }

    async fn get_html(path: &str) -> (StatusCode, String) {
        let res = router(test_state())
            .oneshot(Request::get(path).body(Body::empty()).unwrap())
            .await
            .unwrap();
        let status = res.status();
        let body = axum::body::to_bytes(res.into_body(), 512 * 1024)
            .await
            .unwrap();
        (status, String::from_utf8(body.to_vec()).unwrap())
    }

    async fn get_with_state(state: AppState, path: &str) -> (StatusCode, String) {
        let res = router(state)
            .oneshot(Request::get(path).body(Body::empty()).unwrap())
            .await
            .unwrap();
        let status = res.status();
        let body = axum::body::to_bytes(res.into_body(), 512 * 1024)
            .await
            .unwrap();
        (status, String::from_utf8(body.to_vec()).unwrap())
    }

    async fn get_json(state: AppState, path: &str) -> (StatusCode, serde_json::Value) {
        let (status, body) = get_with_state(state, path).await;
        let json = serde_json::from_str(&body).expect("endpoint must return JSON");
        (status, json)
    }

    /// Full response so export tests can assert headers as well as the body.
    async fn get_full(state: AppState, path: &str) -> (StatusCode, axum::http::HeaderMap, String) {
        let res = router(state)
            .oneshot(Request::get(path).body(Body::empty()).unwrap())
            .await
            .unwrap();
        let status = res.status();
        let headers = res.headers().clone();
        let body = axum::body::to_bytes(res.into_body(), 4 * 1024 * 1024)
            .await
            .unwrap();
        (status, headers, String::from_utf8(body.to_vec()).unwrap())
    }

    #[tokio::test]
    async fn home_renders_content_and_tabs() {
        let (status, html) = get_with_state(live_state(), "/").await;
        assert_eq!(status, StatusCode::OK);

        assert!(html.contains("lang=\"ar\""));
        assert!(html.contains("dir=\"rtl\""));
        assert!(html.contains("Alpha"));
        assert!(html.contains("3 تعديلات"));
        assert!(html.contains("تُحدَّث الأرقام كل خمس دقائق"));
        assert!(html.contains("نشاط المسابقة اليومي"));
        assert!(html.contains("نشاط الساعة"));
        assert!(html.contains("id=\"activity-chart\""));
        assert!(html.contains("id=\"activity-data-body\""));
        assert!(html.contains("جودة المقالات"));
        assert!(html.contains("أحدث المقالات المنشأة"));
        assert!(html.contains("الأكثر إضافة للبايتات"));
        assert!(html.contains("rank-bytes"));

        assert!(html.contains("نظرة عامة"));
        assert!(html.contains("href=\"/monitor\""));
        assert!(html.contains("خريطة الحرارة"));
        assert!(html.contains("نبض المجموعات"));
        assert!(html.contains("مشاركة المستخدمين"));
        assert!(html.contains("أكثر المنشئين للمقالات"));
        assert!(html.contains("أكثر المحررين تعديلًا"));
        assert!(html.contains("الأكثر نشاطًا اليوم"));
        assert!(html.contains("أقسام الموقع"));
        assert!(html.contains("href=\"/indices\""));
        assert!(html.contains("مقالات منشأة"));
        assert!(html.contains("كل المستخدمين"));
        assert!(html.contains("حسب القواعد"));
        assert!(html.contains("حجم نسبي"));
        assert!(html.contains("type=\"checkbox\""));
        assert!(html.contains("apexcharts@4"));
        assert!(!html.contains("heat-download"));
        assert!(!html.contains("?lang="));

        #[cfg(debug_assertions)]
        assert!(html.contains("/__dev/version"));
    }

    #[tokio::test]
    async fn home_without_snapshot_shows_placeholders() {
        let (status, html) = get_html("/").await;
        assert_eq!(status, StatusCode::OK);
        assert!(html.contains("بانتظار أول تحديث"));
        assert!(html.contains("—"));
        assert!(!html.contains("8,540"));
    }

    #[tokio::test]
    async fn healthz_is_ok() {
        let (status, body) = get_html("/healthz").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body, "ok");
    }

    fn content_type(headers: &axum::http::HeaderMap) -> &str {
        headers
            .get(header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .expect("content type header")
    }

    #[tokio::test]
    async fn robots_txt_allows_pages_and_disallows_machine_surfaces() {
        let (status, headers, body) = get_full(test_state(), "/robots.txt").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(content_type(&headers), "text/plain; charset=utf-8");
        assert_eq!(
            body.lines().collect::<Vec<_>>(),
            [
                "User-agent: *",
                "Allow: /",
                "Disallow: /api/",
                "Disallow: /articles.csv",
                "Disallow: /healthz",
                "",
                "Sitemap: https://quarry-documentation.toolforge.org/sitemap.xml",
            ]
        );
        assert!(body.contains("Allow: /\n"));
        for disallow in ["/api/", "/articles.csv", "/healthz"] {
            assert_eq!(
                body.matches(&format!("Disallow: {disallow}\n")).count(),
                1,
                "{disallow}"
            );
        }
        assert_eq!(body.matches("Disallow:").count(), 3);
        assert!(body.ends_with("\n"));
    }

    #[tokio::test]
    async fn sitemap_lists_the_seven_public_pages_with_a_snapshot_lastmod() {
        let (status, headers, body) = get_full(live_state(), "/sitemap.xml").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(content_type(&headers), "application/xml; charset=utf-8");
        assert!(body.starts_with("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n"));
        assert!(body.contains("<urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">"));
        assert!(body.trim_end().ends_with("</urlset>"));

        // Exactly the seven documents, each once.
        assert_eq!(body.matches("<url>").count(), SITEMAP_PATHS.len());
        assert_eq!(body.matches("</url>").count(), SITEMAP_PATHS.len());
        for path in SITEMAP_PATHS {
            let loc = format!("<loc>{SITE_ORIGIN}{path}</loc>");
            assert_eq!(body.matches(&loc).count(), 1, "{path}");
        }

        // `live_state` stores generated_at = 1_000.
        let lastmod = format!("<lastmod>{}</lastmod>", time::format_iso(1_000));
        assert_eq!(lastmod, "<lastmod>1970-01-01T00:16:40Z</lastmod>");
        assert_eq!(body.matches(&lastmod).count(), SITEMAP_PATHS.len());

        // Non-document routes stay out.
        for excluded in ["/api/", "/articles.csv", "/healthz", "/robots.txt"] {
            assert!(!body.contains(excluded), "{excluded}");
        }
    }

    #[tokio::test]
    async fn sitemap_without_a_snapshot_is_valid_and_omits_lastmod() {
        let (status, _, body) = get_full(test_state(), "/sitemap.xml").await;
        assert_eq!(status, StatusCode::OK);
        assert!(body.starts_with("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n"));
        assert!(body.trim_end().ends_with("</urlset>"));
        assert_eq!(body.matches("<url>").count(), SITEMAP_PATHS.len());
        assert_eq!(body.matches("<loc>").count(), SITEMAP_PATHS.len());
        assert!(!body.contains("<lastmod>"));
        assert!(body.contains("<loc>https://quarry-documentation.toolforge.org/</loc>"));
    }

    #[tokio::test]
    async fn crawl_routes_are_head_safe_and_leave_existing_routes_alone() {
        for path in ["/robots.txt", "/sitemap.xml"] {
            let res = router(test_state())
                .oneshot(Request::head(path).body(Body::empty()).unwrap())
                .await
                .unwrap();
            assert_eq!(res.status(), StatusCode::OK, "{path}");
            let body = axum::body::to_bytes(res.into_body(), 64 * 1024)
                .await
                .unwrap();
            assert!(body.is_empty(), "{path}");
        }

        for path in [
            "/",
            "/monitor",
            "/articles",
            "/users",
            "/indices",
            "/compare",
            "/status",
        ] {
            let (status, _) = get_html(path).await;
            assert_eq!(status, StatusCode::OK, "{path}");
        }
        let (status, _) = get_html("/no-such-page").await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn monitor_page_renders_with_tabs() {
        let (status, html) = get_html("/monitor").await;
        assert_eq!(status, StatusCode::OK);
        assert!(html.contains("مراقبة المسابقة"));
        assert!(html.contains(">التعديلات</th>"));
        assert!(html.contains(">المقالات</th>"));
        assert!(html.contains("منذ البداية"));
        assert!(html.contains("المتوسط المتحرك"));
        assert!(html.contains("id=\"m-search\""));
        assert!(html.contains("href=\"/\""));
    }

    #[tokio::test]
    async fn articles_page_paginates() {
        let total = 344;
        let state = state_with_articles(total);
        let page_size = articles::PAGE_SIZE;
        let total_pages = total.div_ceil(page_size);
        assert_eq!(total_pages, 4);

        let (status, first) = get_with_state(state.clone(), "/articles").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(first.matches("مقالة رقم ").count(), page_size);
        assert!(first.contains("مقالة رقم 0"));
        assert!(first.contains(&format!("مقالة رقم {}", page_size - 1)));
        assert!(!first.contains(&format!("مقالة رقم {page_size}")));
        assert!(first.contains(&format!("عرض 1–{page_size} من {total} مقالة")));

        // Page 2 starts with the 101st article when 100 rows fit on a page.
        let (status, second) = get_with_state(state.clone(), "/articles?page=2").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(second.matches("مقالة رقم ").count(), page_size);
        assert!(second.contains(&format!(
            "عرض {}–{} من {total} مقالة",
            page_size + 1,
            2 * page_size
        )));
        assert!(second.contains(&format!("<td class=\"num\">{}</td>", page_size + 1)));
        assert!(second.contains(&format!("مقالة رقم {page_size}")));
        assert!(!second.contains(&format!("مقالة رقم {}", 2 * page_size)));
        assert!(!second.contains(&format!("page={}", total_pages + 1)));

        // The last page holds only the remainder.
        let (status, last) = get_with_state(state.clone(), "/articles?page=4").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(last.matches("مقالة رقم ").count(), total - 3 * page_size);
        assert!(last.contains(&format!(
            "عرض {}–{total} من {total} مقالة",
            3 * page_size + 1
        )));

        // Out-of-range and non-numeric pages clamp to a real page.
        let (status, over) = get_with_state(state.clone(), "/articles?page=999").await;
        assert_eq!(status, StatusCode::OK);
        assert!(over.contains(&format!("عرض {}–{total}", 3 * page_size + 1)));

        let (status, zero) = get_with_state(state.clone(), "/articles?page=0").await;
        assert_eq!(status, StatusCode::OK);
        assert!(zero.contains(&format!("عرض 1–{page_size} من {total} مقالة")));

        let (status, bad) = get_with_state(state, "/articles?page=abc").await;
        assert_eq!(status, StatusCode::OK);
        assert!(bad.contains(&format!("عرض 1–{page_size} من {total} مقالة")));
    }

    #[tokio::test]
    async fn articles_filters_search_creator_and_minima() {
        let state = seeded_articles_state();

        // Search is a case-insensitive substring over title and creator.
        let (status, html) = get_with_state(state.clone(), "/articles?q=ALPHA").await;
        assert_eq!(status, StatusCode::OK);
        assert!(html.contains("كتاب باءا"));
        assert!(html.contains("قسم دالتا"));
        assert!(!html.contains("مقدمة ألفا"));
        assert!(!html.contains("صفحة جيما"));
        assert!(html.contains("عرض 1–2 من مقالتين"));
        assert!(html.contains("value=\"ALPHA\""));

        let (status, html) = get_with_state(state.clone(), "/articles?q=دالتا").await;
        assert_eq!(status, StatusCode::OK);
        assert!(html.contains("قسم دالتا"));
        assert!(!html.contains("كتاب باءا"));
        assert!(html.contains("عرض 1–1 من مقالة واحدة"));

        let (status, html) = get_with_state(state.clone(), "/articles?creator=beta").await;
        assert_eq!(status, StatusCode::OK);
        assert!(html.contains("صفحة جيما"));
        assert!(!html.contains("مقدمة ألفا"));
        assert!(!html.contains("كتاب باءا"));
        assert!(!html.contains("قسم دالتا"));

        let (status, html) = get_with_state(state.clone(), "/articles?min_bytes=600").await;
        assert_eq!(status, StatusCode::OK);
        assert!(html.contains("كتاب باءا"));
        assert!(html.contains("قسم دالتا"));
        assert!(!html.contains("مقدمة ألفا"));
        assert!(!html.contains("صفحة جيما"));
        assert!(html.contains("عرض 1–2 من مقالتين"));

        // An unknown ref count (—) never satisfies a minimum.
        let (status, html) = get_with_state(state.clone(), "/articles?min_refs=5").await;
        assert_eq!(status, StatusCode::OK);
        assert!(html.contains("كتاب باءا"));
        assert!(html.contains("قسم دالتا"));
        assert!(!html.contains("صفحة جيما"));
        assert!(html.contains("عرض 1–2 من مقالتين"));

        // Invalid minima are ignored and not echoed back.
        let (status, html) = get_with_state(state, "/articles?min_bytes=abc&min_refs=-3").await;
        assert_eq!(status, StatusCode::OK);
        assert!(html.contains("عرض 1–4 من 4 مقالات"));
        assert!(html.contains("name=\"min_bytes\" min=\"1\" inputmode=\"numeric\" value=\"\""));
    }

    #[tokio::test]
    async fn articles_metadata_columns_render() {
        let state = seeded_articles_state();
        let (status, html) = get_with_state(state, "/articles").await;
        assert_eq!(status, StatusCode::OK);

        assert!(html.contains("<th class=\"num\">ويكيات أخرى</th>"));
        assert!(html.contains("<th class=\"num\">صور</th>"));
        assert!(html.contains("<th class=\"num\">تصنيفات</th>"));
        assert!(html.contains("<th>معلومات</th>"));
        assert!(html.contains("<th>الفاصل عن المقالة السابقة</th>"));

        // First article of its creator: no previous gap to measure.
        let row = article_row(&html, "مقدمة ألفا");
        assert!(row.contains("<td class=\"num\">41</td>"));
        assert!(row.contains("<td class=\"num\">13</td>"));
        assert!(row.contains("<td class=\"num\">27</td>"));
        assert!(row.contains("<td>نعم</td>"));
        assert!(row.contains("<td>أول مقالة</td>"));

        // Missing image count, an explicitly absent infobox, and a 30-minute gap.
        let row = article_row(&html, "كتاب باءا");
        assert!(row.contains("<td class=\"num\">3</td>"));
        assert!(row.contains("<td class=\"num\">—</td>"));
        assert!(row.contains("<td class=\"num\">2</td>"));
        assert!(row.contains("<td>لا</td>"));
        assert!(row.contains("<td>30 دقيقة</td>"));

        // A snapshot from before the metadata existed: every new count is —.
        let row = article_row(&html, "صفحة جيما");
        assert_eq!(row.matches("<td class=\"num\">—</td>").count(), 4);
        assert!(row.contains("<td>—</td>"));
        assert!(row.contains("<td>ساعتان</td>"));

        let row = article_row(&html, "قسم دالتا");
        assert!(row.contains("<td class=\"num\">2</td>"));
        assert!(row.contains("<td class=\"num\">5</td>"));
        assert!(row.contains("<td class=\"num\">—</td>"));
        assert!(row.contains("<td>نعم</td>"));
        assert!(row.contains("<td>يوم واحد</td>"));
    }

    #[tokio::test]
    async fn articles_quality_filters_narrow_the_list() {
        let state = seeded_articles_state();

        let (status, html) = get_with_state(state.clone(), "/articles?has_langlinks=1").await;
        assert_eq!(status, StatusCode::OK);
        assert!(html.contains("عرض 1–3 من 3 مقالات"));
        assert!(!html.contains("صفحة جيما"));
        assert!(html.contains("name=\"has_langlinks\" value=\"1\" checked"));

        let (status, html) = get_with_state(state.clone(), "/articles?has_infobox=1").await;
        assert_eq!(status, StatusCode::OK);
        assert!(html.contains("عرض 1–2 من مقالتين"));
        assert!(html.contains("مقدمة ألفا"));
        assert!(html.contains("قسم دالتا"));
        assert!(!html.contains("كتاب باءا"));
        assert!(!html.contains("صفحة جيما"));

        let (status, html) = get_with_state(state.clone(), "/articles?has_refs=1").await;
        assert_eq!(status, StatusCode::OK);
        assert!(html.contains("عرض 1–3 من 3 مقالات"));
        assert!(!html.contains("صفحة جيما"));

        // An unknown count («—») never satisfies a numeric minimum.
        let (status, html) = get_with_state(state.clone(), "/articles?min_images=10").await;
        assert_eq!(status, StatusCode::OK);
        assert!(html.contains("عرض 1–1 من مقالة واحدة"));
        assert!(html.contains("مقدمة ألفا"));
        assert!(html.contains("value=\"10\""));

        let (status, html) = get_with_state(state.clone(), "/articles?min_images=5").await;
        assert_eq!(status, StatusCode::OK);
        assert!(html.contains("عرض 1–2 من مقالتين"));
        assert!(html.contains("مقدمة ألفا"));
        assert!(html.contains("قسم دالتا"));

        let (status, html) = get_with_state(state.clone(), "/articles?min_categories=2").await;
        assert_eq!(status, StatusCode::OK);
        assert!(html.contains("عرض 1–2 من مقالتين"));
        assert!(html.contains("مقدمة ألفا"));
        assert!(html.contains("كتاب باءا"));
        assert!(!html.contains("قسم دالتا"));

        // Quality filters compose with the search box.
        let (status, html) = get_with_state(state, "/articles?q=alpha&has_langlinks=1").await;
        assert_eq!(status, StatusCode::OK);
        assert!(html.contains("عرض 1–2 من مقالتين"));
        assert!(html.contains("كتاب باءا"));
        assert!(html.contains("قسم دالتا"));
        assert!(!html.contains("مقدمة ألفا"));
    }

    #[tokio::test]
    async fn articles_quality_filters_ignore_invalid_values() {
        let (status, html) = get_with_state(
            seeded_articles_state(),
            "/articles?has_langlinks=yes&has_infobox=true&has_refs=0\
             &min_images=-2&min_categories=abc&per_page=abc",
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert!(html.contains("عرض 1–4 من 4 مقالات"));
        assert!(!html.contains("name=\"has_langlinks\" value=\"1\" checked"));
        assert!(!html.contains("name=\"has_infobox\" value=\"1\" checked"));
        assert!(!html.contains("<input type=\"hidden\" name=\"has_langlinks\""));
        assert!(!html.contains("<input type=\"hidden\" name=\"has_refs\""));
        assert!(html.contains("name=\"min_images\" min=\"1\" inputmode=\"numeric\" value=\"\""));
        assert!(html.contains("name=\"min_categories\" min=\"1\" inputmode=\"numeric\" value=\"\""));
        assert!(!html.contains("has_langlinks=1"));
        assert!(!html.contains("min_images="));
    }

    #[tokio::test]
    async fn articles_sort_by_langlinks_keeps_missing_last() {
        let state = seeded_articles_state();

        let (status, html) =
            get_with_state(state.clone(), "/articles?sort=langlinks&dir=desc").await;
        assert_eq!(status, StatusCode::OK);
        assert!(position(&html, "مقدمة ألفا") < position(&html, "كتاب باءا"));
        assert!(position(&html, "كتاب باءا") < position(&html, "قسم دالتا"));
        assert!(position(&html, "قسم دالتا") < position(&html, "صفحة جيما"));
        assert!(html.contains("<option value=\"langlinks\" selected>"));

        let (status, html) = get_with_state(state, "/articles?sort=langlinks&dir=asc").await;
        assert_eq!(status, StatusCode::OK);
        assert!(position(&html, "قسم دالتا") < position(&html, "كتاب باءا"));
        assert!(position(&html, "كتاب باءا") < position(&html, "مقدمة ألفا"));
        assert!(position(&html, "مقدمة ألفا") < position(&html, "صفحة جيما"));
    }

    #[tokio::test]
    async fn articles_quality_filters_survive_pagination() {
        let state = quality_articles_state();
        let filters = "q=Alpha&has_langlinks=1&has_infobox=1&min_images=1\
                       &min_categories=1&has_refs=1&min_refs=2&per_page=25";
        let suffix = "&q=Alpha&min_refs=2&has_langlinks=1&has_infobox=1&min_images=1\
                      &min_categories=1&has_refs=1&per_page=25";

        let (status, first) = get_with_state(state.clone(), &format!("/articles?{filters}")).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(first.matches("مقالة جودة ").count(), 25);
        assert!(first.contains("عرض 1–25 من 75 مقالة"));
        assert!(first.contains("الصفحة 1 من 3"));
        assert!(first.contains(&format!("href=\"/articles?page=2{suffix}\" rel=\"next\"")));
        assert!(first.contains("<input type=\"hidden\" name=\"q\" value=\"Alpha\">"));
        assert!(first.contains("<input type=\"hidden\" name=\"has_langlinks\" value=\"1\">"));
        assert!(first.contains("<input type=\"hidden\" name=\"has_infobox\" value=\"1\">"));
        assert!(first.contains("<input type=\"hidden\" name=\"has_refs\" value=\"1\">"));
        assert!(first.contains("<input type=\"hidden\" name=\"min_images\" value=\"1\">"));
        assert!(first.contains("<input type=\"hidden\" name=\"min_categories\" value=\"1\">"));
        assert!(first.contains("<input type=\"hidden\" name=\"per_page\" value=\"25\">"));
        assert!(first.contains("name=\"has_langlinks\" value=\"1\" checked"));

        let (status, second) = get_with_state(state, &format!("/articles?page=2&{filters}")).await;
        assert_eq!(status, StatusCode::OK);
        assert!(second.contains("عرض 26–50 من 75 مقالة"));
        assert!(second.contains("الصفحة 2 من 3"));
        assert!(second.contains(&format!("href=\"/articles?page=1{suffix}\"")));
        assert!(!second.contains("href=\"/articles?page=4"));
    }

    #[test]
    fn gap_phrases_use_arabic_plurals() {
        assert_eq!(humanize_gap(None), "أول مقالة");
        assert_eq!(humanize_gap(Some(59)), "أقل من دقيقة");
        assert_eq!(humanize_gap(Some(60)), "دقيقة واحدة");
        assert_eq!(humanize_gap(Some(3 * 60)), "3 دقائق");
        assert_eq!(humanize_gap(Some(60 * 60)), "ساعة واحدة");
        assert_eq!(humanize_gap(Some(2 * 60 * 60)), "ساعتان");
        assert_eq!(humanize_gap(Some(11 * 60 * 60)), "11 ساعة");
        assert_eq!(humanize_gap(Some(24 * 60 * 60)), "يوم واحد");
    }

    #[tokio::test]
    async fn articles_sort_bytes_and_invalid_fallback() {
        let state = seeded_articles_state();

        let (status, html) = get_with_state(state.clone(), "/articles?sort=bytes&dir=desc").await;
        assert_eq!(status, StatusCode::OK);
        assert!(position(&html, "كتاب باءا") < position(&html, "قسم دالتا"));
        assert!(position(&html, "قسم دالتا") < position(&html, "صفحة جيما"));
        assert!(position(&html, "صفحة جيما") < position(&html, "مقدمة ألفا"));

        let (status, html) = get_with_state(state.clone(), "/articles?sort=bytes&dir=asc").await;
        assert_eq!(status, StatusCode::OK);
        assert!(position(&html, "مقدمة ألفا") < position(&html, "صفحة جيما"));
        assert!(position(&html, "صفحة جيما") < position(&html, "قسم دالتا"));
        assert!(position(&html, "قسم دالتا") < position(&html, "كتاب باءا"));

        // Unknown sort/direction fall back to creation date, newest first.
        let (status, html) = get_with_state(state, "/articles?sort=weird&dir=sideways").await;
        assert_eq!(status, StatusCode::OK);
        assert!(position(&html, "قسم دالتا") < position(&html, "مقدمة ألفا"));
        assert!(position(&html, "مقدمة ألفا") < position(&html, "صفحة جيما"));
        assert!(position(&html, "صفحة جيما") < position(&html, "كتاب باءا"));
        assert!(html.contains("<option value=\"created\" selected>"));
        assert!(html.contains("<option value=\"desc\" selected>"));
    }

    #[tokio::test]
    async fn articles_pager_links_keep_filters() {
        let state = state_with_articles(150);
        let suffix = "&q=Alpha&min_refs=3&sort=bytes&dir=asc";
        let path = "/articles?q=Alpha&min_refs=3&sort=bytes&dir=asc";

        let (status, first) = get_with_state(state.clone(), path).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(first.matches("مقالة رقم ").count(), articles::PAGE_SIZE);
        assert!(first.contains("عرض 1–100 من 150 مقالة"));
        assert!(first.contains(&format!("href=\"/articles?page=2{suffix}\" rel=\"next\"")));
        assert!(!first.contains(&format!("href=\"/articles?page=1{suffix}\"")));
        assert!(first.contains("<input type=\"hidden\" name=\"q\" value=\"Alpha\">"));
        assert!(first.contains("<input type=\"hidden\" name=\"min_refs\" value=\"3\">"));
        assert!(first.contains("<input type=\"hidden\" name=\"sort\" value=\"bytes\">"));
        assert!(first.contains("<input type=\"hidden\" name=\"dir\" value=\"asc\">"));

        let (status, second) = get_with_state(
            state,
            "/articles?page=2&q=Alpha&min_refs=3&sort=bytes&dir=asc",
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            second.matches("مقالة رقم ").count(),
            150 - articles::PAGE_SIZE
        );
        assert!(second.contains("عرض 101–150 من 150 مقالة"));
        assert!(second.contains(&format!("href=\"/articles?page=1{suffix}\"")));
        assert!(!second.contains("href=\"/articles?page=3"));
    }

    #[tokio::test]
    async fn articles_per_page_controls_size_and_links() {
        let state = state_with_articles(150);

        let (status, first) = get_with_state(state.clone(), "/articles?per_page=25").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(first.matches("مقالة رقم ").count(), 25);
        assert!(first.contains("عرض 1–25 من 150 مقالة"));
        assert!(first.contains("الصفحة 1 من 6"));
        assert!(first.contains("href=\"/articles?page=2&per_page=25\" rel=\"next\""));
        assert!(first.contains("<input type=\"hidden\" name=\"per_page\" value=\"25\">"));
        // The numbering is the global filtered position, not the page offset.
        assert!(first.contains("<td class=\"num\">25</td>"));
        assert!(!first.contains("<td class=\"num\">26</td>"));

        let (status, second) = get_with_state(state.clone(), "/articles?per_page=25&page=2").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(second.matches("مقالة رقم ").count(), 25);
        assert!(second.contains("عرض 26–50 من 150 مقالة"));
        assert!(second.contains("الصفحة 2 من 6"));
        assert!(second.contains("<td class=\"num\">26</td>"));

        // Values outside the four documented sizes fall back to 100 rows.
        let (status, invalid) = get_with_state(state.clone(), "/articles?per_page=150").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(invalid.matches("مقالة رقم ").count(), articles::PAGE_SIZE);
        assert!(invalid.contains("الصفحة 1 من 2"));
        assert!(!invalid.contains("per_page="));

        let (status, text) = get_with_state(state.clone(), "/articles?per_page=abc").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(text.matches("مقالة رقم ").count(), articles::PAGE_SIZE);

        // 200 rows per page fits a 150-row result set on a single page.
        let (status, wide) = get_with_state(state, "/articles?per_page=200").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(wide.matches("مقالة رقم ").count(), 150);
        assert!(wide.contains("عرض 1–150 من 150 مقالة"));
        assert!(wide.contains("الصفحة 1 من 1"));
        assert!(!wide.contains("class=\"pagination\""));
        assert!(wide.contains("<input type=\"hidden\" name=\"per_page\" value=\"200\">"));
    }

    #[tokio::test]
    async fn articles_per_page_composes_with_filters() {
        let state = state_with_articles(150);
        let suffix = "&q=Alpha&min_refs=3&sort=bytes&dir=asc&per_page=25";

        let (status, first) = get_with_state(
            state.clone(),
            "/articles?q=Alpha&min_refs=3&sort=bytes&dir=asc&per_page=25",
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(first.matches("مقالة رقم ").count(), 25);
        assert!(first.contains("عرض 1–25 من 150 مقالة"));
        assert!(first.contains(&format!("href=\"/articles?page=2{suffix}\" rel=\"next\"")));
        assert!(first.contains("<input type=\"hidden\" name=\"q\" value=\"Alpha\">"));
        assert!(first.contains("<input type=\"hidden\" name=\"per_page\" value=\"25\">"));

        let (status, second) = get_with_state(
            state,
            "/articles?page=2&q=Alpha&min_refs=3&sort=bytes&dir=asc&per_page=25",
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(second.matches("مقالة رقم ").count(), 25);
        assert!(second.contains("عرض 26–50 من 150 مقالة"));
        assert!(second.contains(&format!("href=\"/articles?page=1{suffix}\"")));
        assert!(second.contains(&format!("href=\"/articles?page=6{suffix}\"")));
    }

    #[tokio::test]
    async fn articles_empty_state_and_empty_result_differ() {
        let (status, empty) = get_html("/articles").await;
        assert_eq!(status, StatusCode::OK);
        assert!(empty.contains("لا مقالات بعد"));
        assert!(!empty.contains("لا نتائج مطابقة للتصفية"));

        let (status, none) = get_with_state(seeded_articles_state(), "/articles?q=zzz").await;
        assert_eq!(status, StatusCode::OK);
        assert!(none.contains("لا نتائج مطابقة للتصفية"));
        assert!(!none.contains("لا مقالات بعد"));
        assert!(none.contains("action=\"/articles\""));
        assert!(!none.contains("class=\"pagination\""));
        assert!(!none.contains("class=\"pager-jump\""));
    }

    /// BOM, CRLF and the Arabic header row are what make the file open cleanly
    /// in Excel rather than as a single garbled column.
    #[tokio::test]
    async fn articles_csv_is_excel_ready() {
        let (status, headers, body) = get_full(seeded_articles_state(), "/articles.csv").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            headers.get(header::CONTENT_TYPE).unwrap().to_str().unwrap(),
            "text/csv; charset=utf-8"
        );
        let disposition = headers
            .get(header::CONTENT_DISPOSITION)
            .unwrap()
            .to_str()
            .unwrap();
        assert!(disposition.starts_with("attachment; filename=articles-"));
        assert!(disposition.ends_with(".csv"));
        assert_eq!(headers.get("x-truncated").unwrap().to_str().unwrap(), "0");
        assert_eq!(headers.get("x-total-rows").unwrap().to_str().unwrap(), "4");

        assert!(body.starts_with('\u{feff}'));
        assert!(body.ends_with("\r\n"));
        assert_eq!(body.matches('\n').count(), body.matches("\r\n").count());
        assert_eq!(body.lines().count(), 1 + 4);

        let header_line = body.lines().next().unwrap();
        let header_line = header_line.strip_prefix('\u{feff}').unwrap();
        assert_eq!(header_line, CSV_HEADERS.join(","));
        assert!(header_line.contains("المنشئ"));
        assert!(header_line.contains("الحجم (بايت)"));
        assert!(header_line.contains("الفاصل عن المقالة السابقة (ثانية)"));
        assert!(header_line.contains("الرابط"));
    }

    /// A title, username or date that starts like a formula must be exported as
    /// text; otherwise Excel and Sheets evaluate it when the file opens.
    #[tokio::test]
    async fn articles_csv_neutralizes_formula_like_fields() {
        let state = test_state();
        let snapshot = Snapshot {
            articles: vec![
                crate::model::ArticleRow {
                    page_id: 7,
                    title: "=1+1".into(),
                    creator: "+cmd".into(),
                    created: "-2".into(),
                    bytes: 10,
                    edits: 1,
                    ..Default::default()
                },
                crate::model::ArticleRow {
                    page_id: 8,
                    title: "@x".into(),
                    creator: "Alpha".into(),
                    created: "2026-12-11".into(),
                    bytes: 20,
                    edits: 1,
                    ..Default::default()
                },
                crate::model::ArticleRow {
                    page_id: 9,
                    title: "مقالة عادية".into(),
                    creator: "Alpha".into(),
                    created: "2026-12-11".into(),
                    bytes: 30,
                    edits: 1,
                    ..Default::default()
                },
            ],
            ..Snapshot::default()
        };
        state.db.save_snapshot(&snapshot).unwrap();

        let (status, _, csv) = get_full(state, "/articles.csv").await;
        assert_eq!(status, StatusCode::OK);
        // Guarded cells keep the apostrophe as their first content byte.
        assert!(csv.contains("\"'=1+1\","));
        assert!(csv.contains("\"'+cmd\","));
        assert!(csv.contains("\"'-2\","));
        assert!(csv.contains("\"'@x\","));
        // Ordinary text is untouched, and the URL column stays as it was.
        assert!(csv.contains("مقالة عادية,Alpha,"));
        assert!(!csv.contains("'مقالة عادية"));
        assert!(csv.contains("https://ar.wikipedia.org/wiki/%40x"));
    }

    /// Every filter and sort the HTML table accepts must select and order the
    /// same rows in the export.
    #[tokio::test]
    async fn articles_csv_matches_article_filters() {
        let state = seeded_articles_state();
        for filter in [
            "",
            "q=alpha",
            "q=zzz",
            "creator=alpha",
            "min_bytes=600",
            "min_refs=5",
            "min_images=5",
            "min_categories=2",
            "has_langlinks=1",
            "has_infobox=1",
            "has_refs=1",
            "sort=title&dir=asc",
            "sort=bytes&dir=asc",
            "sort=langlinks&dir=asc",
        ] {
            let (status, _, csv) =
                get_full(state.clone(), &format!("/articles.csv?{filter}")).await;
            assert_eq!(status, StatusCode::OK, "{filter}");
            let (status, html) =
                get_with_state(state.clone(), &format!("/articles?{filter}")).await;
            assert_eq!(status, StatusCode::OK, "{filter}");
            assert_eq!(
                csv.lines().count() - 1,
                html.matches("<td><a href=\"https://ar.wikipedia.org/wiki/")
                    .count(),
                "{filter}"
            );
        }

        let (_, _, creator) = get_full(state.clone(), "/articles.csv?creator=alpha").await;
        assert!(creator.contains("كتاب باءا"));
        assert!(creator.contains("قسم دالتا"));
        assert!(!creator.contains("مقدمة ألفا"));

        let (_, _, none) = get_full(state, "/articles.csv?q=zzz").await;
        assert_eq!(none.lines().count(), 1);
    }

    #[tokio::test]
    async fn articles_csv_reports_truncation() {
        let state = state_with_articles(CSV_MAX_ROWS + 5);
        let (status, headers, body) = get_full(state, "/articles.csv").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(headers.get("x-truncated").unwrap().to_str().unwrap(), "1");
        assert_eq!(
            headers.get("x-total-rows").unwrap().to_str().unwrap(),
            (CSV_MAX_ROWS + 5).to_string()
        );
        assert_eq!(body.lines().count(), 1 + CSV_MAX_ROWS);
        let last = body.lines().nth(CSV_MAX_ROWS).unwrap();
        assert!(last.starts_with(&format!("مقالة رقم {}", CSV_MAX_ROWS - 1)));
        assert!(!body
            .lines()
            .any(|line| line.starts_with(&format!("مقالة رقم {CSV_MAX_ROWS},"))));
    }

    /// The strip must describe the whole filtered set, not the current page:
    /// 100+900+500+700 bytes, refs 1/10/5, gaps 1800/7200/90000 seconds.
    #[tokio::test]
    async fn articles_summary_describes_the_filtered_set() {
        let state = seeded_articles_state();
        let (status, html) = get_with_state(state.clone(), "/articles").await;
        assert_eq!(status, StatusCode::OK);
        assert!(html.contains("ملخص النتائج المصفّاة"));
        assert!(html.contains("<strong class=\"summary-value\">4</strong>"));
        assert!(html.contains("<strong class=\"summary-value\">2,200</strong>"));
        assert!(html.contains("<strong class=\"summary-value\">5.3</strong>"));
        assert!(html.contains("<strong class=\"summary-value\">9 ساعات</strong>"));

        let (status, filtered) = get_with_state(state, "/articles?creator=alpha").await;
        assert_eq!(status, StatusCode::OK);
        assert!(filtered.contains("<strong class=\"summary-value\">2</strong>"));
        assert!(filtered.contains("<strong class=\"summary-value\">1,600</strong>"));
        assert!(filtered.contains("<strong class=\"summary-value\">7.5</strong>"));
        assert!(filtered.contains("<strong class=\"summary-value\">12 ساعة</strong>"));
    }

    #[tokio::test]
    async fn articles_export_link_keeps_filters_and_sort() {
        let state = seeded_articles_state();
        let (status, html) = get_with_state(
            state.clone(),
            "/articles?q=Alpha&min_refs=1&has_infobox=1&sort=bytes&dir=asc&per_page=25",
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert!(html.contains(
            "href=\"/articles.csv?q=Alpha&min_refs=1&has_infobox=1&sort=bytes&dir=asc&per_page=25\" download"
        ));
        assert!(html.contains("تصدير CSV"));
        assert!(html.contains("حتى 10,000"));

        let (status, plain) = get_with_state(state, "/articles").await;
        assert_eq!(status, StatusCode::OK);
        assert!(plain.contains("href=\"/articles.csv\" download"));
    }

    #[tokio::test]
    async fn stock_pages_render() {
        let (status, users) = get_with_state(live_state(), "/users").await;
        assert_eq!(status, StatusCode::OK);
        assert!(users.contains("data-mode=\"user\""));
        assert!(users.contains("Alpha"));
        assert!(users.contains("lightweight-charts@4.2.0"));
        assert!(users.contains("id=\"candle-chart\""));
        assert!(users.contains("SMA 9"));
        assert!(users.contains("تعديلات/مقالة"));
        assert!(users.contains("البايتات المضافة"));
        assert!(users.contains("id=\"stock-filter\""));
        assert!(users.contains("متوسط الفاصل بين التعديلات"));

        let (status, indices) = get_with_state(live_state(), "/indices").await;
        assert_eq!(status, StatusCode::OK);
        assert!(indices.contains("data-mode=\"index\""));
        assert!(indices.contains("إنشاء المقالات"));
        assert!(indices.contains("حجم الإضافات"));
        assert!(indices.contains("مقالات لكل مساهم"));
        assert!(indices.contains("data-key=\"bytes\""));
        assert!(indices.contains("مساهمون جدد"));
        assert!(indices.contains("data-key=\"newEditors\""));
    }

    /// Two accepted participants with distinct totals, gaps, last edits and
    /// article refs (Beta's name lowercased in its article to exercise the
    /// case-insensitive creator match).
    fn compare_state() -> AppState {
        let state = test_state();
        let mut alpha = test_user("Alpha");
        alpha.last_ts = Some(1_000);
        let mut beta = test_user("Beta");
        beta.edits_total = 10;
        beta.articles_total = 2;
        beta.bytes_total = 900;
        beta.avg_gap_s = Some(3_600);
        beta.last_ts = Some(5_000);
        let articles = vec![
            crate::model::ArticleRow {
                page_id: 1,
                title: "مقالة ألفا".into(),
                creator: "Alpha".into(),
                refs: Some(4),
                ..Default::default()
            },
            crate::model::ArticleRow {
                page_id: 2,
                title: "مقالة بيتا".into(),
                creator: "beta".into(),
                refs: Some(2),
                ..Default::default()
            },
        ];
        let snapshot = Snapshot {
            generated_at: 1_000,
            source: "replica+api".into(),
            window_end: 2_000,
            participants_total: 2,
            accepted_total: 2,
            users: vec![alpha, beta],
            articles,
            ..Snapshot::default()
        };
        state.db.save_snapshot(&snapshot).unwrap();
        state
    }

    #[tokio::test]
    async fn compare_page_renders_with_defaults() {
        let (status, html) = get_with_state(compare_state(), "/compare").await;
        assert_eq!(status, StatusCode::OK);
        // First two accepted participants, stock defaults for metric/interval.
        assert!(html.contains("data-mode=\"user\""));
        assert!(html.contains("data-a=\"Alpha\""));
        assert!(html.contains("data-b=\"Beta\""));
        assert!(html.contains("data-metric=\"articles\""));
        assert!(html.contains("data-interval=\"5m\""));
        assert!(!html.contains("data-insufficient=\"true\""));
        // Nav link is present on every page, and this page keeps its own tab.
        assert!(html.contains("href=\"/compare\""));
        assert!(html.contains(">مقارنة</a>"));
        assert!(html.contains("lightweight-charts@4.2.0"));
        assert!(html.contains("id=\"compare-chart\""));
        assert!(html.contains("id=\"series-summary\""));
        // Snapshot rows: refs are summed case-insensitively (4 and 2), delta is b-a.
        assert!(html.contains("ملخص المشاركين"));
        assert!(html.contains(">المراجع</th>"));
        assert!(html.contains(">4</td>"));
        assert!(html.contains("class=\"num down\">\u{200e}-2</td>"));
        assert!(html.contains("متوسط الفاصل بين التعديلات"));
        assert!(html.contains(">1 س</td>"));
    }

    #[tokio::test]
    async fn compare_page_canonicalizes_unknown_sides() {
        // Unknown names never reach the rendered selection: both fall back to
        // the server defaults.
        let (status, html) = get_with_state(compare_state(), "/compare?a=ghost&b=ghost").await;
        assert_eq!(status, StatusCode::OK);
        assert!(html.contains("data-a=\"Alpha\""));
        assert!(html.contains("data-b=\"Beta\""));
        assert!(!html.contains("data-a=\"ghost\""));
        assert!(!html.contains("data-b=\"ghost\""));

        // The same symbol on both sides is impossible: the pair swaps instead.
        let (_, same) = get_with_state(compare_state(), "/compare?a=Beta&b=Beta").await;
        assert!(same.contains("data-a=\"Beta\""));
        assert!(same.contains("data-b=\"Alpha\""));

        // Names are matched case-insensitively and m/i survive canonicalization.
        let (_, loose) =
            get_with_state(compare_state(), "/compare?a=alpha&b=BETA&m=bytes&i=1h").await;
        assert!(loose.contains("data-a=\"Alpha\""));
        assert!(loose.contains("data-b=\"Beta\""));
        assert!(loose.contains("data-metric=\"bytes\""));
        assert!(loose.contains("data-interval=\"1h\""));

        // Index mode defaults to the first two indices and has no user metric tabs.
        let (status, indices) = get_with_state(compare_state(), "/compare?mode=index").await;
        assert_eq!(status, StatusCode::OK);
        assert!(indices.contains("data-mode=\"index\""));
        assert!(indices.contains("data-a=\"articles\""));
        assert!(indices.contains("data-b=\"edits\""));
        assert!(indices.contains(">إنشاء المقالات</a>"));
        assert!(!indices.contains("id=\"metric-tabs\""));
    }

    #[tokio::test]
    async fn api_reads_a_saved_snapshot() {
        let state = test_state();
        let snapshot = Snapshot {
            generated_at: 100,
            source: "replica+api".into(),
            participants_total: 1,
            users: vec![test_user("Alpha")],
            ..Snapshot::default()
        };
        state.db.save_snapshot(&snapshot).unwrap();

        let (status, body) = get_with_state(state, "/api/home").await;
        assert_eq!(status, StatusCode::OK);
        assert!(body.contains("\"Alpha\""));
        assert!(body.contains("replica+api"));
    }

    #[tokio::test]
    async fn api_meta_reports_fresh_and_stale_snapshots() {
        let state = test_state();
        let article = crate::model::ArticleRow {
            page_id: 1,
            title: "مقالة".into(),
            creator: "Alpha".into(),
            created_ts: 0,
            created: "2026-12-11".into(),
            bytes: 100,
            edits: 1,
            refs: None,
            ..Default::default()
        };
        let fresh = Snapshot {
            generated_at: crate::time::now() - 60,
            source: "replica+api".into(),
            participants_total: 2,
            articles: vec![article],
            ..Snapshot::default()
        };
        state.db.save_snapshot(&fresh).unwrap();

        let (status, meta) = get_json(state.clone(), "/api/meta").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(meta["generated_at"].as_i64(), Some(fresh.generated_at));
        assert_eq!(meta["source"].as_str(), Some("replica+api"));
        assert_eq!(meta["participants_total"].as_i64(), Some(2));
        assert_eq!(meta["articles_total"].as_i64(), Some(1));
        assert_eq!(meta["stale"].as_bool(), Some(false));

        let stale = Snapshot {
            generated_at: crate::time::now() - STALE_AFTER_S - 1,
            ..fresh
        };
        state.db.save_snapshot(&stale).unwrap();

        let (status, meta) = get_json(state, "/api/meta").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(meta["generated_at"].as_i64(), Some(stale.generated_at));
        assert_eq!(meta["stale"].as_bool(), Some(true));
    }

    #[tokio::test]
    async fn api_meta_without_snapshot_is_stale() {
        let (status, meta) = get_json(test_state(), "/api/meta").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(meta["generated_at"].as_i64(), Some(0));
        assert_eq!(meta["source"].as_str(), Some(""));
        assert_eq!(meta["participants_total"].as_i64(), Some(0));
        assert_eq!(meta["articles_total"].as_i64(), Some(0));
        assert_eq!(meta["stale"].as_bool(), Some(true));
    }

    #[tokio::test]
    async fn api_status_without_snapshot_is_stale() {
        let (status, json) = get_json(test_state(), "/api/status").await;
        assert_eq!(status, StatusCode::OK);
        assert!(json["now"].as_i64().unwrap() > 0);
        assert!(json["generated_at"].is_null());
        assert!(json["age_s"].is_null());
        assert_eq!(json["stale"].as_bool(), Some(true));
        assert_eq!(json["articles_total"].as_i64(), Some(0));
        assert_eq!(json["participants_total"].as_i64(), Some(0));
        assert!(json["schema_version"]
            .as_str()
            .is_some_and(|version| !version.is_empty()));
        assert!(json["refresh"].is_null());
    }

    #[tokio::test]
    async fn api_status_marks_a_snapshot_stale_after_five_minutes() {
        let state = test_state();
        let fresh = Snapshot {
            generated_at: crate::time::now() - 60,
            source: "replica+api".into(),
            participants_total: 7,
            articles: (0..3).map(|_| Default::default()).collect(),
            ..Snapshot::default()
        };
        state.db.save_snapshot(&fresh).unwrap();

        let (status, json) = get_json(state.clone(), "/api/status").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(json["generated_at"].as_i64(), Some(fresh.generated_at));
        let age = json["age_s"].as_i64().unwrap();
        assert!((55..=70).contains(&age), "unexpected age {age}");
        assert_eq!(json["stale"].as_bool(), Some(false));
        assert_eq!(json["participants_total"].as_i64(), Some(7));
        assert_eq!(json["articles_total"].as_i64(), Some(3));

        let old = Snapshot {
            generated_at: crate::time::now() - STATUS_STALE_AFTER_S - 1,
            ..fresh
        };
        state.db.save_snapshot(&old).unwrap();

        let (_, json) = get_json(state, "/api/status").await;
        let age = json["age_s"].as_i64().unwrap();
        assert!(age >= STATUS_STALE_AFTER_S, "unexpected age {age}");
        assert_eq!(json["stale"].as_bool(), Some(true));
    }

    #[tokio::test]
    async fn api_status_reports_the_last_refresh_run_without_its_detail() {
        let state = test_state();
        let started = crate::time::now() - 42;
        state
            .db
            .record_refresh_run(started, "ok", "replica+api", "participants=7")
            .unwrap();
        let (status, json) = get_json(state, "/api/status").await;
        assert_eq!(status, StatusCode::OK);
        let run = &json["refresh"];
        assert_eq!(run["status"].as_str(), Some("ok"));
        let finished = run["finished_at"].as_i64().unwrap();
        let duration = run["duration_s"].as_i64().unwrap();
        assert!(finished >= started, "finished before started");
        assert!(
            (42..=45).contains(&duration),
            "unexpected duration {duration}"
        );
        assert!(!json.to_string().contains("participants=7"));
    }

    #[tokio::test]
    async fn status_page_renders_the_empty_state() {
        let (status, html) = get_html("/status").await;
        assert_eq!(status, StatusCode::OK);
        assert!(html.contains("lang=\"ar\""));
        assert!(html.contains("dir=\"rtl\""));
        assert!(html.contains("<title>حالة النظام</title>"));
        assert!(html.contains("بانتظار أول تحديث"));
        assert!(html.contains("href=\"/healthz\""));
        assert!(html.contains("إصدار المخطط"));
        assert!(html.contains("id=\"status-countdown\""));
        assert!(
            !html.contains("class=\"tab active\""),
            "status must stay out of the main nav"
        );
    }

    #[tokio::test]
    async fn status_page_shows_fresh_counts_and_the_last_failed_run() {
        let state = test_state();
        let snapshot = Snapshot {
            generated_at: crate::time::now() - 30,
            source: "replica+api".into(),
            participants_total: 9,
            articles: (0..4).map(|_| Default::default()).collect(),
            ..Snapshot::default()
        };
        state.db.save_snapshot(&snapshot).unwrap();
        state
            .db
            .record_refresh_run(crate::time::now() - 12, "error", "replica+api", "boom")
            .unwrap();

        let (status, html) = get_with_state(state, "/status").await;
        assert_eq!(status, StatusCode::OK);
        assert!(html.contains("بيانات حديثة"));
        assert!(html.contains("id=\"status-participants\">9<"));
        assert!(html.contains("id=\"status-articles\">4<"));
        assert!(html.contains("status-badge error"));
        assert!(html.contains("فاشل"));
    }

    #[tokio::test]
    async fn status_routes_are_head_safe() {
        for path in ["/status", "/api/status"] {
            let res = router(test_state())
                .oneshot(Request::head(path).body(Body::empty()).unwrap())
                .await
                .unwrap();
            assert_eq!(res.status(), StatusCode::OK, "{path}");
            let body = axum::body::to_bytes(res.into_body(), 64 * 1024)
                .await
                .unwrap();
            assert!(body.is_empty(), "{path}");
        }
    }

    #[tokio::test]
    async fn status_is_not_in_the_main_nav_and_existing_routes_still_work() {
        let (status, html) = get_html("/").await;
        assert_eq!(status, StatusCode::OK);
        let nav_start = html.find("<nav class=\"tabs\"").expect("tabs nav");
        let nav_end = html[nav_start..].find("</nav>").expect("tabs nav end") + nav_start;
        assert!(!html[nav_start..nav_end].contains("href=\"/status\""));
        assert!(html.contains("<a class=\"footer-status\" href=\"/status\">حالة النظام</a>"));
        for path in ["/monitor", "/articles", "/healthz", "/api/meta"] {
            let (status, _) = get_html(path).await;
            assert_eq!(status, StatusCode::OK, "{path}");
        }
    }

    #[tokio::test]
    async fn shell_renders_snapshot_status() {
        // No snapshot: waiting text, no update line, no chip.
        let (status, html) = get_html("/").await;
        assert_eq!(status, StatusCode::OK);
        assert!(html.contains("id=\"meta-wait\">بانتظار أول تحديث"));
        assert!(html.contains("id=\"meta-updated\" hidden"));
        assert!(html.contains("id=\"meta-chip\" hidden"));
        assert!(html.contains(
            "id=\"meta-countdown\" data-generated-at=\"0\" data-has-snapshot=\"false\">بانتظار أول تحديث"
        ));

        // An old snapshot shows its time and source, plus the warning chip; its
        // countdown is already overdue.
        let (status, html) = get_with_state(state_with_articles(1), "/monitor").await;
        assert_eq!(status, StatusCode::OK);
        assert!(html.contains("آخر تحديث: <span class=\"meta-time\" id=\"meta-time\" dir=\"ltr\">1970-01-01T00:16:40Z</span>"));
        assert!(html.contains(
            "المصدر: <span id=\"meta-source\">قاعدة بيانات المسابقة وواجهة ويكيبيديا</span>"
        ));
        assert!(html.contains("id=\"meta-chip\">بيانات قديمة"));
        assert!(html.contains("id=\"meta-wait\" hidden"));
        assert!(html.contains(
            "id=\"meta-countdown\" data-generated-at=\"1000\" data-has-snapshot=\"true\">جارٍ التحديث…"
        ));

        // A fresh snapshot keeps the chip out of the page.
        let state = test_state();
        state
            .db
            .save_snapshot(&Snapshot {
                generated_at: crate::time::now(),
                source: "replica+api".into(),
                ..Snapshot::default()
            })
            .unwrap();
        let (status, html) = get_with_state(state, "/articles").await;
        assert_eq!(status, StatusCode::OK);
        assert!(html.contains("id=\"meta-chip\" hidden"));
        assert!(html.contains("id=\"meta-updated\">"));
        assert!(html.contains("data-has-snapshot=\"true\">التحديث القادم بعد 0"));
    }

    #[tokio::test]
    async fn api_user_returns_one_row() {
        let state = live_state();
        let (status, body) = get_with_state(state.clone(), "/api/user?u=Alpha").await;
        assert_eq!(status, StatusCode::OK);
        assert!(body.contains("\"Alpha\""));
        assert!(body.contains("\"bytes_total\":300"));
        let (status, _) = get_with_state(state, "/api/user?u=Nope").await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn api_home_reports_hourly_activity() {
        let state = test_state();
        let now = crate::time::now();
        let current = now.div_euclid(3_600) * 3_600;
        let event = |rev_id: i64, user: &str, ts: i64, creation: bool| crate::model::Event {
            rev_id,
            user: user.into(),
            ts,
            page_id: 7,
            title: "t".into(),
            parent_id: 0,
            size: 1_000,
            prev_size: 0,
            delta: 1_000,
            creation,
            minor: false,
        };
        state
            .db
            .upsert_events(&[
                event(21, "Alpha", now, true),
                event(22, "Beta", now, false),
                event(23, "Alpha", current, true),
            ])
            .unwrap();

        let (status, body) = get_with_state(state, "/api/home").await;
        assert_eq!(status, StatusCode::OK);
        let value: serde_json::Value = serde_json::from_str(&body).unwrap();
        let hours = value["hours"].as_array().expect("hours array");
        assert_eq!(hours.len(), 48);
        assert!(hours.windows(2).all(|pair| {
            pair[1]["t"].as_i64().unwrap() - pair[0]["t"].as_i64().unwrap() == 3_600
        }));

        let sum =
            |field: &str| -> i64 { hours.iter().map(|row| row[field].as_i64().unwrap()).sum() };
        assert_eq!(sum("edits"), 3);
        assert_eq!(sum("articles"), 2);

        // The bucket holding the captured `now` holds all three revisions:
        // one new page by Alpha, one plain edit by Beta, one creation by Alpha.
        let bucket = hours
            .iter()
            .find(|row| {
                let t = row["t"].as_i64().unwrap();
                t <= now && now < t + 3_600
            })
            .expect("bucket containing now");
        assert_eq!(bucket["edits"].as_i64(), Some(3));
        assert_eq!(bucket["articles"].as_i64(), Some(2));
        assert_eq!(bucket["editors"].as_i64(), Some(2));
    }

    #[test]
    fn range_bounds_are_utc_aligned() {
        // 2026-12-12T12:34:56Z, so rolling and calendar windows differ.
        let now: i64 = 1_797_078_896;
        let midnight = now.div_euclid(86_400) * 86_400;
        assert_eq!(RangeKey::Hour1.bounds(now, None), (now - 3_600, now));
        assert_eq!(RangeKey::Hour6.bounds(now, None), (now - 21_600, now));
        assert_eq!(RangeKey::Day1.bounds(now, None), (now - 86_400, now));
        assert_eq!(RangeKey::Day3.bounds(now, None), (now - 3 * 86_400, now));
        assert_eq!(RangeKey::Week1.bounds(now, None), (now - 7 * 86_400, now));
        assert_eq!(RangeKey::Month1.bounds(now, None), (now - 30 * 86_400, now));
        assert_eq!(
            RangeKey::Yesterday.bounds(now, None),
            (midnight - 86_400, midnight - 1)
        );
        assert_eq!(RangeKey::All.bounds(now, Some(42)), (42, now));
        assert_eq!(RangeKey::All.bounds(now, None), (now, now));

        for key in [
            RangeKey::Hour1,
            RangeKey::Hour6,
            RangeKey::Day1,
            RangeKey::Day3,
            RangeKey::Yesterday,
            RangeKey::Week1,
            RangeKey::Month1,
            RangeKey::All,
        ] {
            assert_eq!(RangeKey::parse(Some(key.key())), Some(key));
            assert_eq!(
                RangeKey::parse(Some(&format!(" {} ", key.key()))),
                Some(key)
            );
        }
        // Unset, `today` and unknown values all keep the surface default.
        for raw in [None, Some(""), Some("today"), Some("2d"), Some("72h")] {
            assert_eq!(RangeKey::parse(raw), None);
        }
    }

    #[tokio::test]
    async fn api_home_range_stats_sum_users_and_match_db() {
        let state = test_state();
        let now = crate::time::now();
        state
            .db
            .upsert_events(&[
                test_event(1, "Alpha", now - 3_600, true, 400),
                test_event(2, "Alpha", now - 7_200, false, -100),
                test_event(3, "Beta", now - 2 * 86_400, false, 500),
                test_event(4, "Beta", now - 10 * 86_400, true, 900),
            ])
            .unwrap();

        // The default payload keeps every existing field and adds no range.
        let (status, default) = get_json(state.clone(), "/api/home").await;
        assert_eq!(status, StatusCode::OK);
        assert!(default.get("range").is_none());
        assert!(default.get("range_stats").is_none());
        assert!(default["hours"].is_array());

        let (status, value) = get_json(state.clone(), "/api/home?range=3d").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(value["range"], "3d");
        let stats = &value["range_stats"];
        assert_eq!(stats["key"], "3d");
        let since = stats["since"].as_i64().unwrap();
        let until = stats["until"].as_i64().unwrap();
        assert_eq!(since, until - 3 * 86_400);
        assert!((until - now).abs() <= 5);
        // 30 days back excludes the creation 10 days ago.
        assert_eq!(stats["totals"]["edits"].as_i64(), Some(3));
        assert_eq!(stats["totals"]["articles"].as_i64(), Some(1));
        assert_eq!(stats["totals"]["bytes"].as_i64(), Some(900));
        assert_eq!(stats["totals"]["net"].as_i64(), Some(800));

        let users = stats["users"].as_array().unwrap();
        assert_eq!(users.len(), 2);
        for field in ["edits", "articles", "bytes", "net"] {
            let sum: i64 = users.iter().map(|row| row[field].as_i64().unwrap()).sum();
            assert_eq!(stats["totals"][field].as_i64(), Some(sum), "{field}");
        }

        // The same window read straight from SQLite agrees with the payload.
        let activity = state.db.range_activity(since, until).unwrap();
        assert_eq!(activity.totals.edits, 3);
        assert_eq!(activity.totals.articles, 1);
        assert_eq!(activity.totals.bytes, 900);
        assert_eq!(activity.totals.net, 800);

        // `all` starts at the first stored event, one handler call later.
        let (_, all) = get_json(state.clone(), "/api/home?range=all").await;
        assert_eq!(all["range"], "all");
        assert_eq!(all["range_stats"]["totals"]["edits"].as_i64(), Some(4));
        assert_eq!(
            all["range_stats"]["since"].as_i64(),
            Some(now - 10 * 86_400)
        );

        // `today` and unknown values are the default view, not a window.
        for path in ["/api/home?range=today", "/api/home?range=2d"] {
            let (status, value) = get_json(state.clone(), path).await;
            assert_eq!(status, StatusCode::OK);
            assert!(value.get("range_stats").is_none(), "{path}");
        }
    }

    /// Four creations spread over an hour, five hours, two days and ten days.
    fn ranged_articles_state() -> AppState {
        let state = test_state();
        let now = crate::time::now();
        let article = |page_id: i64, title: &str, created_ts: i64| crate::model::ArticleRow {
            page_id,
            title: title.into(),
            creator: "Alpha".into(),
            created_ts,
            created: "2026-12-11".into(),
            bytes: 1_000,
            edits: 1,
            ..Default::default()
        };
        let snapshot = Snapshot {
            generated_at: now,
            source: "replica+api".into(),
            window_start: 0,
            window_end: now,
            participants_total: 1,
            accepted_total: 1,
            new_total: 0,
            users: vec![test_user("Alpha")],
            articles: vec![
                article(1, "أحدث مقالة", now - 60),
                article(2, "قبل خمس ساعات", now - 5 * 3_600),
                article(3, "قبل يومين", now - 2 * 86_400),
                article(4, "قبل عشرة أيام", now - 10 * 86_400),
            ],
            daily: Vec::new(),
            groups: Vec::new(),
        };
        state.db.save_snapshot(&snapshot).unwrap();
        state
    }

    #[tokio::test]
    async fn articles_range_filters_creations_and_csv_matches() {
        let state = ranged_articles_state();
        for (range, count) in [
            ("1h", 1),
            ("1d", 2),
            ("3d", 3),
            ("1w", 3),
            ("1m", 4),
            ("all", 4),
            ("bogus", 4),
        ] {
            let (status, html) =
                get_with_state(state.clone(), &format!("/articles?range={range}")).await;
            assert_eq!(status, StatusCode::OK);
            let (status, _, csv) =
                get_full(state.clone(), &format!("/articles.csv?range={range}")).await;
            assert_eq!(status, StatusCode::OK);
            assert_eq!(csv.lines().count() - 1, count, "csv {range}");
            assert_eq!(
                html.matches("<td><a href=\"https://ar.wikipedia.org/wiki/")
                    .count(),
                count,
                "html {range}"
            );
        }

        // The export link carries the active window; `all` is the default and
        // adds nothing.
        let (_, html) = get_with_state(state.clone(), "/articles?range=1d&sort=bytes").await;
        assert!(html.contains("href=\"/articles.csv?range=1d&sort=bytes\" download"));
        let (_, plain) = get_with_state(state, "/articles?range=all").await;
        assert!(plain.contains("href=\"/articles.csv\" download"));
    }

    #[tokio::test]
    async fn api_monitor_exposes_window_counts() {
        let (status, value) = get_json(live_state(), "/api/monitor").await;
        assert_eq!(status, StatusCode::OK);
        let row = &value["rows"][0];
        assert_eq!(row["edits_72h"], 3);
        assert_eq!(row["edits_yesterday"], 1);
    }

    #[tokio::test]
    async fn api_series_reads_stored_events() {
        let state = test_state();
        let now = crate::time::now();
        state
            .db
            .upsert_events(&[crate::model::Event {
                rev_id: 1,
                user: "Alpha".into(),
                ts: now - 30,
                page_id: 7,
                title: "t".into(),
                parent_id: 0,
                size: 1_000,
                prev_size: 0,
                delta: 1_000,
                creation: true,
                minor: false,
            }])
            .unwrap();
        let (status, body) = get_with_state(
            state.clone(),
            "/api/series?mode=user&symbol=Alpha&interval=1h&metric=edits",
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert!(body.contains("\"candles\""));
        assert!(body.contains("\"meta\""));

        // No metric parameter: the server default is created-article candles.
        let (status, body) =
            get_with_state(state, "/api/series?mode=user&symbol=Alpha&interval=1h").await;
        assert_eq!(status, StatusCode::OK);
        assert!(body.contains("\"metric\":\"articles\""));
    }

    #[cfg(debug_assertions)]
    #[tokio::test]
    async fn dev_version_answers_with_digits() {
        let (status, text) = get_html("/__dev/version").await;
        assert_eq!(status, StatusCode::OK);
        assert!(!text.is_empty());
        assert!(text.chars().all(|c| c.is_ascii_digit()));
    }

    #[tokio::test]
    async fn unknown_path_renders_arabic_404_page() {
        let (status, html) = get_html("/does-not-exist").await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert!(html.contains("lang=\"ar\""));
        assert!(html.contains("dir=\"rtl\""));
        assert!(html.contains("<title>الصفحة غير موجودة</title>"));
        assert!(html.contains("الصفحة غير موجودة"));
        assert!(html.contains("/does-not-exist"));
        for href in [
            "href=\"/monitor\"",
            "href=\"/articles\"",
            "href=\"/users\"",
            "href=\"/indices\"",
            "href=\"/compare\"",
        ] {
            assert!(html.contains(href), "missing nav link {href}");
        }
    }

    #[tokio::test]
    async fn unknown_path_is_percent_decoded_and_escaped() {
        let (status, html) = get_html("/x%3Cscript%3E%22").await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert!(html.contains("x&#60;script&#62;&#34;"));
        assert!(!html.contains("x<script>"));
    }

    #[tokio::test]
    async fn unknown_api_path_returns_json_404() {
        let res = router(test_state())
            .oneshot(
                Request::get("/api/does-not-exist")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::NOT_FOUND);
        assert_eq!(res.headers()[header::CONTENT_TYPE], "application/json");
        let body = axum::body::to_bytes(res.into_body(), 4 * 1024)
            .await
            .unwrap();
        assert_eq!(&body[..], br#"{"error":"not_found"}"#);
    }

    #[tokio::test]
    async fn unknown_path_head_has_no_body() {
        let res = router(test_state())
            .oneshot(
                Request::head("/does-not-exist")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::NOT_FOUND);
        let body = axum::body::to_bytes(res.into_body(), 64 * 1024)
            .await
            .unwrap();
        assert!(body.is_empty());

        let res = router(test_state())
            .oneshot(
                Request::head("/api/does-not-exist")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::NOT_FOUND);
        let body = axum::body::to_bytes(res.into_body(), 4 * 1024)
            .await
            .unwrap();
        assert!(body.is_empty());
    }

    #[tokio::test]
    async fn unmatched_method_gets_the_404_page() {
        let res = router(test_state())
            .oneshot(Request::post("/").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::NOT_FOUND);
        let body = axum::body::to_bytes(res.into_body(), 512 * 1024)
            .await
            .unwrap();
        let html = String::from_utf8(body.to_vec()).unwrap();
        assert!(html.contains("الصفحة غير موجودة"));
    }
}
