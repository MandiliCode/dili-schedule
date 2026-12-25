//! The event editor's draft (quizzes, exams, assignments, holidays, custom events) and the
//! date picker's month.

use dili_core::{CourseColor, Event, EventKind, EventLead, Schedule, TimeOfDay, days_after, weekday_of};
use jiff::{
    Span,
    civil::{Date, DateTime},
};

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
    /// A custom event's own colour; without one it wears its course's.
    pub color: Option<CourseColor>,
    pub hue: Option<u16>,
    /// When the editor opened: nothing can be planned before it.
    pub now: DateTime,
    /// The day an assignment was ticked off the checklist.
    done: Option<Date>,
    /// The date and time it had, so an old event can still be renamed.
    original: Option<(Date, Date, Option<TimeOfDay>)>,
}

impl EventDraft {
    pub fn new(date: Date, schedule: &Schedule, now: DateTime) -> EventDraft {
        let date = date.max(now.date());
        let mut draft = EventDraft {
            index: None,
            kind: EventKind::Quiz,
            course: None,
            date,
            until: date,
            time: None,
            time_chosen: false,
            leads: EventLead::USUAL.to_vec(),
            color: None,
            hue: None,
            now,
            done: None,
            original: None,
        };
        // The day's first class is a good guess for the course.
        draft.course = schedule.classes_on(date).first().map(|b| b.course);
        draft.follow_class(schedule);
        draft
    }

    pub fn edit(index: usize, event: &Event, schedule: &Schedule, now: DateTime) -> EventDraft {
        EventDraft {
            index: Some(index),
            kind: event.kind,
            course: schedule.courses.iter().position(|c| Some(&c.code) == event.course.as_ref()),
            date: event.date,
            until: event.last_day(),
            time: event.time,
            time_chosen: true,
            leads: event.leads().to_vec(),
            color: event.color,
            hue: event.hue,
            now,
            done: event.done,
            original: Some((event.date, event.last_day(), event.time)),
        }
    }

    /// Guesses the time until the student chooses one: the course's class on that date (the
    /// quiz is probably in it), or the end of the day for an assignment. Never one that's gone.
    pub fn follow_class(&mut self, schedule: &Schedule) {
        if self.time_chosen {
            return;
        }
        if self.kind == EventKind::Assignment {
            self.time = TimeOfDay::new(23, 59);
            return;
        }
        let ahead = |t: &TimeOfDay| self.date.at(t.hour() as i8, t.minute() as i8, 0, 0) > self.now;
        let class = schedule.classes_on(self.date).into_iter().find(|b| Some(b.course) == self.course);
        let next_hour = TimeOfDay::new(self.now.hour() as u16 + 1, 0);
        self.time = class.map(|b| b.start).filter(ahead).or(TimeOfDay::new(8, 0).filter(ahead)).or(next_hour);
    }

