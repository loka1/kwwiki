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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Contest {
    pub name: String,
    pub period: String,
    pub status: String,
    pub href: &'static str,
}

/// Registered competitions, most recent first. Adding a competition here is
/// the only supported way to list one; there is no runtime write path.
pub fn contests(locale: crate::i18n::Locale) -> Vec<Contest> {
    let (name, period, status) = match locale {
        crate::i18n::Locale::Ar => (
            "مسابقة ويكيبيديا العربية الكبرى",
            "10 ديسمبر 2026 – 30 يناير 2027",
            "نشطة",
        ),
        crate::i18n::Locale::En => (
            "Arabic Wikipedia Grand Contest",
            "10 December 2026 – 30 January 2027",
            "Active",
        ),
        crate::i18n::Locale::Fr => (
            "Grand concours de Wikipédia en arabe",
            "10 décembre 2026 – 30 janvier 2027",
            "Actif",
        ),
        crate::i18n::Locale::De => (
            "Großer Wettbewerb der arabischen Wikipedia",
            "10. Dezember 2026 – 30. Januar 2027",
            "Aktiv",
        ),
    };
    vec![Contest {
        name: name.into(),
        period: period.into(),
        status: status.into(),
        href: "/overview",
    }]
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
        for locale in crate::i18n::Locale::all() {
            let contests = contests(locale);
            assert!(!contests.is_empty());
            for contest in contests {
                assert!(!contest.name.is_empty());
                assert!(!contest.period.is_empty());
                assert!(!contest.status.is_empty());
                assert!(contest.href.starts_with('/'));
            }
        }
    }
}
