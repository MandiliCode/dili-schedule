//! The checklist: things to do, with or without a deadline. Assignments from the calendar are
//! on it too (they stay events; ticking one marks the event done).

use jiff::{
    Span,
    civil::{Date, DateTime},
};
use serde::{Deserialize, Serialize};

use crate::{EventKind, EventLead, LOOK_AHEAD, Schedule, Semesters, TimeOfDay, Weekday, days_after, weekday_of};

/// When something has to be done.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "due", rename_all = "kebab-case")]
pub enum Due {
    /// No deadline.
    Someday,
    /// By a date (the end of that day without a time).
    Date {
        date: Date,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        time: Option<TimeOfDay>,
    },
    /// By the next class of its course that starts after `since`. It's looked up every time,
    /// so it moves on by itself when that class is cancelled.
    BeforeClass { since: DateTime },
    /// Every week on these days.
    Weekly {
        days: Vec<Weekday>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        time: Option<TimeOfDay>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Todo {
    pub text: String,
    /// The course's code.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub course: Option<String>,
    #[serde(flatten)]
    pub due: Due,
    /// When to remind. `None` = the usual (see [`Todo::leads`]); empty = never.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reminders: Option<Vec<EventLead>>,
    /// The day it was ticked. It stays crossed out for the rest of that day.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ticked: Option<Date>,
    /// For weekly ones: which day's was ticked last.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ticked_for: Option<Date>,
}

/// A date with or without a time.
pub type Deadline = (Date, Option<TimeOfDay>);

fn moment((date, time): Deadline) -> DateTime {
    let time = time.map_or((23, 59), |t| (t.hour() as i8, t.minute() as i8));
    date.at(time.0, time.1, 0, 0)
}

impl Todo {
    pub fn is_weekly(&self) -> bool {
        matches!(self.due, Due::Weekly { .. })
    }

    /// Crossed out today.
    pub fn is_ticked(&self, today: Date) -> bool {
        self.ticked == Some(today)
    }

    /// Its deadline as things are now. `None` without one, or when the course has no class ahead.
    /// Weekly ones never get late: a missed one gives way to the next.
    pub fn deadline(&self, schedule: &Schedule, now: DateTime) -> Option<Deadline> {
        match &self.due {
            Due::Someday => None,
            Due::Date { date, time } => Some((*date, *time)),
            Due::BeforeClass { since } => next_class(schedule, self.course.as_deref()?, *since),
            Due::Weekly { days, time } => {
                if self.is_ticked(now.date()) {
                    return self.ticked_for.map(|d| (d, *time));
                }
                (0..=14).map(|n| (days_after(now.date(), n), *time)).find(|&(date, time)| {
                    days.contains(&weekday_of(date)) && moment((date, time)) > now && self.ticked_for != Some(date)
                })
            }
        }
    }

    /// Ticks it, or unticks it. Returns whether it's ticked now.
    pub fn toggle(&mut self, schedule: &Schedule, now: DateTime) -> bool {
        if self.is_ticked(now.date()) {
            self.ticked = None;
            self.ticked_for = None;
            return false;
        }
        if self.is_weekly() {
            self.ticked_for = self.deadline(schedule, now).map(|(date, _)| date);
        }
        self.ticked = Some(now.date());
        true
    }

    /// Without a choice of their own, things remind a week, 3 days and the evening before;
    /// weekly ones only the evening before.
    pub fn leads(&self) -> &[EventLead] {
        const USUAL: [EventLead; 3] = [EventLead::Days(7), EventLead::Days(3), EventLead::Days(1)];
        const WEEKLY: [EventLead; 1] = [EventLead::Days(1)];
        self.reminders.as_deref().unwrap_or(if self.is_weekly() { &WEEKLY } else { &USUAL })
    }

    /// Names it in the list of reminders already sent, like [`crate::Event::key`]. `None`
    /// without a deadline.
    pub fn key(&self, schedule: &Schedule, now: DateTime) -> Option<String> {
        let (date, time) = self.deadline(schedule, now)?;
        let clock = time.map(|t| t.to_string()).unwrap_or_default();
        Some(format!("Todo {} {} {date} {clock}", self.course.as_deref().unwrap_or(""), self.text))
    }

    /// The keys of its reminders whose time has passed (see [`crate::Event::passed_keys`]).
    pub fn passed_keys(&self, schedule: &Schedule, now: DateTime) -> Vec<String> {
        let (Some((date, time)), Some(key)) = (self.deadline(schedule, now), self.key(schedule, now)) else {
            return Vec::new();
        };
        let passed = self.leads().iter().filter(|lead| lead.moment_before(date, time).is_some_and(|m| m <= now));
        passed.map(|lead| format!("{key} {lead}")).collect()
    }
}

/// The first class of a course that starts after `since`.
fn next_class(schedule: &Schedule, code: &str, since: DateTime) -> Option<Deadline> {
    (0..=LOOK_AHEAD).map(|n| days_after(since.date(), n.into())).find_map(|date| {
        let classes = schedule.classes_on(date).into_iter().filter(|b| schedule.courses[b.course].code == code);
        classes.map(|b| (date, Some(b.start))).find(|&d| moment(d) > since)
    })
}

/// The checklist's headings, in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Group {
    Overdue,
    Today,
    /// Within the next six days.
    ThisWeek,
    Later,
    NoDate,
}

/// Where a line of the checklist comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// Index into `Semesters::todos`.
    Todo(usize),
    /// An assignment: index into the current schedule's events.
    Assignment(usize),
}

