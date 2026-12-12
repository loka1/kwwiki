use serde::{Deserialize, Serialize};

use crate::time;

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
