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
    let content = snapshot.home_content();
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
    let content = snapshot.home_content();
    assert_eq!(content.stats[0].value, "1");
    assert_eq!(content.stats[4].note, "تعديل واحد");
    assert_eq!(content.stats[5].note, "مقالة واحدة");
    assert!(content.today_stats[1].value.contains('1'));
    assert_eq!(content.indices.len(), 4);
    assert!(!content.updated_at.is_empty());
}
