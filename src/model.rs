//! Shared data model for the refresh worker and the web server.
//!
//! The refresh worker turns replica/API data into one immutable `Snapshot`.
//! Pages and JSON endpoints read that snapshot, so a request never runs the
//! expensive wiki queries.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};

use crate::content::{self, HomeContent, Stat};
use crate::time;

pub const COMPETITION_START: i64 = 1_796_860_800; // 2026-12-10T00:00:00Z
pub const COMPETITION_END: i64 = 1_801_353_599; // 2027-01-30T23:59:59Z

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Participant {
    pub name: String,
    pub status: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct UserMeta {
    pub registered: String,
    pub editcount: i64,
    pub groups: Vec<String>,
}

/// Selectable activity window shared by the home, article and monitoring
/// surfaces. Each surface keeps its own default when `?range=` is absent:
/// the home page keeps today's numbers, the article list keeps everything
/// (the snapshot's competition window), and the monitor keeps its fixed
/// rolling columns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RangeKey {
    Hour1,
    Hour6,
    Day1,
    Day3,
    Yesterday,
    Week1,
    Month1,
    All,
}

impl RangeKey {
    /// Parse a `?range=` value. `None` means "keep the surface default": the
    /// value is absent, blank, `today`, or not one of the documented keys, so
    /// a malformed link can never produce an empty or surprising window.
    pub fn parse(raw: Option<&str>) -> Option<Self> {
        match raw.map(str::trim) {
            Some("1h") => Some(Self::Hour1),
            Some("6h") => Some(Self::Hour6),
            Some("1d") => Some(Self::Day1),
            Some("3d") => Some(Self::Day3),
            Some("yesterday") => Some(Self::Yesterday),
            Some("1w") => Some(Self::Week1),
            Some("1m") => Some(Self::Month1),
            Some("all") => Some(Self::All),
            _ => None,
        }
    }

    /// The canonical spelling used in links and JSON.
    pub fn key(self) -> &'static str {
        match self {
            Self::Hour1 => "1h",
            Self::Hour6 => "6h",
            Self::Day1 => "1d",
            Self::Day3 => "3d",
            Self::Yesterday => "yesterday",
            Self::Week1 => "1w",
            Self::Month1 => "1m",
            Self::All => "all",
        }
    }

    /// Inclusive UTC bounds. Rolling windows end at `now`; `yesterday` is the
    /// previous UTC calendar day; `all` starts at `first_ts` (the first stored
    /// event) and an empty store collapses to `now`.
    pub fn bounds(self, now: i64, first_ts: Option<i64>) -> (i64, i64) {
        let today = time::midnight(now);
        match self {
            Self::Hour1 => (now - 3_600, now),
            Self::Hour6 => (now - 6 * 3_600, now),
            Self::Day1 => (now - 86_400, now),
            Self::Day3 => (now - 3 * 86_400, now),
            Self::Week1 => (now - 7 * 86_400, now),
            Self::Month1 => (now - 30 * 86_400, now),
            Self::Yesterday => (today - 86_400, today - 1),
            Self::All => (first_ts.unwrap_or(now), now),
        }
    }
}

/// Window totals for one activity range.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct RangeTotals {
    pub edits: i64,
    pub articles: i64,
    pub bytes: i64,
    pub net: i64,
}

/// One participant's activity inside a range. `articles` counts creations,
/// which are also edits; `bytes` sums positive growth only, `net` is signed.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct RangeUser {
    pub name: String,
    pub edits: i64,
    pub articles: i64,
    pub bytes: i64,
    pub net: i64,
}

