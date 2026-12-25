//! Decides when to send "class soon" notifications: each class once per lead
//! time per day, plus snoozed reminders coming back.

use std::collections::HashSet;

use dili_core::{Agenda, TimeOfDay, days_after, days_between, due_reminders};
use jiff::{
    Span,
    civil::{Date, DateTime},
};

/// A reminder to show now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fire {
    pub about: About,
    /// The day it starts (tomorrow for something just after midnight).
    pub date: Date,
    pub start: TimeOfDay,
    /// Minutes until it starts; negative once it has started (after a snooze).
    pub minutes_to_start: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum About {
    Class {
        course: usize,
        meeting: usize,
    },
    /// Index into the plans.
    Plan(usize),
}

/// What a snooze is about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Subject {
    /// A class: its course code, date and start.
    Class { code: String, date: Date, start: TimeOfDay },
    /// A plan: its name, date and start.
    Plan { name: String, date: Date, start: TimeOfDay },
    /// A quiz or an exam (`dili_core::Event::key`).
    Event(String),
    /// Something on the checklist (`dili_core::Todo::key`).
    Todo(String),
}

/// A snoozed class reminder still helps this many minutes after the class started; then it's dropped.
const LATE: i32 = 15;

/// What class and plan reminders depend on: what's planned, and the default lead times.
pub type Plan<'a> = (Agenda<'a>, &'a [u16]);

#[derive(Debug, Default)]
pub struct Engine {
    /// (class date, course code, class start, lead) already announced. Codes rather than
    /// positions, so editing the schedule doesn't repeat or lose reminders.
    sent: HashSet<(Date, String, TimeOfDay, u16)>,
    snoozed: Vec<(DateTime, Subject)>,
    /// Post-class "Were you there?" prompts already sent during this run.
    attendance_prompted: HashSet<(Date, String, TimeOfDay)>,
}

/// The moment a date and a time of day make.
pub fn moment(date: Date, time: TimeOfDay) -> DateTime {
    date.at(time.hour() as i8, time.minute() as i8, 0, 0)
}

impl Engine {
    /// Records that a post-class attendance prompt was sent for `(date, code, start)`.
    /// Returns `true` only the first time.
    pub fn mark_attendance_prompted(&mut self, date: Date, code: &str, start: TimeOfDay) -> bool {
        let keep_from = days_after(date, -1);
        self.attendance_prompted.retain(|(d, ..)| *d >= keep_from);
        self.attendance_prompted.insert((date, code.to_owned(), start))
    }

    /// Class and plan reminders to show at this moment. Call it regularly (every ~20 seconds).
    pub fn check(&mut self, date: Date, now: TimeOfDay, agenda: Agenda, defaults: &[u16]) -> Vec<Fire> {
        self.sent.retain(|(d, ..)| *d >= date);
        let schedule = agenda.schedule;
        let mut out = Vec::new();

        for due in due_reminders(schedule, date, now, defaults) {
            let course = &schedule.courses[due.block.course];
            let leads = course.reminders.as_deref().unwrap_or(defaults);
            if self.is_new((due.date, &course.code, due.block.start), due.lead, leads) {
                out.push(Fire {
                    about: About::Class { course: due.block.course, meeting: due.block.meeting },
                    date: due.date,
                    start: due.block.start,
                    minutes_to_start: due.minutes_to_start.into(),
                });
            }
        }
        for due in agenda.due_plans(date, now, defaults) {
            let plan = &agenda.plans[due.plan];
            let leads = plan.reminders.as_deref().unwrap_or(defaults);
            // Not to be mixed up with a course of that name.
            if self.is_new((due.date, &format!("plan {}", plan.name), plan.start), due.lead, leads) {
                out.push(Fire {
                    about: About::Plan(due.plan),
                    date: due.date,
                    start: plan.start,
                    minutes_to_start: due.minutes_to_start.into(),
                });
            }
        }

        let sort = |s: &Subject| matches!(s, Subject::Class { .. } | Subject::Plan { .. });
        for subject in self.woken(moment(date, now), sort) {
            // Find it again by its name (the schedule may have changed meanwhile).
            let found = match &subject {
                Subject::Class { code, date: day, start } => schedule
                    .classes_on(*day)
                    .into_iter()
                    .find(|b| b.start == *start && schedule.courses[b.course].code == *code)
                    .map(|b| (About::Class { course: b.course, meeting: b.meeting }, *day, *start)),
                Subject::Plan { name, date: day, start } => agenda
                    .plans
                    .iter()
                    .position(|p| p.name == *name && p.start == *start && p.occurs_on(*day))
                    .map(|i| (About::Plan(i), *day, *start)),
                _ => None,
            };
            if let Some((about, day, start)) = found {
                let days = days_between(date, day) as i32;
                let minutes_to_start = days * 24 * 60 + i32::from(start.minutes()) - i32::from(now.minutes());
                // The laptop was closed for hours.
                if minutes_to_start > -LATE {
                    out.push(Fire { about, date: day, start, minutes_to_start });
                }
            }
        }
        out
    }

