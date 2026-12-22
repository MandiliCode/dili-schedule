//! The event editor's draft (quizzes, exams, holidays) and the date picker's month.

use dili_core::{Event, EventKind, EventLead, Schedule, TimeOfDay, days_after, weekday_of};
use jiff::{Span, civil::Date};

use crate::EventProblem;

/// What's in the event editor.
#[derive(Debug, Clone, PartialEq)]
pub struct EventDraft {
    /// The event being edited, or `None` for a new one.
    pub index: Option<usize>,
    pub kind: EventKind,
    /// Index into the schedule's courses.
    pub course: Option<usize>,
    pub date: Date,
    /// A holiday's last day.
    pub until: Date,
    /// `None` = not known yet.
    pub time: Option<TimeOfDay>,
    /// The student chose the time: it no longer follows the course's class.
    pub time_chosen: bool,
    pub leads: Vec<EventLead>,
}

impl EventDraft {
    pub fn new(date: Date, schedule: &Schedule) -> EventDraft {
        let mut draft = EventDraft {
            index: None,
            kind: EventKind::Quiz,
            course: None,
            date,
            until: date,
            time: None,
            time_chosen: false,
            leads: EventLead::USUAL.to_vec(),
        };
        // The day's first class is a good guess for the course.
        draft.course = schedule.classes_on(date).first().map(|b| b.course);
        draft.follow_class(schedule);
        draft
    }

    pub fn edit(index: usize, event: &Event, schedule: &Schedule) -> EventDraft {
        EventDraft {
            index: Some(index),
            kind: event.kind,
            course: schedule.courses.iter().position(|c| Some(&c.code) == event.course.as_ref()),
            date: event.date,
            until: event.last_day(),
            time: event.time,
            time_chosen: true,
            leads: event.leads().to_vec(),
        }
    }

    /// When the course has a class on the chosen date, the quiz or exam is probably in it.
    pub fn follow_class(&mut self, schedule: &Schedule) {
        if self.time_chosen {
            return;
        }
        let class = schedule.classes_on(self.date).into_iter().find(|b| Some(b.course) == self.course);
        self.time = class.map(|b| b.start).or(self.time).or(TimeOfDay::new(8, 0));
    }

    pub fn toggle_lead(&mut self, lead: EventLead) {
        match self.leads.iter().position(|l| *l == lead) {
            Some(i) => {
                self.leads.remove(i);
            }
            None => self.leads.push(lead),
        }
    }

    /// The first (`last` = false) or last day was picked; a holiday never ends before it starts.
    pub fn set_date(&mut self, date: Date, last: bool) {
        if last {
            self.until = date;
            self.date = self.date.min(date);
        } else {
            self.date = date;
            self.until = self.until.max(date);
        }
    }

    pub fn build(&self, title: &str, room: &str, schedule: &Schedule) -> Result<Event, EventProblem> {
        let text = |s: &str| Some(s.trim().to_owned()).filter(|s| !s.is_empty());
        if self.kind == EventKind::Holiday {
            return Ok(Event {
                kind: self.kind,
                course: None,
                title: text(title),
                date: self.date,
                until: (self.until > self.date).then_some(self.until),
                time: None,
                room: None,
                reminders: None,
            });
        }
        let course =
            self.course.and_then(|i| schedule.courses.get(i)).map(|c| c.code.clone()).ok_or(EventProblem::NoCourse)?;
        // Earliest first; the usual choice isn't written down, so it can improve later.
        let leads: Vec<EventLead> = EventLead::CHOICES.into_iter().filter(|l| self.leads.contains(l)).collect();
        Ok(Event {
            kind: self.kind,
            course: Some(course),
            title: None,
            date: self.date,
            until: None,
            time: self.time,
            room: text(room),
            reminders: (leads != EventLead::USUAL).then_some(leads),
        })
    }
}

/// The dates a month page shows: whole weeks starting on `first_day` (0 = Sunday).
pub fn month_page(year: i16, month: i8, first_day: usize) -> Vec<Date> {
    let first = jiff::civil::date(year, month, 1);
    let lead = (weekday_of(first).index() + 7 - first_day) % 7;
    let rows = (lead + first.days_in_month() as usize).div_ceil(7);
    let start = days_after(first, -(lead as i64));
    (0..rows as i64 * 7).map(|i| days_after(start, i)).collect()
}

/// The month `delta` months from the one `date` is in (its first day).
pub fn step_month(date: Date, delta: i32) -> Date {
    date.first_of_month().checked_add(Span::new().months(delta)).unwrap_or(date.first_of_month())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view::{WEEK_PRESETS, sample_for_week};
    use jiff::civil::date;

    #[test]
    fn a_quiz_follows_its_class_until_a_time_is_chosen() {
        let s = sample_for_week(WEEK_PRESETS[0]);
        // Sunday 13 December: the first class is CS 201 at 8:00.
        let mut d = EventDraft::new(date(2026, 12, 13), &s);
        assert_eq!((d.course, d.time.unwrap().to_string().as_str()), (Some(0), "08:00"));
        d.course = Some(1); // MATH 202 at 9:00
        d.follow_class(&s);
        assert_eq!(d.time.unwrap().to_string(), "09:00");
        d.time_chosen = true;
        d.course = Some(0);
        d.follow_class(&s);
        assert_eq!(d.time.unwrap().to_string(), "09:00");
    }

    #[test]
    fn builds_exams_and_holidays() {
        let s = sample_for_week(WEEK_PRESETS[0]);
        let mut d = EventDraft::new(date(2026, 12, 13), &s);
        let quiz = d.build("", " Hall 2 ", &s).unwrap();
        assert_eq!(
            (quiz.course.as_deref(), quiz.room.as_deref(), quiz.reminders.clone()),
            (Some("CS 201"), Some("Hall 2"), None)
        );
        assert_eq!(EventDraft::edit(0, &quiz, &s).build("", "Hall 2", &s).unwrap(), quiz);
        d.toggle_lead(EventLead::Days(7));
        d.toggle_lead(EventLead::Minutes(60));
        assert_eq!(d.build("", "", &s).unwrap().reminders, Some(vec![EventLead::Days(7), EventLead::Days(1)]));
        d.course = None;
        assert_eq!(d.build("", "", &s).unwrap_err(), EventProblem::NoCourse);

        d.kind = EventKind::Holiday;
        d.set_date(date(2026, 12, 16), true);
        let h = d.build("Eid", "", &s).unwrap();
        assert_eq!((h.date, h.last_day(), h.time), (date(2026, 12, 13), date(2026, 12, 16), None));
        // Picking a last day before the first moves the first too.
        d.set_date(date(2026, 12, 10), true);
        assert_eq!((d.date, d.until), (date(2026, 12, 10), date(2026, 12, 10)));
        assert_eq!(d.build("", "", &s).unwrap().until, None);
    }

    #[test]
    fn month_pages_are_whole_weeks() {
        let page = month_page(2026, 12, 0); // 1 December 2026 is a Tuesday
        assert_eq!((page.len(), page[0], page[34]), (35, date(2026, 11, 29), date(2027, 1, 2)));
        assert_eq!(month_page(2026, 12, 1)[0], date(2026, 11, 30)); // weeks from Monday
        assert_eq!(month_page(2027, 5, 0).len(), 42); // starts on a Saturday
        assert_eq!(step_month(date(2026, 12, 31), 2), date(2027, 2, 1));
        assert_eq!(step_month(date(2026, 1, 31), -1), date(2025, 12, 1));
    }
}
