//! Crawl surface (`/robots.txt`, `/sitemap.xml`), health probe, the 404
//! fallback, the status page with its shared data, and the debug reload
//! version.

use std::fs;
use std::path::{Path, PathBuf};

use askama::Template;
use askama_web::WebTemplate;
use axum::extract::{OriginalUri, State};
use axum::http::{header, Method, StatusCode};
use axum::response::{IntoResponse, Json, Response};

use crate::content::HomeContent;
use crate::db::Db;
use crate::i18n::{self, LangOption, Messages};
use crate::model::Snapshot;
use crate::time;

use super::pages::page_content;
use super::{attach_lang_cookie, meta_status, resolve_request_locale, AppState, MetaStatus};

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
    pub lang_code: &'static str,
    pub lang_dir: &'static str,
    pub lang_switcher: [LangOption; 4],
    pub t: &'static Messages,
}

/// Freshness window of the status surface. Deliberately shorter than the
/// shell's window: an operator checking status should see a missed run sooner.
pub(super) const STATUS_STALE_AFTER_S: i64 = 5 * 60;

/// Daily archives are written at 03:10 UTC; two hours of grace absorb a slow
/// job queue or a deployment, so no archive at all, or one older than 26 hours,
/// means the backup schedule is missing or failing.
pub(super) const BACKUP_STALE_AFTER_S: i64 = 26 * 3_600;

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
    /// Newest `kwwiki-*.sqlite3` archive: its UTC stamp and size, or `None`
    /// when the backup directory is missing, empty or unreadable.
    pub last_backup_at: Option<i64>,
    pub last_backup_size: Option<u64>,
    /// No archive at all, or the newest one is older than the daily job's
    /// window plus grace (`now - last_backup_at > BACKUP_STALE_AFTER_S`).
    pub backup_stale: bool,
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
            "last_backup_at": self.last_backup_at,
            "last_backup_size": self.last_backup_size,
            "backup_stale": self.backup_stale,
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
    pub last_backup_at: String,
    pub last_backup_size: String,
    pub backup_state_text: String,
    pub backup_state_class: &'static str,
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
    pub lang_code: &'static str,
    pub lang_dir: &'static str,
    pub lang_switcher: [LangOption; 4],
    pub t: &'static Messages,
}

/// Archive names created by `src/backup.rs`: fixed-width `YYYYmmddTHHMMSSZ`
/// between the prefix and suffix, so lexical order is chronological order.
const BACKUP_PREFIX: &str = "kwwiki-";
const BACKUP_SUFFIX: &str = ".sqlite3";

/// Newest archive in a backup directory: the UTC stamp encoded in its name and
/// its size on disk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct BackupInfo {
    pub taken_at: i64,
    pub size: u64,
}

/// Directory holding the archives. `KW_BACKUP_DIR` wins (tests and a moved
/// store); otherwise the `backups` sibling of the live database, which is
/// `/data/.../kwwiki/backups` on Toolforge and `data/backups` locally.
pub(super) fn backup_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("KW_BACKUP_DIR") {
        return PathBuf::from(dir);
    }
    match crate::db::path_from_env().parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent.join("backups"),
        _ => PathBuf::from("backups"),
    }
}

/// Newest `kwwiki-*.sqlite3` archive in `dir`, chosen by name. A missing,
/// empty or unreadable directory is `None`: the status page must render even
/// when no backup has ever run. Entries whose stamp is malformed or that are
/// not regular files are skipped.
pub(super) fn latest_backup(dir: &Path) -> Option<BackupInfo> {
    let mut newest: Option<(String, BackupInfo)> = None;
    for entry in fs::read_dir(dir).ok()?.flatten() {
        let file_name = entry.file_name();
        let Some(name) = file_name.to_str() else {
            continue;
        };
        let Some(stamp) = name
            .strip_prefix(BACKUP_PREFIX)
            .and_then(|rest| rest.strip_suffix(BACKUP_SUFFIX))
        else {
            continue;
        };
        let Some(taken_at) = parse_backup_stamp(stamp) else {
            continue;
        };
        let Ok(metadata) = entry.metadata() else {
            continue;
        };
        if !metadata.is_file() {
            continue;
        }
        if newest
            .as_ref()
            .is_some_and(|(current, _)| name <= current.as_str())
        {
            continue;
        }
        newest = Some((
            name.to_owned(),
            BackupInfo {
                taken_at,
                size: metadata.len(),
            },
        ));
    }
    newest.map(|(_, info)| info)
}

