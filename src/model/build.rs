use std::collections::{BTreeMap, HashMap, HashSet};

use crate::time;

use super::snapshot::{
    ArticleMeta, ArticleRow, DailyRow, DayTop, DayTopEntry, Event, GroupRow, Participant, Snapshot,
    UserMeta, UserRow,
};
use super::{pct, COMPETITION_END, COMPETITION_START};

pub fn ui_group(status: &str, groups: &[String]) -> &'static str {
    if groups.iter().any(|g| g == "sysop") {
        "admin"
    } else if groups.iter().any(|g| {
        matches!(
            g.as_str(),
            "editor" | "reviewer" | "rollbacker" | "patroller"
        )
    }) {
        "reviewer"
    } else if status == "new" {
        "new"
    } else {
        "accepted"
    }
}

struct DayAccum {
    edits: i64,
    articles: i64,
    bytes: i64,
    editors: HashSet<String>,
}

/// MediaWiki group key -> Arabic label, in display precedence order.
const WIKI_GROUP_LABELS: &[(&str, &str)] = &[
    ("sysop", "إداريون"),
    ("bureaucrat", "بيروقراطيون"),
    ("interface-admin", "إداريو واجهة"),
    ("checkuser", "مدققو حسابات"),
    ("oversighter", "مخفون"),
    ("temporary-account-viewer", "مستخدمو حسابات مؤقتة"),
    ("abusefilter", "محررو مرشحات الإساءة"),
    ("reviewer", "مراجعون"),
    ("patroller", "خفراء"),
    ("autoreview", "مراجعون تلقائيون"),
    ("rollbacker", "مسترجعون"),
    ("filemover", "ناقلو ملفات"),
    ("extendedmover", "ناقلو صفحات"),
    ("uploader", "رافعو ملفات"),
    ("templateeditor", "محررو قوالب"),
    ("translationadmin", "إداريو ترجمة"),
    ("extendedconfirmed", "مؤكدون موسعون"),
    ("autoconfirmed", "مؤكدون تلقائيًا"),
    ("confirmed", "مؤكدون"),
    ("event-organizer", "منظمو فعاليات"),
    ("massmessage-sender", "مرسلوا رسائل جماعية"),
    ("ipblock-exempt", "معفون من حجب IP"),
    ("bot", "بوتات"),
    ("editor", "محررون"),
];

/// Groups every account holds implicitly; they are not membership and would
/// otherwise absorb the whole participant list.
const IMPLICIT_GROUPS: &[&str] = &["*", "user"];

#[derive(Default)]
struct WikiGroupAccum {
    members: i64,
    today: i64,
    yesterday: i64,
    articles_today: i64,
}

