//! Bucketing of stored revisions into OHLC candles and volume points.

use std::collections::HashSet;

use crate::db::{Db, DbResult};
use crate::model::{ArticleStatus, Event, COMPETITION_START};
use crate::time;

use super::{Candle, SeriesMeta, SeriesResponse, SeriesSpec, VolumePoint, DEFAULT_SERIES_COUNT};

pub fn compute(
    db: &Db,
    mode: &str,
    symbol: &str,
    interval: &str,
    metric: &str,
) -> DbResult<SeriesResponse> {
    compute_at(db, mode, symbol, interval, metric, time::now())
}

/// Compute an explicit window: candles end at `window_end` (Unix seconds) and
/// at most `count` buckets are returned, shrinking the start when the visible
/// history is shorter. The caller resolves defaults and clamps the end.
pub fn compute_window(
    db: &Db,
    spec: &SeriesSpec<'_>,
    window_end: i64,
    count: i64,
) -> DbResult<SeriesResponse> {
    compute_with(db, spec, window_end, count)
}

pub(super) fn compute_at(
    db: &Db,
    mode: &str,
    symbol: &str,
    interval: &str,
    metric: &str,
    now: i64,
) -> DbResult<SeriesResponse> {
    compute_with(
        db,
        &SeriesSpec {
            mode,
            symbol,
            interval,
            metric,
            status: None,
        },
        now,
        DEFAULT_SERIES_COUNT,
    )
}

fn compute_with(
    db: &Db,
    spec: &SeriesSpec<'_>,
    window_end: i64,
    count: i64,
) -> DbResult<SeriesResponse> {
    let SeriesSpec {
        mode,
        symbol,
        interval,
        metric,
        status,
    } = *spec;
    let step = interval_seconds(interval);
    let user = (mode == "user").then_some(symbol);
    let mut events = db.events_window(COMPETITION_START, window_end, user)?;
    if let Some(status) = status {
        let statuses = db.article_status_map()?;
        events.retain(|event| {
            statuses
                .get(&event.page_id)
                .copied()
                .unwrap_or(ArticleStatus::Live)
                == status
        });
    }
    let mut meta = SeriesMeta {
        mode: mode.into(),
        symbol: symbol.into(),
        interval: interval.into(),
        metric: metric.into(),
        points: 0,
        // The response timestamp is the server clock, not the window end: a
        // client paging backwards still learns how fresh the payload is.
        generated_at: time::now(),
    };
    if events.is_empty() {
        return Ok(SeriesResponse {
            candles: Vec::new(),
            volume: Vec::new(),
            meta,
        });
    }

    let first = events.first().map(|event| event.ts).unwrap_or(window_end);
    let last = events.last().map(|event| event.ts).unwrap_or(window_end);
    // One bucket past the last event, never beyond the requested window end
    // and never at or before that event, so a chart stops where the data
    // stops instead of trailing empty buckets out to the window end.
    let mut end = window_end.max(last + 1).min(last + step);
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

pub(super) fn interval_seconds(interval: &str) -> i64 {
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

pub(super) struct SeriesState {
    mode: String,
    pub(super) metric: String,
    edits: f64,
    pub(super) articles: f64,
    existing: f64,
    bytes: f64,
    net: f64,
    editors: HashSet<String>,
    /// Distinct editors counted as they first appear.
    pub(super) new_editors: f64,
}

impl SeriesState {
    pub(super) fn new(mode: &str, metric: &str) -> Self {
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

    pub(super) fn apply(&mut self, event: &Event) {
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

    pub(super) fn value(&self) -> f64 {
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
