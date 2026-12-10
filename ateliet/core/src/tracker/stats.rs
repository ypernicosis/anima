//! Streaks, consistency and the numbers the screens show.
//!
//! The rules are deliberately plain: a day counts when the entry reaches the
//! target, a skip is neutral, and a period still in progress (today, this
//! week, this month) never breaks a streak before it ends. Quotas (3x a week,
//! 8x a month) are measured by period, not by day.

use super::model::{next_month, week_start, Cadence, Habit};
use chrono::{Datelike, Duration, NaiveDate, Weekday};

#[derive(Clone, Debug, Default)]
pub struct HabitStats {
    pub current: u32,
    pub longest: u32,
    pub done: bool,
    pub value: f32,
    pub progress: f32,
    pub consistency: f32,
    /// The window `consistency` was measured over, for the label.
    pub consistency_days: u32,
    /// Recent performance, weighted towards the last two weeks (0…1).
    pub strength: f32,
    pub total_done: u32,
    pub week_done: u32,
    pub week_target: u32,
    pub best_weekday: Option<Weekday>,
}

pub fn stats(h: &Habit, today: NaiveDate) -> HabitStats {
    let (current, longest) = streaks(h, today);
    let (week_done, week_target) = match h.cadence.quota() {
        Some(n) if h.cadence.is_weekly() => (h.week_progress(today).0, n),
        Some(n) if h.cadence.is_monthly() => (h.month_progress(today).0, n),
        _ => (h.count_done(week_start(today), week_start(today) + Duration::days(6)), 7),
    };
    let days = match h.cadence {
        Cadence::Monthly(_) => 90,
        Cadence::Weekly(_) => 28,
        _ => 30,
    };
    HabitStats {
        current,
        longest,
        done: h.met(today),
        value: h.value(today),
        progress: h.progress(today),
        consistency: consistency(h, today, days),
        consistency_days: days,
        strength: strength(h, today),
        total_done: h.count_done(h.start, today),
        week_done,
        week_target,
        best_weekday: best_weekday(h, today),
    }
}

/// (current, longest) in the cadence's own period: days for daily schedules,
/// weeks for weekly quotas, months for monthly ones.
pub fn streaks(h: &Habit, today: NaiveDate) -> (u32, u32) {
    match h.cadence {
        Cadence::Weekly(n) => streaks_quota_month(h, today, n.max(1), false),
        Cadence::Monthly(n) => streaks_quota_month(h, today, n.max(1), true),
        _ => streaks_days(h, today),
    }
}

fn streaks_days(h: &Habit, today: NaiveDate) -> (u32, u32) {
    let start = h.start.min(today);
    let mut current = 0;
    let mut d = today;
    let mut guard = 0;
    while d >= start && guard < 50_000 {
        if h.cadence.due_on(d, h.start) {
            if h.skipped(d) {
                // neutral
            } else if h.done(d) {
                current += 1;
            } else if d != today {
                break;
            }
        }
        d -= Duration::days(1);
        guard += 1;
    }

    let mut longest = 0;
    let mut run = 0;
    let mut d = start;
    while d <= today {
        if h.cadence.due_on(d, h.start) {
            if h.skipped(d) {
                // neutral
            } else if h.done(d) {
                run += 1;
                longest = longest.max(run);
            } else {
                run = 0;
            }
        }
        d += Duration::days(1);
    }
    (current, longest.max(current))
}