/// A missing archive is stale; otherwise the newest archive's age decides,
/// clamped at zero so a future-dated name (clock skew) never reports stale.
/// Exactly 26 hours still counts as fresh: only strictly older is stale.
pub(super) fn backup_stale(now: i64, last_backup_at: Option<i64>) -> bool {
    last_backup_at.is_none_or(|taken_at| now.saturating_sub(taken_at) > BACKUP_STALE_AFTER_S)
}

/// `YYYYmmddTHHMMSSZ` → UTC epoch seconds. A malformed name is ignored rather
/// than failing the whole directory read.
fn parse_backup_stamp(stamp: &str) -> Option<i64> {
    let (date, time) = stamp.split_once('T')?;
    let time = time.strip_suffix('Z')?;
    if date.len() != 8 || time.len() != 6 {
        return None;
    }
    if !date.bytes().chain(time.bytes()).all(|b| b.is_ascii_digit()) {
        return None;
    }
    let year: i64 = date.get(0..4)?.parse().ok()?;
    let month: i64 = date.get(4..6)?.parse().ok()?;
    let day: i64 = date.get(6..8)?.parse().ok()?;
    let hour: i64 = time.get(0..2)?.parse().ok()?;
    let minute: i64 = time.get(2..4)?.parse().ok()?;
    let second: i64 = time.get(4..6)?.parse().ok()?;
    if !(1..=12).contains(&month)
        || !(1..=31).contains(&day)
        || hour > 23
        || minute > 59
        || second > 59
    {
        return None;
    }
    Some(
        crate::time::days_from_civil(year, month, day) * 86_400
            + hour * 3_600
            + minute * 60
            + second,
    )
}

/// Human-readable archive size with localized unit abbreviations.
pub(super) fn human_size(bytes: u64, t: &Messages) -> String {
    const KIB: f64 = 1024.0;
    let bytes_f = bytes as f64;
    if bytes_f < KIB {
        return format!("{} {}", crate::time::format_num(bytes as i64), t.size_bytes);
    }
    let (value, unit) = if bytes_f < KIB * KIB {
        (bytes_f / KIB, t.size_kib)
    } else if bytes_f < KIB * KIB * KIB {
        (bytes_f / (KIB * KIB), t.size_mib)
    } else {
        (bytes_f / (KIB * KIB * KIB), t.size_gib)
    };
    let text = format!("{value:.1}");
    let text = text.strip_suffix(".0").unwrap_or(&text);
    format!("{text} {unit}")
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
    status_data_in(state, snapshot, &backup_dir())
}

/// `status_data` with an explicit archive directory, so tests never mutate the
/// process environment. Production passes [`backup_dir`].
pub(super) fn status_data_in(
    state: &AppState,
    snapshot: &Snapshot,
    backup_dir: &Path,
) -> StatusData {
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
    let backup = latest_backup(backup_dir);
    let last_backup_at = backup.map(|info| info.taken_at);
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
        last_backup_at,
        last_backup_size: backup.map(|info| info.size),
        backup_stale: backup_stale(now, last_backup_at),
        refresh: last_refresh_run(&state.db),
    }
}

/// Two minutes of clock/commit skew is treated as caught up.
const REPLICA_SYNC_TOLERANCE_S: i64 = 2 * 60;
const SECONDS_PER_HOUR: i64 = 3_600;
const SECONDS_PER_DAY: i64 = 86_400;

/// Localized phrase for a measured lag: synced within tolerance, otherwise
/// "behind ..." with counted minutes/hours/days.
pub(super) fn replica_lag_phrase(lag_s: i64, t: &Messages) -> String {
    if lag_s <= REPLICA_SYNC_TOLERANCE_S {
        return t.replica_synced.into();
    }
    let behind = t.replica_behind;
    if lag_s < SECONDS_PER_HOUR {
        return format!("{behind} {}", minutes_phrase(lag_s / 60, t));
    }
    if lag_s < SECONDS_PER_DAY {
        let hours = lag_s / SECONDS_PER_HOUR;
        let minutes = (lag_s % SECONDS_PER_HOUR) / 60;
        let hours = hours_phrase(hours, t);
        return match minutes {
            0 => format!("{behind} {hours}"),
            _ => format!(
                "{behind} {}",
                join_lag_parts(hours, minutes_phrase(minutes, t), t)
            ),
        };
    }
    let days = lag_s / SECONDS_PER_DAY;
    let hours = (lag_s % SECONDS_PER_DAY) / SECONDS_PER_HOUR;
    let days = days_phrase(days, t);
    match hours {
        0 => format!("{behind} {days}"),
        _ => format!(
            "{behind} {}",
            join_lag_parts(days, hours_phrase(hours, t), t)
        ),
    }
}

