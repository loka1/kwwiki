//! The web surface: Arabic overview, monitoring table, article list, CSV
//! export of that list, lazy JSON endpoints and the stock-style chart pages.

use askama::Template;
use askama_web::WebTemplate;
use axum::extract::{Query, State};
use axum::http::{header, StatusCode};
use axum::response::{Json, Response};
use axum::routing::get;
use axum::Router;
use serde::Deserialize;
use std::sync::{Arc, Mutex};

use crate::articles;
use crate::content::{self, HomeContent};
use crate::db::Db;
use crate::model::{Snapshot, UserRow};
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
    "البايتات",
    "التعديلات",
    "المراجع",
    "الويكيات الأخرى",
    "الصور",
    "التصنيفات",
    "معلومات",
    "الفاصل عن السابق (ثانية)",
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

#[derive(Deserialize)]
pub struct PageQuery {
    page: Option<String>,
    q: Option<String>,
    creator: Option<String>,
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

pub fn router(state: AppState) -> Router {
    let router = Router::new()
        .route("/", get(home))
        .route("/monitor", get(monitor))
        .route("/articles", get(article_list))
        .route("/articles.csv", get(articles_csv))
        .route("/users", get(users_page))
        .route("/indices", get(indices_page))
        .route("/compare", get(compare_page))
        .route("/api/home", get(api_home))
        .route("/api/monitor", get(api_monitor))
        .route("/api/series", get(api_series))
        .route("/api/user", get(api_user))
        .route("/api/meta", get(api_meta))
        .route("/healthz", get(healthz));
    #[cfg(debug_assertions)]
    let router = router.route("/__dev/version", get(dev_version));
    router.with_state(state)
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
                _ => "—".into(),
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
            label: "متوسط الفاصل".into(),
            value: gap,
        },
        StockMetric {
            label: "المتوسط المتحرك".into(),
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

async fn api_home(State(state): State<AppState>) -> Json<serde_json::Value> {
    let snapshot = state.cache.get();
    Json(serde_json::json!({
        "generated_at": snapshot.generated_at,
        "source": snapshot.source,
        "window_start": snapshot.window_start,
        "window_end": snapshot.window_end,
        "participants_total": snapshot.participants_total,
        "users": snapshot.users,
        "groups": snapshot.groups,
        "daily": snapshot.daily,
        "articles": snapshot.articles,
    }))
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

    #[tokio::test]
    async fn home_renders_content_and_tabs() {
        let (status, html) = get_with_state(live_state(), "/").await;
        assert_eq!(status, StatusCode::OK);

        assert!(html.contains("lang=\"ar\""));
        assert!(html.contains("dir=\"rtl\""));
        assert!(html.contains("Alpha"));
        assert!(html.contains("3 تعديلًا"));
        assert!(html.contains("تُحدَّث الأرقام كل خمس دقائق"));
        assert!(html.contains("نشاط المسابقة اليومي"));
        assert!(html.contains("جودة المقالات"));
        assert!(html.contains("أحدث المقالات المنشأة"));
        assert!(html.contains("الأكثر إضافة للبايتات"));
        assert!(html.contains("rank-bytes"));

        assert!(html.contains("نظرة عامة"));
        assert!(html.contains("href=\"/monitor\""));
        assert!(html.contains("الحرارة المسابقة"));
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
        assert!(html.contains("عرض 1–2 من 2 مقالة"));
        assert!(html.contains("value=\"ALPHA\""));

        let (status, html) = get_with_state(state.clone(), "/articles?q=دالتا").await;
        assert_eq!(status, StatusCode::OK);
        assert!(html.contains("قسم دالتا"));
        assert!(!html.contains("كتاب باءا"));
        assert!(html.contains("عرض 1–1 من 1 مقالة"));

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
        assert!(html.contains("عرض 1–2 من 2 مقالة"));

        // An unknown ref count (—) never satisfies a minimum.
        let (status, html) = get_with_state(state.clone(), "/articles?min_refs=5").await;
        assert_eq!(status, StatusCode::OK);
        assert!(html.contains("كتاب باءا"));
        assert!(html.contains("قسم دالتا"));
        assert!(!html.contains("صفحة جيما"));
        assert!(html.contains("عرض 1–2 من 2 مقالة"));

        // Invalid minima are ignored and not echoed back.
        let (status, html) = get_with_state(state, "/articles?min_bytes=abc&min_refs=-3").await;
        assert_eq!(status, StatusCode::OK);
        assert!(html.contains("عرض 1–4 من 4 مقالة"));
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
        assert!(html.contains("<th>الفاصل عن السابق</th>"));

        // First article of its creator: no previous gap to measure.
        let row = article_row(&html, "مقدمة ألفا");
        assert!(row.contains("<td class=\"num\">41</td>"));
        assert!(row.contains("<td class=\"num\">13</td>"));
        assert!(row.contains("<td class=\"num\">27</td>"));
        assert!(row.contains("<td>نعم</td>"));
        assert!(row.contains("<td>أول مقالة</td>"));

        // Missing image count, no infobox, and a 30-minute gap.
        let row = article_row(&html, "كتاب باءا");
        assert!(row.contains("<td class=\"num\">3</td>"));
        assert!(row.contains("<td class=\"num\">—</td>"));
        assert!(row.contains("<td class=\"num\">2</td>"));
        assert!(row.contains("<td>—</td>"));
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
        assert!(html.contains("عرض 1–3 من 3 مقالة"));
        assert!(!html.contains("صفحة جيما"));
        assert!(html.contains("name=\"has_langlinks\" value=\"1\" checked"));

        let (status, html) = get_with_state(state.clone(), "/articles?has_infobox=1").await;
        assert_eq!(status, StatusCode::OK);
        assert!(html.contains("عرض 1–2 من 2 مقالة"));
        assert!(html.contains("مقدمة ألفا"));
        assert!(html.contains("قسم دالتا"));
        assert!(!html.contains("كتاب باءا"));
        assert!(!html.contains("صفحة جيما"));

        let (status, html) = get_with_state(state.clone(), "/articles?has_refs=1").await;
        assert_eq!(status, StatusCode::OK);
        assert!(html.contains("عرض 1–3 من 3 مقالة"));
        assert!(!html.contains("صفحة جيما"));

        // An unknown count («—») never satisfies a numeric minimum.
        let (status, html) = get_with_state(state.clone(), "/articles?min_images=10").await;
        assert_eq!(status, StatusCode::OK);
        assert!(html.contains("عرض 1–1 من 1 مقالة"));
        assert!(html.contains("مقدمة ألفا"));
        assert!(html.contains("value=\"10\""));

        let (status, html) = get_with_state(state.clone(), "/articles?min_images=5").await;
        assert_eq!(status, StatusCode::OK);
        assert!(html.contains("عرض 1–2 من 2 مقالة"));
        assert!(html.contains("مقدمة ألفا"));
        assert!(html.contains("قسم دالتا"));

        let (status, html) = get_with_state(state.clone(), "/articles?min_categories=2").await;
        assert_eq!(status, StatusCode::OK);
        assert!(html.contains("عرض 1–2 من 2 مقالة"));
        assert!(html.contains("مقدمة ألفا"));
        assert!(html.contains("كتاب باءا"));
        assert!(!html.contains("قسم دالتا"));

        // Quality filters compose with the search box.
        let (status, html) = get_with_state(state, "/articles?q=alpha&has_langlinks=1").await;
        assert_eq!(status, StatusCode::OK);
        assert!(html.contains("عرض 1–2 من 2 مقالة"));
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
        assert!(html.contains("عرض 1–4 من 4 مقالة"));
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
        assert!(html.contains("متوسط الفاصل"));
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
        assert!(html.contains("المصدر: <span id=\"meta-source\">replica+api</span>"));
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
}
