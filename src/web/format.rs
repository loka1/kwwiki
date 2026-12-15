//! Formatting helpers: Arabic counted phrases and gaps, numbers, CSV cells and
//! percent-encoding for links and exports.

use crate::model::ArticleStatus;
use crate::time;

/// CSV columns, in order. Arabic headers so the file opens readably in Excel.
pub(super) const CSV_HEADERS: [&str; 14] = [
    "العنوان",
    "الحالة",
    "المنشئ",
    "تاريخ الإنشاء",
    "الحجم (بايت)",
    "التعديلات",
    "المراجع",
    "الويكيات الأخرى",
    "الصور",
    "التصنيفات",
    "معلومات",
    "الفاصل عن المقالة السابقة (ثانية)",
    "معرف الصفحة",
    "الرابط",
];

/// Trimmed query-string value, treating blank as absent.
pub(super) fn query_value(raw: &Option<String>) -> Option<&str> {
    raw.as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
}

/// Positive integer minimum; anything else means "no filter".
pub(super) fn parse_minimum(raw: &Option<String>) -> Option<i64> {
    query_value(raw)
        .and_then(|value| value.parse::<i64>().ok())
        .filter(|value| *value > 0)
}

/// Presence flag: only the literal `1` turns the filter on, so a missing or
/// malformed value is the same as no filter.
pub(super) fn parse_flag(raw: &Option<String>) -> bool {
    query_value(raw) == Some("1")
}

/// Parse `?status=all|live|redirected|deleted`. The web pages treat unknown
/// values as `all`; API callers validate the result themselves.
pub(super) fn parse_article_status(raw: &Option<String>) -> Result<Option<ArticleStatus>, ()> {
    match query_value(raw).map(|value| value.to_ascii_lowercase()) {
        None => Ok(None),
        Some(value) => match value.as_str() {
            "all" => Ok(None),
            "live" => Ok(Some(ArticleStatus::Live)),
            "redirected" => Ok(Some(ArticleStatus::Redirected)),
            "deleted" => Ok(Some(ArticleStatus::Deleted)),
            _ => Err(()),
        },
    }
}

pub(super) fn status_filter_key(status: Option<ArticleStatus>) -> &'static str {
    status.map(ArticleStatus::key).unwrap_or("all")
}

pub(super) fn status_label(status: ArticleStatus) -> &'static str {
    match status {
        ArticleStatus::Live => "قائمة",
        ArticleStatus::Redirected => "محوّلة",
        ArticleStatus::Deleted => "محذوفة",
    }
}

/// Order two optional metrics. Known values sort naturally; an uncollected
/// value («—») always lands last, in both directions.
pub(super) fn optional_order(a: Option<i64>, b: Option<i64>, dir: &str) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    match (a, b) {
        (Some(a), Some(b)) => {
            let order = a.cmp(&b);
            if dir == "asc" {
                order
            } else {
                order.reverse()
            }
        }
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => Ordering::Equal,
    }
}

/// Percent-encode a query-string value. Kept local so the page does not need
/// another dependency; unreserved characters stay literal.
pub(super) fn encode_query_value(value: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut out = String::with_capacity(value.len());
    for &byte in value.as_bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char);
            }
            b' ' => out.push('+'),
            _ => {
                out.push('%');
                out.push(HEX[(byte >> 4) as usize] as char);
                out.push(HEX[(byte & 0x0f) as usize] as char);
            }
        }
    }
    out
}

pub(super) fn contains_ignore_case(haystack: &str, needle_lower: &str) -> bool {
    haystack.to_lowercase().contains(needle_lower)
}

/// Snapshot counts are optional: a snapshot taken before the metadata existed
/// has no value at all, which the table shows as «—» rather than zero.
pub(super) fn count_or_dash(value: Option<i64>) -> String {
    match value {
        Some(value) => value.to_string(),
        None => "—".into(),
    }
}

/// The gap to the same creator's previous article in words, from minutes up.
pub(super) fn humanize_gap(seconds: Option<i64>) -> String {
    let Some(seconds) = seconds else {
        return "أول مقالة".into();
    };
    let minutes = seconds.max(0) / 60;
    if minutes < 1 {
        return "أقل من دقيقة".into();
    }
    if minutes < 60 {
        return time::arabic_count(minutes, "دقيقة واحدة", "دقيقتان", "دقائق", "دقيقة");
    }
    let hours = minutes / 60;
    if hours < 24 {
        return time::arabic_count(hours, "ساعة واحدة", "ساعتان", "ساعات", "ساعة");
    }
    let days = hours / 24;
    time::arabic_count(days, "يوم واحد", "يومان", "أيام", "يومًا")
}

/// Compact gap used in the stock stats: `45 د` under an hour, then `3 س`.
pub(super) fn compact_gap(seconds: Option<i64>) -> String {
    seconds
        .map(|seconds| {
            if seconds < 3600 {
                format!("{} د", (seconds / 60).max(1))
            } else {
                format!("{} س", seconds / 3600)
            }
        })
        .unwrap_or_else(|| "—".into())
}

