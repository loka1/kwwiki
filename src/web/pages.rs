//! The seven server-rendered HTML pages: contests index, overview, monitoring
//! table, article list with its CSV export, stock-style user/index charts and
//! the compare view.

use askama::Template;
use askama_web::WebTemplate;
use axum::extract::{OriginalUri, Query, State};
use axum::http::{header, HeaderMap};
use axum::response::{IntoResponse, Response};

use crate::articles;
use crate::content::{self, HomeContent};
use crate::i18n::{self, LangOption, Locale, Messages};
use crate::model::{ArticleStatus, RangeKey, Snapshot, UserRow};
use crate::time;

use super::format::{
    average_text, compact_gap, contains_ignore_case, count_or_dash, csv_document, csv_filename,
    delta_class, encode_query_value, format_last_edit, humanize_gap, optional_order,
    parse_article_status, parse_flag, parse_minimum, query_value, signed_number, status_filter_key,
    status_label,
};
use super::{
    attach_lang_cookie, meta_status, resolve_request_locale, AppState, CompareQuery, MetaStatus,
    PageQuery, SymbolQuery, CSV_MAX_ROWS,
};

#[derive(Template, WebTemplate)]
#[template(path = "contests.html")]
pub struct HomeTemplate {
    pub css: &'static str,
    pub live_reload: bool,
    pub content: HomeContent,
    pub meta: MetaStatus,
    pub active_tab: &'static str,
    pub contests: Vec<content::Contest>,
    pub lang_code: &'static str,
    pub lang_dir: &'static str,
    pub lang_switcher: [LangOption; 4],
    pub t: &'static Messages,
}

#[derive(Template, WebTemplate)]
#[template(path = "home.html")]
pub struct OverviewTemplate {
    pub css: &'static str,
    pub live_reload: bool,
    pub content: HomeContent,
    pub meta: MetaStatus,
    pub active_tab: &'static str,
    /// Active article status filter key: `all`, `live`, `redirected` or `deleted`.
    pub status: &'static str,
    pub lang_code: &'static str,
    pub lang_dir: &'static str,
    pub lang_switcher: [LangOption; 4],
    pub t: &'static Messages,
    pub months_json: &'static str,
    pub count_forms_json: &'static str,
}

#[derive(Template, WebTemplate)]
#[template(path = "monitor.html")]
pub struct MonitorTemplate {
    pub css: &'static str,
    pub live_reload: bool,
    pub content: HomeContent,
    pub meta: MetaStatus,
    pub active_tab: &'static str,
    pub lang_code: &'static str,
    pub lang_dir: &'static str,
    pub lang_switcher: [LangOption; 4],
    pub t: &'static Messages,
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
    /// Stable status key for CSS classes and tests.
    pub status_key: &'static str,
    /// Arabic status label shown in the table.
    pub status_label: &'static str,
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
    pub status: &'static str,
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
    pub lang_code: &'static str,
    pub lang_dir: &'static str,
    pub lang_switcher: [LangOption; 4],
    pub t: &'static Messages,
}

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
    pub heading: String,
    pub lead: String,
    pub mode: &'static str,
    pub items: Vec<StockItem>,
    pub selected: String,
    pub selected_key: String,
    pub stats: Vec<StockMetric>,
    pub competition_start: i64,
    /// Active article status filter key.
    pub status: &'static str,
    pub lang_code: &'static str,
    pub lang_dir: &'static str,
    pub lang_switcher: [LangOption; 4],
    pub t: &'static Messages,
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
    pub label: String,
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
    /// Active article status filter key.
    pub status: &'static str,
    /// Snapshot-level rows for user comparisons; empty for index mode.
    pub rows: Vec<CompareRow>,
    /// True when the snapshot cannot supply two distinct sides.
    pub insufficient: bool,
    pub lang_code: &'static str,
    pub lang_dir: &'static str,
    pub lang_switcher: [LangOption; 4],
    pub t: &'static Messages,
}

