use crate::content::{self, HomeContent, Stat};
use crate::i18n::{self, Locale, Messages};
use crate::time;

use super::snapshot::{DailyRow, Snapshot, UserRow};
use super::{pct, COMPETITION_END};

impl Snapshot {
    pub fn home_content(&self, t: &Messages, locale: Locale) -> HomeContent {
        let mut content = content::home();
        if self.users.is_empty() {
            // Localize labels even for the empty snapshot placeholder.
            localize_home_labels(&mut content, t);
            for stat in content
                .stats
                .iter_mut()
                .chain(content.today_stats.iter_mut())
            {
                stat.value = "—".into();
                stat.note = t.waiting_first_update.into();
            }
            for index in content.indices.iter_mut() {
                index.value = "—".into();
                index.change = "—".into();
                index.dir = "flat".into();
                index.spark = "0,14 100,14".into();
            }
            return content;
        }
        content.updated_at = time::format_iso(self.generated_at);
        content.source = self.source.clone();
        localize_home_labels(&mut content, t);

        let total_edits: i64 = self.users.iter().map(|u| u.edits_total).sum();
        let total_articles: i64 = self.users.iter().map(|u| u.articles_total).sum();
        let today_edits: i64 = self.users.iter().map(|u| u.edits_today).sum();
        let today_articles: i64 = self.users.iter().map(|u| u.articles_today).sum();
        let yesterday_edits: i64 = self.users.iter().map(|u| u.edits_yesterday).sum();
        let yesterday_articles: i64 = self.users.iter().map(|u| u.articles_yesterday).sum();
        let active_today = self.users.iter().filter(|u| u.edits_today > 0).count();
        let active_yesterday = self.users.iter().filter(|u| u.edits_yesterday > 0).count();
        let top_editor = self.top(|u| u.edits_total);
        let top_creator = self.top(|u| u.articles_total);
        let top_editor_today = self.top(|u| u.edits_today);
        let top_creator_today = self.top(|u| u.articles_today);
        let least = self.users.iter().min_by_key(|u| u.edits_total);
        let least_today = self
            .users
            .iter()
            .filter(|u| u.edits_today > 0)
            .min_by_key(|u| u.edits_today);
        let remaining_days = ((COMPETITION_END - self.generated_at).max(0) + 86_399) / 86_400;

        let set_stat = |stats: &mut Vec<Stat>, index: usize, value: String, note: String| {
            if let Some(stat) = stats.get_mut(index) {
                stat.value = value;
                stat.note = note;
            }
        };

        let accepted_forms = t.accepted_forms;
        let new_participant_forms = t.new_participant_forms;
        let participant_forms = t.participant_forms;
        let day_forms = t.day_forms;

        set_stat(
            &mut content.stats,
            0,
            time::format_num(self.participants_total as i64),
            format!(
                "{} + {}",
                i18n::count(locale, self.accepted_total as i64, accepted_forms),
                i18n::count(locale, self.new_total as i64, new_participant_forms)
            ),
        );
        set_stat(
            &mut content.stats,
            1,
            time::format_num(total_articles),
            t.during_competition.into(),
        );
        set_stat(
            &mut content.stats,
            2,
            time::format_num(total_edits),
            t.participants_edits_total.into(),
        );
        set_stat(
            &mut content.stats,
            3,
            time::format_num(today_articles),
            t.since_today_utc.into(),
        );
        set_stat(
            &mut content.stats,
            4,
            name_or(top_editor),
            top_editor
                .map(|u| i18n::count(locale, u.edits_total, t.edit_forms))
                .unwrap_or_else(|| t.no_edits.into()),
        );
        set_stat(
            &mut content.stats,
            5,
            name_or(top_creator),
            top_creator
                .map(|u| i18n::count(locale, u.articles_total, t.article_forms))
                .unwrap_or_else(|| t.no_articles_label.into()),
        );
        set_stat(
            &mut content.stats,
            6,
            name_or(least),
            least
                .map(|u| least_note(u, t, locale))
                .unwrap_or_else(|| t.no_participants.into()),
        );
        set_stat(
            &mut content.stats,
            7,
            i18n::count(locale, remaining_days, day_forms),
            t.until_end_date.into(),
        );

        set_stat(
            &mut content.today_stats,
            0,
            time::format_num(active_today as i64),
            format!(
                "{} {}",
                t.of_total_prefix,
                i18n::count(locale, self.participants_total as i64, participant_forms)
            ),
        );
        set_stat(
            &mut content.today_stats,
            1,
            time::format_num(today_articles),
            t.since_today_utc.into(),
        );
        set_stat(
            &mut content.today_stats,
            2,
            time::format_num(today_edits),
            t.since_today_utc.into(),
        );
        set_stat(
            &mut content.today_stats,
            3,
            name_or(top_editor_today),
            top_editor_today
                .map(|u| i18n::count(locale, u.edits_today, t.edit_forms))
                .unwrap_or_else(|| t.no_edits.into()),
        );
        set_stat(
            &mut content.today_stats,
            4,
            name_or(top_creator_today),
            top_creator_today
                .map(|u| i18n::count(locale, u.articles_today, t.article_forms))
                .unwrap_or_else(|| t.no_articles_label.into()),
        );
        set_stat(
            &mut content.today_stats,
            5,
            name_or(least_today),
            least_today
                .map(|u| i18n::count(locale, u.edits_today, t.edit_forms))
                .unwrap_or_else(|| t.no_edits_today_label.into()),
        );
        set_stat(
            &mut content.today_stats,
            6,
            i18n::count(locale, remaining_days, day_forms),
            t.until_end_date.into(),
        );

        let edits_change = pct(today_edits, yesterday_edits);
        let articles_change = pct(today_articles, yesterday_articles);
        let existing_today = (today_edits - today_articles).max(0);
        let existing_yesterday = (yesterday_edits - yesterday_articles).max(0);
        let existing_change = pct(existing_today, existing_yesterday);
        let editors_change = pct(active_today as i64, active_yesterday as i64);

        let cards = [
            (
                today_articles,
                articles_change,
                spark_values(&self.daily, |d| d.articles),
            ),
            (
                today_edits,
                edits_change,
                spark_values(&self.daily, |d| d.edits),
            ),
            (
                existing_today,
                existing_change,
                spark_values(&self.daily, |d| (d.edits - d.articles).max(0)),
            ),
            (
                active_today as i64,
                editors_change,
                spark_values(&self.daily, |d| d.editors),
            ),
        ];
        for (index, (value, change, spark)) in cards.into_iter().enumerate() {
            if let Some(card) = content.indices.get_mut(index) {
                card.value = time::format_num(value);
                card.change = change_text(change);
                card.dir = if change > 0 {
                    "up".into()
                } else if change < 0 {
                    "down".into()
                } else {
                    "flat".into()
                };
                card.spark = spark;
            }
        }
        content
    }
}

