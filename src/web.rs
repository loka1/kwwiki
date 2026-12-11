//! The web surface: Arabic overview, monitoring table, article list, lazy JSON
//! endpoints and the stock-style chart pages.

use askama::Template;
use askama_web::WebTemplate;
use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::response::Json;
use axum::routing::get;
use axum::Router;
use serde::Deserialize;
use std::sync::{Arc, Mutex};

use crate::articles;
use crate::content::{self, HomeContent};
use crate::db::Db;
use crate::model::{Snapshot, UserRow};

#[derive(Template, WebTemplate)]
#[template(path = "home.html")]
pub struct HomeTemplate {
    pub css: &'static str,
    pub live_reload: bool,
    pub content: HomeContent,
    pub active_tab: &'static str,
}

#[derive(Template, WebTemplate)]
#[template(path = "monitor.html")]
pub struct MonitorTemplate {
    pub css: &'static str,
    pub live_reload: bool,
    pub content: HomeContent,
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
}

pub struct PageLink {
    pub num: usize,
    pub active: bool,
}

#[derive(Template, WebTemplate)]
#[template(path = "articles.html")]
pub struct ArticlesTemplate {
    pub css: &'static str,
    pub live_reload: bool,
    pub content: HomeContent,
    pub active_tab: &'static str,
    pub rows: Vec<RowView>,
    pub page: usize,
    pub total_pages: usize,
    pub total: usize,
    pub start_index: usize,
    pub end_index: usize,
    pub pages: Vec<PageLink>,
}

pub struct StockItem {
    pub key: String,
    pub name: String,
    pub active: bool,
}

#[derive(Template, WebTemplate)]
#[template(path = "stock.html")]
pub struct StockTemplate {
    pub css: &'static str,
    pub live_reload: bool,
    pub content: HomeContent,
    pub active_tab: &'static str,
    pub heading: &'static str,
    pub lead: &'static str,
    pub mode: &'static str,
    pub items: Vec<StockItem>,
    pub selected: String,
    pub selected_key: String,
}

#[derive(Deserialize)]
pub struct PageQuery {
    page: Option<usize>,
}

#[derive(Deserialize)]
pub struct SymbolQuery {
    u: Option<String>,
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

pub fn router(state: AppState) -> Router {
    let router = Router::new()
        .route("/", get(home))
        .route("/monitor", get(monitor))
        .route("/articles", get(article_list))
        .route("/users", get(users_page))
        .route("/indices", get(indices_page))
        .route("/api/home", get(api_home))
        .route("/api/monitor", get(api_monitor))
        .route("/api/series", get(api_series))
        .route("/healthz", get(healthz));
    #[cfg(debug_assertions)]
    let router = router.route("/__dev/version", get(dev_version));
    router.with_state(state)
}

fn page_content(snapshot: &Snapshot) -> HomeContent {
    if snapshot.is_live() {
        snapshot.home_content()
    } else {
        content::home()
    }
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
        active_tab: "overview",
    }
}

async fn monitor(State(state): State<AppState>) -> MonitorTemplate {
    let snapshot = state.cache.get();
    MonitorTemplate {
        css: include_str!("../static/app.css"),
        live_reload: cfg!(debug_assertions),
        content: page_content(&snapshot),
        active_tab: "monitor",
    }
}

async fn article_list(
    State(state): State<AppState>,
    Query(params): Query<PageQuery>,
) -> ArticlesTemplate {
    let snapshot = state.cache.get();
    let mut all: Vec<RowView> = if snapshot.is_live() {
        snapshot
            .articles
            .iter()
            .map(|article| RowView {
                n: 0,
                title: article.title.clone(),
                creator: article.creator.clone(),
                created: article.created.clone(),
                bytes: article.bytes,
                edits: article.edits,
                refs: article
                    .refs
                    .map(|value| value.to_string())
                    .unwrap_or_else(|| "—".into()),
            })
            .collect()
    } else {
        articles::all()
            .iter()
            .map(|article| RowView {
                n: 0,
                title: article.title.into(),
                creator: article.creator.into(),
                created: article.created.into(),
                bytes: article.bytes,
                edits: article.edits,
                refs: article.refs.to_string(),
            })
            .collect()
    };
    for (index, row) in all.iter_mut().enumerate() {
        row.n = index + 1;
    }
    let total = all.len();
    let total_pages = total.div_ceil(articles::PAGE_SIZE).max(1);
    let page = params.page.unwrap_or(1).clamp(1, total_pages);
    let start = (page - 1) * articles::PAGE_SIZE;
    let end = (start + articles::PAGE_SIZE).min(total);
    let rows = all.drain(start..end).collect();

    ArticlesTemplate {
        css: include_str!("../static/app.css"),
        live_reload: cfg!(debug_assertions),
        content: page_content(&snapshot),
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
    }
}

