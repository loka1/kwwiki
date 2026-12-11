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
    compute_at(db, mode, symbol, interval, metric, time::now())
}

fn compute_at(
    db: &Db,
    mode: &str,
    symbol: &str,
    interval: &str,
    metric: &str,
    now: i64,
) -> DbResult<SeriesResponse> {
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
    let last = events.last().map(|event| event.ts).unwrap_or(now);
    // One bucket past the last event, never beyond now and never at or
    // before that event, so a chart stops where the data stops instead of
    // trailing empty buckets out to the present.
    let mut end = now.max(last + 1).min(last + step);
    // Daily and weekly candles must start on calendar boundaries, so round
    // the exclusive end up to the next multiple of the step. Intraday
    // intervals keep their rolling alignment.
    if step >= 86_400 {
        end = end.div_euclid(step) * step + step;
    }
    // Use the full window when the stored history is long enough; otherwise
    // shrink to the buckets the history actually fills so there is no blank
    // leading half.
    let needed = (end - first + step - 1) / step;
    let bucket_count = needed.clamp(1, count) as usize;
    let range_start = end - bucket_count as i64 * step;

    let mut state = SeriesState::new(mode, metric);
    // Seed with activity before the visible range so cumulative charts start
    // at their real value rather than zero. Those events must not be applied
    // again by the bucket loop below.
    let seeded = events.partition_point(|event| event.ts < range_start);
    for event in &events[..seeded] {
        state.apply(event);
    }

    let mut candles = Vec::with_capacity(bucket_count);
    let mut volume = Vec::with_capacity(bucket_count);
    let mut index = seeded;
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
        "2h" => 7_200,
        "1d" => 86_400,
        "1w" => 604_800,
        "1M" => 2_592_000,
        _ => 60,
    }
}

