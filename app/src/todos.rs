//! The checklist's panel: a new line or one being changed, and turning it into a
//! `dili_core::Todo`, or into an assignment on the calendar.

use dili_core::{
    Deadline, Due, Event, EventKind, EventLead, Schedule, Semesters, Source, TimeOfDay, Todo, Weekday, days_after,
    weekday_of,
};
use jiff::civil::{Date, DateTime};

use crate::TodoProblem;

/// The choices of "When", in the order of their numbers in the UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum When {
    BeforeClass,
    Today,
    Tomorrow,
    Date,
    Weekly,
    NoDate,
}

impl When {
    pub const ALL: [When; 6] = [When::BeforeClass, When::Today, When::Tomorrow, When::Date, When::Weekly, When::NoDate];

    /// On one date of its own.
    pub fn is_dated(self) -> bool {
        matches!(self, When::Today | When::Tomorrow | When::Date)
    }
}

/// How many of [`EventLead::CHOICES`] the checklist offers.
pub const LEADS: usize = 4;

/// The line being changed, as it was. Undo stays within reach while the panel is open, so its
/// place in the list can change: it's found again by what it is.
#[derive(Debug, Clone, PartialEq)]
pub enum Line {
    Todo(Todo),
    Assignment(Event),
}

impl Line {
    pub fn at(source: Source, semesters: &Semesters) -> Option<Line> {
        match source {
            Source::Todo(i) => semesters.todos.get(i).cloned().map(Line::Todo),
            Source::Assignment(i) => semesters.current().schedule.events.get(i).cloned().map(Line::Assignment),
        }
    }