pub(super) fn page_content(
    snapshot: &Snapshot,
    t: &i18n::Messages,
    locale: i18n::Locale,
) -> HomeContent {
    if snapshot.is_live() {
        return snapshot.home_content(t, locale);
    }
    // Without a snapshot, keep the editable labels but never show demo numbers.
    let mut content = content::home();
    // Localize labels from the JSON skeleton.
    let stat_labels = [
        t.stat_participants,
        t.stat_articles,
        t.stat_edits,
        t.stat_articles_today,
        t.stat_top_editor,
        t.stat_top_creator,
        t.stat_least_active,
        t.stat_remaining,
    ];
    for (i, label) in stat_labels.into_iter().enumerate() {
        if let Some(stat) = content.stats.get_mut(i) {
            stat.label = label.into();
        }
    }
    content.today_title = t.today_summary_title.into();
    let today_labels = [
        t.stat_active_today,
        t.stat_articles_created_today,
        t.stat_edits_today,
        t.stat_top_editor_today,
        t.stat_top_creator_today,
        t.stat_least_active_today,
        t.stat_remaining,
    ];
    for (i, label) in today_labels.into_iter().enumerate() {
        if let Some(stat) = content.today_stats.get_mut(i) {
            stat.label = label.into();
        }
    }
    let index_names = [
        t.index_articles_today,
        t.index_edits_today,
        t.index_existing_edits_today,
        t.index_active_users_today,
    ];
    for (i, name) in index_names.into_iter().enumerate() {
        if let Some(index) = content.indices.get_mut(i) {
            index.name = name.into();
        }
    }
    content.updated_at.clear();
    content.source.clear();
    for stat in content
        .stats
        .iter_mut()
        .chain(content.today_stats.iter_mut())
    {
        stat.value = "—".into();
        stat.note = t.waiting_first_update.into();
    }
    for index in content.indices.iter_mut() {
        index.value = "—".into();
        index.change = "—".into();
        index.dir = "flat".into();
        index.spark = "0,14 100,14".into();
    }
    content
}

pub(super) async fn home(
    State(state): State<AppState>,
    OriginalUri(uri): OriginalUri,
    headers: HeaderMap,
    Query(query): Query<PageQuery>,
) -> Response {
    let (locale, set_cookie) = resolve_request_locale(query.lang.as_deref(), &headers);
    let t = i18n::messages(locale);
    let snapshot = state.cache.get();
    let mut response = HomeTemplate {
        css: include_str!("../../static/app.css"),
        live_reload: cfg!(debug_assertions),
        content: page_content(&snapshot, t, locale),
        meta: meta_status(&snapshot, t),
        active_tab: "",
        contests: content::contests(locale),
        lang_code: locale.code(),
        lang_dir: locale.dir(),
        lang_switcher: i18n::lang_options(locale, uri.path(), uri.query()),
        t,
    }
    .into_response();
    attach_lang_cookie(&mut response, locale, set_cookie);
    response
}

pub(super) async fn overview(
    State(state): State<AppState>,
    OriginalUri(uri): OriginalUri,
    headers: HeaderMap,
    Query(query): Query<super::RangeQuery>,
) -> Response {
    let (locale, set_cookie) = resolve_request_locale(query.lang.as_deref(), &headers);
    let t = i18n::messages(locale);
    let snapshot = state.cache.get();
    let status = parse_article_status(&query.status).unwrap_or(None);
    let mut response = OverviewTemplate {
        css: include_str!("../../static/app.css"),
        live_reload: cfg!(debug_assertions),
        content: page_content(&snapshot, t, locale),
        meta: meta_status(&snapshot, t),
        active_tab: "overview",
        status: status_filter_key(status),
        lang_code: locale.code(),
        lang_dir: locale.dir(),
        lang_switcher: i18n::lang_options(locale, uri.path(), uri.query()),
        t,
        months_json: i18n::home_months_json(locale),
        count_forms_json: i18n::home_count_forms_json(locale),
    }
    .into_response();
    attach_lang_cookie(&mut response, locale, set_cookie);
    response
}

pub(super) async fn monitor(
    State(state): State<AppState>,
    OriginalUri(uri): OriginalUri,
    headers: HeaderMap,
    Query(query): Query<PageQuery>,
) -> Response {
    let (locale, set_cookie) = resolve_request_locale(query.lang.as_deref(), &headers);
    let t = i18n::messages(locale);
    let snapshot = state.cache.get();
    let mut response = MonitorTemplate {
        css: include_str!("../../static/app.css"),
        live_reload: cfg!(debug_assertions),
        content: page_content(&snapshot, t, locale),
        meta: meta_status(&snapshot, t),
        active_tab: "monitor",
        lang_code: locale.code(),
        lang_dir: locale.dir(),
        lang_switcher: i18n::lang_options(locale, uri.path(), uri.query()),
        t,
    }
    .into_response();
    attach_lang_cookie(&mut response, locale, set_cookie);
    response
}

