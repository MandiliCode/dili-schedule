//! Things with a date of their own: quizzes, exams, assignments, holidays and the student's own.

use std::{fmt, str::FromStr};

use jiff::{
    Span,
    civil::{Date, DateTime},
};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::{CourseColor, Schedule, TimeOfDay};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EventKind {
    #[default]
    Quiz,
    Midterm,
    Final,
    Holiday,
    /// Due at its time.
    Assignment,
    /// The student's own, with a colour and an emoji.
    Custom,
}

impl EventKind {
    /// In the order of their numbers in the UI.
    pub const ALL: [EventKind; 6] = [
        EventKind::Quiz,
        EventKind::Midterm,
        EventKind::Final,
        EventKind::Holiday,
        EventKind::Assignment,
        EventKind::Custom,
    ];

    /// Everything but holidays: it happens at a moment, reminds and counts down.
    pub fn is_timed(self) -> bool {
        self != EventKind::Holiday
    }
}

/// A quiz, an exam, an assignment, a custom event, or a holiday (one day or several).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Event {
    pub kind: EventKind,
    /// The course's code (optional for custom events, none for holidays).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub course: Option<String>,
    /// Its own name; without one it's called after its kind.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    pub date: Date,
    /// A holiday's last day, when it's longer than one day.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub until: Option<Date>,
    /// When it starts; `None` while the time isn't known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub time: Option<TimeOfDay>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub room: Option<String>,
    /// A custom event's own colour (a preset, or a hue like a course's) and emoji. Without
    /// a colour it wears its course's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<CourseColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hue: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub emoji: Option<String>,
    /// When to remind. `None` = the usual (see [`EventLead::USUAL`]); empty = never.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reminders: Option<Vec<EventLead>>,
    /// The day an assignment was ticked off the checklist.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub done: Option<Date>,
}

impl Event {
    pub fn last_day(&self) -> Date {
        self.until.unwrap_or(self.date).max(self.date)
    }

    pub fn covers(&self, date: Date) -> bool {
        self.date <= date && date <= self.last_day()
    }

    /// The moment it starts, or the end of its day while the time isn't known.
    pub fn moment(&self) -> DateTime {
        match self.time {
            Some(t) => self.date.at(t.hour() as i8, t.minute() as i8, 0, 0),
            None => self.date.at(23, 59, 0, 0),
        }
    }

    /// Names this event in the list of reminders already sent. It changes when the event
    /// moves, so a new date reminds again.
    pub fn key(&self) -> String {
        let time = self.time.map(|t| t.to_string()).unwrap_or_default();
        let (course, title) = (self.course.as_deref().unwrap_or(""), self.title.as_deref().unwrap_or(""));
        format!("Event {} {time} {:?} {course}|{title}", self.date, self.kind)
    }

    /// The key it had until v0.7.0. It left out the name of an event with a course, so two
    /// assignments due at the same time were one.
    fn old_key(&self) -> String {
        let time = self.time.map(|t| t.to_string()).unwrap_or_default();
        let name = self.course.as_deref().or(self.title.as_deref()).unwrap_or("");
        format!("{:?} {name} {} {time}", self.kind, self.date)
    }

    pub fn leads(&self) -> &[EventLead] {
        self.reminders.as_deref().unwrap_or(&EventLead::USUAL)
    }
}

/// How early to remind about an event. In files: "1d" (8 PM the day before), "60m".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EventLead {
    /// In the evening, this many days before.
    Days(u8),
    /// This many minutes before it starts (needs a time).
    Minutes(u16),
}

/// The evening reminders come at 8 PM.
const EVENING: i8 = 20;

impl EventLead {
    /// Without a choice of their own, events remind a week, 3 days, the evening and an hour before.
    pub const USUAL: [EventLead; 4] =
        [EventLead::Days(7), EventLead::Days(3), EventLead::Days(1), EventLead::Minutes(60)];
    /// The choices the app offers, earliest first.
    pub const CHOICES: [EventLead; 5] =
        [EventLead::Days(7), EventLead::Days(3), EventLead::Days(1), EventLead::Minutes(60), EventLead::Minutes(10)];

