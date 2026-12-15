//! Shared data model for the refresh worker and the web server.
//!
//! The refresh worker turns replica/API data into one immutable `Snapshot`.
//! Pages and JSON endpoints read that snapshot, so a request never runs the
//! expensive wiki queries.

mod build;
mod home;
mod range;
mod snapshot;

#[cfg(test)]
mod tests;

pub use build::{build_snapshot, ui_group};
pub use range::{RangeActivity, RangeKey, RangeTotals, RangeUser};
pub use snapshot::{
    ArticleMeta, ArticleRow, ArticleStatus, DailyRow, DayTop, DayTopEntry, Event, GroupRow,
    HourRow, Participant, Snapshot, UserMeta, UserRow,
};

pub const COMPETITION_START: i64 = 1_796_860_800; // 2026-12-10T00:00:00Z
pub const COMPETITION_END: i64 = 1_801_353_599; // 2027-01-30T23:59:59Z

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