fn count_compare_row(label: String, a: i64, b: i64) -> CompareRow {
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

fn optional_count_compare_row(label: String, a: Option<i64>, b: Option<i64>) -> CompareRow {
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

/// Average inter-edit gap compared in words.
fn gap_compare_row(a: Option<i64>, b: Option<i64>, t: &Messages) -> CompareRow {
    let delta = match (a, b) {
        (Some(a), Some(b)) if b > a => {
            format!("{} {}", t.compare_longer_by, humanize_gap(Some(b - a), t))
        }
        (Some(a), Some(b)) if b < a => {
            format!("{} {}", t.compare_shorter_by, humanize_gap(Some(a - b), t))
        }
        (Some(_), Some(_)) => t.compare_same.into(),
        _ => "—".into(),
    };
    CompareRow {
        label: t.compare_avg_gap_label.into(),
        a: compact_gap(a, t),
        b: compact_gap(b, t),
        delta,
        delta_class: "",
        wide: false,
    }
}

/// Last-edit row: absolute timestamps plus which side edited most recently.
fn last_edit_compare_row(a: Option<i64>, b: Option<i64>, t: &Messages) -> CompareRow {
    let delta = match (a, b) {
        (Some(a), Some(b)) if b > a => {
            format!("{} {}", t.compare_newer_by, humanize_gap(Some(b - a), t))
        }
        (Some(a), Some(b)) if b < a => {
            format!("{} {}", t.compare_older_by, humanize_gap(Some(a - b), t))
        }
        (Some(_), Some(_)) => t.compare_same.into(),
        _ => "—".into(),
    };
    CompareRow {
        label: t.compare_last_edit_label.into(),
        a: format_last_edit(a, t),
        b: format_last_edit(b, t),
        delta,
        delta_class: "",
        wide: true,
    }
}

fn compare_rows(snapshot: &Snapshot, a: &UserRow, b: &UserRow, t: &Messages) -> Vec<CompareRow> {
    vec![
        count_compare_row(
            t.compare_articles_label.into(),
            a.articles_total,
            b.articles_total,
        ),
        count_compare_row(t.compare_edits_label.into(), a.edits_total, b.edits_total),
        count_compare_row(t.compare_bytes_label.into(), a.bytes_total, b.bytes_total),
        optional_count_compare_row(
            t.compare_refs_label.into(),
            refs_sum(snapshot, &a.name),
            refs_sum(snapshot, &b.name),
        ),
        gap_compare_row(a.avg_gap_s, b.avg_gap_s, t),
        last_edit_compare_row(a.last_ts, b.last_ts, t),
    ]
}
/// `a`/`b` are canonical keys or unknown values normalized to server defaults.
fn compare_href(
    mode: &str,
    a: &str,
    b: &str,
    metric: &str,
    interval: &str,
    status: &str,
) -> String {
    let mut href = format!(
        "/compare?mode={mode}&a={}&b={}&i={interval}",
        encode_query_value(a),
        encode_query_value(b)
    );
    if mode == "user" {
        href.push_str("&m=");
        href.push_str(metric);
    }
    if status != "all" {
        href.push_str("&status=");
        href.push_str(status);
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

pub(super) async fn compare_page(
    State(state): State<AppState>,
    OriginalUri(uri): OriginalUri,
    headers: HeaderMap,
    Query(query): Query<CompareQuery>,
) -> Response {
    let (locale, set_cookie) = resolve_request_locale(query.lang.as_deref(), &headers);
    let t = i18n::messages(locale);
    let snapshot = state.cache.get();
    let status = status_filter_key(parse_article_status(&query.status).unwrap_or(None));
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
            .map(|(key, _name, _)| {
                (
                    (*key).to_string(),
                    localized_index_name(key, locale).to_string(),
                )
            })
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
        Some("2h") => "2h",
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
                compare_href(mode, &key_b, &key_a, metric, interval, status)
            } else {
                compare_href(mode, key, &key_b, metric, interval, status)
            };
            let href_b = if key == &key_a {
                compare_href(mode, &key_b, &key_a, metric, interval, status)
            } else {
                compare_href(mode, &key_a, key, metric, interval, status)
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
            (Some(a), Some(b)) => compare_rows(&snapshot, a, b, t),
            _ => Vec::new(),
        }
    } else {
        Vec::new()
    };

    let template = CompareTemplate {
        css: include_str!("../../static/app.css"),
        live_reload: cfg!(debug_assertions),
        content: page_content(&snapshot, t, locale),
        meta: meta_status(&snapshot, t),
        active_tab: "compare",
        mode,
        selected_a: name_of(&key_a),
        selected_b: name_of(&key_b),
        insufficient: key_a.is_empty() || key_b.is_empty(),
        key_a,
        key_b,
        metric,
        interval,
        status,
        rows,
        items,
        lang_code: locale.code(),
        lang_dir: locale.dir(),
        lang_switcher: i18n::lang_options(locale, uri.path(), uri.query()),
        t,
    };
    let mut response = template.into_response();
    attach_lang_cookie(&mut response, locale, set_cookie);
    response
}

/// Parsed `/articles` query and the rows it matches, in display order. The HTML
/// table slices these rows into pages; `/articles.csv` takes them whole, so the
/// two surfaces cannot drift in what they select or how they order it.
struct ArticleSelection<'a> {
    q: Option<&'a str>,
    creator: Option<&'a str>,
    range: Option<RangeKey>,
    status: Option<ArticleStatus>,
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
            ("status", self.status.map(|status| status.key().to_string())),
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
    let status = parse_article_status(&params.status).unwrap_or(None);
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
                && status.is_none_or(|status| article.status == status)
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
        status,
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
fn articles_summary(rows: &[&crate::model::ArticleRow], t: &Messages) -> ArticlesSummary {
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
            humanize_gap(Some((gap_sum as f64 / gap_count as f64).round() as i64), t)
        },
    }
}