    /// Earliest first, each once. Times the app doesn't offer (written by hand) stay.
    pub fn in_order(mut leads: Vec<EventLead>) -> Vec<EventLead> {
        leads.sort_by_key(|lead| match lead {
            EventLead::Days(n) => (0, u16::MAX - u16::from(*n)),
            EventLead::Minutes(n) => (1, u16::MAX - n),
        });
        leads.dedup();
        leads
    }

    /// When it reminds; `None` for minutes before an unknown time.
    pub fn moment(self, event: &Event) -> Option<DateTime> {
        self.moment_before(event.date, event.time)
    }

    /// When it reminds about something on `date`, at `time` if that's known.
    pub fn moment_before(self, date: Date, time: Option<TimeOfDay>) -> Option<DateTime> {
        match self {
            EventLead::Days(n) => date.checked_sub(Span::new().days(i64::from(n))).ok().map(|d| d.at(EVENING, 0, 0, 0)),
            EventLead::Minutes(m) => {
                let t = time?;
                let start = date.at(t.hour() as i8, t.minute() as i8, 0, 0);
                start.checked_sub(Span::new().minutes(i64::from(m))).ok()
            }
        }
    }
}

impl fmt::Display for EventLead {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            EventLead::Days(n) => write!(f, "{n}d"),
            EventLead::Minutes(n) => write!(f, "{n}m"),
        }
    }
}

impl FromStr for EventLead {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let bad = || format!("bad reminder \"{s}\", expected something like 1d or 60m");
        let s = s.trim();
        if let Some(n) = s.strip_suffix('d') {
            return n.parse().map(EventLead::Days).map_err(|_| bad());
        }
        s.strip_suffix('m').and_then(|n| n.parse().ok()).map(EventLead::Minutes).ok_or_else(bad)
    }
}

impl Serialize for EventLead {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for EventLead {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        String::deserialize(d)?.parse().map_err(serde::de::Error::custom)
    }
}

/// An event to announce now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DueEvent {
    /// Index into `Schedule::events`.
    pub event: usize,
    /// When the latest of its waiting reminders was meant to come.
    pub since: DateTime,
    /// What to remember so it isn't announced again: this reminder and the earlier ones.
    pub keys: Vec<String>,
}

/// Reminders that a pause held back come at 8 in the morning.
const MORNING: i8 = 8;

/// The night after "Pause for today": a reminder that was meant to come before midnight (`since`)
/// waits until the morning, unless what it's about is at `start`, 8:00 or earlier.
pub fn waits_for_morning(since: DateTime, start: DateTime, now: DateTime) -> bool {
    let morning = now.date().at(MORNING, 0, 0, 0);
    now < morning && since < now.date().at(0, 0, 0, 0) && start > morning
}

impl Event {
    /// The keys of all its reminders.
    pub fn reminder_keys(&self) -> Vec<String> {
        self.leads().iter().map(|lead| format!("{} {lead}", self.key())).collect()
    }

    /// The keys of its reminders whose time has passed: an event added late doesn't remind
    /// about them right away.
    pub fn passed_keys(&self, now: DateTime) -> Vec<String> {
        self.passed(now).map(|(_, key)| key).collect()
    }

    fn passed(&self, now: DateTime) -> impl Iterator<Item = (DateTime, String)> {
        let moments = self.leads().iter().filter_map(|lead| Some((lead.moment(self)?, lead)));
        moments.filter(move |(m, _)| *m <= now).map(|(m, lead)| (m, format!("{} {lead}", self.key())))
    }
}