fn join_lag_parts(left: String, right: String, t: &Messages) -> String {
    match t.locale {
        crate::i18n::Locale::Ar => format!("{left} و{right}"),
        crate::i18n::Locale::Fr => format!("{left} et {right}"),
        _ => format!("{left} and {right}"),
    }
}

pub(super) fn replica_lag_label(lag_s: Option<i64>, t: &Messages) -> String {
    match lag_s {
        None => "—".into(),
        Some(lag) => replica_lag_phrase(lag, t),
    }
}

fn minutes_phrase(value: i64, t: &Messages) -> String {
    crate::i18n::count(t.locale, value, t.minute_forms)
}

fn hours_phrase(value: i64, t: &Messages) -> String {
    crate::i18n::count(t.locale, value, t.hour_forms)
}

fn days_phrase(value: i64, t: &Messages) -> String {
    crate::i18n::count(t.locale, value, t.day_forms)
}

/// Localized duration from seconds up.
pub(super) fn human_seconds(seconds: i64, t: &Messages) -> String {
    let seconds = seconds.max(0);
    if seconds < 60 {
        // seconds: reuse minute/hour/day style not available; show as minutes-less-than or raw seconds.
        return match t.locale {
            crate::i18n::Locale::Ar => match seconds {
                0 => "0 ثانية".into(),
                1 => "ثانية واحدة".into(),
                2 => "ثانيتان".into(),
                3..=10 => format!("{} ثوانٍ", crate::time::format_num(seconds)),
                _ => format!("{} ثانية", crate::time::format_num(seconds)),
            },
            crate::i18n::Locale::Fr => match seconds {
                1 => "1 seconde".into(),
                _ => format!("{} secondes", crate::time::format_num(seconds)),
            },
            crate::i18n::Locale::De => match seconds {
                1 => "1 Sekunde".into(),
                _ => format!("{} Sekunden", crate::time::format_num(seconds)),
            },
            crate::i18n::Locale::En => match seconds {
                1 => "1 second".into(),
                _ => format!("{} seconds", crate::time::format_num(seconds)),
            },
        };
    }
    let minutes = seconds / 60;
    if minutes < 60 {
        return crate::i18n::count(t.locale, minutes, t.minute_forms);
    }
    let hours = minutes / 60;
    if hours < 24 {
        return crate::i18n::count(t.locale, hours, t.hour_forms);
    }
    crate::i18n::count(t.locale, hours / 24, t.day_forms)
}

pub(super) fn refresh_label(status: &str, t: &Messages) -> String {
    match status {
        "ok" => t.refresh_status_ok.into(),
        "error" => t.refresh_status_error.into(),
        other => other.to_string(),
    }
}

impl StatusView {
    fn new(data: &StatusData, t: &Messages) -> Self {
        let refresh = data.refresh.as_ref();
        let (chip_text, chip_class) = if !data.has_snapshot {
            (t.status_chip_waiting.to_string(), "wait")
        } else if data.stale {
            (t.status_chip_stale.to_string(), "stale")
        } else {
            (t.status_chip_fresh.to_string(), "fresh")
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
            age: data
                .age_s
                .map(|s| human_seconds(s, t))
                .unwrap_or_else(|| "—".into()),
            generated: data
                .generated_at
                .map(time::format_iso)
                .unwrap_or_else(|| "—".into()),
            latest_revision: data
                .latest_revision_at
                .map(time::format_iso)
                .unwrap_or_else(|| "—".into()),
            replica_lag: replica_lag_label(data.replica_lag_s, t),
            articles: count(data.articles_total),
            participants: count(data.participants_total),
            schema_version: data.schema_version.clone().unwrap_or_else(|| "—".into()),
            last_backup_at: data
                .last_backup_at
                .map(time::format_iso)
                .unwrap_or_else(|| t.no_backup_yet.into()),
            last_backup_size: data
                .last_backup_size
                .map(|bytes| human_size(bytes, t))
                .unwrap_or_else(|| "—".into()),
            backup_state_text: if data.backup_stale {
                t.backup_needs.into()
            } else {
                t.backup_fresh.into()
            },
            backup_state_class: if data.backup_stale { "error" } else { "ok" },
            refresh_status: refresh
                .map(|run| refresh_label(&run.status, t))
                .unwrap_or_else(|| t.no_refresh_record.into()),
            refresh_status_class: refresh
                .map(|run| if run.status == "ok" { "ok" } else { "error" })
                .unwrap_or("none"),
            refresh_time: refresh
                .and_then(|run| run.finished_at)
                .map(time::format_iso)
                .unwrap_or_else(|| "—".into()),
            refresh_duration: refresh
                .and_then(|run| run.duration_s)
                .map(|s| human_seconds(s, t))
                .unwrap_or_else(|| "—".into()),
        }
    }
}

