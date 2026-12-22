//! Decides when to send "class soon" notifications: each class once per lead
//! time per day, plus snoozed reminders coming back.

use std::collections::HashSet;

use dili_core::{Schedule, TimeOfDay, days_after, days_between, due_reminders};
use jiff::{
    Span,
    civil::{Date, DateTime},
};

/// A reminder to show now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fire {
    pub course: usize,
    pub meeting: usize,
    /// The day the class starts (tomorrow for one just after midnight).
    pub date: Date,
    pub start: TimeOfDay,
    /// Minutes until the class starts; negative once it has started (after a snooze).
    pub minutes_to_start: i32,
}

/// What a snooze is about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Subject {
    /// A class: its course code, date and start.
    Class { code: String, date: Date, start: TimeOfDay },
    /// A quiz or an exam (`dili_core::Event::key`).
    Event(String),
}

#[derive(Debug, Default)]
pub struct Engine {
    /// (class date, course code, class start, lead) already announced. Codes rather than
    /// positions, so editing the schedule doesn't repeat or lose reminders.
    sent: HashSet<(Date, String, TimeOfDay, u16)>,
    snoozed: Vec<(DateTime, Subject)>,
}

/// The moment a date and a time of day make.
pub fn moment(date: Date, time: TimeOfDay) -> DateTime {
    date.at(time.hour() as i8, time.minute() as i8, 0, 0)
}

impl Engine {
    /// Class reminders to show at this moment. Call it regularly (every ~20 seconds).
    pub fn check(&mut self, date: Date, now: TimeOfDay, schedule: &Schedule, defaults: &[u16]) -> Vec<Fire> {
        self.sent.retain(|(d, ..)| *d >= date);
        let mut out = Vec::new();

        for due in due_reminders(schedule, date, now, defaults) {
            let course = &schedule.courses[due.block.course];
            let leads = course.reminders.as_deref().unwrap_or(defaults);
            let key = |lead| (due.date, course.code.clone(), due.block.start, lead);
            if self.sent.contains(&key(due.lead)) {
                continue;
            }
            // Mark this lead and any longer ones as done, so opening the app at 9:55
            // doesn't also announce the 30-minutes-before reminder afterwards.
            for &lead in leads.iter().filter(|&&l| l >= due.lead) {
                self.sent.insert(key(lead));
            }
            out.push(Fire {
                course: due.block.course,
                meeting: due.block.meeting,
                date: due.date,
                start: due.block.start,
                minutes_to_start: due.minutes_to_start.into(),
            });
        }

        for subject in self.woken(moment(date, now), |s| matches!(s, Subject::Class { .. })) {
            let Subject::Class { code, date: day, start } = subject else { continue };
            // Find the class again by its code (the schedule may have changed meanwhile).
            let block = schedule
                .classes_on(day)
                .into_iter()
                .find(|b| b.start == start && schedule.courses[b.course].code == code);
            if let Some(block) = block {
                let days = days_between(date, day) as i32;
                out.push(Fire {
                    course: block.course,
                    meeting: block.meeting,
                    date: day,
                    start,
                    minutes_to_start: days * 24 * 60 + i32::from(start.minutes()) - i32::from(now.minutes()),
                });
            }
        }
        out
    }

    /// Snoozed quizzes and exams whose time is up (their keys).
    pub fn snoozed_events(&mut self, now: DateTime) -> Vec<String> {
        self.woken(now, |s| matches!(s, Subject::Event(_)))
            .into_iter()
            .filter_map(|s| match s {
                Subject::Event(key) => Some(key),
                Subject::Class { .. } => None,
            })
            .collect()
    }

    /// Takes out the snoozed subjects of one sort that are due; ones forgotten for a day are dropped.
    fn woken(&mut self, now: DateTime, sort: impl Fn(&Subject) -> bool) -> Vec<Subject> {
        let (ready, waiting): (Vec<_>, Vec<_>) = self.snoozed.drain(..).partition(|(due, s)| sort(s) && *due <= now);
        self.snoozed = waiting;
        let yesterday = days_after(now.date(), -1);
        ready.into_iter().filter(|(due, _)| due.date() >= yesterday).map(|(_, s)| s).collect()
    }