pub fn build_snapshot(
    now: i64,
    participants: &[Participant],
    meta: &HashMap<String, UserMeta>,
    events: &[Event],
    articles_meta: &HashMap<i64, ArticleMeta>,
) -> Snapshot {
    let start = COMPETITION_START;
    let end = now.min(COMPETITION_END);
    let today = time::midnight(now);
    let yesterday = today - 86_400;
    let mut by_user: HashMap<&str, Vec<&Event>> = HashMap::new();
    let mut by_page: HashMap<i64, Vec<&Event>> = HashMap::new();
    let mut days: BTreeMap<String, DayAccum> = BTreeMap::new();

    // Leaderboard days: the last seven UTC days, clamped to the competition
    // window. Per day and user: (edits, article creations).
    let today_index = now.div_euclid(86_400);
    let first_index = (today_index - 6).max(start.div_euclid(86_400));
    let first_day_ts = first_index * 86_400;
    let mut day_leaders: BTreeMap<i64, HashMap<&str, (i64, i64)>> = BTreeMap::new();

    for event in events.iter().filter(|e| e.ts >= start && e.ts <= end) {
        by_user.entry(event.user.as_str()).or_default().push(event);
        by_page.entry(event.page_id).or_default().push(event);
        let entry = days.entry(time::day(event.ts)).or_insert_with(|| DayAccum {
            edits: 0,
            articles: 0,
            bytes: 0,
            editors: HashSet::new(),
        });
        entry.edits += 1;
        if event.creation {
            entry.articles += 1;
        }
        entry.bytes += event.delta.max(0);
        entry.editors.insert(event.user.clone());

        if event.ts >= first_day_ts {
            let per_user = day_leaders
                .entry(event.ts.div_euclid(86_400))
                .or_default()
                .entry(event.user.as_str())
                .or_insert((0, 0));
            per_user.0 += 1;
            if event.creation {
                per_user.1 += 1;
            }
        }
    }

    let mut users = Vec::with_capacity(participants.len());
    for participant in participants {
        let user_events = by_user
            .get(participant.name.as_str())
            .cloned()
            .unwrap_or_default();
        let info = meta.get(&participant.name).cloned().unwrap_or_default();
        let group = ui_group(&participant.status, &info.groups).to_string();
        let bot = info.groups.iter().any(|g| g == "bot");
        let admin = info.groups.iter().any(|g| g == "sysop");
        let reviewer = group == "reviewer";

        let mut edits_total = 0;
        let mut articles_total = 0;
        let mut bytes_total = 0;
        let mut net_total = 0;
        let mut edits_today = 0;
        let mut articles_today = 0;
        let mut bytes_today = 0;
        let mut net_today = 0;
        let mut edits_yesterday = 0;
        let mut articles_yesterday = 0;
        let mut bytes_yesterday = 0;
        let mut net_yesterday = 0;
        let mut edits_1h = 0;
        let mut edits_6h = 0;
        let mut edits_24h = 0;
        let mut edits_72h = 0;
        let mut edits_7d = 0;
        let mut edits_month = 0;
        let mut edits_prev_24h = 0;
        let mut articles_1h = 0;
        let mut articles_6h = 0;
        let mut articles_24h = 0;
        let mut articles_7d = 0;
        let mut timestamps = Vec::with_capacity(user_events.len());
        let mut creation_ts = Vec::new();

        for event in &user_events {
            let articles = i64::from(event.creation);
            let positive = event.delta.max(0);
            edits_total += 1;
            articles_total += articles;
            net_total += event.delta;
            bytes_total += positive;
            timestamps.push(event.ts);
            if event.creation {
                creation_ts.push(event.ts);
            }
            if event.ts >= today {
                edits_today += 1;
                articles_today += articles;
                net_today += event.delta;
                bytes_today += positive;
            } else if event.ts >= yesterday {
                edits_yesterday += 1;
                articles_yesterday += articles;
                net_yesterday += event.delta;
                bytes_yesterday += positive;
            }
            if event.ts >= now - 3_600 {
                edits_1h += 1;
                articles_1h += articles;
            }
            if event.ts >= now - 6 * 3_600 {
                edits_6h += 1;
                articles_6h += articles;
            }
            if event.ts >= now - 86_400 {
                edits_24h += 1;
                articles_24h += articles;
            } else if event.ts >= now - 2 * 86_400 {
                edits_prev_24h += 1;
            }
            if event.ts >= now - 72 * 3_600 {
                edits_72h += 1;
            }
            if event.ts >= now - 7 * 86_400 {
                edits_7d += 1;
                articles_7d += articles;
            }
            if event.ts >= now - 30 * 86_400 {
                edits_month += 1;
            }
        }

        timestamps.sort_unstable();
        creation_ts.sort_unstable();
        let change_24h = pct(edits_24h, edits_prev_24h);
        users.push(UserRow {
            name: participant.name.clone(),
            status: participant.status.clone(),
            group,
            registered: info.registered,
            editcount: info.editcount,
            bot,
            admin,
            reviewer,
            wiki_groups: info.groups.clone(),
            edits_total,
            articles_total,
            bytes_total,
            net_total,
            edits_today,
            articles_today,
            bytes_today,
            net_today,
            edits_yesterday,
            articles_yesterday,
            bytes_yesterday,
            net_yesterday,
            edits_1h,
            edits_6h,
            edits_24h,
            edits_72h,
            edits_7d,
            edits_month,
            edits_prev_24h,
            articles_1h,
            articles_6h,
            articles_24h,
            articles_7d,
            first_ts: timestamps.first().copied(),
            last_ts: timestamps.last().copied(),
            avg_gap_s: average_gap(&timestamps),
            avg_article_gap_s: average_gap(&creation_ts),
            moving_7d: edits_7d as f64 / 7.0,
            change_24h,
            share_24h: 0,
        });
    }

    let total_24h: i64 = users.iter().map(|user| user.edits_24h).sum();
    for user in &mut users {
        user.share_24h = if total_24h > 0 {
            (user.edits_24h * 100 + total_24h / 2) / total_24h
        } else {
            0
        };
    }

    users.sort_by(|a, b| {
        b.edits_total
            .cmp(&a.edits_total)
            .then_with(|| a.name.cmp(&b.name))
    });

    // Per creation event, in ascending creation order: the gap to the
    // previous creation of the same creator. The first article of each
    // creator has no gap. Keyed by revision id, not page id: a page can be
    // recreated (or appear twice) and each event keeps its own gap.
    let mut creations: Vec<&Event> = events
        .iter()
        .filter(|event| event.creation && event.ts >= start && event.ts <= end)
        .collect();
    creations.sort_by_key(|event| (event.user.as_str(), event.ts, event.page_id));
    let mut prev_gap: HashMap<i64, Option<i64>> = HashMap::new();
    let mut previous: Option<(&str, i64)> = None;
    for event in creations {
        let gap = match previous {
            Some((user, ts)) if user == event.user => Some(event.ts - ts),
            _ => None,
        };
        prev_gap.insert(event.rev_id, gap);
        previous = Some((event.user.as_str(), event.ts));
    }

    let mut articles: Vec<ArticleRow> = events
        .iter()
        .filter(|event| event.creation && event.ts >= start && event.ts <= end)
        .map(|event| {
            let meta = articles_meta.get(&event.page_id);
            ArticleRow {
                page_id: event.page_id,
                title: event.title.clone(),
                creator: event.user.clone(),
                created_ts: event.ts,
                created: time::day(event.ts),
                bytes: event.size.max(0),
                edits: by_page
                    .get(&event.page_id)
                    .map(|list| list.len() as i64)
                    .unwrap_or(1),
                refs: meta.and_then(|meta| meta.refs),
                langlinks: meta.and_then(|meta| meta.langlinks),
                images: meta.and_then(|meta| meta.images),
                categories: meta.and_then(|meta| meta.categories),
                infobox: meta.and_then(|meta| meta.infobox),
                prev_gap_s: prev_gap.get(&event.rev_id).copied().flatten(),
                status: meta.map(|meta| meta.status).unwrap_or_default(),
            }
        })
        .collect();
    articles.sort_by(|a, b| {
        b.created_ts
            .cmp(&a.created_ts)
            .then_with(|| a.title.cmp(&b.title))
    });

    let mut daily: Vec<DailyRow> = Vec::new();
    let first_day = time::days_from_civil(2026, 12, 10);
    let last_day = now.div_euclid(86_400);
    for offset in first_day..=last_day {
        let day = time::day(offset * 86_400);
        let entry = days.remove(&day);
        daily.push(DailyRow {
            day,
            edits: entry.as_ref().map(|d| d.edits).unwrap_or(0),
            articles: entry.as_ref().map(|d| d.articles).unwrap_or(0),
            editors: entry.as_ref().map(|d| d.editors.len() as i64).unwrap_or(0),
            bytes: entry.as_ref().map(|d| d.bytes).unwrap_or(0),
        });
    }

    // Newest first: each day's top editor and top article creator. Days with
    // no activity stay in the list with empty entries, so the home list always
    // covers the same seven-day span.
    let mut daily_top = Vec::with_capacity((today_index - first_index + 1).max(0) as usize);
    for day_index in (first_index..=today_index).rev() {
        let per_user = day_leaders.get(&day_index);
        let leader = |pick: fn(&(i64, i64)) -> i64| -> DayTopEntry {
            match per_user {
                Some(per_user) => {
                    top_entry(per_user.iter().map(|(name, counts)| (*name, pick(counts))))
                }
                None => DayTopEntry::default(),
            }
        };
        daily_top.push(DayTop {
            date: time::day(day_index * 86_400),
            edits: leader(|counts| counts.0),
            articles: leader(|counts| counts.1),
        });
    }

    // The UI is Arabic-only: a MediaWiki group with no label in
    // WIKI_GROUP_LABELS is dropped rather than shown under its English API key.
    let mut wiki_group_accum: HashMap<&str, WikiGroupAccum> = HashMap::new();
    for user in &users {
        for group in &user.wiki_groups {
            if IMPLICIT_GROUPS.contains(&group.as_str())
                || !WIKI_GROUP_LABELS
                    .iter()
                    .any(|(key, _)| *key == group.as_str())
            {
                continue;
            }
            let entry = wiki_group_accum.entry(group.as_str()).or_default();
            entry.members += 1;
            entry.today += user.edits_today;
            entry.yesterday += user.edits_yesterday;
            entry.articles_today += user.articles_today;
        }
    }

    // Known groups, in precedence order.
    let mut groups = Vec::new();
    for (key, name) in WIKI_GROUP_LABELS {
        if let Some(accum) = wiki_group_accum.remove(*key) {
            groups.push(GroupRow {
                key: (*key).into(),
                name: (*name).into(),
                today: accum.today,
                yesterday: accum.yesterday,
                pct: pct(accum.today, accum.yesterday),
                articles_today: accum.articles_today,
                members: accum.members,
            });
        }
    }

    let accepted_total = participants.iter().filter(|p| p.status == "مقبول").count();
    let new_total = participants.len().saturating_sub(accepted_total);

    Snapshot {
        generated_at: now,
        source: String::new(),
        window_start: start,
        window_end: end,
        participants_total: participants.len(),
        accepted_total,
        new_total,
        users,
        articles,
        daily,
        daily_top,
        groups,
    }
}