/// One line of the checklist.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Entry {
    pub source: Source,
    pub group: Group,
    pub deadline: Option<Deadline>,
    /// Ticked today.
    pub ticked: bool,
}

/// Late assignments leave the checklist after this many days (they stay on the calendar), so
/// a semester's worth of old ones doesn't pile up.
const LATE_ASSIGNMENTS: i64 = 14;

/// Something on the checklist to announce now, like [`crate::DueEvent`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DueTodo {
    pub todo: usize,
    pub keys: Vec<String>,
}

impl Semesters {
    /// The whole checklist in order: by heading, then by deadline. What was ticked before
    /// today is gone.
    pub fn checklist(&self, now: DateTime) -> Vec<Entry> {
        let schedule = &self.current().schedule;
        let today = now.date();
        let group = |deadline: Option<Deadline>| match deadline {
            None => Group::NoDate,
            Some(d) if moment(d) <= now => Group::Overdue,
            Some((date, _)) if date <= today => Group::Today,
            Some((date, _)) if date <= days_after(today, 6) => Group::ThisWeek,
            Some(_) => Group::Later,
        };
        let todos = self.todos.iter().enumerate().filter_map(|(i, t)| {
            let gone = !t.is_weekly() && t.ticked.is_some_and(|d| d != today);
            let deadline = t.deadline(schedule, now);
            let entry = Entry { source: Source::Todo(i), group: group(deadline), deadline, ticked: t.is_ticked(today) };
            (!gone).then_some(entry)
        });
        let assignments = schedule.events.iter().enumerate().filter_map(|(i, e)| {
            let gone = e.done.is_some_and(|d| d != today) || e.date < days_after(today, -LATE_ASSIGNMENTS);
            let deadline = Some((e.date, e.time));
            let ticked = e.done == Some(today);
            let entry = Entry { source: Source::Assignment(i), group: group(deadline), deadline, ticked };
            (e.kind == EventKind::Assignment && !gone).then_some(entry)
        });
        let mut all: Vec<Entry> = todos.chain(assignments).collect();
        all.sort_by_key(|e| (e.group, e.deadline.map(moment)));
        all
    }

    /// Things whose reminder time has come and that aren't done or late, skipping reminders
    /// `sent` before. Several due for one thing give one announcement.
    pub fn due_todos(&self, now: DateTime, sent: impl Fn(&str) -> bool) -> Vec<DueTodo> {
        let schedule = &self.current().schedule;
        let mut out = Vec::new();
        for (todo, t) in self.todos.iter().enumerate() {
            let ahead = t.deadline(schedule, now).is_some_and(|d| moment(d) > now);
            if !ahead || t.is_ticked(now.date()) || (!t.is_weekly() && t.ticked.is_some()) {
                continue;
            }
            let keys = t.passed_keys(schedule, now);
            if keys.iter().any(|k| !sent(k)) {
                out.push(DueTodo { todo, keys });
            }
        }
        out
    }

