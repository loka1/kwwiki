use std::collections::HashMap;

use super::*;

fn event(rev_id: i64, user: &str, ts: i64, page_id: i64, creation: bool) -> Event {
    Event {
        rev_id,
        user: user.into(),
        ts,
        page_id,
        title: format!("article-{page_id}"),
        parent_id: if creation { 0 } else { rev_id - 1 },
        size: 5_000,
        prev_size: 0,
        delta: 5_000,
        creation,
        minor: false,
    }
}

#[test]
fn builds_user_windows_and_articles() {
    let now = 1_796_860_800 + 2 * 86_400 + 3_600;
    let participants = vec![
        Participant {
            name: "Alpha".into(),
            status: "مقبول".into(),
        },
        Participant {
            name: "Beta".into(),
            status: "جديد".into(),
        },
    ];
    let events = vec![
        event(1, "Alpha", now - 7_200, 10, true),
        event(2, "Alpha", now - 600, 11, false),
        event(3, "Beta", now - 30, 12, true),
    ];
    let snapshot = build_snapshot(
        now,
        &participants,
        &HashMap::new(),
        &events,
        &HashMap::new(),
    );
    assert_eq!(snapshot.participants_total, 2);
    assert_eq!(snapshot.accepted_total, 1);
    assert_eq!(snapshot.new_total, 1);
    let alpha = snapshot.users.iter().find(|u| u.name == "Alpha").unwrap();
    assert_eq!(alpha.edits_total, 2);
    assert_eq!(alpha.articles_total, 1);
    assert_eq!(alpha.edits_1h, 1);
    assert_eq!(alpha.edits_today, 1);
    assert_eq!(alpha.articles_today, 0);
    assert_eq!(alpha.articles_yesterday, 1);
    assert_eq!(snapshot.articles.len(), 2);
    let today = snapshot.daily.last().unwrap();
    assert_eq!(today.edits, 2);
    assert_eq!(today.editors, 2);
}

#[test]
fn counts_edits_in_the_72_hour_window() {
    let now = COMPETITION_START + 5 * 86_400;
    let participants = vec![Participant {
        name: "Alpha".into(),
        status: "مقبول".into(),
    }];
    let events = vec![
        event(1, "Alpha", now - 72 * 3_600, 10, false),
        event(2, "Alpha", now - 72 * 3_600 - 1, 11, false),
        event(3, "Alpha", now - 1, 12, false),
    ];
    let snapshot = build_snapshot(
        now,
        &participants,
        &HashMap::new(),
        &events,
        &HashMap::new(),
    );
    let alpha = &snapshot.users[0];
    // The window includes exactly 72 hours back; one second older is out.
    assert_eq!(alpha.edits_72h, 2);
    assert_eq!(alpha.edits_7d, 3);
    assert_eq!(alpha.edits_month, 3);
}

#[test]
fn copies_article_metadata_and_creation_gaps() {
    let now = COMPETITION_START + 5 * 86_400;
    let participants = vec![Participant {
        name: "Alpha".into(),
        status: "مقبول".into(),
    }];
    let events = vec![
        event(1, "Alpha", now - 3_600, 10, true),
        event(2, "Alpha", now - 1_800, 11, true),
        event(3, "Beta", now - 900, 12, true),
    ];
    let mut articles_meta = HashMap::new();
    articles_meta.insert(
        10,
        ArticleMeta {
            refs: Some(4),
            langlinks: Some(2),
            images: Some(5),
            categories: Some(6),
            infobox: Some(true),
            ..Default::default()
        },
    );
    let snapshot = build_snapshot(now, &participants, &HashMap::new(), &events, &articles_meta);
    let row = |page_id: i64| {
        snapshot
            .articles
            .iter()
            .find(|article| article.page_id == page_id)
            .unwrap()
    };

    let first = row(10);
    assert_eq!(first.refs, Some(4));
    assert_eq!(first.langlinks, Some(2));
    assert_eq!(first.images, Some(5));
    assert_eq!(first.categories, Some(6));
    assert_eq!(first.infobox, Some(true));
    assert_eq!(first.prev_gap_s, None);

    let second = row(11);
    assert_eq!(second.prev_gap_s, Some(1_800));
    assert_eq!(second.refs, None);
    assert_eq!(second.infobox, None);

    // Another creator starts a new chain: no gap.
    assert_eq!(row(12).prev_gap_s, None);
}

