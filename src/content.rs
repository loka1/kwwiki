//! Home page labels and the fallback demo metrics, loaded from `data/home.json`.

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

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct HomeContent {
    pub today_title: String,
    pub stats: Vec<Stat>,
    pub today_stats: Vec<Stat>,
    pub indices: Vec<IndexCard>,
    /// Set for a live snapshot; empty for the checked-in demo content.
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
}