    /// Where it is now; `None` when it's gone.
    pub fn find(&self, semesters: &Semesters) -> Option<Source> {
        match self {
            Line::Todo(todo) => semesters.todos.iter().position(|t| t == todo).map(Source::Todo),
            Line::Assignment(event) => {
                semesters.current().schedule.events.iter().position(|e| e == event).map(Source::Assignment)
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct TodoDraft {
    /// The line being changed, or `None` for a new one.
    pub line: Option<Line>,
    /// Index into the schedule's courses.
    pub course: Option<usize>,
    /// A course code that isn't in this semester (kept unless another course is chosen).
    foreign: Option<String>,
    pub when: When,
    pub date: Date,
    pub time: Option<TimeOfDay>,
    pub days: [bool; 7],
    /// Chosen by hand; otherwise the usual ones for what it is.
    leads: Option<Vec<EventLead>>,
    /// It's an assignment, so it belongs on the calendar.
    pub assignment: bool,
    /// "Before the next class" looks for one after this moment.
    since: DateTime,
    pub now: DateTime,
    /// The deadline it had, so something late can still be renamed.
    original: Option<Deadline>,
}

/// What the panel makes.
#[derive(Debug, Clone, PartialEq)]
pub enum Built {
    Todo(Todo),
    /// Its text, date, time and reminders; the rest of an assignment that's already there stays.
    Assignment(Event),
}

impl TodoDraft {
    pub fn new(now: DateTime) -> TodoDraft {
        TodoDraft {
            line: None,
            course: None,
            foreign: None,
            when: When::NoDate,
            date: days_after(now.date(), 1),
            time: None,
            days: [false; 7],
            leads: None,
            assignment: false,
            since: now,
            now,
            original: None,
        }
    }

    /// "Add to the checklist" on a class: before that course's next one.
    pub fn for_course(course: usize, now: DateTime) -> TodoDraft {
        TodoDraft { course: Some(course), when: When::BeforeClass, ..TodoDraft::new(now) }
    }

    fn dated(&mut self, date: Date, time: Option<TimeOfDay>) {
        let days = dili_core::days_between(self.now.date(), date);
        self.when = match days {
            0 => When::Today,
            1 => When::Tomorrow,
            _ => When::Date,
        };
        (self.date, self.time, self.original) = (date, time, Some((date, time)));
    }

    pub fn edit(todo: &Todo, schedule: &Schedule, now: DateTime) -> TodoDraft {
        let course = schedule.courses.iter().position(|c| Some(&c.code) == todo.course.as_ref());
        let mut d = TodoDraft {
            line: Some(Line::Todo(todo.clone())),
            course,
            foreign: todo.course.clone().filter(|_| course.is_none()),
            leads: todo.reminders.clone(),
            ..TodoDraft::new(now)
        };
        match &todo.due {
            Due::Someday => {}
            Due::Date { date, time } => d.dated(*date, *time),
            Due::BeforeClass { since } => (d.when, d.since) = (When::BeforeClass, *since),
            Due::Weekly { days, time } => {
                (d.when, d.time) = (When::Weekly, *time);
                days.iter().for_each(|day| d.days[day.index()] = true);
            }
        }
        d
    }

    pub fn edit_assignment(event: &Event, schedule: &Schedule, now: DateTime) -> TodoDraft {
        let mut d = TodoDraft {
            line: Some(Line::Assignment(event.clone())),
            course: schedule.courses.iter().position(|c| Some(&c.code) == event.course.as_ref()),
            leads: Some(event.leads().to_vec()),
            assignment: true,
            ..TodoDraft::new(now)
        };
        d.dated(event.date, event.time);
        d
    }

    /// After Undo, another semester or a reload: finds the course again by its code. False when
    /// the line being changed isn't there any more.
    pub fn refit(&mut self, before: &Schedule, after: &Semesters) -> bool {
        let code = self.course.and_then(|i| before.courses.get(i)).map(|c| c.code.clone());
        let code = code.or_else(|| self.foreign.take());
        self.course = after.current().schedule.courses.iter().position(|c| Some(&c.code) == code.as_ref());
        // Only a line that had it already keeps a course from another semester.
        self.foreign = code.filter(|_| self.course.is_none() && self.line.is_some());
        self.line.as_ref().is_none_or(|line| line.find(after).is_some())
    }

    pub fn pick_course(&mut self, course: Option<usize>) {
        self.course = course;
        self.foreign = None;
        self.since = self.now;
    }

    pub fn pick_when(&mut self, when: When) {
        // The next class from now on, not from when it was written down.
        if when == When::BeforeClass && self.when != when {
            self.since = self.now;
        }
        self.when = when;
        match when {
            When::Today => self.date = self.now.date(),
            When::Tomorrow => self.date = days_after(self.now.date(), 1),
            // Weekly: start with today's weekday.
            When::Weekly if !self.days.contains(&true) => {
                self.days[weekday_of(self.now.date()).index()] = true;
            }
            _ => {}
        }
    }

    pub fn is_assignment(&self) -> bool {
        self.assignment && self.when.is_dated() && self.course.is_some()
    }

    /// The reminders that are on: the chosen ones, or the usual ones.
    pub fn leads(&self) -> Vec<EventLead> {
        self.leads.clone().unwrap_or_else(|| match (self.is_assignment(), self.when) {
            (true, _) => EventLead::USUAL.to_vec(),
            (false, When::Weekly) => vec![EventLead::Days(1)],
            _ => vec![EventLead::Days(7), EventLead::Days(3), EventLead::Days(1)],
        })
    }

    pub fn toggle_lead(&mut self, lead: EventLead) {
        let mut leads = self.leads();
        match leads.iter().position(|l| *l == lead) {
            Some(i) => {
                leads.remove(i);
            }
            None => leads.push(lead),
        }
        // Earliest first.
        self.leads = Some(EventLead::CHOICES.into_iter().filter(|l| leads.contains(l)).collect());
    }

    fn due(&self) -> Due {
        match self.when {
            When::BeforeClass => Due::BeforeClass { since: self.since },
            When::Today | When::Tomorrow | When::Date => Due::Date { date: self.date, time: self.time },
            When::Weekly => Due::Weekly {
                days: Weekday::ALL.into_iter().filter(|d| self.days[d.index()]).collect(),
                time: self.time,
            },
            When::NoDate => Due::Someday,
        }
    }

    fn todo(&self, text: &str, schedule: &Schedule) -> Todo {
        let course = self.course.and_then(|i| schedule.courses.get(i)).map(|c| c.code.clone());
        let mut todo = Todo {
            text: text.trim().to_owned(),
            course: course.or_else(|| self.foreign.clone()),
            due: self.due(),
            reminders: None,
            ticked: None,
            ticked_for: None,
        };
        // Still due at the same moment: still ticked.
        if let Some(Line::Todo(old)) = &self.line
            && old.due == todo.due
        {
            (todo.ticked, todo.ticked_for) = (old.ticked, old.ticked_for);
        }
        // The usual choice isn't written down, so it can improve later.
        todo.reminders = self.leads.clone().filter(|l| l.as_slice() != todo.leads());
        todo
    }

    /// When the course's next class is, for "Before next class".
    pub fn next_class(&self, schedule: &Schedule) -> Option<Deadline> {
        TodoDraft { when: When::BeforeClass, ..self.clone() }.todo("", schedule).deadline(schedule, self.now)
    }

    pub fn build(&self, text: &str, schedule: &Schedule) -> Result<Built, TodoProblem> {
        if text.trim().is_empty() {
            return Err(TodoProblem::NoText);
        }
        if self.when == When::Weekly && !self.days.contains(&true) {
            return Err(TodoProblem::NoDays);
        }
        let deadline = (self.date, self.time);
        if self.when.is_dated() && self.original != Some(deadline) {
            let end = self.time.unwrap_or(TimeOfDay::new(23, 59).unwrap_or(TimeOfDay::MIDNIGHT));
            if self.date.at(end.hour() as i8, end.minute() as i8, 0, 0) <= self.now {
                return Err(TodoProblem::Past);
            }
        }
        if !self.is_assignment() {
            return Ok(Built::Todo(self.todo(text, schedule)));
        }
        let leads = self.leads();
        let old = match &self.line {
            Some(Line::Assignment(event)) => Some(event.clone()),
            _ => None,
        };
        let course = self.course.and_then(|i| schedule.courses.get(i)).map(|c| c.code.clone());
        let event = Event {
            kind: EventKind::Assignment,
            course,
            title: Some(text.trim().to_owned()),
            date: self.date,
            until: None,
            time: self.time,
            room: None,
            color: None,
            hue: None,
            emoji: None,
            reminders: (leads != EventLead::USUAL).then_some(leads),
            // A new date means it has to be done again.
            done: old.as_ref().and_then(|e| e.done).filter(|_| self.original == Some(deadline)),
        };
        Ok(Built::Assignment(match old {
            // What only the calendar's window knows stays.
            Some(old) => Event { room: old.room, color: old.color, hue: old.hue, emoji: old.emoji, ..event },
            None => event,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view::{WEEK_PRESETS, sample_for_week};

    fn t(s: &str) -> TimeOfDay {
        s.parse().unwrap()
    }

    /// Tuesday 22 December 2026, 16:20.
    fn now() -> DateTime {
        jiff::civil::date(2026, 12, 22).at(16, 20, 0, 0)
    }

    fn todo(d: &TodoDraft, text: &str, s: &Schedule) -> Todo {
        match d.build(text, s) {
            Ok(Built::Todo(t)) => t,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn before_the_next_class() {
        let s = sample_for_week(WEEK_PRESETS[0]); // CS 201: Sunday, Tuesday, Thursday 8:00
        let d = TodoDraft::for_course(0, now());
        assert_eq!(d.next_class(&s), Some((jiff::civil::date(2026, 12, 24), Some(t("08:00")))));
        let made = todo(&d, " Bring the coat ", &s);
        assert_eq!((made.text.as_str(), made.course.as_deref()), ("Bring the coat", Some("CS 201")));
        assert_eq!(made.due, Due::BeforeClass { since: now() });
        // Opened again a week later, it's still about the same class.
        let later = days_after(now().date(), 7).at(9, 0, 0, 0);
        assert_eq!(todo(&TodoDraft::edit(&made, &s, later), "Bring the coat", &s), made);
    }

    #[test]
    fn reminders_follow_what_it_is_until_chosen() {
        let s = sample_for_week(WEEK_PRESETS[0]);
        let mut d = TodoDraft::new(now());
        d.pick_when(When::Tomorrow);
        assert_eq!(todo(&d, "x", &s).reminders, None);
        d.pick_when(When::Weekly);
        assert_eq!((d.leads(), d.days[2]), (vec![EventLead::Days(1)], true));
        d.toggle_lead(EventLead::Days(3));
        assert_eq!(todo(&d, "x", &s).reminders, Some(vec![EventLead::Days(3), EventLead::Days(1)]));
        // Back to the usual: nothing to write down.
        d.toggle_lead(EventLead::Days(3));
        assert_eq!(todo(&d, "x", &s).reminders, None);
    }

    #[test]
    fn an_assignment_goes_to_the_calendar_and_back() {
        let mut s = sample_for_week(WEEK_PRESETS[0]);
        let mut d = TodoDraft::new(now());
        d.pick_course(Some(2));
        d.pick_when(When::Tomorrow);
        d.assignment = true;
        let Ok(Built::Assignment(mut event)) = d.build("Assignment 3", &s) else { panic!() };
        assert_eq!(
            (event.kind, event.course.as_deref(), event.reminders.clone()),
            (EventKind::Assignment, Some("CS 230"), None)
        );
        // Its room, given in the calendar, survives a change from the checklist.
        event.room = Some("B11".into());
        event.done = Some(now().date());
        s.events = vec![event];
        let mut again = TodoDraft::edit_assignment(&s.events[0], &s, now());
        assert_eq!((again.when, again.assignment), (When::Tomorrow, true));
        let Ok(Built::Assignment(same)) = again.build("Assignment 3b", &s) else { panic!() };
        assert_eq!((same.room.as_deref(), same.done), (Some("B11"), Some(now().date())));
        again.pick_when(When::Today);
        let Ok(Built::Assignment(moved)) = again.build("Assignment 3b", &s) else { panic!() };
        assert_eq!(moved.done, None);
        // Without a date it can't be one.
        again.pick_when(When::NoDate);
        assert!(matches!(again.build("Assignment 3b", &s), Ok(Built::Todo(_))));
    }

    #[test]
    fn says_what_is_wrong() {
        let s = sample_for_week(WEEK_PRESETS[0]);
        let mut d = TodoDraft::new(now());
        assert_eq!(d.build("  ", &s), Err(TodoProblem::NoText));
        d.pick_when(When::Weekly);
        d.days = [false; 7];
        assert_eq!(d.build("x", &s), Err(TodoProblem::NoDays));
        d.pick_when(When::Today);
        assert!(d.build("x", &s).is_ok());
        d.time = Some(t("16:00"));
        assert_eq!(d.build("x", &s), Err(TodoProblem::Past));
        // Something late can still be renamed, but not moved within the past.
        let late = Todo {
            due: Due::Date { date: days_after(now().date(), -1), time: None },
            ..todo(&TodoDraft::new(now()), "x", &s)
        };
        let mut d = TodoDraft::edit(&late, &s, now());
        assert!(d.build("y", &s).is_ok());
        d.time = Some(t("10:00"));
        assert_eq!(d.build("y", &s), Err(TodoProblem::Past));
        // A course from another semester stays with it.
        let other = Todo { course: Some("OLD 1".into()), ..late };
        assert_eq!(todo(&TodoDraft::edit(&other, &s, now()), "y", &s).course.as_deref(), Some("OLD 1"));
    }

    fn someday(text: &str, course: Option<&str>) -> Todo {
        let todo = todo(&TodoDraft::new(now()), text, &Schedule::default());
        Todo { course: course.map(Into::into), ..todo }
    }

    #[test]
    fn a_line_is_found_again_after_undo() {
        let schedule = sample_for_week(WEEK_PRESETS[0]);
        let (a, b) = (someday("A", None), someday("B", Some("CS 230")));
        let mut now_there = Semesters { todos: vec![b.clone()], ..Semesters::single(schedule.clone()) };
        let mut d = TodoDraft::edit(&b, &schedule, now());
        assert_eq!(d.course, Some(2));
        // Undo brings A back above it, and the course list is another one.
        now_there.todos.insert(0, a);
        now_there.current_mut().schedule.courses.remove(0);
        assert!(d.refit(&schedule, &now_there));
        assert_eq!(d.course, Some(1));
        assert_eq!(d.line.as_ref().unwrap().find(&now_there), Some(Source::Todo(1)));
        // Undo takes the line itself away.
        now_there.todos.pop();
        assert!(!d.refit(&schedule, &now_there));
        // A semester without the course: a line that's there keeps it, a new one doesn't.
        let other = Semesters { todos: vec![b.clone()], ..Default::default() };
        let mut d = TodoDraft::edit(&b, &schedule, now());
        assert!(d.refit(&schedule, &other));
        assert_eq!(todo(&d, "B", &other.current().schedule), b);
        let mut d = TodoDraft::for_course(2, now());
        assert!(d.refit(&schedule, &other));
        assert_eq!(todo(&d, "x", &other.current().schedule).course, None);
    }

    #[test]
    fn an_assignment_is_only_found_in_its_semester() {
        let schedule = sample_for_week(WEEK_PRESETS[0]);
        let mut d = TodoDraft::for_course(2, now());
        d.pick_when(When::Tomorrow);
        d.assignment = true;
        let Ok(Built::Assignment(event)) = d.build("Report", &schedule) else { panic!() };
        let with = Schedule { events: vec![event.clone()], ..schedule };
        let mut d = TodoDraft::edit_assignment(&event, &with, now());
        assert!(d.refit(&with, &Semesters::single(with.clone())));
        assert!(!d.refit(&with, &Semesters::default()));
    }

    #[test]
    fn a_new_name_keeps_the_tick() {
        let s = Schedule::default();
        let ticked = Todo { ticked: Some(now().date()), ..someday("A", None) };
        let mut d = TodoDraft::edit(&ticked, &s, now());
        assert_eq!(todo(&d, "B", &s).ticked, ticked.ticked);
        // A new moment means it has to be done again.
        d.pick_when(When::Tomorrow);
        assert_eq!(todo(&d, "B", &s).ticked, None);
    }
}