pub(super) async fn articles_csv(
    State(state): State<AppState>,
    OriginalUri(_uri): OriginalUri,
    headers: HeaderMap,
    Query(params): Query<PageQuery>,
) -> Response {
    let (locale, set_cookie) = resolve_request_locale(params.lang.as_deref(), &headers);
    let t = i18n::messages(locale);
    let snapshot = state.cache.get();
    let selection = select_articles(&snapshot, &params);
    let total = selection.rows.len();
    let body = csv_document(&selection.rows[..total.min(CSV_MAX_ROWS)], t);
    let filename = csv_filename(time::now());
    let mut response = Response::builder()
        .header(header::CONTENT_TYPE, "text/csv; charset=utf-8")
        .header(
            header::CONTENT_DISPOSITION,
            format!("attachment; filename={filename}"),
        )
        .header("x-truncated", if total > CSV_MAX_ROWS { "1" } else { "0" })
        .header("x-total-rows", total.to_string())
        .body(axum::body::Body::from(body))
        .expect("CSV response headers are valid");
    attach_lang_cookie(&mut response, locale, set_cookie);
    response
}

pub(super) async fn article_list(
    State(state): State<AppState>,
    OriginalUri(uri): OriginalUri,
    headers: HeaderMap,
    Query(params): Query<PageQuery>,
) -> Response {
    let (locale, set_cookie) = resolve_request_locale(params.lang.as_deref(), &headers);
    let t = i18n::messages(locale);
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
                Some(true) => t.yes.into(),
                Some(false) => t.no.into(),
                None => "—".into(),
            },
            prev_gap: humanize_gap(article.prev_gap_s, t),
            status_key: article.status.key(),
            status_label: status_label(article.status, t),
        })
        .collect();

    let query = selection.query_suffix(per_page);
    // The export keeps every active filter and sort but drops paging.
    let csv_query = if query.is_empty() {
        String::new()
    } else {
        format!("?{}", &query[1..])
    };

    let mut response = ArticlesTemplate {
        css: include_str!("../../static/app.css"),
        live_reload: cfg!(debug_assertions),
        content: page_content(&snapshot, t, locale),
        meta: meta_status(&snapshot, t),
        active_tab: "articles",
        rows,
        page,
        total_pages,
        total,
        total_label: crate::i18n::count(t.locale, total as i64, t.article_forms),
        start_index: if total == 0 { 0 } else { start + 1 },
        end_index: end,
        pages: (1..=total_pages)
            .map(|num| PageLink {
                num,
                active: num == page,
            })
            .collect(),
        status: status_filter_key(selection.status),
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
        summary: articles_summary(&selection.rows, t),
        csv_query,
        csv_limit: time::format_num(CSV_MAX_ROWS as i64),
        lang_code: locale.code(),
        lang_dir: locale.dir(),
        lang_switcher: i18n::lang_options(locale, uri.path(), uri.query()),
        t,
    }
    .into_response();
    attach_lang_cookie(&mut response, locale, set_cookie);
    response
}