/// Events whose reminder time has come and that haven't started yet, skipping
/// reminders `sent` before. If several are due for one event (the PC was off for a while),
/// it's announced once.
pub fn due_events(schedule: &Schedule, now: DateTime, sent: impl Fn(&str) -> bool) -> Vec<DueEvent> {
    let mut out = Vec::new();
    for (i, event) in schedule.events.iter().enumerate() {
        if !event.kind.is_timed()
            || event.done.is_some()
            || event.moment() <= now
            || event.course.as_deref().is_some_and(|c| schedule.is_dropped_code(c))
        {
            continue;
        }
        let passed: Vec<_> = event.passed(now).collect();
        if let Some(since) = passed.iter().filter(|(_, key)| !sent(key)).map(|(m, _)| *m).max() {
            out.push(DueEvent { event: i, since, keys: passed.into_iter().map(|(_, key)| key).collect() });
        }
    }
    out
}

/// Renames the reminders an older version sent to the keys of today, so an update doesn't
/// send them again. Returns whether there were any.
pub fn upgrade_sent<'a>(sent: &mut Vec<String>, events: impl Iterator<Item = &'a Event> + Clone) -> bool {
    let mut renamed = false;
    let old = std::mem::take(sent);
    for reminder in old {
        let is_lead = |rest: &str| rest.strip_prefix(' ').is_some_and(|lead| lead.parse::<EventLead>().is_ok());
        let new = events.clone().filter_map(|e| {
            let lead = reminder.strip_prefix(&e.old_key()).filter(|rest| is_lead(rest))?;
            Some(format!("{}{lead}", e.key()))
        });
        let before = sent.len();
        sent.extend(new);
        if sent.len() == before {
            sent.push(reminder);
        } else {
            renamed = true;
        }
    }
    renamed
}

impl Schedule {
    /// Keeps events in date order (a day's holiday first, then by time).
    pub fn sort_events(&mut self) {
        self.events.sort_by_key(|e| (e.date, e.kind.is_timed(), e.time));
    }

