//! Things with a date of their own: quizzes, exams and holidays.

use std::{fmt, str::FromStr};

use jiff::{
    Span,
    civil::{Date, DateTime},
};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::{Schedule, TimeOfDay};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EventKind {
    #[default]
    Quiz,
    Midterm,
    Final,
    Holiday,
}

impl EventKind {
    pub const ALL: [EventKind; 4] = [EventKind::Quiz, EventKind::Midterm, EventKind::Final, EventKind::Holiday];

    pub fn is_exam(self) -> bool {
        self != EventKind::Holiday
    }
}

/// A quiz, an exam, or a holiday (one day or several).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Event {
    pub kind: EventKind,
    /// The course's code (quizzes and exams).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub course: Option<String>,
    /// A holiday's name.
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
    /// When to remind. `None` = the usual (see [`EventLead::USUAL`]); empty = never.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reminders: Option<Vec<EventLead>>,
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
        format!("{:?} {} {} {time}", self.kind, self.course.as_deref().unwrap_or(""), self.date)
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
    /// Without a choice of their own, events remind the evening before and an hour before.
    pub const USUAL: [EventLead; 2] = [EventLead::Days(1), EventLead::Minutes(60)];
    /// The choices the app offers, earliest first.
    pub const CHOICES: [EventLead; 5] =
        [EventLead::Days(7), EventLead::Days(3), EventLead::Days(1), EventLead::Minutes(60), EventLead::Minutes(10)];

    /// When it reminds; `None` for minutes before an unknown time.
    pub fn moment(self, event: &Event) -> Option<DateTime> {
        match self {
            EventLead::Days(n) => {
                event.date.checked_sub(Span::new().days(i64::from(n))).ok().map(|d| d.at(EVENING, 0, 0, 0))
            }
            EventLead::Minutes(m) => {
                event.time?;
                event.moment().checked_sub(Span::new().minutes(i64::from(m))).ok()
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
    /// What to remember so it isn't announced again: this reminder and the earlier ones.
    pub keys: Vec<String>,
}

/// Quizzes and exams whose reminder time has come and that haven't started yet, skipping
/// reminders `sent` before. If several are due for one event (the PC was off for a while),
/// it's announced once.
pub fn due_events(schedule: &Schedule, now: DateTime, sent: impl Fn(&str) -> bool) -> Vec<DueEvent> {
    let mut out = Vec::new();
    for (i, event) in schedule.events.iter().enumerate() {
        if !event.kind.is_exam() || event.moment() <= now {
            continue;
        }
        let keys: Vec<String> = event
            .leads()
            .iter()
            .filter(|lead| lead.moment(event).is_some_and(|m| m <= now))
            .map(|lead| format!("{} {lead}", event.key()))
            .collect();
        if keys.iter().any(|k| !sent(k)) {
            out.push(DueEvent { event: i, keys });
        }
    }
    out
}

impl Schedule {
    /// Keeps events in date order (a day's holiday first, then by time).
    pub fn sort_events(&mut self) {
        self.events.sort_by_key(|e| (e.date, e.kind.is_exam(), e.time));
    }

    /// The next quiz or exam that hasn't started, if it's at most `days` days away.
    pub fn next_exam(&self, now: DateTime, days: i64) -> Option<usize> {
        let limit = now.date().checked_add(Span::new().days(days)).unwrap_or(now.date());
        self.events
            .iter()
            .enumerate()
            .filter(|(_, e)| e.kind.is_exam() && e.moment() > now && e.date <= limit)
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
            time: time.map(|t| t.parse().unwrap()),
            room: None,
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
    fn reminds_the_evening_before_and_an_hour_before() {
        let s = with(vec![exam(24, Some("19:00"))]);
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
        assert_eq!(due_events(&s, date(2026, 12, 24).at(8, 0, 0, 0), |_| false)[0].keys.len(), 1);
        assert!(due_events(&s, date(2026, 12, 25).at(0, 0, 0, 0), |_| false).is_empty());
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
}