/// Per-user rows plus their sums for one range.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct RangeActivity {
    pub totals: RangeTotals,
    pub users: Vec<RangeUser>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Event {
    pub rev_id: i64,
    pub user: String,
    pub ts: i64,
    pub page_id: i64,
    pub title: String,
    pub parent_id: i64,
    pub size: i64,
    pub prev_size: i64,
    pub delta: i64,
    pub creation: bool,
    pub minor: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct UserRow {
    pub name: String,
    pub status: String,
    pub group: String,
    pub registered: String,
    pub editcount: i64,
    pub bot: bool,
    pub admin: bool,
    pub reviewer: bool,
    /// Raw MediaWiki groups from `usprop=groups`, e.g. `sysop`, `autoconfirmed`.
    #[serde(default)]
    pub wiki_groups: Vec<String>,

    pub edits_total: i64,
    pub articles_total: i64,
    pub bytes_total: i64,
    pub net_total: i64,

    pub edits_today: i64,
    pub articles_today: i64,
    pub bytes_today: i64,
    pub net_today: i64,
    pub edits_yesterday: i64,
    pub articles_yesterday: i64,
    pub bytes_yesterday: i64,
    pub net_yesterday: i64,

    pub edits_1h: i64,
    pub edits_6h: i64,
    pub edits_24h: i64,
    /// Rolling 72-hour edit count used by the monitor's window columns.
    #[serde(default)]
    pub edits_72h: i64,
    pub edits_7d: i64,
    pub edits_prev_24h: i64,
    pub articles_1h: i64,
    pub articles_6h: i64,
    pub articles_24h: i64,
    pub articles_7d: i64,

    pub first_ts: Option<i64>,
    pub last_ts: Option<i64>,
    pub avg_gap_s: Option<i64>,
    pub avg_article_gap_s: Option<i64>,
    pub moving_7d: f64,
    pub change_24h: i64,
    pub share_24h: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ArticleMeta {
    pub refs: Option<i64>,
    pub langlinks: Option<i64>,
    pub images: Option<i64>,
    pub categories: Option<i64>,
    pub infobox: Option<bool>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ArticleRow {
    pub page_id: i64,
    pub title: String,
    pub creator: String,
    pub created_ts: i64,
    pub created: String,
    pub bytes: i64,
    pub edits: i64,
    pub refs: Option<i64>,
    #[serde(default)]
    pub langlinks: Option<i64>,
    #[serde(default)]
    pub images: Option<i64>,
    #[serde(default)]
    pub categories: Option<i64>,
    #[serde(default)]
    pub infobox: Option<bool>,
    /// Seconds since the same creator's previous article creation, if any.
    #[serde(default)]
    pub prev_gap_s: Option<i64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DailyRow {
    pub day: String,
    pub edits: i64,
    pub articles: i64,
    pub editors: i64,
    pub bytes: i64,
}

/// One UTC hour of stored activity, used by the home hourly chart.
///
/// `t` is the hour start in Unix seconds. `articles` counts new-page
/// creations, which are also counted in `edits` (a creation is an edit).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct HourRow {
    pub t: i64,
    pub edits: i64,
    pub articles: i64,
    pub editors: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GroupRow {
    pub key: String,
    pub name: String,
    pub today: i64,
    pub yesterday: i64,
    pub pct: i64,
    pub articles_today: i64,
    pub members: i64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Snapshot {
    pub generated_at: i64,
    pub source: String,
    pub window_start: i64,
    pub window_end: i64,
    pub participants_total: usize,
    pub accepted_total: usize,
    pub new_total: usize,
    pub users: Vec<UserRow>,
    pub articles: Vec<ArticleRow>,
    pub daily: Vec<DailyRow>,
    pub groups: Vec<GroupRow>,
}

impl Snapshot {
    pub fn is_live(&self) -> bool {
        !self.source.is_empty() && self.source != "demo"
    }

    pub fn top(&self, by: impl Fn(&UserRow) -> i64) -> Option<&UserRow> {
        self.users.iter().max_by_key(|row| by(row))
    }

    pub fn home_content(&self) -> HomeContent {
        let mut content = content::home();
        if self.users.is_empty() {
            return content;
        }
        content.updated_at = time::format_iso(self.generated_at);
        content.source = self.source.clone();

        let total_edits: i64 = self.users.iter().map(|u| u.edits_total).sum();
        let total_articles: i64 = self.users.iter().map(|u| u.articles_total).sum();
        let today_edits: i64 = self.users.iter().map(|u| u.edits_today).sum();
        let today_articles: i64 = self.users.iter().map(|u| u.articles_today).sum();
        let yesterday_edits: i64 = self.users.iter().map(|u| u.edits_yesterday).sum();
        let yesterday_articles: i64 = self.users.iter().map(|u| u.articles_yesterday).sum();
        let active_today = self.users.iter().filter(|u| u.edits_today > 0).count();
        let active_yesterday = self.users.iter().filter(|u| u.edits_yesterday > 0).count();
        let top_editor = self.top(|u| u.edits_total);
        let top_creator = self.top(|u| u.articles_total);
        let top_editor_today = self.top(|u| u.edits_today);
        let top_creator_today = self.top(|u| u.articles_today);
        let least = self.users.iter().min_by_key(|u| u.edits_total);
        let least_today = self
            .users
            .iter()
            .filter(|u| u.edits_today > 0)
            .min_by_key(|u| u.edits_today);
        let remaining_days = ((COMPETITION_END - self.generated_at).max(0) + 86_399) / 86_400;

        let set_stat = |stats: &mut Vec<Stat>, index: usize, value: String, note: String| {
            if let Some(stat) = stats.get_mut(index) {
                stat.value = value;
                stat.note = note;
            }
        };

        set_stat(
            &mut content.stats,
            0,
            time::format_num(self.participants_total as i64),
            format!(
                "{} + {}",
                arabic_count(
                    self.accepted_total as i64,
                    "مقبول واحد",
                    "مقبولان",
                    "مقبولين",
                    "مقبولًا"
                ),
                arabic_count(
                    self.new_total as i64,
                    "مشارك جديد",
                    "مشاركان جديدان",
                    "مشاركين جدد",
                    "مشاركًا جديدًا"
                )
            ),
        );
        set_stat(
            &mut content.stats,
            1,
            time::format_num(total_articles),
            "خلال فترة المسابقة".into(),
        );
        set_stat(
            &mut content.stats,
            2,
            time::format_num(total_edits),
            "مجموع تعديلات المشاركين".into(),
        );
        set_stat(
            &mut content.stats,
            3,
            time::format_num(today_articles),
            "منذ بداية اليوم (UTC)".into(),
        );
        set_stat(
            &mut content.stats,
            4,
            name_or(top_editor),
            top_editor
                .map(|u| arabic_count(u.edits_total, "تعديل واحد", "تعديلان", "تعديلات", "تعديلًا"))
                .unwrap_or_else(|| "لا تعديلات".into()),
        );
        set_stat(
            &mut content.stats,
            5,
            name_or(top_creator),
            top_creator
                .map(|u| arabic_count(u.articles_total, "مقالة واحدة", "مقالتان", "مقالات", "مقالة"))
                .unwrap_or_else(|| "لا مقالات".into()),
        );
        set_stat(
            &mut content.stats,
            6,
            name_or(least),
            least.map(least_note).unwrap_or_else(|| "لا مشاركين".into()),
        );
        set_stat(
            &mut content.stats,
            7,
            arabic_count(remaining_days, "يوم واحد", "يومان", "أيام", "يومًا"),
            "حتى 30 يناير 2027".into(),
        );

        set_stat(
            &mut content.today_stats,
            0,
            time::format_num(active_today as i64),
            format!(
                "من أصل {}",
                arabic_count(
                    self.participants_total as i64,
                    "مشارك واحد",
                    "مشاركان",
                    "مشاركين",
                    "مشاركًا"
                )
            ),
        );
        set_stat(
            &mut content.today_stats,
            1,
            time::format_num(today_articles),
            "منذ بداية اليوم (UTC)".into(),
        );
        set_stat(
            &mut content.today_stats,
            2,
            time::format_num(today_edits),
            "منذ بداية اليوم (UTC)".into(),
        );
        set_stat(
            &mut content.today_stats,
            3,
            name_or(top_editor_today),
            top_editor_today
                .map(|u| arabic_count(u.edits_today, "تعديل واحد", "تعديلان", "تعديلات", "تعديلًا"))
                .unwrap_or_else(|| "لا تعديلات".into()),
        );
        set_stat(
            &mut content.today_stats,
            4,
            name_or(top_creator_today),
            top_creator_today
                .map(|u| arabic_count(u.articles_today, "مقالة واحدة", "مقالتان", "مقالات", "مقالة"))
                .unwrap_or_else(|| "لا مقالات".into()),
        );
        set_stat(
            &mut content.today_stats,
            5,
            name_or(least_today),
            least_today
                .map(|u| arabic_count(u.edits_today, "تعديل واحد", "تعديلان", "تعديلات", "تعديلًا"))
                .unwrap_or_else(|| "لا نشاط اليوم".into()),
        );
        set_stat(
            &mut content.today_stats,
            6,
            arabic_count(remaining_days, "يوم واحد", "يومان", "أيام", "يومًا"),
            "حتى 30 يناير 2027".into(),
        );

        let edits_change = pct(today_edits, yesterday_edits);
        let articles_change = pct(today_articles, yesterday_articles);
        let existing_today = (today_edits - today_articles).max(0);
        let existing_yesterday = (yesterday_edits - yesterday_articles).max(0);
        let existing_change = pct(existing_today, existing_yesterday);
        let editors_change = pct(active_today as i64, active_yesterday as i64);

        let cards = [
            (
                today_articles,
                articles_change,
                spark_values(&self.daily, |d| d.articles),
            ),
            (
                today_edits,
                edits_change,
                spark_values(&self.daily, |d| d.edits),
            ),
            (
                existing_today,
                existing_change,
                spark_values(&self.daily, |d| (d.edits - d.articles).max(0)),
            ),
            (
                active_today as i64,
                editors_change,
                spark_values(&self.daily, |d| d.editors),
            ),
        ];
        for (index, (value, change, spark)) in cards.into_iter().enumerate() {
            if let Some(card) = content.indices.get_mut(index) {
                card.value = time::format_num(value);
                card.change = change_text(change);
                card.dir = if change > 0 {
                    "up".into()
                } else if change < 0 {
                    "down".into()
                } else {
                    "flat".into()
                };
                card.spark = spark;
            }
        }
        content
    }
}

/// Arabic counted-noun agreement: 1 «تعديل واحد», 2 «تعديلان», 3–10
/// «3 تعديلات», 11 and above «11 تعديلًا». `one` and `two` are the full
/// singular/dual phrases; `few` and `many` follow the number.
fn arabic_count(value: i64, one: &str, two: &str, few: &str, many: &str) -> String {
    match value {
        1 => one.to_string(),
        2 => two.to_string(),
        3..=10 => format!("{} {few}", time::format_num(value)),
        _ => format!("{} {many}", time::format_num(value)),
    }
}

fn name_or(row: Option<&UserRow>) -> String {
    row.map(|u| u.name.clone()).unwrap_or_else(|| "—".into())
}

fn least_note(row: &UserRow) -> String {
    if row.edits_total == 0 {
        "لا تعديلات".into()
    } else {
        arabic_count(row.edits_total, "تعديل واحد", "تعديلان", "تعديلات", "تعديلًا")
    }
}

fn pct(today: i64, yesterday: i64) -> i64 {
    if yesterday == 0 {
        if today > 0 {
            100
        } else {
            0
        }
    } else {
        (((today - yesterday) as f64 / yesterday as f64) * 100.0).round() as i64
    }
}

fn change_text(change: i64) -> String {
    if change > 0 {
        format!("+{change}%")
    } else {
        format!("{change}%")
    }
}

fn spark_values(daily: &[DailyRow], pick: impl Fn(&DailyRow) -> i64) -> String {
    let mut values: Vec<i64> = daily.iter().rev().take(7).map(pick).collect();
    values.reverse();
    if values.len() < 2 {
        return "0,14 100,14".into();
    }
    let min = *values.iter().min().unwrap_or(&0);
    let max = *values.iter().max().unwrap_or(&0);
    let span = (values.len() - 1) as f64;
    values
        .iter()
        .enumerate()
        .map(|(i, value)| {
            let x = (i as f64 / span * 100.0).round() as i64;
            let y = if max == min {
                14
            } else {
                (24.0 - ((value - min) as f64 / (max - min) as f64) * 20.0).round() as i64
            };
            format!("{x},{y}")
        })
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn ui_group(status: &str, groups: &[String]) -> &'static str {
    if groups.iter().any(|g| g == "sysop") {
        "admin"
    } else if groups.iter().any(|g| {
        matches!(
            g.as_str(),
            "editor" | "reviewer" | "rollbacker" | "patroller"
        )
    }) {
        "reviewer"
    } else if status == "new" {
        "new"
    } else {
        "accepted"
    }
}

struct DayAccum {
    edits: i64,
    articles: i64,
    bytes: i64,
    editors: HashSet<String>,
}

/// MediaWiki group key -> Arabic label, in display precedence order.
const WIKI_GROUP_LABELS: &[(&str, &str)] = &[
    ("sysop", "إداريون"),
    ("bureaucrat", "بيروقراطيون"),
    ("interface-admin", "إداريو واجهة"),
    ("checkuser", "مدققو حسابات"),
    ("oversighter", "مخفون"),
    ("temporary-account-viewer", "مستخدمو حسابات مؤقتة"),
    ("abusefilter", "محررو مرشحات الإساءة"),
    ("reviewer", "مراجعون"),
    ("patroller", "خفراء"),
    ("autoreview", "مراجعون تلقائيون"),
    ("rollbacker", "مسترجعون"),
    ("filemover", "ناقلو ملفات"),
    ("extendedmover", "ناقلو صفحات"),
    ("uploader", "رافعو ملفات"),
    ("templateeditor", "محررو قوالب"),
    ("translationadmin", "إداريو ترجمة"),
    ("extendedconfirmed", "مؤكدون موسعون"),
    ("autoconfirmed", "مؤكدون تلقائيًا"),
    ("confirmed", "مؤكدون"),
    ("event-organizer", "منظمو فعاليات"),
    ("massmessage-sender", "مرسلوا رسائل جماعية"),
    ("ipblock-exempt", "معفون من حجب IP"),
    ("bot", "بوتات"),
    ("editor", "محررون"),
];

/// Groups every account holds implicitly; they are not membership and would
/// otherwise absorb the whole participant list.
const IMPLICIT_GROUPS: &[&str] = &["*", "user"];

#[derive(Default)]
struct WikiGroupAccum {
    members: i64,
    today: i64,
    yesterday: i64,
    articles_today: i64,
}

pub fn build_snapshot(
    now: i64,
    participants: &[Participant],
    meta: &HashMap<String, UserMeta>,
    events: &[Event],
    articles_meta: &HashMap<i64, ArticleMeta>,
) -> Snapshot {
    let start = COMPETITION_START;
    let end = now.min(COMPETITION_END);
    let today = time::midnight(now);
    let yesterday = today - 86_400;
    let mut by_user: HashMap<&str, Vec<&Event>> = HashMap::new();
    let mut by_page: HashMap<i64, Vec<&Event>> = HashMap::new();
    let mut days: BTreeMap<String, DayAccum> = BTreeMap::new();

    for event in events.iter().filter(|e| e.ts >= start && e.ts <= end) {
        by_user.entry(event.user.as_str()).or_default().push(event);
        by_page.entry(event.page_id).or_default().push(event);
        let entry = days.entry(time::day(event.ts)).or_insert_with(|| DayAccum {
            edits: 0,
            articles: 0,
            bytes: 0,
            editors: HashSet::new(),
        });
        entry.edits += 1;
        if event.creation {
            entry.articles += 1;
        }
        entry.bytes += event.delta.max(0);
        entry.editors.insert(event.user.clone());
    }

    let mut users = Vec::with_capacity(participants.len());
    for participant in participants {
        let user_events = by_user
            .get(participant.name.as_str())
            .cloned()
            .unwrap_or_default();
        let info = meta.get(&participant.name).cloned().unwrap_or_default();
        let group = ui_group(&participant.status, &info.groups).to_string();
        let bot = info.groups.iter().any(|g| g == "bot");
        let admin = info.groups.iter().any(|g| g == "sysop");
        let reviewer = group == "reviewer";

        let mut edits_total = 0;
        let mut articles_total = 0;
        let mut bytes_total = 0;
        let mut net_total = 0;
        let mut edits_today = 0;
        let mut articles_today = 0;
        let mut bytes_today = 0;
        let mut net_today = 0;
        let mut edits_yesterday = 0;
        let mut articles_yesterday = 0;
        let mut bytes_yesterday = 0;
        let mut net_yesterday = 0;
        let mut edits_1h = 0;
        let mut edits_6h = 0;
        let mut edits_24h = 0;
        let mut edits_72h = 0;
        let mut edits_7d = 0;
        let mut edits_prev_24h = 0;
        let mut articles_1h = 0;
        let mut articles_6h = 0;
        let mut articles_24h = 0;
        let mut articles_7d = 0;
        let mut timestamps = Vec::with_capacity(user_events.len());
        let mut creation_ts = Vec::new();

        for event in &user_events {
            let articles = i64::from(event.creation);
            let positive = event.delta.max(0);
            edits_total += 1;
            articles_total += articles;
            net_total += event.delta;
            bytes_total += positive;
            timestamps.push(event.ts);
            if event.creation {
                creation_ts.push(event.ts);
            }
            if event.ts >= today {
                edits_today += 1;
                articles_today += articles;
                net_today += event.delta;
                bytes_today += positive;
            } else if event.ts >= yesterday {
                edits_yesterday += 1;
                articles_yesterday += articles;
                net_yesterday += event.delta;
                bytes_yesterday += positive;
            }
            if event.ts >= now - 3_600 {
                edits_1h += 1;
                articles_1h += articles;
            }
            if event.ts >= now - 6 * 3_600 {
                edits_6h += 1;
                articles_6h += articles;
            }
            if event.ts >= now - 86_400 {
                edits_24h += 1;
                articles_24h += articles;
            } else if event.ts >= now - 2 * 86_400 {
                edits_prev_24h += 1;
            }
            if event.ts >= now - 72 * 3_600 {
                edits_72h += 1;
            }
            if event.ts >= now - 7 * 86_400 {
                edits_7d += 1;
                articles_7d += articles;
            }
        }

        timestamps.sort_unstable();
        creation_ts.sort_unstable();
        let change_24h = pct(edits_24h, edits_prev_24h);
        users.push(UserRow {
            name: participant.name.clone(),
            status: participant.status.clone(),
            group,
            registered: info.registered,
            editcount: info.editcount,
            bot,
            admin,
            reviewer,
            wiki_groups: info.groups.clone(),
            edits_total,
            articles_total,
            bytes_total,
            net_total,
            edits_today,
            articles_today,
            bytes_today,
            net_today,
            edits_yesterday,
            articles_yesterday,
            bytes_yesterday,
            net_yesterday,
            edits_1h,
            edits_6h,
            edits_24h,
            edits_72h,
            edits_7d,
            edits_prev_24h,
            articles_1h,
            articles_6h,
            articles_24h,
            articles_7d,
            first_ts: timestamps.first().copied(),
            last_ts: timestamps.last().copied(),
            avg_gap_s: average_gap(&timestamps),
            avg_article_gap_s: average_gap(&creation_ts),
            moving_7d: edits_7d as f64 / 7.0,
            change_24h,
            share_24h: 0,
        });
    }

    let total_24h: i64 = users.iter().map(|user| user.edits_24h).sum();
    for user in &mut users {
        user.share_24h = if total_24h > 0 {
            (user.edits_24h * 100 + total_24h / 2) / total_24h
        } else {
            0
        };
    }

    users.sort_by(|a, b| {
        b.edits_total
            .cmp(&a.edits_total)
            .then_with(|| a.name.cmp(&b.name))
    });

    // Per creator, in ascending creation order: the gap to the previous
    // creation. The first article of each creator has no gap.
    let mut creations: Vec<&Event> = events
        .iter()
        .filter(|event| event.creation && event.ts >= start && event.ts <= end)
        .collect();
    creations.sort_by_key(|event| (event.user.as_str(), event.ts, event.page_id));
    let mut prev_gap: HashMap<i64, Option<i64>> = HashMap::new();
    let mut previous: Option<(&str, i64)> = None;
    for event in creations {
        let gap = match previous {
            Some((user, ts)) if user == event.user => Some(event.ts - ts),
            _ => None,
        };
        prev_gap.insert(event.page_id, gap);
        previous = Some((event.user.as_str(), event.ts));
    }

    let mut articles: Vec<ArticleRow> = events
        .iter()
        .filter(|event| event.creation && event.ts >= start && event.ts <= end)
        .map(|event| {
            let meta = articles_meta.get(&event.page_id);
            ArticleRow {
                page_id: event.page_id,
                title: event.title.clone(),
                creator: event.user.clone(),
                created_ts: event.ts,
                created: time::day(event.ts),
                bytes: event.size.max(0),
                edits: by_page
                    .get(&event.page_id)
                    .map(|list| list.len() as i64)
                    .unwrap_or(1),
                refs: meta.and_then(|meta| meta.refs),
                langlinks: meta.and_then(|meta| meta.langlinks),
                images: meta.and_then(|meta| meta.images),
                categories: meta.and_then(|meta| meta.categories),
                infobox: meta.and_then(|meta| meta.infobox),
                prev_gap_s: prev_gap.get(&event.page_id).copied().flatten(),
            }
        })
        .collect();
    articles.sort_by(|a, b| {
        b.created_ts
            .cmp(&a.created_ts)
            .then_with(|| a.title.cmp(&b.title))
    });

    let mut daily: Vec<DailyRow> = Vec::new();
    let first_day = time::days_from_civil(2026, 12, 10);
    let last_day = now.div_euclid(86_400);
    for offset in first_day..=last_day {
        let day = time::day(offset * 86_400);
        let entry = days.remove(&day);
        daily.push(DailyRow {
            day,
            edits: entry.as_ref().map(|d| d.edits).unwrap_or(0),
            articles: entry.as_ref().map(|d| d.articles).unwrap_or(0),
            editors: entry.as_ref().map(|d| d.editors.len() as i64).unwrap_or(0),
            bytes: entry.as_ref().map(|d| d.bytes).unwrap_or(0),
        });
    }

    // The UI is Arabic-only: a MediaWiki group with no label in
    // WIKI_GROUP_LABELS is dropped rather than shown under its English API key.
    let mut wiki_group_accum: HashMap<&str, WikiGroupAccum> = HashMap::new();
    for user in &users {
        for group in &user.wiki_groups {
            if IMPLICIT_GROUPS.contains(&group.as_str())
                || !WIKI_GROUP_LABELS
                    .iter()
                    .any(|(key, _)| *key == group.as_str())
            {
                continue;
            }
            let entry = wiki_group_accum.entry(group.as_str()).or_default();
            entry.members += 1;
            entry.today += user.edits_today;
            entry.yesterday += user.edits_yesterday;
            entry.articles_today += user.articles_today;
        }
    }

    // Known groups, in precedence order.
    let mut groups = Vec::new();
    for (key, name) in WIKI_GROUP_LABELS {
        if let Some(accum) = wiki_group_accum.remove(*key) {
            groups.push(GroupRow {
                key: (*key).into(),
                name: (*name).into(),
                today: accum.today,
                yesterday: accum.yesterday,
                pct: pct(accum.today, accum.yesterday),
                articles_today: accum.articles_today,
                members: accum.members,
            });
        }
    }

    let accepted_total = participants.iter().filter(|p| p.status == "مقبول").count();
    let new_total = participants.len().saturating_sub(accepted_total);

    Snapshot {
        generated_at: now,
        source: String::new(),
        window_start: start,
        window_end: end,
        participants_total: participants.len(),
        accepted_total,
        new_total,
        users,
        articles,
        daily,
        groups,
    }
}

fn average_gap(timestamps: &[i64]) -> Option<i64> {
    if timestamps.len() < 2 {
        return None;
    }
    let mut total = 0_i64;
    for pair in timestamps.windows(2) {
        total += pair[1] - pair[0];
    }
    Some(total / (timestamps.len() as i64 - 1))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(rev_id: i64, user: &str, ts: i64, page_id: i64, creation: bool) -> Event {
        Event {
            rev_id,
            user: user.into(),
            ts,
            page_id,
            title: format!("article-{page_id}"),
            parent_id: if creation { 0 } else { rev_id - 1 },
            size: 5_000,
            prev_size: 0,
            delta: 5_000,
            creation,
            minor: false,
        }
    }

    #[test]
    fn builds_user_windows_and_articles() {
        let now = 1_796_860_800 + 2 * 86_400 + 3_600;
        let participants = vec![
            Participant {
                name: "Alpha".into(),
                status: "مقبول".into(),
            },
            Participant {
                name: "Beta".into(),
                status: "جديد".into(),
            },
        ];
        let events = vec![
            event(1, "Alpha", now - 7_200, 10, true),
            event(2, "Alpha", now - 600, 11, false),
            event(3, "Beta", now - 30, 12, true),
        ];
        let snapshot = build_snapshot(
            now,
            &participants,
            &HashMap::new(),
            &events,
            &HashMap::new(),
        );
        assert_eq!(snapshot.participants_total, 2);
        assert_eq!(snapshot.accepted_total, 1);
        assert_eq!(snapshot.new_total, 1);
        let alpha = snapshot.users.iter().find(|u| u.name == "Alpha").unwrap();
        assert_eq!(alpha.edits_total, 2);
        assert_eq!(alpha.articles_total, 1);
        assert_eq!(alpha.edits_1h, 1);
        assert_eq!(alpha.edits_today, 1);
        assert_eq!(alpha.articles_today, 0);
        assert_eq!(alpha.articles_yesterday, 1);
        assert_eq!(snapshot.articles.len(), 2);
        let today = snapshot.daily.last().unwrap();
        assert_eq!(today.edits, 2);
        assert_eq!(today.editors, 2);
    }

    #[test]
    fn counts_edits_in_the_72_hour_window() {
        let now = COMPETITION_START + 5 * 86_400;
        let participants = vec![Participant {
            name: "Alpha".into(),
            status: "مقبول".into(),
        }];
        let events = vec![
            event(1, "Alpha", now - 72 * 3_600, 10, false),
            event(2, "Alpha", now - 72 * 3_600 - 1, 11, false),
            event(3, "Alpha", now - 1, 12, false),
        ];
        let snapshot = build_snapshot(
            now,
            &participants,
            &HashMap::new(),
            &events,
            &HashMap::new(),
        );
        let alpha = &snapshot.users[0];
        // The window includes exactly 72 hours back; one second older is out.
        assert_eq!(alpha.edits_72h, 2);
        assert_eq!(alpha.edits_7d, 3);
    }

    #[test]
    fn copies_article_metadata_and_creation_gaps() {
        let now = COMPETITION_START + 5 * 86_400;
        let participants = vec![Participant {
            name: "Alpha".into(),
            status: "مقبول".into(),
        }];
        let events = vec![
            event(1, "Alpha", now - 3_600, 10, true),
            event(2, "Alpha", now - 1_800, 11, true),
            event(3, "Beta", now - 900, 12, true),
        ];
        let mut articles_meta = HashMap::new();
        articles_meta.insert(
            10,
            ArticleMeta {
                refs: Some(4),
                langlinks: Some(2),
                images: Some(5),
                categories: Some(6),
                infobox: Some(true),
            },
        );
        let snapshot = build_snapshot(now, &participants, &HashMap::new(), &events, &articles_meta);
        let row = |page_id: i64| {
            snapshot
                .articles
                .iter()
                .find(|article| article.page_id == page_id)
                .unwrap()
        };

        let first = row(10);
        assert_eq!(first.refs, Some(4));
        assert_eq!(first.langlinks, Some(2));
        assert_eq!(first.images, Some(5));
        assert_eq!(first.categories, Some(6));
        assert_eq!(first.infobox, Some(true));
        assert_eq!(first.prev_gap_s, None);

        let second = row(11);
        assert_eq!(second.prev_gap_s, Some(1_800));
        assert_eq!(second.refs, None);
        assert_eq!(second.infobox, None);

        // Another creator starts a new chain: no gap.
        assert_eq!(row(12).prev_gap_s, None);
    }

    #[test]
    fn pulse_groups_come_from_wiki_groups_not_contest_status() {
        let now = COMPETITION_START + 2 * 86_400 + 3_600;
        let participants = vec![
            Participant {
                name: "Alpha".into(),
                status: "مقبول".into(),
            },
            Participant {
                name: "Beta".into(),
                status: "جديد".into(),
            },
            Participant {
                name: "Gamma".into(),
                status: "مقبول".into(),
            },
            Participant {
                name: "Delta".into(),
                status: "جديد".into(),
            },
            Participant {
                name: "Epsilon".into(),
                status: "مقبول".into(),
            },
        ];
        let mut meta = HashMap::new();
        meta.insert(
            "Alpha".into(),
            UserMeta {
                groups: vec!["user".into(), "autoconfirmed".into(), "sysop".into()],
                ..Default::default()
            },
        );
        meta.insert(
            "Beta".into(),
            UserMeta {
                groups: vec!["user".into(), "autoconfirmed".into(), "rollbacker".into()],
                ..Default::default()
            },
        );
        meta.insert(
            "Gamma".into(),
            UserMeta {
                groups: vec!["user".into(), "*".into()],
                ..Default::default()
            },
        );
        meta.insert(
            "Delta".into(),
            UserMeta {
                groups: vec!["user".into(), "patroller".into()],
                ..Default::default()
            },
        );
        meta.insert(
            "Epsilon".into(),
            UserMeta {
                groups: vec![
                    "user".into(),
                    "abusefilter".into(),
                    "event-organizer".into(),
                    "extendedmover".into(),
                    "interface-admin".into(),
                    "temporary-account-viewer".into(),
                    "somefutureright".into(),
                ],
                ..Default::default()
            },
        );

        let events = vec![
            event(1, "Alpha", now - 60, 10, true),
            event(2, "Alpha", now - 120, 11, false),
            event(3, "Beta", now - 86_460, 12, true),
        ];
        let snapshot = build_snapshot(now, &participants, &meta, &events, &HashMap::new());

        let keys: Vec<&str> = snapshot
            .groups
            .iter()
            .map(|group| group.key.as_str())
            .collect();
        assert_eq!(
            keys,
            [
                "sysop",
                "interface-admin",
                "temporary-account-viewer",
                "abusefilter",
                "patroller",
                "rollbacker",
                "extendedmover",
                "autoconfirmed",
                "event-organizer",
            ]
        );

        let group = |key: &str| {
            snapshot
                .groups
                .iter()
                .find(|group| group.key == key)
                .unwrap()
        };

        let sysop = group("sysop");
        assert_eq!(sysop.name, "إداريون");
        assert_eq!(sysop.members, 1);
        assert_eq!(sysop.today, 2);
        assert_eq!(sysop.articles_today, 1);

        let rollbacker = group("rollbacker");
        assert_eq!(rollbacker.name, "مسترجعون");
        assert_eq!(rollbacker.today, 0);
        assert_eq!(rollbacker.yesterday, 1);
        assert_eq!(rollbacker.pct, -100);

        assert_eq!(group("interface-admin").name, "إداريو واجهة");
        assert_eq!(
            group("temporary-account-viewer").name,
            "مستخدمو حسابات مؤقتة"
        );
        assert_eq!(group("abusefilter").name, "محررو مرشحات الإساءة");
        assert_eq!(group("patroller").name, "خفراء");
        assert_eq!(group("extendedmover").name, "ناقلو صفحات");
        assert_eq!(group("event-organizer").name, "منظمو فعاليات");
        assert_eq!(group("autoconfirmed").members, 2);

        // Arabic-only UI: a group with no Arabic label is dropped, never
        // emitted with its English API key.
        assert!(snapshot
            .groups
            .iter()
            .all(|group| group.key != "somefutureright"));
        assert!(snapshot.groups.iter().all(|group| group
            .name
            .chars()
            .any(|c| ('\u{0600}'..='\u{06ff}').contains(&c))));

        for contest in ["accepted", "new", "admin", "reviewer"] {
            assert!(!keys.contains(&contest));
        }
        assert!(!keys.contains(&"user"));
        assert!(!keys.contains(&"*"));

        // The contest bucket used by filters and the monitor table is intact.
        let alpha = snapshot
            .users
            .iter()
            .find(|user| user.name == "Alpha")
            .unwrap();
        assert_eq!(alpha.group, "admin");
        assert!(alpha.wiki_groups.iter().any(|group| group == "sysop"));
    }

    #[test]
    fn unchanged_index_cards_are_flat() {
        let now = COMPETITION_START + 86_400 + 3_600;
        let participants = vec![Participant {
            name: "Alpha".into(),
            status: "مقبول".into(),
        }];
        let events = vec![
            event(1, "Alpha", COMPETITION_START + 43_200, 10, true),
            event(2, "Alpha", now - 1_800, 11, true),
        ];
        let snapshot = build_snapshot(
            now,
            &participants,
            &HashMap::new(),
            &events,
            &HashMap::new(),
        );
        let content = snapshot.home_content();
        assert_eq!(content.indices.len(), 4);
        for card in &content.indices {
            assert_eq!(card.change, "0%");
            assert_eq!(card.dir, "flat");
        }
    }

    #[test]
    fn home_content_uses_snapshot_numbers() {
        let now = 1_796_860_800 + 86_400 + 3_600;
        let participants = vec![Participant {
            name: "Alpha".into(),
            status: "مقبول".into(),
        }];
        let events = vec![event(1, "Alpha", now - 60, 10, true)];
        let snapshot = build_snapshot(
            now,
            &participants,
            &HashMap::new(),
            &events,
            &HashMap::new(),
        );
        let content = snapshot.home_content();
        assert_eq!(content.stats[0].value, "1");
        assert_eq!(content.stats[4].note, "تعديل واحد");
        assert_eq!(content.stats[5].note, "مقالة واحدة");
        assert!(content.today_stats[1].value.contains('1'));
        assert_eq!(content.indices.len(), 4);
        assert!(!content.updated_at.is_empty());
    }

    #[test]
    fn arabic_count_uses_number_agreement() {
        let edits = |n| arabic_count(n, "تعديل واحد", "تعديلان", "تعديلات", "تعديلًا");
        assert_eq!(edits(1), "تعديل واحد");
        assert_eq!(edits(2), "تعديلان");
        assert_eq!(edits(3), "3 تعديلات");
        assert_eq!(edits(11), "11 تعديلًا");

        let articles = |n| arabic_count(n, "مقالة واحدة", "مقالتان", "مقالات", "مقالة");
        assert_eq!(articles(1), "مقالة واحدة");
        assert_eq!(articles(2), "مقالتان");
        assert_eq!(articles(3), "3 مقالات");
        assert_eq!(articles(11), "11 مقالة");

        let new = |n| {
            arabic_count(
                n,
                "مشارك جديد",
                "مشاركان جديدان",
                "مشاركين جدد",
                "مشاركًا جديدًا",
            )
        };
        assert_eq!(new(1), "مشارك جديد");
        assert_eq!(new(2), "مشاركان جديدان");
        assert_eq!(new(3), "3 مشاركين جدد");
        assert_eq!(new(11), "11 مشاركًا جديدًا");
    }
}
