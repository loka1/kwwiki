//! Home page labels and placeholder values, loaded from `data/home.json`.

use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Stat {
    pub label: String,
    pub value: String,
    pub note: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct IndexCard {
    pub name: String,
    pub value: String,
    pub change: String,
    pub dir: String,
    pub spark: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ContestPage {
    pub label: &'static str,
    pub href: &'static str,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Contest {
    pub name: &'static str,
    pub period: &'static str,
    pub status: &'static str,
    pub href: &'static str,
    pub pages: &'static [ContestPage],
}

const CONTEST_PAGES: &[ContestPage] = &[
    ContestPage {
        label: "نظرة عامة",
        href: "/",
    },
    ContestPage {
        label: "مراقبة المسابقة",
        href: "/monitor",
    },
    ContestPage {
        label: "المقالات",
        href: "/articles",
    },
    ContestPage {
        label: "المستخدمون",
        href: "/users",
    },
    ContestPage {
        label: "المؤشرات",
        href: "/indices",
    },
    ContestPage {
        label: "مقارنة",
        href: "/compare",
    },
];

/// Registered competitions, most recent first. Adding a competition here is
/// the only supported way to list one; there is no runtime write path.
const CONTESTS: &[Contest] = &[Contest {
    name: "مسابقة ويكيبيديا العربية الكبرى",
    period: "10 ديسمبر 2026 – 30 يناير 2027",
    status: "نشطة",
    href: "/",
    pages: CONTEST_PAGES,
}];

pub fn contests() -> &'static [Contest] {
    CONTESTS
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct HomeContent {
    pub today_title: String,
    pub stats: Vec<Stat>,
    pub today_stats: Vec<Stat>,
    pub indices: Vec<IndexCard>,
    /// Set for a live snapshot; empty for the placeholder content.
    #[serde(default)]
    pub updated_at: String,
    #[serde(default)]
    pub source: String,
}

static HOME: LazyLock<HomeContent> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../data/home.json"))
        .expect("data/home.json must be valid JSON matching HomeContent")
});

pub fn home() -> HomeContent {
    HOME.clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn home_content_is_populated() {
        let content = home();
        assert!(!content.today_title.is_empty());
        assert!(!content.stats.is_empty());
        assert!(!content.today_stats.is_empty());
        assert!(!content.indices.is_empty());
    }

    #[test]
    fn contests_are_well_formed() {
        let contests = contests();
        assert!(!contests.is_empty());
        for contest in contests {
            assert!(!contest.name.is_empty());
            assert!(!contest.period.is_empty());
            assert!(!contest.status.is_empty());
            assert!(contest.href.starts_with('/'));
            assert!(!contest.pages.is_empty());
            for page in contest.pages {
                assert!(!page.label.is_empty());
                assert!(page.href.starts_with('/'));
            }
        }
    }
}