    /// Whether this reminder hasn't come yet; then it's marked as sent, and so are any longer
    /// ones, so opening the app at 9:55 doesn't also announce the 30-minutes-before one.
    fn is_new(&mut self, what: (Date, &str, TimeOfDay), lead: u16, leads: &[u16]) -> bool {
        let key = |lead| (what.0, what.1.to_owned(), what.2, lead);
        if self.sent.contains(&key(lead)) {
            return false;
        }
        for &longer in leads.iter().filter(|&&l| l >= lead) {
            self.sent.insert(key(longer));
        }
        true
    }

    /// The lead times were changed: one that was just turned on doesn't announce a class right away
    /// when its moment has already passed.
    pub fn settle(&mut self, date: Date, now: TimeOfDay, before: Plan, after: Plan) {
        let is_new = |old: Option<&[u16]>, lead: u16| old.is_some_and(|old| !old.contains(&lead));
        let mut passed = Vec::new();
        for due in due_reminders(after.0.schedule, date, now, after.1) {
            let course = &after.0.schedule.courses[due.block.course];
            let old = before.0.schedule;
            let mut classes = old.classes_on(due.date).into_iter().map(|b| (b.start, &old.courses[b.course]));
            let class = classes.find(|(start, c)| *start == due.block.start && c.code == course.code);
            if is_new(class.map(|(_, c)| c.reminders.as_deref().unwrap_or(before.1)), due.lead) {
                passed.push((due.date, course.code.clone(), due.block.start, due.lead));
            }
        }
        for due in after.0.due_plans(date, now, after.1) {
            let plan = &after.0.plans[due.plan];
            let mut old = before.0.plans.iter();
            let old = old.find(|p| p.name == plan.name && p.start == plan.start && p.occurs_on(due.date));
            if is_new(old.map(|p| p.reminders.as_deref().unwrap_or(before.1)), due.lead) {
                passed.push((due.date, format!("plan {}", plan.name), plan.start, due.lead));
            }
        }
        self.sent.extend(passed);
    }

    /// Whether a reminder about a quiz, an exam or the checklist is snoozed. `reminder` is its key
    /// with the lead time after it.
    pub fn is_snoozed(&self, reminder: &str) -> bool {
        let Some((about, _)) = reminder.rsplit_once(' ') else { return false };
        self.snoozed.iter().any(|(_, s)| matches!(s, Subject::Event(key) | Subject::Todo(key) if key == about))
    }

    /// Snoozed quizzes and exams whose time is up (their keys).
    pub fn snoozed_events(&mut self, now: DateTime) -> Vec<String> {
        let woken = self.woken(now, |s| matches!(s, Subject::Event(_)));
        woken.into_iter().filter_map(|s| if let Subject::Event(key) = s { Some(key) } else { None }).collect()
    }

    /// The same for the checklist.
    pub fn snoozed_todos(&mut self, now: DateTime) -> Vec<String> {
        let woken = self.woken(now, |s| matches!(s, Subject::Todo(_)));
        woken.into_iter().filter_map(|s| if let Subject::Todo(key) = s { Some(key) } else { None }).collect()
    }

    /// Takes out the snoozed subjects of one sort that are due; ones forgotten for a day are dropped.
    fn woken(&mut self, now: DateTime, sort: impl Fn(&Subject) -> bool) -> Vec<Subject> {
        let (ready, waiting): (Vec<_>, Vec<_>) = self.snoozed.drain(..).partition(|(due, s)| sort(s) && *due <= now);
        self.snoozed = waiting;
        let yesterday = days_after(now.date(), -1);
        ready.into_iter().filter(|(due, _)| due.date() >= yesterday).map(|(_, s)| s).collect()
    }