/// Rounded two-decimal quotient, or zero when the denominator is empty.
fn ratio(numerator: f64, denominator: f64) -> f64 {
    if denominator <= 0.0 {
        0.0
    } else {
        (numerator / denominator * 100.0).round() / 100.0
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
    /// Distinct editors counted as they first appear.
    new_editors: f64,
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
            new_editors: 0.0,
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
        if self.mode == "index" && self.editors.insert(event.user.clone()) {
            self.new_editors += 1.0;
        }
    }

    fn value(&self) -> f64 {
        let editors = self.editors.len() as f64;
        if self.mode == "index" {
            match self.metric.as_str() {
                "articles" => self.articles,
                "existing" => self.existing,
                "editors" => editors,
                "newEditors" => self.new_editors,
                "bytes" => self.bytes,
                "net" => self.net,
                "creationShare" => ratio(self.articles * 100.0, self.edits),
                "avgBytes" => ratio(self.bytes, self.edits),
                "perArticle" => ratio(self.edits, self.articles),
                "articlesPerEditor" => ratio(self.articles, editors),
                _ => self.edits,
            }
        } else {
            match self.metric.as_str() {
                "articles" => self.articles,
                "bytes" => self.bytes,
                "net" => self.net,
                "creationShare" => ratio(self.articles * 100.0, self.edits),
                "avgBytes" => ratio(self.bytes, self.edits),
                "perArticle" => ratio(self.edits, self.articles),
                _ => self.edits,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Event;
    use crate::time;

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
        assert_eq!(interval_seconds("2h"), 7_200);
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

    #[test]
    fn new_editors_counts_first_seen_only() {
        let mut state = SeriesState::new("index", "newEditors");
        state.apply(&event(1, "A", 100, false));
        state.apply(&event(2, "A", 101, false));
        state.apply(&event(3, "B", 102, true));
        assert_eq!(state.value(), 2.0);
        assert_eq!(state.new_editors, 2.0);
        state.metric = "editors".into();
        assert_eq!(state.value(), 2.0);
    }

    #[test]
    fn creation_share_and_average_bytes() {
        let mut state = SeriesState::new("index", "avgBytes");
        let mut creation = event(1, "A", 100, true);
        creation.delta = 1_500;
        let mut follow_up = event(2, "B", 101, false);
        follow_up.delta = -500;
        state.apply(&creation);
        state.apply(&follow_up);
        assert_eq!(state.value(), 750.0);
        state.metric = "creationShare".into();
        assert_eq!(state.value(), 50.0);
        state.metric = "perArticle".into();
        assert_eq!(state.value(), 2.0);
        state.metric = "articlesPerEditor".into();
        assert_eq!(state.value(), 0.5);
        state.metric = "articles".into();
        assert_eq!(state.value(), 1.0);
        state.metric = "existing".into();
        assert_eq!(state.value(), 1.0);
    }

    #[test]
    fn sparse_tail_stops_at_last_event() {
        let db = Db::in_memory().unwrap();
        let now = time::now();
        let old = now - 72_000;
        let last = now - 36_000;
        db.upsert_events(&[event(1, "A", old, false), event(2, "A", last, false)])
            .unwrap();

        let series = compute(&db, "index", "", "1m", "edits").unwrap();
        assert_eq!(series.candles.len(), 96);
        assert_eq!(series.candles.last().map(|c| c.time), Some(last));
        assert_eq!(series.candles.last().map(|c| c.close), Some(2.0));
        // The only in-window event is the last one; the earlier one opened it.
        assert_eq!(series.candles.first().map(|c| c.open), Some(1.0));
    }

    #[test]
    fn short_history_uses_only_available_buckets() {
        let db = Db::in_memory().unwrap();
        let now = time::now();
        let last = now - 36_000;
        let first = last - 1_500;
        let events: Vec<Event> = (0..6)
            .map(|i| event(i, "A", first + i * 300, false))
            .collect();
        db.upsert_events(&events).unwrap();

        let series = compute(&db, "index", "", "1m", "edits").unwrap();
        assert_eq!(series.candles.len(), 26);
        assert_eq!(series.candles.first().map(|c| c.time), Some(first));
        assert_eq!(series.candles.first().map(|c| c.close), Some(1.0));
        assert_eq!(series.candles.last().map(|c| c.time), Some(last));
        assert_eq!(series.candles.last().map(|c| c.close), Some(6.0));
    }

    #[test]
    fn seeds_cumulative_state_once_before_window() {
        let db = Db::in_memory().unwrap();
        let now = time::now();
        db.upsert_events(&[
            event(1, "A", now - 10_000, false),
            event(2, "B", now - 200, false),
            event(3, "C", now - 100, true),
        ])
        .unwrap();

        let series = compute(&db, "index", "", "1m", "edits").unwrap();
        assert_eq!(series.candles.len(), 96);
        assert_eq!(series.candles.first().map(|c| c.open), Some(1.0));
        assert_eq!(series.candles.first().map(|c| c.close), Some(1.0));
        assert_eq!(series.candles.last().map(|c| c.close), Some(3.0));
        let activity: f64 = series.volume.iter().map(|point| point.value).sum();
        assert_eq!(activity, 2.0);
    }

    #[test]
    fn daily_buckets_align_to_calendar_boundaries() {
        let db = Db::in_memory().unwrap();
        // Synthetic noon two days into the competition, so the test does not
        // depend on the wall clock or on midnight.
        let now = COMPETITION_START + 2 * 86_400 + 12 * 3_600;
        db.upsert_events(&[
            event(1, "A", now - 72_000, false),
            event(2, "B", now - 7_200, false),
        ])
        .unwrap();

        let daily = compute_at(&db, "index", "", "1d", "edits", now).unwrap();
        let shifted = compute_at(&db, "index", "", "1d", "edits", now + 3_600).unwrap();
        assert!(!daily.candles.is_empty());
        for candle in &daily.candles {
            assert_eq!(candle.time % 86_400, 0);
        }
        let times: Vec<i64> = daily.candles.iter().map(|c| c.time).collect();
        let shifted_times: Vec<i64> = shifted.candles.iter().map(|c| c.time).collect();
        assert_eq!(times, shifted_times, "same day, same buckets");
        // The final bucket is the day holding the last event.
        assert_eq!(daily.candles.last().map(|c| c.close), Some(2.0));

        let weekly = compute_at(&db, "index", "", "1w", "edits", now).unwrap();
        assert!(!weekly.candles.is_empty());
        for candle in &weekly.candles {
            assert_eq!(candle.time % 604_800, 0);
        }
        assert_eq!(weekly.candles.last().map(|c| c.close), Some(2.0));
    }

    #[test]
    fn two_hour_buckets_are_seven_thousand_two_hundred_apart() {
        let db = Db::in_memory().unwrap();
        let now = COMPETITION_START + 3 * 86_400 + 6 * 3_600;
        db.upsert_events(&[
            event(1, "A", now - 50_000, false),
            event(2, "B", now - 3_600, false),
        ])
        .unwrap();

        let series = compute_at(&db, "index", "", "2h", "edits", now).unwrap();
        assert_eq!(series.meta.interval, "2h");
        assert_eq!(series.candles.len(), 7);
        for pair in series.candles.windows(2) {
            assert_eq!(pair[1].time - pair[0].time, 7_200);
        }
        assert_eq!(series.candles.last().map(|c| c.close), Some(2.0));
    }
}