fn streaks_quota_month(h: &Habit, today: NaiveDate, quota: u32, monthly: bool) -> (u32, u32) {
    let start = h.start.min(today);
    let current_period = if monthly { super::model::month_start(today) } else { week_start(today) };
    let period_end = |p: NaiveDate| if monthly { next_month(p) - Duration::days(1) } else { p + Duration::days(6) };

    let mut current = 0;
    let mut p = current_period;
    let mut guard = 0;
    while period_end(p) >= start && guard < 5_000 {
        let from = p.max(start);
        let to = period_end(p).min(today);
        let done = if from <= to { h.count_done(from, to) } else { 0 };
        if done >= quota {
            current += 1;
        } else if p != current_period {
            // a past period that fell short breaks the run; the period in
            // progress gets until its last day
            if to >= start {
                break;
            }
        }
        p = if monthly { super::model::prev_month(p) } else { p - Duration::days(7) };
        guard += 1;
    }

    let mut longest = 0;
    let mut run = 0;
    let mut p = if monthly { super::model::month_start(start) } else { week_start(start) };
    while p <= current_period {
        let from = p.max(start);
        let to = period_end(p).min(today);
        let done = if from <= to { h.count_done(from, to) } else { 0 };
        if done >= quota {
            run += 1;
            longest = longest.max(run);
        } else if p != current_period {
            run = 0;
        }
        p = if monthly { next_month(p) } else { p + Duration::days(7) };
    }
    (current, longest.max(current))
}

/// Fraction of the scheduled days (or quota periods) completed in the last
/// `days` days. Skips leave the denominator; the period in progress is only
/// counted once it is met.
pub fn consistency(h: &Habit, today: NaiveDate, days: u32) -> f32 {
    let from = (today - Duration::days(days as i64 - 1)).max(h.start);
    if from > today {
        return 0.0;
    }
    match h.cadence {
        Cadence::Weekly(n) => {
            let mut done = 0;
            let mut total = 0;
            let mut p = week_start(from);
            while p <= today {
                let end = p + Duration::days(6);
                let a = p.max(from);
                let b = end.min(today);
                let is_current = p == week_start(today);
                let got = h.count_done(a, b);
                if !is_current || got >= n {
                    total += 1;
                    if got >= n {
                        done += 1;
                    }
                }
                p += Duration::days(7);
            }
            if total == 0 {
                0.0
            } else {
                done as f32 / total as f32
            }
        }
        Cadence::Monthly(n) => {
            let mut done = 0;
            let mut total = 0;
            let mut p = super::model::month_start(from);
            while p <= today {
                let end = next_month(p) - Duration::days(1);
                let a = p.max(from);
                let b = end.min(today);
                let is_current = p == super::model::month_start(today);
                let got = h.count_done(a, b);
                if !is_current || got >= n {
                    total += 1;
                    if got >= n {
                        done += 1;
                    }
                }
                p = next_month(p);
            }
            if total == 0 {
                0.0
            } else {
                done as f32 / total as f32
            }
        }
        _ => {
            let mut done = 0;
            let mut expected = 0;
            let mut d = from;
            while d <= today {
                if h.cadence.due_on(d, h.start) && !h.skipped(d) {
                    // the day in progress is not a miss yet
                    let pending_today = d == today && !h.done(d);
                    if !pending_today {
                        expected += 1;
                        if h.done(d) {
                            done += 1;
                        }
                    }
                }
                d += Duration::days(1);
            }
            if expected == 0 {
                0.0
            } else {
                done as f32 / expected as f32
            }
        }
    }
}

/// A Loop-style habit score: recent completions weigh more, and one bad day
/// does not erase a long run. Exponential weight with a 14-day half-life.
pub fn strength(h: &Habit, today: NaiveDate) -> f32 {
    let window = 84;
    let from = (today - Duration::days(window - 1)).max(h.start);
    if from > today {
        return 0.0;
    }
    let mut sum = 0.0;
    let mut weight = 0.0;
    match h.cadence.quota() {
        Some(quota) if h.cadence.is_weekly() => {
            let mut p = week_start(from);
            while p <= today {
                let end = p + Duration::days(6);
                let a = p.max(from);
                let b = end.min(today);
                let got = h.count_done(a, b) as f32 / quota as f32;
                let age = (today - p).num_days().max(0) as f32;
                let w = 0.5_f32.powf(age / 14.0);
                sum += got.clamp(0.0, 1.0) * w;
                weight += w;
                p += Duration::days(7);
            }
        }
        Some(quota) if h.cadence.is_monthly() => {
            let mut p = super::model::month_start(from);
            while p <= today {
                let end = next_month(p) - Duration::days(1);
                let a = p.max(from);
                let b = end.min(today);
                let got = h.count_done(a, b) as f32 / quota as f32;
                let age = (today - p).num_days().max(0) as f32;
                let w = 0.5_f32.powf(age / 14.0);
                sum += got.clamp(0.0, 1.0) * w;
                weight += w;
                p = next_month(p);
            }
        }
        _ => {
            let mut d = from;
            while d <= today {
                if h.cadence.due_on(d, h.start) && !h.skipped(d) {
                    let age = (today - d).num_days().max(0) as f32;
                    let w = 0.5_f32.powf(age / 14.0);
                    if h.done(d) {
                        sum += w;
                    }
                    weight += w;
                }
                d += Duration::days(1);
            }
        }
    }
    if weight == 0.0 {
        0.0
    } else {
        (sum / weight).clamp(0.0, 1.0)
    }
}