#[test]
fn pulse_groups_come_from_wiki_groups_not_contest_status() {
    let now = COMPETITION_START + 2 * 86_400 + 3_600;
    let participants = vec![
        Participant {
            name: "Alpha".into(),
            status: "مقبول".into(),
        },
        Participant {
            name: "Beta".into(),
            status: "جديد".into(),
        },
        Participant {
            name: "Gamma".into(),
            status: "مقبول".into(),
        },
        Participant {
            name: "Delta".into(),
            status: "جديد".into(),
        },
        Participant {
            name: "Epsilon".into(),
            status: "مقبول".into(),
        },
    ];
    let mut meta = HashMap::new();
    meta.insert(
        "Alpha".into(),
        UserMeta {
            groups: vec!["user".into(), "autoconfirmed".into(), "sysop".into()],
            ..Default::default()
        },
    );
    meta.insert(
        "Beta".into(),
        UserMeta {
            groups: vec!["user".into(), "autoconfirmed".into(), "rollbacker".into()],
            ..Default::default()
        },
    );
    meta.insert(
        "Gamma".into(),
        UserMeta {
            groups: vec!["user".into(), "*".into()],
            ..Default::default()
        },
    );
    meta.insert(
        "Delta".into(),
        UserMeta {
            groups: vec!["user".into(), "patroller".into()],
            ..Default::default()
        },
    );
    meta.insert(
        "Epsilon".into(),
        UserMeta {
            groups: vec![
                "user".into(),
                "abusefilter".into(),
                "event-organizer".into(),
                "extendedmover".into(),
                "interface-admin".into(),
                "temporary-account-viewer".into(),
                "somefutureright".into(),
            ],
            ..Default::default()
        },
    );

    let events = vec![
        event(1, "Alpha", now - 60, 10, true),
        event(2, "Alpha", now - 120, 11, false),
        event(3, "Beta", now - 86_460, 12, true),
    ];
    let snapshot = build_snapshot(now, &participants, &meta, &events, &HashMap::new());

    let keys: Vec<&str> = snapshot
        .groups
        .iter()
        .map(|group| group.key.as_str())
        .collect();
    assert_eq!(
        keys,
        [
            "sysop",
            "interface-admin",
            "temporary-account-viewer",
            "abusefilter",
            "patroller",
            "rollbacker",
            "extendedmover",
            "autoconfirmed",
            "event-organizer",
        ]
    );

    let group = |key: &str| {
        snapshot
            .groups
            .iter()
            .find(|group| group.key == key)
            .unwrap()
    };

    let sysop = group("sysop");
    assert_eq!(sysop.name, "إداريون");
    assert_eq!(sysop.members, 1);
    assert_eq!(sysop.today, 2);
    assert_eq!(sysop.articles_today, 1);

    let rollbacker = group("rollbacker");
    assert_eq!(rollbacker.name, "مسترجعون");
    assert_eq!(rollbacker.today, 0);
    assert_eq!(rollbacker.yesterday, 1);
    assert_eq!(rollbacker.pct, -100);

    assert_eq!(group("interface-admin").name, "إداريو واجهة");
    assert_eq!(
        group("temporary-account-viewer").name,
        "مستخدمو حسابات مؤقتة"
    );
    assert_eq!(group("abusefilter").name, "محررو مرشحات الإساءة");
    assert_eq!(group("patroller").name, "خفراء");
    assert_eq!(group("extendedmover").name, "ناقلو صفحات");
    assert_eq!(group("event-organizer").name, "منظمو فعاليات");
    assert_eq!(group("autoconfirmed").members, 2);

    // Arabic-only UI: a group with no Arabic label is dropped, never
    // emitted with its English API key.
    assert!(snapshot
        .groups
        .iter()
        .all(|group| group.key != "somefutureright"));
    assert!(snapshot.groups.iter().all(|group| group
        .name
        .chars()
        .any(|c| ('\u{0600}'..='\u{06ff}').contains(&c))));

    for contest in ["accepted", "new", "admin", "reviewer"] {
        assert!(!keys.contains(&contest));
    }
    assert!(!keys.contains(&"user"));
    assert!(!keys.contains(&"*"));

    // The contest bucket used by filters and the monitor table is intact.
    let alpha = snapshot
        .users
        .iter()
        .find(|user| user.name == "Alpha")
        .unwrap();
    assert_eq!(alpha.group, "admin");
    assert!(alpha.wiki_groups.iter().any(|group| group == "sysop"));
}

