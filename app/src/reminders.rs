//! Decides when to send "class soon" notifications: each class once per lead
//! time per day, plus snoozed reminders coming back.

use std::collections::HashSet;

use dili_core::{Schedule, TimeOfDay, Weekday, due_reminders};
use jiff::civil::Date;

/// A reminder to show now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fire {
    pub course: usize,
    pub meeting: usize,
    pub start: TimeOfDay,
    /// Minutes until the class starts; negative once it has started (after a snooze).
    pub minutes_to_start: i32,
}

/// What a snooze remembers: which class, and when to remind again.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Snoozed {
    date: Date,
    due: TimeOfDay,
    code: String,
    start: TimeOfDay,
}

#[derive(Debug, Default)]
pub struct Engine {
    date: Option<Date>,
    /// (course code, class start, lead) already announced today. Codes rather than
    /// positions, so editing the schedule doesn't repeat or lose reminders.
    sent: HashSet<(String, TimeOfDay, u16)>,
    snoozed: Vec<Snoozed>,
}

impl Engine {
    /// Reminders to show at this moment. Call it regularly (every ~20 seconds).
    pub fn check(
        &mut self,
        date: Date,
        today: Weekday,
        now: TimeOfDay,
        schedule: &Schedule,
        defaults: &[u16],
    ) -> Vec<Fire> {
        if self.date != Some(date) {
            self.date = Some(date);
            self.sent.clear();
        }
        let mut out = Vec::new();

        for due in due_reminders(schedule, today, now, defaults) {
            let course = &schedule.courses[due.block.course];
            let leads = course.reminders.as_deref().unwrap_or(defaults);
            let key = (course.code.clone(), due.block.start, due.lead);
            if self.sent.contains(&key) {
                continue;
            }
            // Mark this lead and any longer ones as done, so opening the app at 9:55
            // doesn't also announce the 30-minutes-before reminder afterwards.
            for &lead in leads.iter().filter(|&&l| l >= due.lead) {
                self.sent.insert((course.code.clone(), due.block.start, lead));
            }
            out.push(Fire {
                course: due.block.course,
                meeting: due.block.meeting,
                start: due.block.start,
                minutes_to_start: due.minutes_to_start.into(),
            });
        }

        let (ready, waiting): (Vec<_>, Vec<_>) =
            self.snoozed.drain(..).partition(|s| s.date < date || (s.date == date && s.due <= now));
        self.snoozed = waiting;
        for s in ready.into_iter().filter(|s| s.date == date) {
            // Find the class again by its code (the schedule may have changed meanwhile).
            if let Some(block) = schedule
                .blocks()
                .into_iter()
                .find(|b| b.day == today && b.start == s.start && schedule.courses[b.course].code == s.code)
            {
                out.push(Fire {
                    course: block.course,
                    meeting: block.meeting,
                    start: block.start,
                    minutes_to_start: i32::from(block.start.minutes()) - i32::from(now.minutes()),
                });
            }
        }
        out
    }

    /// Reminds about the class again after `minutes` (dropped if that's past midnight).
    pub fn snooze(&mut self, date: Date, now: TimeOfDay, minutes: u16, code: &str, start: TimeOfDay) {
        if let Some(due) = TimeOfDay::from_minutes(now.minutes() + minutes) {
            self.snoozed.retain(|s| !(s.code == code && s.start == start));
            self.snoozed.push(Snoozed { date, due, code: code.to_owned(), start });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view::{WEEK_PRESETS, sample_for_week};

    fn t(s: &str) -> TimeOfDay {
        s.parse().unwrap()
    }

    fn day(d: i8) -> Date {
        jiff::civil::date(2026, 12, d)
    }

    #[test]
    fn sends_each_reminder_once() {
        let s = sample_for_week(WEEK_PRESETS[0]); // Sunday: CS 201 at 8:00, MATH 202 at 9:00
        let mut e = Engine::default();
        assert!(e.check(day(13), Weekday::Sun, t("07:49"), &s, &[10]).is_empty());
        let first = e.check(day(13), Weekday::Sun, t("07:50"), &s, &[10]);
        assert_eq!(first.len(), 1);
        assert_eq!((s.courses[first[0].course].code.as_str(), first[0].minutes_to_start), ("CS 201", 10));
        assert!(e.check(day(13), Weekday::Sun, t("07:55"), &s, &[10]).is_empty(), "no repeat");
        // Next day, same time: a new reminder.
        assert_eq!(e.check(day(15), Weekday::Tue, t("07:50"), &s, &[10]).len(), 1);
    }

    #[test]
    fn two_lead_times_fire_separately_but_not_backwards() {
        let s = sample_for_week(WEEK_PRESETS[0]);
        let mut e = Engine::default();
        assert_eq!(e.check(day(13), Weekday::Sun, t("07:30"), &s, &[30, 10]).len(), 1);
        assert!(e.check(day(13), Weekday::Sun, t("07:40"), &s, &[30, 10]).is_empty());
        assert_eq!(e.check(day(13), Weekday::Sun, t("07:50"), &s, &[30, 10]).len(), 1);

        // Opening the app late: only the closest reminder, never the earlier one afterwards.
        let mut late = Engine::default();
        assert_eq!(late.check(day(13), Weekday::Sun, t("07:55"), &s, &[30, 10]).len(), 1);
        assert!(late.check(day(13), Weekday::Sun, t("07:56"), &s, &[30, 10]).is_empty());
    }

    #[test]
    fn snoozed_reminders_come_back() {
        let s = sample_for_week(WEEK_PRESETS[0]);
        let mut e = Engine::default();
        e.check(day(13), Weekday::Sun, t("07:50"), &s, &[10]);
        e.snooze(day(13), t("07:50"), 5, "CS 201", t("08:00"));
        assert!(e.check(day(13), Weekday::Sun, t("07:54"), &s, &[10]).is_empty());
        let again = e.check(day(13), Weekday::Sun, t("07:55"), &s, &[10]);
        assert_eq!(again.len(), 1);
        assert_eq!(again[0].minutes_to_start, 5);
        // After the class started, a snooze reports it as started.
        e.snooze(day(13), t("07:58"), 5, "CS 201", t("08:00"));
        assert_eq!(e.check(day(13), Weekday::Sun, t("08:03"), &s, &[10])[0].minutes_to_start, -3);
    }
}