/// The weekday with the best completion ratio over the last 90 days, when at
/// least three samples make it meaningful.
pub fn best_weekday(h: &Habit, today: NaiveDate) -> Option<Weekday> {
    if h.cadence.quota().is_some() {
        return None;
    }
    let from = (today - Duration::days(89)).max(h.start);
    let mut total = [0u32; 7];
    let mut done = [0u32; 7];
    let mut d = from;
    while d <= today {
        if h.cadence.due_on(d, h.start) && !h.skipped(d) {
            let i = d.weekday().num_days_from_monday() as usize;
            total[i] += 1;
            if h.done(d) {
                done[i] += 1;
            }
        }
        d += Duration::days(1);
    }
    let mut best: Option<(usize, f32)> = None;
    for i in 0..7 {
        if total[i] < 3 {
            continue;
        }
        let ratio = done[i] as f32 / total[i] as f32;
        if best.is_none_or(|(_, r)| ratio > r) {
            best = Some((i, ratio));
        }
    }
    best.filter(|(_, r)| *r > 0.0).map(|(i, _)| match i {
        0 => Weekday::Mon,
        1 => Weekday::Tue,
        2 => Weekday::Wed,
        3 => Weekday::Thu,
        4 => Weekday::Fri,
        5 => Weekday::Sat,
        _ => Weekday::Sun,
    })
}

/// One cell of a heatmap.
#[derive(Clone, Copy, Debug)]
pub struct DayState {
    pub date: NaiveDate,
    pub scheduled: bool,
    pub done: bool,
    pub skip: bool,
    pub value: f32,
    pub progress: f32,
}

/// The last `days` days ending at `end`, oldest first.
pub fn day_states(h: &Habit, end: NaiveDate, days: u32) -> Vec<DayState> {
    let mut out = Vec::with_capacity(days as usize);
    let from = end - Duration::days(days as i64 - 1);
    let mut d = from;
    while d <= end {
        out.push(DayState {
            date: d,
            scheduled: h.cadence.due_on(d, h.start),
            done: h.done(d),
            skip: h.skipped(d),
            value: h.value(d),
            progress: h.progress(d),
        });
        d += Duration::days(1);
    }
    out
}

/// (done days, expected days) for one week, for the review note.
pub fn week_summary(h: &Habit, start: NaiveDate) -> (u32, u32) {
    let end = start + Duration::days(6);
    match h.cadence.quota() {
        Some(n) if h.cadence.is_weekly() => (h.count_done(start, end), n),
        Some(n) => {
            let weekly = ((n as f32) / 4.0).round().max(1.0) as u32;
            (h.count_done(start, end), weekly)
        }
        None => {
            let mut expected = 0;
            let mut d = start;
            while d <= end {
                if h.cadence.due_on(d, h.start) && !h.skipped(d) {
                    expected += 1;
                }
                d += Duration::days(1);
            }
            (h.count_done(start, end), expected)
        }
    }
}