fn localize_home_labels(content: &mut HomeContent, t: &Messages) {
    let stat_labels = [
        t.stat_participants,
        t.stat_articles,
        t.stat_edits,
        t.stat_articles_today,
        t.stat_top_editor,
        t.stat_top_creator,
        t.stat_least_active,
        t.stat_remaining,
    ];
    for (i, label) in stat_labels.into_iter().enumerate() {
        if let Some(stat) = content.stats.get_mut(i) {
            stat.label = label.into();
        }
    }
    content.today_title = t.today_summary_title.into();
    let today_labels = [
        t.stat_active_today,
        t.stat_articles_created_today,
        t.stat_edits_today,
        t.stat_top_editor_today,
        t.stat_top_creator_today,
        t.stat_least_active_today,
        t.stat_remaining,
    ];
    for (i, label) in today_labels.into_iter().enumerate() {
        if let Some(stat) = content.today_stats.get_mut(i) {
            stat.label = label.into();
        }
    }
    let index_names = [
        t.index_articles_today,
        t.index_edits_today,
        t.index_existing_edits_today,
        t.index_active_users_today,
    ];
    for (i, name) in index_names.into_iter().enumerate() {
        if let Some(index) = content.indices.get_mut(i) {
            index.name = name.into();
        }
    }
}

fn name_or(row: Option<&UserRow>) -> String {
    row.map(|u| u.name.clone()).unwrap_or_else(|| "—".into())
}

fn least_note(row: &UserRow, t: &Messages, locale: Locale) -> String {
    if row.edits_total == 0 {
        t.no_edits.into()
    } else {
        i18n::count(locale, row.edits_total, t.edit_forms)
    }
}

fn change_text(change: i64) -> String {
    if change > 0 {
        format!("+{change}%")
    } else {
        format!("{change}%")
    }
}

fn spark_values(daily: &[DailyRow], pick: impl Fn(&DailyRow) -> i64) -> String {
    let mut values: Vec<i64> = daily.iter().rev().take(7).map(pick).collect();
    values.reverse();
    if values.len() < 2 {
        return "0,14 100,14".into();
    }
    let min = *values.iter().min().unwrap_or(&0);
    let max = *values.iter().max().unwrap_or(&0);
    let span = (values.len() - 1) as f64;
    values
        .iter()
        .enumerate()
        .map(|(i, value)| {
            let x = (i as f64 / span * 100.0).round() as i64;
            let y = if max == min {
                14
            } else {
                (24.0 - ((value - min) as f64 / (max - min) as f64) * 20.0).round() as i64
            };
            format!("{x},{y}")
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use crate::time::arabic_count;

    #[test]
    fn arabic_count_uses_number_agreement() {
        let edits = |n| arabic_count(n, "تعديل واحد", "تعديلان", "تعديلات", "تعديلًا");
        assert_eq!(edits(1), "تعديل واحد");
        assert_eq!(edits(2), "تعديلان");
        assert_eq!(edits(3), "3 تعديلات");
        assert_eq!(edits(11), "11 تعديلًا");

        let articles = |n| arabic_count(n, "مقالة واحدة", "مقالتان", "مقالات", "مقالة");
        assert_eq!(articles(1), "مقالة واحدة");
        assert_eq!(articles(2), "مقالتان");
        assert_eq!(articles(3), "3 مقالات");
        assert_eq!(articles(11), "11 مقالة");

        let new = |n| {
            arabic_count(
                n,
                "مشارك جديد",
                "مشاركان جديدان",
                "مشاركين جدد",
                "مشاركًا جديدًا",
            )
        };
        assert_eq!(new(1), "مشارك جديد");
        assert_eq!(new(2), "مشاركان جديدان");
        assert_eq!(new(3), "3 مشاركين جدد");
        assert_eq!(new(11), "11 مشاركًا جديدًا");
        assert_eq!(edits(1_000), "1,000 تعديلًا");
    }
}