#[test]
fn unchanged_index_cards_are_flat() {
    let now = COMPETITION_START + 86_400 + 3_600;
    let participants = vec![Participant {
        name: "Alpha".into(),
        status: "مقبول".into(),
    }];
    let events = vec![
        event(1, "Alpha", COMPETITION_START + 43_200, 10, true),
        event(2, "Alpha", now - 1_800, 11, true),
    ];
    let snapshot = build_snapshot(
        now,
        &participants,
        &HashMap::new(),
        &events,
        &HashMap::new(),
    );
    let content = snapshot.home_content(
        crate::i18n::messages(crate::i18n::Locale::Ar),
        crate::i18n::Locale::Ar,
    );
    assert_eq!(content.indices.len(), 4);
    for card in &content.indices {
        assert_eq!(card.change, "0%");
        assert_eq!(card.dir, "flat");
    }
}

#[test]
fn home_content_uses_snapshot_numbers() {
    let now = 1_796_860_800 + 86_400 + 3_600;
    let participants = vec![Participant {
        name: "Alpha".into(),
        status: "مقبول".into(),
    }];
    let events = vec![event(1, "Alpha", now - 60, 10, true)];
    let snapshot = build_snapshot(
        now,
        &participants,
        &HashMap::new(),
        &events,
        &HashMap::new(),
    );
    let content = snapshot.home_content(
        crate::i18n::messages(crate::i18n::Locale::Ar),
        crate::i18n::Locale::Ar,
    );
    assert_eq!(content.stats[0].value, "1");
    assert_eq!(content.stats[4].note, "تعديل واحد");
    assert_eq!(content.stats[5].note, "مقالة واحدة");
    assert!(content.today_stats[1].value.contains('1'));
    assert_eq!(content.indices.len(), 4);
    assert!(!content.updated_at.is_empty());
}

#[test]
fn daily_top_lists_yesterday_leaders_newest_first() {
    // Eight days after the window start: the last seven UTC days all fall
    // inside the competition, so none is clamped away.
    let now = COMPETITION_START + 8 * 86_400 + 3_600;
    let today = now.div_euclid(86_400) * 86_400;
    let yesterday = today - 86_400;
    let participants = ["Alpha", "Beta", "Gamma", "Delta"]
        .into_iter()
        .map(|name| Participant {
            name: name.into(),
            status: "مقبول".into(),
        })
        .collect::<Vec<_>>();
    let events = vec![
        // Yesterday: Alpha and Beta tie at three edits; Alpha wins by name.
        event(1, "Alpha", yesterday + 100, 10, false),
        event(2, "Alpha", yesterday + 200, 11, false),
        event(3, "Alpha", yesterday + 300, 12, true),
        event(4, "Beta", yesterday + 400, 13, false),
        event(5, "Beta", yesterday + 500, 14, false),
        event(6, "Beta", yesterday + 600, 15, true),
        // Gamma leads creations yesterday with two.
        event(7, "Gamma", yesterday + 700, 16, false),
        event(8, "Gamma", yesterday + 800, 17, true),
        event(9, "Gamma", yesterday + 900, 18, true),
        // Today: Delta leads every measure with two edits and one creation.
        event(10, "Delta", today + 100, 19, false),
        event(11, "Delta", today + 200, 20, true),
        event(12, "Alpha", today + 300, 21, false),
    ];
    let snapshot = build_snapshot(
        now,
        &participants,
        &HashMap::new(),
        &events,
        &HashMap::new(),
    );

    assert_eq!(snapshot.daily_top.len(), 7);
    let expected_dates: Vec<String> = (0..7)
        .map(|offset| crate::time::day(today - offset * 86_400))
        .collect();
    let dates: Vec<&str> = snapshot
        .daily_top
        .iter()
        .map(|day| day.date.as_str())
        .collect();
    assert_eq!(dates, expected_dates);

    let top_today = &snapshot.daily_top[0];
    assert_eq!(top_today.date, crate::time::day(today));
    assert_eq!(top_today.edits.name, "Delta");
    assert_eq!(top_today.edits.count, 2);
    assert_eq!(top_today.articles.name, "Delta");
    assert_eq!(top_today.articles.count, 1);

    let top_yesterday = &snapshot.daily_top[1];
    assert_eq!(top_yesterday.date, crate::time::day(yesterday));
    assert_eq!(top_yesterday.edits.name, "Alpha");
    assert_eq!(top_yesterday.edits.count, 3);
    assert_eq!(top_yesterday.articles.name, "Gamma");
    assert_eq!(top_yesterday.articles.count, 2);

    // A day without activity keeps its row with empty entries.
    let quiet = &snapshot.daily_top[2];
    assert_eq!(quiet.edits.name, "");
    assert_eq!(quiet.edits.count, 0);
    assert_eq!(quiet.articles.count, 0);
}