    /// Reminds about it again after `minutes`.
    pub fn snooze(&mut self, now: DateTime, minutes: u16, subject: Subject) {
        let Ok(due) = now.checked_add(Span::new().minutes(i64::from(minutes))) else { return };
        self.snoozed.retain(|(_, s)| *s != subject);
        self.snoozed.push((due, subject));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view::{WEEK_PRESETS, sample_for_week};

    fn t(s: &str) -> TimeOfDay {
        s.parse().unwrap()
    }

    fn cs201(e: &mut Engine, now: &str) {
        let class = Subject::Class { code: "CS 201".into(), date: day(13), start: t("08:00") };
        e.snooze(moment(day(13), t(now)), 5, class);
    }

    fn day(d: i8) -> Date {
        jiff::civil::date(2026, 12, d)
    }

    #[test]
    fn sends_each_reminder_once() {
        let s = sample_for_week(WEEK_PRESETS[0]); // Sunday: CS 201 at 8:00, MATH 202 at 9:00
        let mut e = Engine::default();
        assert!(e.check(day(13), t("07:49"), &s, &[10]).is_empty());
        let first = e.check(day(13), t("07:50"), &s, &[10]);
        assert_eq!(first.len(), 1);
        assert_eq!((s.courses[first[0].course].code.as_str(), first[0].minutes_to_start), ("CS 201", 10));
        assert!(e.check(day(13), t("07:55"), &s, &[10]).is_empty(), "no repeat");
        // Next day, same time: a new reminder.
        assert_eq!(e.check(day(15), t("07:50"), &s, &[10]).len(), 1);
    }

    #[test]
    fn two_lead_times_fire_separately_but_not_backwards() {
        let s = sample_for_week(WEEK_PRESETS[0]);
        let mut e = Engine::default();
        assert_eq!(e.check(day(13), t("07:30"), &s, &[30, 10]).len(), 1);
        assert!(e.check(day(13), t("07:40"), &s, &[30, 10]).is_empty());
        assert_eq!(e.check(day(13), t("07:50"), &s, &[30, 10]).len(), 1);

        // Opening the app late: only the closest reminder, never the earlier one afterwards.
        let mut late = Engine::default();
        assert_eq!(late.check(day(13), t("07:55"), &s, &[30, 10]).len(), 1);
        assert!(late.check(day(13), t("07:56"), &s, &[30, 10]).is_empty());
    }

    #[test]
    fn snoozed_reminders_come_back() {
        let s = sample_for_week(WEEK_PRESETS[0]);
        let mut e = Engine::default();
        e.check(day(13), t("07:50"), &s, &[10]);
        cs201(&mut e, "07:50");
        assert!(e.check(day(13), t("07:54"), &s, &[10]).is_empty());
        let again = e.check(day(13), t("07:55"), &s, &[10]);
        assert_eq!(again.len(), 1);
        assert_eq!(again[0].minutes_to_start, 5);
        // After the class started, a snooze reports it as started.
        cs201(&mut e, "07:58");
        assert_eq!(e.check(day(13), t("08:03"), &s, &[10])[0].minutes_to_start, -3);
    }

    #[test]
    fn a_reminder_before_midnight_is_not_repeated_after_it() {
        let mut s = sample_for_week(WEEK_PRESETS[0]);
        s.courses.truncate(1);
        s.courses[0].meetings.truncate(1);
        s.courses[0].meetings[0].days = vec![dili_core::Weekday::Mon];
        s.courses[0].meetings[0].start = t("00:10");
        let mut e = Engine::default();
        let first = e.check(day(13), t("23:55"), &s, &[30]);
        assert_eq!((first.len(), first[0].minutes_to_start, first[0].date), (1, 15, day(14)));
        assert!(e.check(day(14), t("00:01"), &s, &[30]).is_empty());
        // Snoozed past midnight, it still comes back.
        e.snooze(
            moment(day(13), t("23:58")),
            5,
            Subject::Class { code: "CS 201".into(), date: day(14), start: t("00:10") },
        );
        assert_eq!(e.check(day(14), t("00:03"), &s, &[30])[0].minutes_to_start, 7);
    }

    #[test]
    fn snoozed_events_come_back_on_their_own() {
        let mut e = Engine::default();
        let at = |time: &str| moment(day(13), t(time));
        e.snooze(at("20:00"), 5, Subject::Event("quiz".into()));
        assert!(e.snoozed_events(at("20:04")).is_empty());
        assert_eq!(e.snoozed_events(at("20:05")), vec!["quiz".to_owned()]);
        assert!(e.snoozed_events(at("20:06")).is_empty());
    }
}
