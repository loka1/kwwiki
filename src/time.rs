//! Minimal UTC time helpers. The project avoids a date-time dependency: the
//! wiki timestamps and the dashboard only need UTC seconds and `YYYY-MM-DD`.

use std::time::{SystemTime, UNIX_EPOCH};

pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

pub fn midnight(ts: i64) -> i64 {
    ts.div_euclid(86_400) * 86_400
}

pub fn day(ts: i64) -> String {
    let (y, m, d) = civil_from_days(ts.div_euclid(86_400));
    format!("{y:04}-{m:02}-{d:02}")
}

pub fn format_mw(ts: i64) -> String {
    let (y, m, d) = civil_from_days(ts.div_euclid(86_400));
    let secs = ts.rem_euclid(86_400);
    format!(
        "{y:04}{m:02}{d:02}{:02}{:02}{:02}",
        secs / 3600,
        (secs % 3600) / 60,
        secs % 60
    )
}

pub fn format_iso(ts: i64) -> String {
    let (y, m, d) = civil_from_days(ts.div_euclid(86_400));
    let secs = ts.rem_euclid(86_400);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        secs / 3600,
        (secs % 3600) / 60,
        secs % 60
    )
}

/// Parse `YYYYMMDDHHMMSS` (the replica format) or an ISO timestamp.
pub fn parse_timestamp(raw: &str) -> Option<i64> {
    let raw = raw.trim();
    if raw.len() >= 19 && raw.as_bytes().get(4) == Some(&b'-') {
        let y: i64 = raw.get(0..4)?.parse().ok()?;
        let m: i64 = raw.get(5..7)?.parse().ok()?;
        let d: i64 = raw.get(8..10)?.parse().ok()?;
        let hh: i64 = raw.get(11..13)?.parse().ok()?;
        let mm: i64 = raw.get(14..16)?.parse().ok()?;
        let ss: i64 = raw.get(17..19)?.parse().ok()?;
        return Some(days_from_civil(y, m, d) * 86_400 + hh * 3600 + mm * 60 + ss);
    }
    if raw.len() == 14 && raw.bytes().all(|b| b.is_ascii_digit()) {
        let y: i64 = raw.get(0..4)?.parse().ok()?;
        let m: i64 = raw.get(4..6)?.parse().ok()?;
        let d: i64 = raw.get(6..8)?.parse().ok()?;
        let hh: i64 = raw.get(8..10)?.parse().ok()?;
        let mm: i64 = raw.get(10..12)?.parse().ok()?;
        let ss: i64 = raw.get(12..14)?.parse().ok()?;
        return Some(days_from_civil(y, m, d) * 86_400 + hh * 3600 + mm * 60 + ss);
    }
    None
}

/// Howard Hinnant's civil-date algorithms, valid for the proleptic Gregorian
/// calendar and all timestamps this project handles.
pub fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

pub fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}

pub fn format_num(value: i64) -> String {
    let negative = value < 0;
    let digits = value.unsigned_abs().to_string();
    let mut out = String::new();
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    if negative {
        out.insert(0, '-');
    }
    out
}

/// Arabic counted-noun agreement: 1 «تعديل واحد», 2 «تعديلان», 3–10
/// «3 تعديلات», 11 and above «11 تعديلًا». `one` and `two` are the full
/// singular/dual phrases; `few` and `many` follow the thousands-separated
/// number.
pub fn arabic_count(value: i64, one: &str, two: &str, few: &str, many: &str) -> String {
    match value {
        1 => one.to_string(),
        2 => two.to_string(),
        3..=10 => format!("{} {few}", format_num(value)),
        _ => format!("{} {many}", format_num(value)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn epoch_and_round_trips() {
        assert_eq!(parse_timestamp("19700101000000"), Some(0));
        assert_eq!(parse_timestamp("2026-12-10T00:00:00Z"), Some(1_796_860_800));
        assert_eq!(format_iso(1_796_860_800), "2026-12-10T00:00:00Z");
        assert_eq!(day(1_796_860_800 + 5 * 86400), "2026-12-15");
    }

    #[test]
    fn formats_thousands() {
        assert_eq!(format_num(0), "0");
        assert_eq!(format_num(8_540), "8,540");
        assert_eq!(format_num(-1_234_567), "-1,234,567");
    }
}