/// Canonical origin for the crawl surface; the site is served from this host.
pub(super) const SITE_ORIGIN: &str = "https://quarry-documentation.toolforge.org";

/// Public pages that belong in the sitemap, in document order. API, export,
/// health and 404 routes are excluded: they are not indexable documents.
pub(super) const SITEMAP_PATHS: [&str; 8] = [
    "/",
    "/overview",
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
    headers: axum::http::HeaderMap,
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
    let lang = super::query_lang(&uri);
    let (locale, set_cookie) = resolve_request_locale(lang.as_deref(), &headers);
    let t = i18n::messages(locale);
    let snapshot = state.cache.get();
    let template = NotFoundTemplate {
        css: include_str!("../../static/app.css"),
        live_reload: cfg!(debug_assertions),
        content: page_content(&snapshot, t, locale),
        meta: meta_status(&snapshot, t),
        active_tab: "",
        path: display_path(path),
        lang_code: locale.code(),
        lang_dir: locale.dir(),
        lang_switcher: i18n::lang_options(locale, uri.path(), uri.query()),
        t,
    };
    let mut response = (StatusCode::NOT_FOUND, template).into_response();
    attach_lang_cookie(&mut response, locale, set_cookie);
    if head {
        *response.body_mut() = axum::body::Body::empty();
    }
    response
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

pub(super) async fn status_page(
    State(state): State<AppState>,
    OriginalUri(uri): OriginalUri,
    headers: axum::http::HeaderMap,
    axum::extract::Query(query): axum::extract::Query<super::PageQuery>,
) -> Response {
    let (locale, set_cookie) = resolve_request_locale(query.lang.as_deref(), &headers);
    let t = i18n::messages(locale);
    let snapshot = state.cache.get();
    let task_state = state.clone();
    let task_snapshot = snapshot.clone();
    let status = tokio::task::spawn_blocking(move || status_data(&task_state, &task_snapshot))
        .await
        .unwrap_or_else(|error| {
            tracing::error!(%error, "status task failed");
            status_data(&state, &snapshot)
        });
    let template = StatusTemplate {
        css: include_str!("../../static/app.css"),
        live_reload: cfg!(debug_assertions),
        content: page_content(&snapshot, t, locale),
        meta: meta_status(&snapshot, t),
        active_tab: "",
        status: StatusView::new(&status, t),
        lang_code: locale.code(),
        lang_dir: locale.dir(),
        lang_switcher: i18n::lang_options(locale, uri.path(), uri.query()),
        t,
    };
    let mut response = template.into_response();
    attach_lang_cookie(&mut response, locale, set_cookie);
    response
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
        let t = crate::i18n::messages(crate::i18n::Locale::Ar);
        assert_eq!(replica_lag_label(None, t), "—");
        assert_eq!(replica_lag_label(Some(0), t), "متزامن");
        assert_eq!(replica_lag_label(Some(120), t), "متزامن");
        assert_eq!(replica_lag_label(Some(121), t), "متأخر دقيقتان");
        assert_eq!(replica_lag_label(Some(59 * 60), t), "متأخر 59 دقيقة");
        assert_eq!(replica_lag_label(Some(59 * 60 + 59), t), "متأخر 59 دقيقة");
        // 60 minutes: hours tier with a zero-minute remainder dropped.
        assert_eq!(replica_lag_label(Some(60 * 60), t), "متأخر ساعة واحدة");
        assert_eq!(
            replica_lag_label(Some(60 * 60 + 60), t),
            "متأخر ساعة واحدة ودقيقة واحدة"
        );
        assert_eq!(replica_lag_label(Some(2 * 60 * 60), t), "متأخر ساعتان");
        assert_eq!(replica_lag_label(Some(23 * 3600), t), "متأخر 23 ساعة");
        assert_eq!(
            replica_lag_label(Some(23 * 3600 + 59 * 60), t),
            "متأخر 23 ساعة و59 دقيقة"
        );
        // 24 hours: days tier with a zero-hour remainder dropped.
        assert_eq!(replica_lag_label(Some(24 * 3600), t), "متأخر يوم واحد");
        assert_eq!(
            replica_lag_label(Some(24 * 3600 + 3600), t),
            "متأخر يوم واحد وساعة واحدة"
        );
        assert_eq!(replica_lag_label(Some(3 * 86400), t), "متأخر 3 أيام");
        assert_eq!(replica_lag_label(Some(2 * 86400), t), "متأخر يومان");
        assert_eq!(
            replica_lag_label(Some(2 * 86400 + 2 * 3600), t),
            "متأخر يومان وساعتان"
        );
        assert_eq!(replica_lag_label(Some(11 * 86400), t), "متأخر 11 يومًا");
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

#[cfg(test)]
mod status_backup_tests {
    use super::*;
    use crate::db::Db;
    use crate::web::SnapshotCache;

    fn state() -> AppState {
        let db = Db::in_memory().unwrap();
        let cache = SnapshotCache::new(&db);
        AppState { db, cache }
    }

    fn write_backup(dir: &Path, stamp: &str, bytes: usize) -> PathBuf {
        fs::create_dir_all(dir).unwrap();
        let path = dir.join(format!("{BACKUP_PREFIX}{stamp}{BACKUP_SUFFIX}"));
        fs::write(&path, vec![b'x'; bytes]).unwrap();
        path
    }

    /// Archive name for a UTC instant, matching `src/backup.rs`.
    fn backup_stamp(ts: i64) -> String {
        let digits = time::format_mw(ts);
        format!("{}T{}Z", &digits[..8], &digits[8..])
    }

    fn render_status(state: &AppState, backup_dir: &Path) -> String {
        let snapshot = state.cache.get();
        let data = status_data_in(state, &snapshot, backup_dir);
        let locale = crate::i18n::Locale::Ar;
        let t = crate::i18n::messages(locale);
        StatusTemplate {
            css: "",
            live_reload: false,
            content: page_content(&snapshot, t, locale),
            meta: meta_status(&snapshot, t),
            active_tab: "",
            status: StatusView::new(&data, t),
            lang_code: locale.code(),
            lang_dir: locale.dir(),
            lang_switcher: crate::i18n::lang_options(locale, "/status", None),
            t,
        }
        .render()
        .unwrap()
    }

    #[test]
    fn latest_backup_picks_the_newest_name_and_reports_its_size() {
        let dir = tempfile::tempdir().unwrap();
        let backups = dir.path().join("backups");
        write_backup(&backups, "20260101T030000Z", 5);
        write_backup(&backups, "20260301T030000Z", 11);
        write_backup(&backups, "20260201T030000Z", 7);
        // Junk must never shadow a valid archive.
        fs::write(backups.join("notes.txt"), b"x").unwrap();
        fs::write(backups.join("kwwiki-not-a-stamp.sqlite3"), b"x").unwrap();
        fs::write(backups.join("kwwiki-20260401T030000Z.sqlite3.tmp"), b"x").unwrap();
        fs::create_dir(backups.join("kwwiki-20260501T030000Z.sqlite3")).unwrap();

        let info = latest_backup(&backups).unwrap();
        assert_eq!(info.taken_at, 1_772_334_000); // 2026-03-01T03:00:00Z
        assert_eq!(info.size, 11);
    }

    #[test]
    fn latest_backup_is_none_for_missing_empty_and_junk_directories() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(latest_backup(&dir.path().join("missing")), None);
        assert_eq!(latest_backup(dir.path()), None);

        fs::write(dir.path().join("kwwiki-20260101T030000Z.db"), b"x").unwrap();
        fs::write(dir.path().join("kwwiki-bogus.sqlite3"), b"x").unwrap();
        assert_eq!(latest_backup(dir.path()), None);
    }

    #[test]
    fn backup_stale_covers_fresh_boundary_old_and_missing() {
        let now = 1_800_000_000;
        let hour = 3_600;
        // 25 h 59 m: inside the daily job's window plus grace.
        assert!(!backup_stale(now, Some(now - (25 * hour + 59 * 60))));
        // Exactly 26 h is still fresh; only strictly older is stale.
        assert!(!backup_stale(now, Some(now - 26 * hour)));
        assert!(backup_stale(now, Some(now - 26 * hour - 1)));
        assert!(backup_stale(now, Some(now - 72 * hour)));
        assert!(backup_stale(now, None));
        // A future-dated name (clock skew) is never stale.
        assert!(!backup_stale(now, Some(now + 60)));
    }

    #[test]
    fn human_size_switches_units_and_trims_whole_decimals() {
        let t = crate::i18n::messages(crate::i18n::Locale::Ar);
        assert_eq!(human_size(0, t), "0 بايت");
        assert_eq!(human_size(512, t), "512 بايت");
        assert_eq!(human_size(1_024, t), "1 ك.ب");
        assert_eq!(human_size(2_048, t), "2 ك.ب");
        assert_eq!(human_size(1_153_434, t), "1.1 م.ب");
        assert_eq!(human_size(1_048_576, t), "1 م.ب");
        assert_eq!(human_size(1_610_612_736, t), "1.5 ج.ب");
    }

    #[test]
    fn status_data_exposes_the_backup_fields_and_their_empty_state() {
        let dir = tempfile::tempdir().unwrap();
        let backups = dir.path().join("backups");
        write_backup(&backups, "20260301T030000Z", 1_153_434);

        let state = state();
        let snapshot = state.cache.get();
        let json = status_data_in(&state, &snapshot, &backups).json();
        assert_eq!(json["last_backup_at"].as_i64(), Some(1_772_334_000));
        assert_eq!(json["last_backup_size"].as_u64(), Some(1_153_434));
        // 2026-03-01 is far older than the 26-hour window.
        assert_eq!(json["backup_stale"].as_bool(), Some(true));

        let empty = status_data_in(&state, &snapshot, &dir.path().join("missing")).json();
        assert!(empty["last_backup_at"].is_null());
        assert!(empty["last_backup_size"].is_null());
        assert_eq!(empty["backup_stale"].as_bool(), Some(true));
    }

    #[test]
    fn status_data_flags_a_fresh_backup_as_current() {
        let dir = tempfile::tempdir().unwrap();
        let backups = dir.path().join("backups");
        write_backup(&backups, &backup_stamp(time::now()), 8);

        let state = state();
        let snapshot = state.cache.get();
        let json = status_data_in(&state, &snapshot, &backups).json();
        assert_eq!(json["backup_stale"].as_bool(), Some(false));
        assert!(json["last_backup_at"].as_i64().is_some());
    }

    #[test]
    fn status_page_renders_the_backup_card_with_time_and_size() {
        let dir = tempfile::tempdir().unwrap();
        let backups = dir.path().join("backups");
        write_backup(&backups, "20260301T030000Z", 1_153_434);

        let html = render_status(&state(), &backups);
        assert!(html.contains("<h3>آخر نسخة احتياطية</h3>"));
        assert!(html.contains("id=\"status-backup-state\">تحتاج نسخة<"));
        assert!(html.contains("id=\"status-backup-at\">2026-03-01T03:00:00Z<"));
        assert!(html.contains("id=\"status-backup-size\">1.1 م.ب<"));
    }

    #[test]
    fn status_page_marks_a_fresh_backup_as_current() {
        let dir = tempfile::tempdir().unwrap();
        let backups = dir.path().join("backups");
        write_backup(&backups, &backup_stamp(time::now()), 1_153_434);

        let html = render_status(&state(), &backups);
        assert!(html.contains("id=\"status-backup-state\">حديثة<"));
        assert!(html.contains("class=\"status-badge ok\" id=\"status-backup-state\""));
        assert!(html.contains("id=\"status-backup-size\">1.1 م.ب<"));
    }

    #[test]
    fn status_page_renders_the_backup_empty_state() {
        let dir = tempfile::tempdir().unwrap();
        let html = render_status(&state(), &dir.path().join("missing"));
        assert!(html.contains("id=\"status-backup-state\">تحتاج نسخة<"));
        assert!(html.contains("id=\"status-backup-at\">لا توجد نسخة بعد<"));
        assert!(html.contains("id=\"status-backup-size\">—<"));
    }
}
