//! Home page metrics, loaded once from `data/home.json`.

use serde::Deserialize;
use std::sync::LazyLock;

#[derive(Debug, Deserialize)]
pub struct Stat {
    pub label: String,
    pub value: String,
    pub note: String,
}

#[derive(Debug, Deserialize)]
pub struct IndexCard {
    pub name: String,
    pub value: String,
    pub change: String,
    pub dir: String,
    pub spark: String,
}

#[derive(Debug, Deserialize)]
pub struct HomeContent {
    pub today_title: String,
    pub stats: Vec<Stat>,
    pub today_stats: Vec<Stat>,
    pub indices: Vec<IndexCard>,
}

static HOME: LazyLock<HomeContent> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../data/home.json"))
        .expect("data/home.json must be valid JSON matching HomeContent")
});

pub fn home() -> &'static HomeContent {
    &HOME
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