    /// Daily clean-up: removes what was ticked before today, and holds "before class" deadlines
    /// in place before old cancellations are forgotten (call it before
    /// [`Schedule::prune_cancelled`]). Returns whether anything changed.
    pub fn tidy_checklist(&mut self, now: DateTime) -> bool {
        let schedule = &self.current().schedule;
        let today = now.date();
        let week = schedule.week_start(today).at(0, 0, 0, 0);
        let mut todos = self.todos.clone();
        todos.retain(|t| t.is_weekly() || t.ticked.is_none_or(|d| d >= today));
        for t in &mut todos {
            let Due::BeforeClass { since } = t.due else { continue };
            // It was set in an earlier week and its class is still ahead, perhaps because one
            // in between was cancelled: from now on, look right before that class.
            if since < week
                && let Some(d) = t.deadline(schedule, now).map(moment).filter(|&d| d >= week)
                && let Ok(since) = d.checked_sub(Span::new().minutes(1))
            {
                t.due = Due::BeforeClass { since };
            }
        }
        let changed = todos != self.todos;
        self.todos = todos;
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Course, CourseColor, Event, Meeting};
    use Weekday::*;

    fn t(s: &str) -> TimeOfDay {
        s.parse().unwrap()
    }

    fn date(day: i8) -> Date {
        jiff::civil::date(2026, 12, day)
    }

    /// Sunday 13 December 2026 is day 13.
    fn at(day: i8, time: &str) -> DateTime {
        moment((date(day), Some(t(time))))
    }

    fn todo(text: &str, due: Due) -> Todo {
        Todo { text: text.into(), course: Some("CS 1".into()), due, reminders: None, ticked: None, ticked_for: None }
    }

    /// CS 1 on Tuesday at 9:00.
    fn semesters(todos: Vec<Todo>) -> Semesters {
        let schedule = Schedule {
            courses: vec![Course {
                code: "CS 1".into(),
                name: "Intro".into(),
                color: CourseColor::Blue,
                crn: None,
                section: None,
                units: None,
                instructor: None,
                reminders: None,
                hidden: None,
                hue: None,
                emoji: None,
                link: None,
                online: false,
                meetings: vec![Meeting {
                    days: vec![Tue],
                    start: t("09:00"),
                    end: t("09:50"),
                    room: None,
                    link: None,
                    online: false,
                }],
            }],
            ..Default::default()
        };
        Semesters { todos, ..Semesters::single(schedule) }
    }

    fn assignment(day: i8) -> Event {
        Event {
            kind: EventKind::Assignment,
            course: Some("CS 1".into()),
            title: Some("Assignment 4".into()),
            date: date(day),
            until: None,
            time: None,
            room: None,
            color: None,
            hue: None,
            emoji: None,
            reminders: None,
            done: None,
        }
    }

    #[test]
    fn before_class_follows_the_schedule() {
        let mut s = semesters(vec![todo("Lab coat", Due::BeforeClass { since: at(13, "12:00") })]);
        let deadline = |s: &Semesters, now| s.todos[0].deadline(&s.current().schedule, now);
        assert_eq!(deadline(&s, at(13, "12:00")), Some((date(15), Some(t("09:00")))));
        // Added during the class: the next one, a week later.
        s.todos[0].due = Due::BeforeClass { since: at(15, "09:00") };
        assert_eq!(deadline(&s, at(15, "09:10")).unwrap().0, date(22));
        // Cancelled: it moves on by itself.
        s.todos[0].due = Due::BeforeClass { since: at(13, "12:00") };
        s.current_mut().schedule.toggle_cancelled("CS 1", Tue, t("09:00"), "2026-12-13");
        assert_eq!(deadline(&s, at(13, "12:00")).unwrap().0, date(22));
        // Next week the cancellation is forgotten, but the deadline stays where it was.
        let monday = at(21, "08:00");
        assert!(s.tidy_checklist(monday));
        s.current_mut().schedule.prune_cancelled("2026-12-20");
        assert_eq!(deadline(&s, monday).unwrap().0, date(22));
        assert!(!s.tidy_checklist(monday));
        // Missed, it's late instead of jumping to the next class.
        assert_eq!(s.checklist(at(23, "08:00"))[0].group, Group::Overdue);
        // Without the course there's no deadline to work out.
        s.todos[0].course = Some("CS 2".into());
        assert_eq!(s.checklist(monday)[0].group, Group::NoDate);
    }

