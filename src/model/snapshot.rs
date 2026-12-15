use serde::{Deserialize, Serialize};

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
    /// Rolling 30-day edit count used by the monitor's «آخر 30 يومًا» window.
    #[serde(default)]
    pub edits_month: i64,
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

/// Current wiki state of a page created during the competition.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArticleStatus {
    #[default]
    Live,
    Redirected,
    Deleted,
}

impl ArticleStatus {
    pub fn key(self) -> &'static str {
        match self {
            Self::Live => "live",
            Self::Redirected => "redirected",
            Self::Deleted => "deleted",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ArticleMeta {
    pub refs: Option<i64>,
    pub langlinks: Option<i64>,
    pub images: Option<i64>,
    pub categories: Option<i64>,
    pub infobox: Option<bool>,
    #[serde(default)]
    pub status: ArticleStatus,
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
    /// Whether the page still exists as an article, became a redirect, or was deleted.
    #[serde(default)]
    pub status: ArticleStatus,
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

/// One name/count pair in a [`DayTop`]: the day's leading editor or creator.
///
/// An empty `name` with `count == 0` means no activity that day.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct DayTopEntry {
    pub name: String,
    pub count: i64,
}

/// One UTC day of the last seven: the top editor and top article creator.
///
/// Days are listed newest first. Both entries are picked from the same stored
/// events as the rest of the snapshot, with ties broken by name for a stable
/// order.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct DayTop {
    pub date: String,
    pub edits: DayTopEntry,
    pub articles: DayTopEntry,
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
    /// The last seven UTC days, newest first: each day's top editor and top
    /// article creator. Additive: snapshots written before this field existed
    /// deserialize empty.
    #[serde(default)]
    pub daily_top: Vec<DayTop>,
    pub groups: Vec<GroupRow>,
}

impl Snapshot {
    pub fn is_live(&self) -> bool {
        !self.source.is_empty() && self.source != "demo"
    }

    pub fn top(&self, by: impl Fn(&UserRow) -> i64) -> Option<&UserRow> {
        self.users.iter().max_by_key(|row| by(row))
    }
}
