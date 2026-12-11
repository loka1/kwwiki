//! The web surface: Arabic overview, monitoring table, and article list.

use askama::Template;
use askama_web::WebTemplate;
use axum::extract::Query;
use axum::routing::get;
use axum::Router;
use serde::Deserialize;

use crate::articles;
use crate::content::{self, HomeContent};

#[derive(Template, WebTemplate)]
#[template(path = "home.html")]
pub struct HomeTemplate {
    pub css: &'static str,
    pub live_reload: bool,
    pub content: &'static HomeContent,
    pub active_tab: &'static str,
}

#[derive(Template, WebTemplate)]
#[template(path = "monitor.html")]
pub struct MonitorTemplate {
    pub css: &'static str,
    pub live_reload: bool,
    pub content: &'static HomeContent,
    pub active_tab: &'static str,
}

pub struct RowView {
    pub n: usize,
    pub title: &'static str,
    pub creator: &'static str,
    pub created: &'static str,
    pub bytes: i64,
    pub edits: i64,
    pub refs: i64,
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
    pub content: &'static HomeContent,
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
    pub name: &'static str,
    pub active: bool,
}

#[derive(Template, WebTemplate)]
#[template(path = "stock.html")]
pub struct StockTemplate {
    pub css: &'static str,
    pub live_reload: bool,
    pub content: &'static HomeContent,
    pub active_tab: &'static str,
    pub heading: &'static str,
    pub lead: &'static str,
    pub mode: &'static str,
    pub items: Vec<StockItem>,
    pub selected: &'static str,
}

#[derive(Deserialize)]
pub struct PageQuery {
    page: Option<usize>,
}

/// Shared process state. Pages still render static demo data; the database and
/// arwiki client are wired for the ingestion work that comes next.
#[derive(Clone)]
pub struct AppState {
    pub db: crate::db::Db,
    pub arwiki: crate::arwiki::ArwikiClient,
}

pub fn router(state: AppState) -> Router {
    let router = Router::new()
        .route("/", get(home))
        .route("/monitor", get(monitor))
        .route("/articles", get(article_list))
        .route("/users", get(users_page))
        .route("/indices", get(indices_page))
        .route("/healthz", get(healthz));
    #[cfg(debug_assertions)]
    let router = router.route("/__dev/version", get(dev_version));
    router.with_state(state)
}

async fn healthz() -> &'static str {
    "ok"
}

async fn home() -> HomeTemplate {
    HomeTemplate {
        css: include_str!("../static/app.css"),
        live_reload: cfg!(debug_assertions),
        content: content::home(),
        active_tab: "overview",
    }
}

async fn monitor() -> MonitorTemplate {
    MonitorTemplate {
        css: include_str!("../static/app.css"),
        live_reload: cfg!(debug_assertions),
        content: content::home(),
        active_tab: "monitor",
    }
}

async fn article_list(Query(params): Query<PageQuery>) -> ArticlesTemplate {
    let all = articles::all();
    let total = all.len();
    let total_pages = total.div_ceil(articles::PAGE_SIZE).max(1);
    let page = params.page.unwrap_or(1).clamp(1, total_pages);
    let start = (page - 1) * articles::PAGE_SIZE;
    let end = (start + articles::PAGE_SIZE).min(total);

    let rows = all[start..end]
        .iter()
        .enumerate()
        .map(|(offset, article)| RowView {
            n: start + offset + 1,
            title: article.title,
            creator: article.creator,
            created: article.created,
            bytes: article.bytes,
            edits: article.edits,
            refs: article.refs,
        })
        .collect();

    ArticlesTemplate {
        css: include_str!("../static/app.css"),
        live_reload: cfg!(debug_assertions),
        content: content::home(),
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

async fn users_page() -> StockTemplate {
    let names = articles::creators();
    let items = names
        .iter()
        .enumerate()
        .map(|(i, name)| StockItem {
            name,
            active: i == 0,
        })
        .collect();

    StockTemplate {
        css: include_str!("../static/app.css"),
        live_reload: cfg!(debug_assertions),
        content: content::home(),
        active_tab: "users",
        heading: "المستخدمون",
        lead: "اختر مستخدمًا لعرض نشاطه كشموع يابانية حسب الفترة الزمنية.",
        mode: "user",
        selected: names.first().copied().unwrap_or(""),
        items,
    }
}

async fn indices_page() -> StockTemplate {
    let content = content::home();
    let items = content
        .indices
        .iter()
        .enumerate()
        .map(|(i, index)| StockItem {
            name: index.name.as_str(),
            active: i == 0,
        })
        .collect();

    StockTemplate {
        css: include_str!("../static/app.css"),
        live_reload: cfg!(debug_assertions),
        content,
        active_tab: "indices",
        heading: "المؤشرات",
        lead: "اختر مؤشرًا لعرض حركته كشموع يابانية حسب الفترة الزمنية.",
        mode: "index",
        selected: content
            .indices
            .first()
            .map(|index| index.name.as_str())
            .unwrap_or(""),
        items,
    }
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
        AppState {
            db: crate::db::Db::in_memory().unwrap(),
            arwiki: crate::arwiki::ArwikiClient::new().unwrap(),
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

    #[cfg(debug_assertions)]
    #[tokio::test]
    async fn dev_version_answers_with_digits() {
        let (status, text) = get_html("/__dev/version").await;
        assert_eq!(status, StatusCode::OK);
        assert!(!text.is_empty());
        assert!(text.chars().all(|c| c.is_ascii_digit()));
    }
}