fn average_gap(timestamps: &[i64]) -> Option<i64> {
    if timestamps.len() < 2 {
        return None;
    }
    let mut total = 0_i64;
    for pair in timestamps.windows(2) {
        total += pair[1] - pair[0];
    }
    Some(total / (timestamps.len() as i64 - 1))
}

/// Highest count wins; equal counts keep the name that sorts first, so the
/// leaderboard does not depend on `HashMap` iteration order.
fn top_entry<'a>(entries: impl Iterator<Item = (&'a str, i64)>) -> DayTopEntry {
    let mut best: Option<(&str, i64)> = None;
    for (name, count) in entries {
        if count <= 0 {
            continue;
        }
        let replace = match best {
            None => true,
            Some((best_name, best_count)) => {
                count > best_count || (count == best_count && name < best_name)
            }
        };
        if replace {
            best = Some((name, count));
        }
    }
    match best {
        Some((name, count)) => DayTopEntry {
            name: name.to_string(),
            count,
        },
        None => DayTopEntry::default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn creation(rev_id: i64, ts: i64, page_id: i64) -> Event {
        Event {
            rev_id,
            user: "Alpha".into(),
            ts,
            page_id,
            title: format!("article-{page_id}"),
            parent_id: 0,
            size: 100,
            prev_size: 0,
            delta: 100,
            creation: true,
            minor: false,
        }
    }

    #[test]
    fn recreated_page_keeps_each_events_own_gap() {
        let now = COMPETITION_START + 7 * 86_400;
        let participants = vec![Participant {
            name: "Alpha".into(),
            status: "مقبول".into(),
        }];
        // Two parent-less revisions of page 7, with an earlier creation in
        // between, so each event has a different gap to the previous one.
        let events = vec![
            creation(10, COMPETITION_START + 1_000, 1),
            creation(11, COMPETITION_START + 4_000, 7),
            creation(12, COMPETITION_START + 40_000, 7),
        ];
        let snapshot = build_snapshot(
            now,
            &participants,
            &HashMap::new(),
            &events,
            &HashMap::new(),
        );
        let mut gaps: Vec<(i64, Option<i64>)> = snapshot
            .articles
            .iter()
            .filter(|article| article.page_id == 7)
            .map(|article| (article.created_ts, article.prev_gap_s))
            .collect();
        gaps.sort_unstable();
        assert_eq!(
            gaps,
            [
                (COMPETITION_START + 4_000, Some(3_000)),
                (COMPETITION_START + 40_000, Some(36_000)),
            ]
        );
    }
}
