//! Lazy candlestick series computed from the stored revision rows.
//!
//! The refresh job stores every participant revision; this module aggregates
//! them into OHLC buckets only when a chart asks for one symbol.

mod aggregate;
#[cfg(test)]
mod tests;

use serde::Serialize;

use crate::model::ArticleStatus;

pub use aggregate::{compute, compute_window};

/// Chart series parameters resolved from the request query.
#[derive(Clone, Copy, Debug)]
pub struct SeriesSpec<'a> {
    pub mode: &'a str,
    pub symbol: &'a str,
    pub interval: &'a str,
    pub metric: &'a str,
    pub status: Option<ArticleStatus>,
}

/// Buckets a series returns when the request does not pass `count`. The
/// explicit-window API may ask for 2–2000 instead.
pub const DEFAULT_SERIES_COUNT: i64 = 96;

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