pub(super) async fn users_page(
    State(state): State<AppState>,
    OriginalUri(uri): OriginalUri,
    headers: HeaderMap,
    Query(query): Query<SymbolQuery>,
) -> Response {
    let (locale, set_cookie) = resolve_request_locale(query.lang.as_deref(), &headers);
    let t = i18n::messages(locale);
    let snapshot = state.cache.get();
    let status = parse_article_status(&query.status).unwrap_or(None);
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
        .and_then(|name| {
            snapshot
                .users
                .iter()
                .find(|user| user.name == name)
                .cloned()
        })
        .map(|mut user| {
            if let Some(status) = status {
                user.articles_total = snapshot
                    .articles
                    .iter()
                    .filter(|article| article.creator == user.name && article.status == status)
                    .count() as i64;
            }
            user_stats(&user, t)
        })
        .unwrap_or_default();
    let mut response = StockTemplate {
        css: include_str!("../../static/app.css"),
        live_reload: cfg!(debug_assertions),
        content: page_content(&snapshot, t, locale),
        meta: meta_status(&snapshot, t),
        active_tab: "users",
        heading: t.users_heading.into(),
        lead: t.users_lead.into(),
        mode: "user",
        selected: selected_item
            .map(|item| item.name.clone())
            .unwrap_or_default(),
        selected_key: selected_item
            .map(|item| item.key.clone())
            .unwrap_or_default(),
        items,
        stats,
        competition_start: crate::model::COMPETITION_START,
        status: status_filter_key(status),
        lang_code: locale.code(),
        lang_dir: locale.dir(),
        lang_switcher: i18n::lang_options(locale, uri.path(), uri.query()),
        t,
    }
    .into_response();
    attach_lang_cookie(&mut response, locale, set_cookie);
    response
}