    /// Whether it would be planned in the past (keeping an old event's date is fine).
    fn is_past(&self) -> bool {
        if self.original == Some((self.date, self.until, self.time)) {
            return false;
        }
        match self.kind {
            EventKind::Holiday => self.until < self.now.date(),
            _ => match self.time {
                Some(t) => self.date.at(t.hour() as i8, t.minute() as i8, 0, 0) <= self.now,
                None => self.date < self.now.date(),
            },
        }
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

    /// Everything in the window, to notice changes.
    pub fn fingerprint(&self, title: &str, room: &str, emoji: Option<&str>) -> String {
        // In the order they're shown, whatever order they were tapped in.
        let leads = EventLead::CHOICES.map(|l| self.leads.contains(&l));
        format!(
            "{:?}|{:?}|{}|{:?}|{:?}|{}|{}|{emoji:?}|{:?}|{:?}|{leads:?}",
            self.kind,
            self.course,
            self.date,
            // Only a holiday has a last day; it has no time.
            (self.kind == EventKind::Holiday).then_some(self.until),
            (self.kind != EventKind::Holiday).then_some(self.time),
            title.trim(),
            room.trim(),
            self.hue.is_none().then_some(self.color),
            self.hue,
        )
    }

    pub fn build(
        &self,
        title: &str,
        room: &str,
        emoji: Option<&str>,
        schedule: &Schedule,
    ) -> Result<Event, EventProblem> {
        let text = |s: &str| Some(s.trim().to_owned()).filter(|s| !s.is_empty());
        if self.is_past() {
            return Err(EventProblem::Past);
        }
        if self.kind == EventKind::Holiday {
            return Ok(Event {
                kind: self.kind,
                course: None,
                title: text(title),
                date: self.date,
                until: (self.until > self.date).then_some(self.until),
                time: None,
                room: None,
                color: None,
                hue: None,
                emoji: None,
                reminders: None,
                done: None,
            });
        }
        let custom = self.kind == EventKind::Custom;
        let course = self.course.and_then(|i| schedule.courses.get(i)).map(|c| c.code.clone());
        // Only the student's own events can go without a course.
        if course.is_none() && !custom {
            return Err(EventProblem::NoCourse);
        }
        // Times written in the file by hand stay, though the window doesn't show them. The usual
        // choice isn't written down, so it can improve later.
        let leads = EventLead::in_order(self.leads.clone());
        Ok(Event {
            kind: self.kind,
            course,
            title: text(title),
            date: self.date,
            until: None,
            // A new date means it has to be done again.
            done: self
                .done
                .filter(|_| self.kind == EventKind::Assignment && self.original.is_some_and(|o| o.0 == self.date)),
            time: self.time,
            room: text(room),
            // A hue also keeps the closest preset, like a course's.
            color: self.hue.map(CourseColor::closest).or(self.color).filter(|_| custom),
            hue: self.hue.filter(|_| custom),
            emoji: emoji.filter(|_| custom).map(str::to_owned),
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

    /// Saturday 12 December 2026, noon.
    fn now() -> DateTime {
        date(2026, 12, 12).at(12, 0, 0, 0)
    }

    #[test]
    fn only_real_changes_count() {
        let s = sample_for_week(WEEK_PRESETS[0]);
        let mut d = EventDraft::new(date(2026, 12, 13), &s, now());
        let base = d.fingerprint("", "", None);
        assert_ne!(d.fingerprint("Chapter 3", "", None), base);
        assert_eq!(d.fingerprint("  ", "", None), base);
        // Off and on again: nothing changed, though it stands at the end of the list now.
        d.toggle_lead(EventLead::USUAL[0]);
        assert_ne!(d.fingerprint("", "", None), base);
        d.toggle_lead(EventLead::USUAL[0]);
        assert_eq!(d.fingerprint("", "", None), base);
        // A quiz has no last day; a holiday has.
        d.until = date(2026, 12, 20);
        assert_eq!(d.fingerprint("", "", None), base);
        d.kind = EventKind::Holiday;
        assert_ne!(d.fingerprint("", "", None), base);
    }

    #[test]
    fn a_quiz_follows_its_class_until_a_time_is_chosen() {
        let s = sample_for_week(WEEK_PRESETS[0]);
        // Sunday 13 December: the first class is CS 201 at 8:00.
        let mut d = EventDraft::new(date(2026, 12, 13), &s, now());
        assert_eq!((d.course, d.time.unwrap().to_string().as_str()), (Some(0), "08:00"));
        d.course = Some(1); // MATH 202 at 9:00
        d.follow_class(&s);
        assert_eq!(d.time.unwrap().to_string(), "09:00");
        // An assignment is due at the end of the day.
        d.kind = EventKind::Assignment;
        d.follow_class(&s);
        assert_eq!(d.time.unwrap().to_string(), "23:59");
        d.kind = EventKind::Quiz;
        d.time_chosen = true;
        d.course = Some(0);
        d.follow_class(&s);
        assert_eq!(d.time.unwrap().to_string(), "23:59");
    }

    #[test]
    fn times_written_by_hand_stay() {
        let s = sample_for_week(WEEK_PRESETS[0]);
        let mut d = EventDraft::new(date(2026, 12, 20), &s, now());
        let mut event = d.build("", "", None, &s).unwrap();
        event.reminders = Some(vec![EventLead::Days(2), EventLead::Minutes(90)]);
        d = EventDraft::edit(0, &event, &s, now());
        assert_eq!(d.build("", "Lab 4", None, &s).unwrap().reminders, event.reminders);
        d.toggle_lead(EventLead::Minutes(60));
        d.toggle_lead(EventLead::Days(7));
        let all = [EventLead::Days(7), EventLead::Days(2), EventLead::Minutes(90), EventLead::Minutes(60)];
        assert_eq!(d.build("", "", None, &s).unwrap().reminders, Some(all.to_vec()));
    }

    #[test]
    fn nothing_is_planned_in_the_past() {
        let s = sample_for_week(WEEK_PRESETS[0]);
        let sunday = date(2026, 12, 13).at(8, 30, 0, 0);
        // Yesterday becomes today, and today's class at 8:00 is gone: the next hour instead.
        let mut d = EventDraft::new(date(2026, 12, 12), &s, sunday);
        assert_eq!((d.date, d.time.unwrap().to_string().as_str()), (date(2026, 12, 13), "09:00"));
        d.time = TimeOfDay::new(8, 30);
        assert_eq!(d.build("", "", None, &s).unwrap_err(), EventProblem::Past);
        d.time = TimeOfDay::new(8, 31);
        let quiz = d.build("", "", None, &s).unwrap();
        // Later it can still be renamed, but not moved to another moment that's gone.
        let mut old = EventDraft::edit(0, &quiz, &s, date(2026, 12, 20).at(9, 0, 0, 0));
        assert_eq!(old.build("Chapter 3", "", None, &s).unwrap().title.as_deref(), Some("Chapter 3"));
        old.time = TimeOfDay::new(10, 0);
        assert_eq!(old.build("", "", None, &s).unwrap_err(), EventProblem::Past);
        // Late at night there's no next hour today: not known yet.
        let late = EventDraft::new(date(2026, 12, 13), &s, date(2026, 12, 13).at(23, 10, 0, 0));
        assert_eq!(late.time, None);
    }

    #[test]
    fn builds_every_kind() {
        let s = sample_for_week(WEEK_PRESETS[0]);
        let mut d = EventDraft::new(date(2026, 12, 13), &s, now());
        let quiz = d.build("", " Hall 2 ", None, &s).unwrap();
        assert_eq!(
            (quiz.course.as_deref(), quiz.room.as_deref(), quiz.reminders.clone()),
            (Some("CS 201"), Some("Hall 2"), None)
        );
        assert_eq!(EventDraft::edit(0, &quiz, &s, now()).build("", "Hall 2", None, &s).unwrap(), quiz);
        d.toggle_lead(EventLead::Days(3));
        d.toggle_lead(EventLead::Minutes(60));
        assert_eq!(d.build("", "", None, &s).unwrap().reminders, Some(vec![EventLead::Days(7), EventLead::Days(1)]));
        d.course = None;
        assert_eq!(d.build("", "", None, &s).unwrap_err(), EventProblem::NoCourse);
        // A custom event doesn't need a course, and has its own colour and emoji.
        d.kind = EventKind::Custom;
        d.hue = Some(200);
        let own = d.build("Dentist", "", Some("🦷"), &s).unwrap();
        assert_eq!((own.title.as_deref(), own.hue, own.emoji.as_deref()), (Some("Dentist"), Some(200), Some("🦷")));
        assert_eq!(own.color, Some(CourseColor::closest(200)));

        d.kind = EventKind::Holiday;
        d.set_date(date(2026, 12, 16), true);
        let h = d.build("Eid", "", None, &s).unwrap();
        assert_eq!((h.date, h.last_day(), h.time, h.hue), (date(2026, 12, 13), date(2026, 12, 16), None, None));
        // Picking a last day before the first moves the first too.
        d.set_date(date(2026, 12, 12), true);
        assert_eq!((d.date, d.until), (date(2026, 12, 12), date(2026, 12, 12)));
        assert_eq!(d.build("", "", None, &s).unwrap().until, None);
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