    #[test]
    fn weekly_things_come_back() {
        let mut s = semesters(vec![todo("Lab coat", Due::Weekly { days: vec![Sun], time: None })]);
        let schedule = s.current().schedule.clone();
        let next = |s: &Semesters, now| s.todos[0].deadline(&schedule, now).unwrap().0;
        assert_eq!(next(&s, at(12, "10:00")), date(13));
        // Ticked on Saturday for Sunday: crossed out that day, then it's about the week after.
        assert!(s.todos[0].toggle(&schedule, at(12, "10:00")));
        assert_eq!(next(&s, at(12, "20:00")), date(13));
        assert!(s.checklist(at(12, "20:00"))[0].ticked);
        assert_eq!(next(&s, at(13, "08:00")), date(20));
        assert!(!s.checklist(at(13, "08:00"))[0].ticked);
        assert!(!s.tidy_checklist(at(13, "08:00")));
        // Unticking puts it back; missed, it moves on without being late.
        assert!(s.todos[0].toggle(&schedule, at(20, "08:00")));
        assert!(!s.todos[0].toggle(&schedule, at(20, "09:00")));
        assert_eq!(next(&s, at(20, "09:00")), date(20));
        assert_eq!(next(&s, at(21, "09:00")), date(27));
    }

    #[test]
    fn the_checklist_is_grouped_and_sorted() {
        let by = |day: i8, time: Option<&str>| Due::Date { date: date(day), time: time.map(t) };
        let mut s = semesters(vec![
            todo("Someday", Due::Someday),
            todo("Later", by(22, None)),
            todo("Week", by(18, Some("10:00"))),
            todo("Late", by(15, Some("08:00"))),
            todo("Today", by(15, None)),
        ]);
        let old = Event { date: jiff::civil::date(2026, 11, 30), ..assignment(1) };
        s.current_mut().schedule.events = vec![old, assignment(17)];
        let now = at(15, "08:00");
        let list: Vec<_> = s.checklist(now).iter().map(|e| (e.source, e.group)).collect();
        assert_eq!(
            list,
            [
                (Source::Todo(3), Group::Overdue),
                (Source::Todo(4), Group::Today),
                (Source::Assignment(1), Group::ThisWeek),
                (Source::Todo(2), Group::ThisWeek),
                (Source::Todo(1), Group::Later),
                (Source::Todo(0), Group::NoDate),
            ]
        );
        // Ticked things stay for the day, then go.
        let schedule = s.current().schedule.clone();
        s.todos[4].toggle(&schedule, now);
        s.current_mut().schedule.events[1].done = Some(date(15));
        assert_eq!(s.checklist(now).iter().filter(|e| e.ticked).count(), 2);
        assert_eq!(s.checklist(at(16, "00:01")).len(), 4);
        assert!(s.tidy_checklist(at(16, "00:01")));
        assert_eq!(s.todos.len(), 4);
    }

    #[test]
    fn reminders_come_once_and_stop_when_ticked() {
        let mut s = semesters(vec![todo("Report", Due::Date { date: date(22), time: Some(t("10:00")) })]);
        let due = |s: &Semesters, now, sent: &[String]| s.due_todos(now, |k| sent.iter().any(|x| x == k));
        assert!(due(&s, at(15, "19:59"), &[]).is_empty());
        let week = due(&s, at(15, "20:00"), &[]);
        assert_eq!((week.len(), week[0].keys.len()), (1, 1));
        assert!(due(&s, at(16, "09:00"), &week[0].keys).is_empty());
        // The evening before; nothing once it's ticked or late.
        assert_eq!(due(&s, at(21, "20:00"), &week[0].keys)[0].keys.len(), 3);
        assert!(due(&s, at(22, "10:00"), &[]).is_empty());
        let schedule = s.current().schedule.clone();
        s.todos[0].toggle(&schedule, at(21, "12:00"));
        assert!(due(&s, at(21, "20:00"), &[]).is_empty());
        assert!(due(&s, at(22, "09:00"), &[]).is_empty());
        // Weekly ones: the evening before only.
        s.todos[0] = todo("Coat", Due::Weekly { days: vec![Sun], time: None });
        assert!(due(&s, at(19, "19:00"), &[]).is_empty());
        assert_eq!(due(&s, at(19, "20:00"), &[]).len(), 1);
    }

    #[test]
    fn every_kind_survives_the_file() {
        let s = semesters(vec![
            todo("A", Due::Someday),
            todo("B", Due::Date { date: date(20), time: Some(t("23:00")) }),
            todo("C", Due::BeforeClass { since: at(13, "12:00") }),
            Todo {
                reminders: Some(vec![EventLead::Minutes(60)]),
                ticked: Some(date(13)),
                ticked_for: Some(date(14)),
                ..todo("D", Due::Weekly { days: vec![Sun, Tue], time: None })
            },
        ]);
        let text = toml::to_string(&s).unwrap();
        assert!(text.contains("due = \"before-class\""), "{text}");
        assert_eq!(toml::from_str::<Semesters>(&text).unwrap(), s);
    }
}