fn user_stats(user: &UserRow, t: &Messages) -> Vec<StockMetric> {
    let gap = compact_gap(user.avg_gap_s, t);
    vec![
        StockMetric {
            label: t.compare_edits_label.into(),
            value: crate::time::format_num(user.edits_total),
        },
        StockMetric {
            label: t.compare_articles_label.into(),
            value: crate::time::format_num(user.articles_total),
        },
        StockMetric {
            label: t.compare_bytes_label.into(),
            value: crate::time::format_num(user.bytes_total),
        },
        StockMetric {
            label: t.compare_net_bytes_label.into(),
            value: crate::time::format_num(user.net_total),
        },
        StockMetric {
            label: t.compare_edits_today_label.into(),
            value: crate::time::format_num(user.edits_today),
        },
        StockMetric {
            label: t.compare_avg_gap_label.into(),
            value: gap,
        },
        StockMetric {
            label: t.compare_moving_avg_7d_label.into(),
            value: format!("{:.1}", user.moving_7d),
        },
        StockMetric {
            label: t.compare_last_edit_label.into(),
            value: format_last_edit(user.last_ts, t),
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

fn localized_index_name(key: &str, locale: Locale) -> &'static str {
    match (locale, key) {
        (Locale::Ar, "articles") => "إنشاء المقالات",
        (Locale::Ar, "edits") => "التعديلات",
        (Locale::Ar, "existing") => "تعديلات المقالات القائمة",
        (Locale::Ar, "editors") => "مساهمو التعديلات",
        (Locale::Ar, "bytes") => "حجم الإضافات",
        (Locale::Ar, "net") => "صافي البايتات",
        (Locale::Ar, "perArticle") => "تعديلات لكل مقالة",
        (Locale::Ar, "articlesPerEditor") => "مقالات لكل مساهم",
        (Locale::Ar, "newEditors") => "مساهمون جدد",
        (Locale::Ar, "creationShare") => "نسبة إنشاء المقالات",
        (Locale::Ar, "avgBytes") => "متوسط البايتات لكل تعديل",
        (Locale::En, "articles") => "Article creation",
        (Locale::En, "edits") => "Edits",
        (Locale::En, "existing") => "Existing-article edits",
        (Locale::En, "editors") => "Editors",
        (Locale::En, "bytes") => "Bytes added",
        (Locale::En, "net") => "Net bytes",
        (Locale::En, "perArticle") => "Edits per article",
        (Locale::En, "articlesPerEditor") => "Articles per editor",
        (Locale::En, "newEditors") => "New editors",
        (Locale::En, "creationShare") => "Article creation share",
        (Locale::En, "avgBytes") => "Average bytes per edit",
        (Locale::Fr, "articles") => "Création d'articles",
        (Locale::Fr, "edits") => "Modifications",
        (Locale::Fr, "existing") => "Modifications d'articles existants",
        (Locale::Fr, "editors") => "Contributeurs",
        (Locale::Fr, "bytes") => "Octets ajoutés",
        (Locale::Fr, "net") => "Octets nets",
        (Locale::Fr, "perArticle") => "Modifications par article",
        (Locale::Fr, "articlesPerEditor") => "Articles par contributeur",
        (Locale::Fr, "newEditors") => "Nouveaux contributeurs",
        (Locale::Fr, "creationShare") => "Part de création d'articles",
        (Locale::Fr, "avgBytes") => "Octets moyens par modification",
        (Locale::De, "articles") => "Artikelerstellung",
        (Locale::De, "edits") => "Bearbeitungen",
        (Locale::De, "existing") => "Bearbeitungen bestehender Artikel",
        (Locale::De, "editors") => "Bearbeiter",
        (Locale::De, "bytes") => "Hinzugefügte Bytes",
        (Locale::De, "net") => "Netto-Bytes",
        (Locale::De, "perArticle") => "Bearbeitungen pro Artikel",
        (Locale::De, "articlesPerEditor") => "Artikel pro Bearbeiter",
        (Locale::De, "newEditors") => "Neue Bearbeiter",
        (Locale::De, "creationShare") => "Anteil der Artikelerstellung",
        (Locale::De, "avgBytes") => "Durchschnittliche Bytes pro Bearbeitung",
        _ => "—",
    }
}

pub(super) async fn indices_page(
    State(state): State<AppState>,
    OriginalUri(uri): OriginalUri,
    headers: HeaderMap,
    Query(query): Query<SymbolQuery>,
) -> Response {
    let (locale, set_cookie) = resolve_request_locale(query.lang.as_deref(), &headers);
    let t = i18n::messages(locale);
    let snapshot = state.cache.get();
    let status = parse_article_status(&query.status).unwrap_or(None);
    let mut items: Vec<StockItem> = INDEXES
        .iter()
        .map(|(key, _, _)| StockItem {
            key: (*key).into(),
            name: localized_index_name(key, locale).into(),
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
    let mut response = StockTemplate {
        css: include_str!("../../static/app.css"),
        live_reload: cfg!(debug_assertions),
        content: page_content(&snapshot, t, locale),
        meta: meta_status(&snapshot, t),
        active_tab: "indices",
        heading: t.indices_heading.into(),
        lead: t.indices_lead.into(),
        mode: "index",
        selected: selected_item
            .map(|item| item.name.clone())
            .unwrap_or_default(),
        selected_key: selected_item
            .map(|item| item.key.clone())
            .unwrap_or_default(),
        items,
        stats: Vec::new(),
        competition_start: crate::model::COMPETITION_START,
        status: status_filter_key(status),
        lang_code: locale.code(),
        lang_dir: locale.dir(),
        lang_switcher: i18n::lang_options(locale, uri.path(), uri.query()),
        t,
    }
    .into_response();
    attach_lang_cookie(&mut response, locale, set_cookie);
    response
}