/// The weekly review as a note: the numbers, then space to write.
pub fn review_note(habits: &[Habit], start: NaiveDate, today: NaiveDate) -> String {
    let end = start + Duration::days(6);
    let week = start.iso_week();
    let mut rows = String::new();
    let (mut done_total, mut expected_total) = (0, 0);
    for h in habits.iter().filter(|h| !h.archived) {
        if h.start > end {
            continue;
        }
        let (done, expected) = week_summary(h, start);
        done_total += done;
        expected_total += expected;
        let (streak, _) = streaks(h, today);
        let pct = if expected == 0 { 0 } else { ((done as f32 / expected as f32) * 100.0).round().min(100.0) as u32 };
        rows.push_str(&format!("| {} | {} | {} | {}% | {} |\n", h.name.replace('|', "\\|"), done, expected, pct, streak));
    }
    let overall = if expected_total == 0 { 0 } else { ((done_total as f32 / expected_total as f32) * 100.0).round().min(100.0) as u32 };
    format!(
        "---\ntracker: {}\nsemana: {}-W{:02}\ninicio: {}\nfim: {}\n---\n\n# Revisão da semana {}\n\n{} a {} · {}% do planejado\n\n| Hábito | Feitos | Esperado | Consistência | Sequência |\n| --- | --- | --- | --- | --- |\n{}\n## O que funcionou\n\n\n## O que atrapalhou\n\n\n## Ajustes para a próxima semana\n\n",
        super::model::REVIEW_KIND,
        week.year(),
        week.week(),
        start.format("%Y-%m-%d"),
        end.format("%Y-%m-%d"),
        week.week(),
        start.format("%d/%m"),
        end.format("%d/%m"),
        overall,
        rows
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tracker::model::{Entry, Habit};

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    fn habit(cadence: Cadence, start: &str) -> Habit {
        let mut h = Habit::new("Rotina/Teste.md", "Teste", "Geral", d(start));
        h.cadence = cadence;
        h
    }

    fn mark(h: &mut Habit, days: &[&str]) {
        for day in days {
            h.entries.insert(d(day), Entry::done(1.0));
        }
    }

    #[test]
    fn daily_streak_survives_an_unfinished_today() {
        let mut h = habit(Cadence::Daily, "2026-11-24");
        mark(&mut h, &["2026-11-29", "2026-11-30", "2026-12-01"]);
        assert_eq!(streaks(&h, d("2026-12-02")), (3, 3));
        // 2026-12-02 is today and has no entry yet: still three, not zero
        mark(&mut h, &["2026-12-02"]);
        assert_eq!(streaks(&h, d("2026-12-02")), (4, 4));
    }

    #[test]
    fn a_missed_day_breaks_the_streak() {
        let mut h = habit(Cadence::Daily, "2026-11-24");
        mark(&mut h, &["2026-11-27", "2026-11-28"]);
        assert_eq!(streaks(&h, d("2026-12-02")), (0, 2));
    }

    #[test]
    fn skips_do_not_break_the_streak() {
        let mut h = habit(Cadence::Daily, "2026-11-24");
        mark(&mut h, &["2026-11-29", "2026-11-30", "2026-12-01"]);
        h.entries.insert(d("2026-11-28"), Entry::skip());
        assert_eq!(streaks(&h, d("2026-12-01")), (3, 3));
        // a skip today is neutral: the run up to yesterday still stands
        h.entries.insert(d("2026-12-01"), Entry::skip());
        assert_eq!(streaks(&h, d("2026-12-01")), (2, 2));
    }

    #[test]
    fn weekday_habits_skip_unscheduled_days() {
        let mut h = habit(Cadence::Days(vec![1, 3, 5]), "2026-11-24");
        // Mon 30 Nov, Wed 2 Dec; Fri 27 Nov
        mark(&mut h, &["2026-11-27", "2026-11-30", "2026-12-02"]);
        assert_eq!(streaks(&h, d("2026-12-02")), (3, 3));
        // Tuesday 1 Dec is not due: it does not break or count
        assert_eq!(streaks(&h, d("2026-12-03")), (3, 3));
    }

    #[test]
    fn every_n_days_uses_the_start_as_anchor() {
        let mut h = habit(Cadence::Every(2), "2026-11-30");
        mark(&mut h, &["2026-11-30", "2026-12-02"]);
        assert!(h.cadence.due_on(d("2026-12-04"), h.start));
        assert_eq!(streaks(&h, d("2026-12-02")), (2, 2));
    }

    #[test]
    fn weekly_quota_builds_a_weekly_streak() {
        let mut h = habit(Cadence::Weekly(3), "2026-11-02");
        // weeks of 2, 9, 16 and 23 Nov (Mondays), three each
        for week in ["2026-11-02", "2026-11-09", "2026-11-16", "2026-11-23"] {
            let start = d(week);
            for i in 0..3 {
                h.entries.insert(start + Duration::days(i), Entry::done(1.0));
            }
        }
        // current week (30 Nov) not met yet: the run was 4
        assert_eq!(streaks(&h, d("2026-12-02")).0, 4);
        h.entries.insert(d("2026-11-30"), Entry::done(1.0));
        h.entries.insert(d("2026-12-01"), Entry::done(1.0));
        h.entries.insert(d("2026-12-02"), Entry::done(1.0));
        assert_eq!(streaks(&h, d("2026-12-02")).0, 5);
    }

    #[test]
    fn monthly_quota_works() {
        let mut h = habit(Cadence::Monthly(2), "2026-10-01");
        h.entries.insert(d("2026-10-05"), Entry::done(1.0));
        h.entries.insert(d("2026-10-06"), Entry::done(1.0));
        h.entries.insert(d("2026-11-05"), Entry::done(1.0));
        assert_eq!(streaks(&h, d("2026-11-20")).0, 1);
        h.entries.insert(d("2026-11-07"), Entry::done(1.0));
        assert_eq!(streaks(&h, d("2026-11-20")).0, 2);
    }

    #[test]
    fn a_new_habit_has_no_consistency_yet() {
        let h = habit(Cadence::Daily, "2026-12-02");
        assert!((consistency(&h, d("2026-12-02"), 30)).abs() < 0.001);
        assert_eq!(strength(&h, d("2026-12-02")), 0.0);
    }

    #[test]
    fn consistency_ignores_skips() {
        let mut h = habit(Cadence::Daily, "2026-11-27");
        mark(&mut h, &["2026-11-27", "2026-11-28", "2026-11-30", "2026-12-01"]);
        h.entries.insert(d("2026-11-29"), Entry::skip());
        // four scheduled (not skipped) days, all done
        assert!((consistency(&h, d("2026-12-02"), 30) - 1.0).abs() < 0.001);
    }

    #[test]
    fn strength_weighs_recent_days_more() {
        let mut old = habit(Cadence::Daily, "2026-10-01");
        mark(&mut old, &["2026-10-01", "2026-10-02", "2026-10-03"]);
        let mut recent = habit(Cadence::Daily, "2026-10-01");
        mark(&mut recent, &["2026-11-29", "2026-11-30", "2026-12-01"]);
        assert!(strength(&recent, d("2026-12-02")) > strength(&old, d("2026-12-02")));
    }

    #[test]
    fn best_weekday_needs_samples() {
        let mut h = habit(Cadence::Daily, "2026-11-09");
        for i in 0..21 {
            let day = d("2026-11-09") + Duration::days(i);
            if day.weekday() == Weekday::Mon {
                h.entries.insert(day, Entry::done(1.0));
            }
        }
        assert_eq!(best_weekday(&h, d("2026-11-30")), Some(Weekday::Mon));
    }

    #[test]
    fn review_lists_each_habit() {
        let mut h = habit(Cadence::Daily, "2026-11-30");
        h.name = "Leitura".into();
        mark(&mut h, &["2026-11-30", "2026-12-01"]);
        let note = review_note(&[h], d("2026-11-30"), d("2026-12-02"));
        assert!(note.contains("# Revisão da semana 49"));
        assert!(note.contains("| Leitura | 2 | 7 | 29% | 2 |"));
        assert!(note.contains("## Ajustes para a próxima semana"));
    }

    #[test]
    fn heatmap_states_cover_the_window() {
        let mut h = habit(Cadence::Daily, "2026-11-01");
        h.entries.insert(d("2026-11-30"), Entry::done(1.0));
        let cells = day_states(&h, d("2026-12-02"), 7);
        assert_eq!(cells.len(), 7);
        assert!(cells.iter().any(|c| c.date == d("2026-11-30") && c.done));
        assert!(cells.iter().all(|c| c.scheduled));
    }
}