    /// An event got another name while its reminder is snoozed.
    pub fn rename_event(&mut self, old: &str, new: String) {
        for (_, subject) in &mut self.snoozed {
            if matches!(subject, Subject::Event(key) if key == old) {
                *subject = Subject::Event(new.clone());
            }
        }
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
    use dili_core::Schedule;

    use super::*;
    use crate::view::{WEEK_PRESETS, sample_for_week};

    fn only(schedule: &Schedule) -> Agenda<'_> {
        Agenda { schedule, plans: &[] }
    }

    fn course(fire: &Fire) -> usize {
        match fire.about {
            About::Class { course, .. } => course,
            About::Plan(_) => panic!("a plan"),
        }
    }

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
        assert!(e.check(day(13), t("07:49"), only(&s), &[10]).is_empty());
        let first = e.check(day(13), t("07:50"), only(&s), &[10]);
        assert_eq!(first.len(), 1);
        assert_eq!((s.courses[course(&first[0])].code.as_str(), first[0].minutes_to_start), ("CS 201", 10));
        assert!(e.check(day(13), t("07:55"), only(&s), &[10]).is_empty(), "no repeat");
        // Next day, same time: a new reminder.
        assert_eq!(e.check(day(15), t("07:50"), only(&s), &[10]).len(), 1);
    }

    #[test]
    fn two_lead_times_fire_separately_but_not_backwards() {
        let s = sample_for_week(WEEK_PRESETS[0]);
        let mut e = Engine::default();
        assert_eq!(e.check(day(13), t("07:30"), only(&s), &[30, 10]).len(), 1);
        assert!(e.check(day(13), t("07:40"), only(&s), &[30, 10]).is_empty());
        assert_eq!(e.check(day(13), t("07:50"), only(&s), &[30, 10]).len(), 1);

        // Opening the app late: only the closest reminder, never the earlier one afterwards.
        let mut late = Engine::default();
        assert_eq!(late.check(day(13), t("07:55"), only(&s), &[30, 10]).len(), 1);
        assert!(late.check(day(13), t("07:56"), only(&s), &[30, 10]).is_empty());
    }

    #[test]
    fn snoozed_reminders_come_back() {
        let s = sample_for_week(WEEK_PRESETS[0]);
        let mut e = Engine::default();
        e.check(day(13), t("07:50"), only(&s), &[10]);
        cs201(&mut e, "07:50");
        assert!(e.check(day(13), t("07:54"), only(&s), &[10]).is_empty());
        let again = e.check(day(13), t("07:55"), only(&s), &[10]);
        assert_eq!(again.len(), 1);
        assert_eq!(again[0].minutes_to_start, 5);
        // After the class started, a snooze reports it as started.
        cs201(&mut e, "07:58");
        assert_eq!(e.check(day(13), t("08:03"), only(&s), &[10])[0].minutes_to_start, -3);
    }

    #[test]
    fn an_old_snooze_is_dropped() {
        let s = sample_for_week(WEEK_PRESETS[0]); // CS 201 at 8:00
        for (woken, comes) in [("08:14", true), ("08:15", false), ("13:00", false)] {
            let mut e = Engine::default();
            e.check(day(13), t("07:50"), only(&s), &[10]);
            cs201(&mut e, "07:50");
            let fires = e.check(day(13), t(woken), only(&s), &[]);
            assert_eq!(
                fires.iter().map(|f| f.start).collect::<Vec<_>>(),
                vec![t("08:00"); usize::from(comes)],
                "{woken}"
            );
            assert!(e.check(day(13), t(woken), only(&s), &[]).is_empty(), "gone for good");
        }
    }

    #[test]
    fn an_earlier_reminder_turned_on_late_stays_quiet() {
        let s = sample_for_week(WEEK_PRESETS[0]); // CS 201 at 8:00
        let mut e = Engine::default();
        // Half an hour before class, "an hour before" is turned on.
        e.settle(day(13), t("07:30"), (only(&s), &[10]), (only(&s), &[60, 10]));
        let first = e.check(day(13), t("07:30"), only(&s), &[60, 10]);
        assert!(first.iter().all(|f| s.courses[course(f)].code != "CS 201"), "{first:?}");
        // The one that was on already still comes.
        assert_eq!(e.check(day(13), t("07:50"), only(&s), &[60, 10])[0].minutes_to_start, 10);
        // The same for one course's own choice.
        let mut own = s.clone();
        own.courses[0].reminders = Some(vec![45]);
        let mut e = Engine::default();
        e.settle(day(13), t("07:20"), (only(&s), &[10]), (only(&own), &[10]));
        assert!(e.check(day(13), t("07:20"), only(&own), &[10]).is_empty());
        // A class that's new, or a choice that didn't change, reminds as always.
        let mut e = Engine::default();
        let empty = Schedule::default();
        e.settle(day(13), t("07:55"), (only(&empty), &[10]), (only(&s), &[10]));
        e.settle(day(13), t("07:55"), (only(&s), &[10]), (only(&s), &[10]));
        assert_eq!(e.check(day(13), t("07:55"), only(&s), &[10]).len(), 1);
    }

    #[test]
    fn a_reminder_before_midnight_is_not_repeated_after_it() {
        let mut s = sample_for_week(WEEK_PRESETS[0]);
        s.courses.truncate(1);
        s.courses[0].meetings.truncate(1);
        s.courses[0].meetings[0].days = vec![dili_core::Weekday::Mon];
        s.courses[0].meetings[0].start = t("00:10");
        let mut e = Engine::default();
        let first = e.check(day(13), t("23:55"), only(&s), &[30]);
        assert_eq!((first.len(), first[0].minutes_to_start, first[0].date), (1, 15, day(14)));
        assert!(e.check(day(14), t("00:01"), only(&s), &[30]).is_empty());
        // Snoozed past midnight, it still comes back.
        e.snooze(
            moment(day(13), t("23:58")),
            5,
            Subject::Class { code: "CS 201".into(), date: day(14), start: t("00:10") },
        );
        assert_eq!(e.check(day(14), t("00:03"), only(&s), &[30])[0].minutes_to_start, 7);
    }

    #[test]
    fn plans_remind_and_snooze_like_classes() {
        let s = sample_for_week(WEEK_PRESETS[0]);
        let plans = [dili_core::Plan {
            name: "Gym".into(),
            emoji: None,
            color: dili_core::CourseColor::Red,
            hue: None,
            days: vec![dili_core::Weekday::Sun],
            dates: Vec::new(),
            start: t("17:00"),
            end: t("18:00"),
            place: None,
            reminders: None,
            skipped: Vec::new(),
        }];
        let agenda = Agenda { schedule: &s, plans: &plans };
        let mut e = Engine::default();
        assert!(e.check(day(13), t("16:49"), agenda, &[10]).is_empty());
        let fires = e.check(day(13), t("16:50"), agenda, &[10]);
        assert_eq!((fires.len(), fires[0].about, fires[0].minutes_to_start), (1, About::Plan(0), 10));
        assert!(e.check(day(13), t("16:51"), agenda, &[10]).is_empty());
        e.snooze(
            moment(day(13), t("16:51")),
            5,
            Subject::Plan { name: "Gym".into(), date: day(13), start: t("17:00") },
        );
        assert_eq!(e.check(day(13), t("16:56"), agenda, &[10])[0].minutes_to_start, 4);
    }

    #[test]
    fn snoozed_events_come_back_on_their_own() {
        let mut e = Engine::default();
        let at = |time: &str| moment(day(13), t(time));
        e.snooze(at("20:00"), 5, Subject::Event("quiz".into()));
        assert!(e.is_snoozed("quiz 1d") && !e.is_snoozed("quiz 2 1d"));
        assert!(e.snoozed_events(at("20:04")).is_empty());
        assert_eq!(e.snoozed_events(at("20:05")), vec!["quiz".to_owned()]);
        assert!(e.snoozed_events(at("20:06")).is_empty());
        e.snooze(at("20:00"), 5, Subject::Todo("coat".into()));
        assert!(e.snoozed_events(at("20:05")).is_empty());
        assert_eq!(e.snoozed_todos(at("20:05")), vec!["coat".to_owned()]);
    }
}