    /// The next event (holidays, done assignments and dropped courses aside) that hasn't started, if it's at most `days` days away.
    pub fn next_exam(&self, now: DateTime, days: i64) -> Option<usize> {
        let limit = now.date().checked_add(Span::new().days(days)).unwrap_or(now.date());
        self.events
            .iter()
            .enumerate()
            .filter(|(_, e)| {
                e.kind.is_timed()
                    && e.done.is_none()
                    && e.moment() > now
                    && e.date <= limit
                    && !e.course.as_deref().is_some_and(|c| self.is_dropped_code(c))
            })
            .min_by_key(|(_, e)| e.moment())
            .map(|(i, _)| i)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;

    fn exam(day: i8, time: Option<&str>) -> Event {
        Event {
            kind: EventKind::Midterm,
            course: Some("CS 1".into()),
            title: None,
            date: date(2026, 12, day),
            until: None,
            done: None,
            time: time.map(|t| t.parse().unwrap()),
            room: None,
            color: None,
            hue: None,
            emoji: None,
            reminders: None,
        }
    }

    fn with(events: Vec<Event>) -> Schedule {
        Schedule { events, ..Default::default() }
    }

    #[test]
    fn events_round_trip_in_files() {
        let mut e = exam(24, Some("19:00"));
        e.reminders = Some(vec![EventLead::Days(3), EventLead::Minutes(10)]);
        let text = toml::to_string(&with(vec![e.clone()])).unwrap();
        assert!(text.contains("date = \"2026-12-24\""), "{text}");
        assert!(text.contains("reminders = [\"3d\", \"10m\"]"), "{text}");
        assert_eq!(toml::from_str::<Schedule>(&text).unwrap().events, vec![e]);
        assert!("soon".parse::<EventLead>().is_err());
    }

    #[test]
    fn reminds_until_it_starts() {
        let mut late = exam(24, Some("19:00"));
        late.reminders = Some(vec![EventLead::Days(1), EventLead::Minutes(60)]);
        let s = with(vec![late]);
        let at = |d: i8, h: i8, m: i8| date(2026, 12, d).at(h, m, 0, 0);
        assert!(due_events(&s, at(23, 19, 59), |_| false).is_empty());
        let evening = due_events(&s, at(23, 20, 0), |_| false);
        assert_eq!((evening.len(), evening[0].keys.len()), (1, 1));
        // Once sent, quiet until an hour before.
        let sent = evening[0].keys.clone();
        assert!(due_events(&s, at(24, 9, 0), |k| sent.contains(&k.to_owned())).is_empty());
        assert_eq!(due_events(&s, at(24, 18, 0), |k| sent.contains(&k.to_owned())).len(), 1);
        // The PC was off in the evening: announced once when it's back on, both marked.
        assert_eq!(due_events(&s, at(24, 18, 30), |_| false)[0].keys.len(), 2);
        // Started: too late.
        assert!(due_events(&s, at(24, 19, 0), |_| false).is_empty());
    }

    #[test]
    fn unknown_times_only_remind_by_day() {
        let s = with(vec![exam(24, None)]);
        // By default: a week, 3 days and the evening before (an hour before needs a time).
        assert_eq!(due_events(&s, date(2026, 12, 24).at(8, 0, 0, 0), |_| false)[0].keys.len(), 3);
        assert_eq!(s.events[0].passed_keys(date(2026, 12, 22).at(12, 0, 0, 0)).len(), 2);
        assert!(due_events(&s, date(2026, 12, 25).at(0, 0, 0, 0), |_| false).is_empty());
    }

    #[test]
    fn a_pause_holds_reminders_until_the_morning() {
        let at = |d: i8, h: i8, m: i8| date(2026, 12, d).at(h, m, 0, 0);
        let evening = at(23, 20, 0);
        // A quiz at 11: quiet all night, then at 8.
        assert!(waits_for_morning(evening, at(24, 11, 0), at(24, 0, 0)));
        assert!(waits_for_morning(evening, at(24, 11, 0), at(24, 7, 59)));
        assert!(!waits_for_morning(evening, at(24, 11, 0), at(24, 8, 0)));
        // At 8 or before, 8 in the morning is too late.
        assert!(!waits_for_morning(evening, at(24, 8, 0), at(24, 0, 0)));
        assert!(!waits_for_morning(evening, at(24, 7, 30), at(24, 0, 0)));
        assert!(waits_for_morning(evening, at(24, 8, 1), at(24, 0, 0)));
        // One meant for this night or morning comes on time.
        assert!(!waits_for_morning(at(24, 7, 30), at(24, 8, 30), at(24, 7, 30)));
        // The hour before is its own moment, even while the evening's was still waiting.
        let mut quiz = exam(24, Some("08:30"));
        quiz.reminders = Some(vec![EventLead::Days(1), EventLead::Minutes(60)]);
        let s = with(vec![quiz]);
        assert_eq!(due_events(&s, at(24, 7, 0), |_| false)[0].since, evening);
        assert_eq!(due_events(&s, at(24, 7, 30), |_| false)[0].since, at(24, 7, 30));
    }

    #[test]
    fn reminders_are_put_in_order() {
        let read = |list: &[&str]| list.iter().map(|l| l.parse().unwrap()).collect::<Vec<EventLead>>();
        let mixed = read(&["10m", "2d", "60m", "7d", "2d", "90m"]);
        assert_eq!(EventLead::in_order(mixed), read(&["7d", "2d", "90m", "60m", "10m"]));
        assert_eq!(EventLead::in_order(EventLead::CHOICES.to_vec()), EventLead::CHOICES);
    }

    #[test]
    fn next_exam_within_a_week() {
        let mut holiday = exam(23, None);
        holiday.kind = EventKind::Holiday;
        let s = with(vec![exam(30, Some("09:00")), holiday, exam(24, Some("19:00"))]);
        let noon = |d: i8| date(2026, 12, d).at(12, 0, 0, 0);
        assert_eq!(s.next_exam(noon(16), 7), None);
        assert_eq!(s.next_exam(noon(17), 7), Some(2));
        assert_eq!(s.next_exam(date(2026, 12, 24).at(19, 0, 0, 0), 7), Some(0));
    }

    fn assignment(title: &str) -> Event {
        Event { kind: EventKind::Assignment, title: Some(title.into()), ..exam(24, Some("23:59")) }
    }

    #[test]
    fn assignments_due_together_are_told_apart() {
        let s = with(vec![assignment("Assignment 3"), assignment("Lab report")]);
        assert_ne!(s.events[0].key(), s.events[1].key());
        let now = date(2026, 12, 23).at(20, 0, 0, 0);
        let due = due_events(&s, now, |_| false);
        assert_eq!(due.len(), 2);
        // One of them announced: the other one still comes.
        let left = due_events(&s, now, |k| due[0].keys.iter().any(|x| x == k));
        assert_eq!(left, due[1..]);
    }

    #[test]
    fn an_update_sends_nothing_twice() {
        let mut own = assignment("Move the car");
        (own.kind, own.course) = (EventKind::Custom, None);
        let s = with(vec![assignment("Assignment 3"), assignment("Lab report"), own, exam(26, None)]);
        let now = date(2026, 12, 23).at(20, 0, 0, 0);
        // As v0.7.0 wrote them.
        let passed = |e: &Event| -> Vec<String> {
            let leads = e.leads().iter().filter(|l| l.moment(e).is_some_and(|m| m <= now));
            leads.map(|l| format!("{} {l}", e.old_key())).collect()
        };
        let mut sent: Vec<String> = s.events.iter().flat_map(passed).collect();
        sent.push("Todo CS 1 Report 2026-12-24  1d".into());
        assert!(sent.contains(&"Assignment CS 1 2026-12-24 23:59 1d".to_owned()), "{sent:?}");
        assert!(sent.contains(&"Midterm CS 1 2026-12-26  3d".to_owned()), "{sent:?}");
        assert!(!due_events(&s, now, |k| sent.iter().any(|x| x == k)).is_empty());
        assert!(upgrade_sent(&mut sent, s.events.iter()));
        assert_eq!(due_events(&s, now, |k| sent.iter().any(|x| x == k)), []);
        // The next reminder still comes, the rest stays, and a second time changes nothing.
        assert_eq!(due_events(&s, date(2026, 12, 25).at(20, 0, 0, 0), |k| sent.iter().any(|x| x == k)).len(), 1);
        assert!(sent.contains(&"Todo CS 1 Report 2026-12-24  1d".to_owned()));
        let once = sent.clone();
        assert!(!upgrade_sent(&mut sent, s.events.iter()));
        assert_eq!(sent, once);
    }

    #[test]
    fn dropped_courses_stop_reminding_while_finished_keep_going() {
        use crate::{Course, CourseColor};
        let make = |code: &str, hidden: Option<&str>| Course {
            code: code.into(),
            name: code.into(),
            color: CourseColor::Blue,
            crn: None,
            link: None,
            online: false,
            section: None,
            units: None,
            instructor: None,
            reminders: None,
            hidden: hidden.map(Into::into),
            hue: None,
            emoji: None,
            attendance_limit: None,
            already_missed: 0,
            meetings: Vec::new(),
        };
        let mut dropped_exam = exam(24, Some("19:00"));
        dropped_exam.course = Some("DROP 101".into());
        let mut finished_exam = exam(25, Some("19:00"));
        finished_exam.course = Some("FIN 101".into());
        let s = Schedule {
            courses: vec![make("DROP 101", Some("dropped")), make("FIN 101", Some("finished"))],
            events: vec![dropped_exam, finished_exam],
            ..Default::default()
        };
        let now = date(2026, 12, 24).at(18, 0, 0, 0);
        // Only the "Classes finished" exam reminds and appears in the countdown.
        let due = due_events(&s, now, |_| false);
        assert_eq!(due.len(), 1);
        assert_eq!(due[0].event, 1);
        assert_eq!(s.next_exam(now, 7), Some(1));
    }
}
