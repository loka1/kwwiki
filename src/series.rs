//! Lazy candlestick series computed from the stored revision rows.
//!
//! The refresh job stores every participant revision; this module aggregates
//! them into OHLC buckets only when a chart asks for one symbol.

use serde::Serialize;
use std::collections::HashSet;

use crate::db::{Db, DbResult};
use crate::model::{Event, COMPETITION_START};
use crate::time;

#[derive(Clone, Debug, Serialize)]
pub struct Candle {
    pub time: i64,
    pub open: f64,
    pub high: f64,
    pub low: f64,
    pub close: f64,
}

#[derive(Clone, Debug, Serialize)]
pub struct VolumePoint {
    pub time: i64,
    pub value: f64,
    pub color: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct SeriesMeta {
    pub mode: String,
    pub symbol: String,
    pub interval: String,
    pub metric: String,
    pub points: usize,
    pub generated_at: i64,
}

#[derive(Clone, Debug, Serialize)]
pub struct SeriesResponse {
    pub candles: Vec<Candle>,
    pub volume: Vec<VolumePoint>,
    pub meta: SeriesMeta,
}

pub fn compute(
    db: &Db,
    mode: &str,
    symbol: &str,
    interval: &str,
    metric: &str,
) -> DbResult<SeriesResponse> {
    let now = time::now();
    let step = interval_seconds(interval);
    let count: i64 = 96;
    let user = (mode == "user").then_some(symbol);
    let events = db.events_window(COMPETITION_START, now, user)?;
    let mut meta = SeriesMeta {
        mode: mode.into(),
        symbol: symbol.into(),
        interval: interval.into(),
        metric: metric.into(),
        points: 0,
        generated_at: now,
    };
    if events.is_empty() {
        return Ok(SeriesResponse {
            candles: Vec::new(),
            volume: Vec::new(),
            meta,
        });
    }

    let first = events.first().map(|event| event.ts).unwrap_or(now);
    let range_start = (now - (count - 1) * step).max(first);
    let bucket_count = ((now - range_start) / step + 1).max(1) as usize;

    let mut state = SeriesState::new(mode, metric);
    // Seed with activity before the visible range so cumulative charts start
    // at their real value rather than zero.
    for event in events.iter().filter(|event| event.ts < range_start) {
        state.apply(event);
    }

    let mut candles = Vec::with_capacity(bucket_count);
    let mut volume = Vec::with_capacity(bucket_count);
    let mut index = 0;
    for bucket in 0..bucket_count {
        let start = range_start + bucket as i64 * step;
        let end = start + step;
        let open = state.value();
        let mut high = open;
        let mut low = open;
        let mut activity = 0.0;
        while index < events.len() && events[index].ts < end {
            let event = &events[index];
            state.apply(event);
            let value = state.value();
            high = high.max(value);
            low = low.min(value);
            activity += 1.0;
            index += 1;
        }
        let close = state.value();
        let direction = if close >= open { "#22c55e" } else { "#ef4444" };
        candles.push(Candle {
            time: start,
            open,
            high: high.max(open).max(close),
            low: low.min(open).min(close),
            close,
        });
        volume.push(VolumePoint {
            time: start,
            value: activity,
            color: direction.into(),
        });
    }
    meta.points = candles.len();
    Ok(SeriesResponse {
        candles,
        volume,
        meta,
    })
}

fn interval_seconds(interval: &str) -> i64 {
    match interval {
        "1m" => 60,
        "5m" => 300,
        "10m" => 600,
        "15m" => 900,
        "1h" => 3_600,
        "1d" => 86_400,
        "1w" => 604_800,
        "1M" => 2_592_000,
        _ => 60,
    }
}

struct SeriesState {
    mode: String,
    metric: String,
    edits: f64,
    articles: f64,
    existing: f64,
    bytes: f64,
    net: f64,
    editors: HashSet<String>,
}

impl SeriesState {
    fn new(mode: &str, metric: &str) -> Self {
        Self {
            mode: mode.into(),
            metric: metric.into(),
            edits: 0.0,
            articles: 0.0,
            existing: 0.0,
            bytes: 0.0,
            net: 0.0,
            editors: HashSet::new(),
        }
    }

    fn apply(&mut self, event: &Event) {
        self.edits += 1.0;
        self.bytes += event.delta.max(0) as f64;
        self.net += event.delta as f64;
        if event.creation {
            self.articles += 1.0;
        } else {
            self.existing += 1.0;
        }
        if self.mode == "index" {
            self.editors.insert(event.user.clone());
        }
    }

    fn value(&self) -> f64 {
        if self.mode == "index" {
            match self.metric.as_str() {
                "articles" => self.articles,
                "existing" => self.existing,
                "editors" => self.editors.len() as f64,
                "bytes" => self.bytes,
                "net" => self.net,
                "perArticle" => {
                    if self.articles <= 0.0 {
                        0.0
                    } else {
                        (self.edits / self.articles * 100.0).round() / 100.0
                    }
                }
                "articlesPerEditor" => {
                    let editors = self.editors.len() as f64;
                    if editors <= 0.0 {
                        0.0
                    } else {
                        (self.articles / editors * 100.0).round() / 100.0
                    }
                }
                _ => self.edits,
            }
        } else {
            match self.metric.as_str() {
                "articles" => self.articles,
                "bytes" => self.bytes,
                "net" => self.net,
                "perArticle" => {
                    if self.articles <= 0.0 {
                        0.0
                    } else {
                        (self.edits / self.articles * 100.0).round() / 100.0
                    }
                }
                _ => self.edits,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Event;

    fn event(rev_id: i64, user: &str, ts: i64, creation: bool) -> Event {
        Event {
            rev_id,
            user: user.into(),
            ts,
            page_id: 1,
            title: "t".into(),
            parent_id: 0,
            size: 1_000,
            prev_size: 0,
            delta: 1_000,
            creation,
            minor: false,
        }
    }

    #[test]
    fn interval_aliases() {
        assert_eq!(interval_seconds("1h"), 3_600);
        assert_eq!(interval_seconds("1d"), 86_400);
        assert_eq!(interval_seconds("nope"), 60);
    }

    #[test]
    fn bytes_and_net_metrics() {
        let mut state = SeriesState::new("index", "bytes");
        let mut first = event(1, "A", 100, true);
        first.delta = 500;
        let mut second = event(2, "A", 101, false);
        second.delta = -200;
        state.apply(&first);
        state.apply(&second);
        assert_eq!(state.value(), 500.0);
        state.metric = "net".into();
        assert_eq!(state.value(), 300.0);
    }

    #[test]
    fn cumulative_state_counts_creations() {
        let mut state = SeriesState::new("user", "edits");
        state.apply(&event(1, "A", 100, true));
        state.apply(&event(2, "A", 101, false));
        assert_eq!(state.value(), 2.0);
        assert_eq!(state.articles, 1.0);
    }
}