/// Timestamp in «YYYY-MM-DD HH:MM UTC», the form the stock pages show.
pub(super) fn format_last_edit(ts: Option<i64>) -> String {
    ts.map(|ts| {
        let iso = time::format_iso(ts);
        format!("{} UTC", iso[..16].replace('T', " "))
    })
    .unwrap_or_else(|| "—".into())
}

/// A signed count delta: `+12`, `-3` or `0`.
pub(super) fn signed_number(delta: i64) -> String {
    match delta {
        0 => "0".into(),
        positive if positive > 0 => format!("\u{200e}+{}", time::format_num(positive)),
        negative => format!("\u{200e}-{}", time::format_num(negative.abs())),
    }
}

pub(super) fn delta_class(delta: i64) -> &'static str {
    match delta {
        0 => "",
        positive if positive > 0 => "up",
        _ => "down",
    }
}

/// Mean with one decimal when it is not whole, thousands-separated otherwise.
pub(super) fn average_text(sum: i64, count: usize) -> String {
    if count == 0 {
        return "—".into();
    }
    let average = sum as f64 / count as f64;
    let rounded = average.round();
    if (average - rounded).abs() < 0.05 {
        time::format_num(rounded as i64)
    } else {
        format!("{average:.1}")
    }
}

/// `BOM + CRLF` CSV so Excel opens the Arabic headers without an import step.
pub(super) fn csv_document(rows: &[&crate::model::ArticleRow]) -> String {
    let mut out = String::with_capacity(3 + rows.len() * 96);
    out.push('\u{feff}');
    out.push_str(&CSV_HEADERS.join(","));
    out.push_str("\r\n");
    for article in rows {
        push_csv_field(&mut out, &article.title);
        out.push(',');
        push_csv_field(&mut out, status_label(article.status));
        out.push(',');
        push_csv_field(&mut out, &article.creator);
        out.push(',');
        push_csv_field(&mut out, &article.created);
        out.push(',');
        push_csv_number(&mut out, article.bytes);
        out.push(',');
        push_csv_number(&mut out, article.edits);
        for count in [
            article.refs,
            article.langlinks,
            article.images,
            article.categories,
        ] {
            out.push(',');
            push_csv_optional(&mut out, count);
        }
        out.push(',');
        match article.infobox {
            Some(true) => out.push_str("نعم"),
            Some(false) => out.push_str("لا"),
            None => {}
        }
        out.push(',');
        push_csv_optional(&mut out, article.prev_gap_s);
        out.push(',');
        push_csv_number(&mut out, article.page_id);
        out.push(',');
        push_csv_field(
            &mut out,
            &format!(
                "https://ar.wikipedia.org/wiki/{}",
                encode_path(&article.title)
            ),
        );
        out.push_str("\r\n");
    }
    out
}

/// Quote a CSV field only when it contains a delimiter, quote or line break,
/// and prepend an apostrophe to anything a spreadsheet would evaluate as a
/// formula (`=`, `+`, `-`, `@`, tab, CR) so it lands as text.
pub(super) fn push_csv_field(out: &mut String, value: &str) {
    let guarded = value.starts_with(['=', '+', '-', '@', '\t', '\r']);
    if guarded || value.contains([',', '"', '\n', '\r']) {
        out.push('"');
        if guarded {
            out.push('\'');
        }
        for ch in value.chars() {
            if ch == '"' {
                out.push('"');
            }
            out.push(ch);
        }
        out.push('"');
    } else {
        out.push_str(value);
    }
}

pub(super) fn push_csv_number(out: &mut String, value: i64) {
    use std::fmt::Write as _;
    write!(out, "{value}").expect("writing to a String cannot fail");
}

/// A value the snapshot never collected stays blank rather than becoming `0`.
pub(super) fn push_csv_optional(out: &mut String, value: Option<i64>) {
    if let Some(value) = value {
        push_csv_number(out, value);
    }
}

/// Percent-encode a title for a MediaWiki `/wiki/` path: spaces become `%20`,
/// unlike the query encoding the pager uses.
pub(super) fn encode_path(value: &str) -> String {
    encode_query_value(value).replace('+', "%20")
}

/// `articles-YYYYMMDD-HHMM.csv` in UTC, so two exports in one day differ.
pub(super) fn csv_filename(ts: i64) -> String {
    let (year, month, day) = time::civil_from_days(ts.div_euclid(86_400));
    let secs = ts.rem_euclid(86_400);
    format!(
        "articles-{year:04}{month:02}{day:02}-{:02}{:02}.csv",
        secs / 3600,
        (secs % 3600) / 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn humanize_gap_thousands_separates_large_counts() {
        assert_eq!(humanize_gap(Some(1_000 * 86_400)), "1,000 يومًا");
        assert_eq!(humanize_gap(Some(1_234 * 86_400)), "1,234 يومًا");
    }
}