async fn users_page(
    State(state): State<AppState>,
    Query(query): Query<SymbolQuery>,
) -> StockTemplate {
    let snapshot = state.cache.get();
    let mut items: Vec<StockItem> = if snapshot.is_live() {
        snapshot
            .users
            .iter()
            .map(|user| StockItem {
                key: user.name.clone(),
                name: user.name.clone(),
                active: false,
            })
            .collect()
    } else {
        articles::creators()
            .iter()
            .map(|name| StockItem {
                key: (*name).into(),
                name: (*name).into(),
                active: false,
            })
            .collect()
    };
    if let Some(index) = query
        .u
        .as_deref()
        .and_then(|selected| items.iter().position(|item| item.key == selected))
        .or(if items.is_empty() { None } else { Some(0) })
    {
        items[index].active = true;
    }
    let selected_item = items.iter().find(|item| item.active);
    StockTemplate {
        css: include_str!("../static/app.css"),
        live_reload: cfg!(debug_assertions),
        content: page_content(&snapshot),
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
    }
}

const INDEXES: [(&str, &str, &str); 4] = [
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

async fn api_series(
    State(state): State<AppState>,
    Query(query): Query<SeriesQuery>,
) -> Result<Json<crate::series::SeriesResponse>, (StatusCode, String)> {
    let mode = query.mode.unwrap_or_else(|| "user".into());
    let symbol = query.symbol.unwrap_or_default();
    let interval = query.interval.unwrap_or_else(|| "1m".into());
    let metric = query.metric.unwrap_or_else(|| "edits".into());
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

    async fn get_html(path: &str) -> (StatusCode, String) {
        let res = router(test_state())
            .oneshot(Request::get(path).body(Body::empty()).unwrap())
            .await
            .unwrap();
        let status = res.status();
        let body = axum::body::to_bytes(res.into_body(), 128 * 1024)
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

    #[tokio::test]
    async fn home_renders_content_and_tabs() {
        let (status, html) = get_html("/").await;
        assert_eq!(status, StatusCode::OK);

        let content = crate::content::home();
        assert!(html.contains("lang=\"ar\""));
        assert!(html.contains("dir=\"rtl\""));
        for stat in &content.stats {
            assert!(html.contains(stat.label.as_str()));
            assert!(html.contains(stat.value.as_str()));
        }
        for stat in &content.today_stats {
            assert!(html.contains(stat.label.as_str()));
            assert!(html.contains(stat.value.as_str()));
        }
        for index in &content.indices {
            assert!(html.contains(index.name.as_str()));
            assert!(html.contains(index.value.as_str()));
        }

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
        let (status, first) = get_html("/articles").await;
        assert_eq!(status, StatusCode::OK);
        assert!(first.contains("الذكاء الاصطناعي التوليدي"));
        assert!(first.contains("عرض 1"));

        let (status, second) = get_html("/articles?page=2").await;
        assert_eq!(status, StatusCode::OK);
        assert!(second.contains(&format!("عرض {}", articles::PAGE_SIZE + 1)));

        let total = articles::all().len();
        let last_page = total.div_ceil(articles::PAGE_SIZE);
        let last_start = (last_page - 1) * articles::PAGE_SIZE + 1;
        let (status, over) = get_html("/articles?page=999").await;
        assert_eq!(status, StatusCode::OK);
        assert!(over.contains(&format!("عرض {last_start}")));

        let (status, zero) = get_html("/articles?page=0").await;
        assert_eq!(status, StatusCode::OK);
        assert!(zero.contains("عرض 1"));
    }

    #[tokio::test]
    async fn stock_pages_render() {
        let (status, users) = get_html("/users").await;
        assert_eq!(status, StatusCode::OK);
        assert!(users.contains("data-mode=\"user\""));
        assert!(users.contains("Mr. Ibrahem"));
        assert!(users.contains("lightweight-charts@4.2.0"));
        assert!(users.contains("id=\"candle-chart\""));
        assert!(users.contains("SMA 9"));
        assert!(users.contains("تعديلات/مقالة"));

        let (status, indices) = get_html("/indices").await;
        assert_eq!(status, StatusCode::OK);
        assert!(indices.contains("data-mode=\"index\""));
        assert!(indices.contains("إنشاء المقالات"));
        assert!(!indices.contains("تعديلات/مقالة"));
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
            state,
            "/api/series?mode=user&symbol=Alpha&interval=1h&metric=edits",
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert!(body.contains("\"candles\""));
        assert!(body.contains("\"meta\""));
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
