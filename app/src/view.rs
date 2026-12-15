//! Turns the schedule into the ready-to-show data the UI expects
//! (formatted times, column numbers, clash flags). No UI calls happen here.

use std::collections::HashSet;

use dili_core::{Schedule, Status, TimeOfDay, Weekday, clashes};
use dili_i18n::Format;
use slint::{ModelRc, SharedString, VecModel};

use crate::{BlockView, CourseView, MeetingView, StatusKind, StatusView};

/// Week choices offered in the welcome tour and in Settings.
pub const WEEK_PRESETS: [&[Weekday]; 3] = {
    use Weekday::*;
    [&[Sun, Mon, Tue, Wed, Thu], &[Mon, Tue, Wed, Thu, Fri], &[Mon, Tue, Wed, Thu, Fri, Sat]]
};

/// Index in [`WEEK_PRESETS`], or -1 for a custom week.
pub fn week_preset(week: &[Weekday]) -> i32 {
    WEEK_PRESETS.iter().position(|p| *p == week).map_or(-1, |i| i as i32)
}

pub fn model<T: Clone + 'static>(items: Vec<T>) -> ModelRc<T> {
    ModelRc::new(VecModel::from(items))
}

fn range(fmt: &Format, start: TimeOfDay, end: TimeOfDay) -> String {
    fmt.range(start.minutes().into(), end.minutes().into())
}

/// `rtl`: list each meeting's days right-to-left, so they read correctly in Arabic.
pub fn courses(schedule: &Schedule, lang: &str, fmt: &Format, rtl: bool) -> Vec<CourseView> {
    schedule
        .courses
        .iter()
        .map(|c| CourseView {
            code: c.code.as_str().into(),
            name: c.name.get(lang).into(),
            color: c.color.index() as i32,
            crn: fmt.digits(c.crn.as_deref().unwrap_or("")).into(),
            section: c.section.as_deref().unwrap_or("").into(),
            units: c.units.map(|u| fmt.number(u.into())).unwrap_or_default().into(),
            instructor: c.instructor.as_deref().unwrap_or("").into(),
            meetings: model(
                c.meetings
                    .iter()
                    .map(|m| MeetingView {
                        days: model({
                            let mut days: Vec<i32> = m.days.iter().map(|d| d.index() as i32).collect();
                            if rtl {
                                days.reverse();
                            }
                            days
                        }),
                        time: range(fmt, m.start, m.end).into(),
                        room: m.room.as_deref().unwrap_or("").into(),
                    })
                    .collect(),
            ),
        })
        .collect()
}

/// Class blocks on days that are part of the week, with overlapping ones flagged.
pub fn blocks(schedule: &Schedule, fmt: &Format) -> Vec<BlockView> {
    let clashing: HashSet<(usize, usize, Weekday)> =
        clashes(schedule).iter().flat_map(|c| [c.a, c.b]).map(|b| (b.course, b.meeting, b.day)).collect();

    schedule
        .blocks()
        .into_iter()
        .filter_map(|b| {
            let column = schedule.week.iter().position(|d| *d == b.day)?;
            let meeting = &schedule.courses[b.course].meetings[b.meeting];
            Some(BlockView {
                course: b.course as i32,
                meeting: b.meeting as i32,
                column: column as i32,
                start: b.start.minutes().into(),
                end: b.end.minutes().into(),
                time: range(fmt, b.start, b.end).into(),
                room: meeting.room.as_deref().unwrap_or("").into(),
                clash: clashing.contains(&(b.course, b.meeting, b.day)),
            })
        })
        .collect()
}

pub fn hour_labels(first: u16, last: u16, fmt: &Format) -> Vec<SharedString> {
    (first..=last).map(|h| fmt.hour(h.into()).into()).collect()
}

/// The status card's content. `variant` picks the day's phrasing (e.g. the day of the year).
pub fn status(schedule: &Schedule, today: Weekday, now: TimeOfDay, fmt: &Format, variant: u32) -> StatusView {
    let time = |t: TimeOfDay| SharedString::from(fmt.time(t.minutes().into()));
    let todays: Vec<_> =
        schedule.blocks().into_iter().filter(|b| b.day == today && schedule.week.contains(&b.day)).collect();
    let base = StatusView { variant: variant as i32, then_course: -1, ..Default::default() };
    match dili_core::status(schedule, today, now) {
        Status::Empty => StatusView { kind: StatusKind::Empty, ..base },
        Status::Now { block, minutes_left } => {
            // The next class today that starts once this one is over.
            let then = todays.iter().filter(|b| b.start >= block.end).min_by_key(|b| b.start);
            StatusView {
                kind: StatusKind::Now,
                course: block.course as i32,
                minutes_left: fmt.number(minutes_left.into()).into(),
                start: time(block.start),
                end: time(block.end),
                weekday: today.index() as i32,
                then_course: then.map_or(-1, |b| b.course as i32),
                then_start: then.map(|b| time(b.start)).unwrap_or_default(),
                ..base
            }
        }
        Status::Next { block, days_ahead } => {
            let kind = match days_ahead {
                0 => StatusKind::NextToday,
                _ if !todays.is_empty() => StatusKind::DoneToday,
                _ => StatusKind::DayOff,
            };
            let until = if days_ahead == 0 { block.start.minutes() - now.minutes() } else { 0 };
            StatusView {
                kind,
                course: block.course as i32,
                start: time(block.start),
                end: time(block.end),
                days_ahead: days_ahead.into(),
                weekday: today.plus(days_ahead.into()).index() as i32,
                until_total: until.into(),
                until_hours: fmt.number((until / 60).into()).into(),
                until_minutes: fmt.number(if until >= 60 { until % 60 } else { until }.into()).into(),
                ..base
            }
        }
    }
}

/// Today's classes: how many in total, how many aren't over yet, and when the last one ends.
pub struct Today {
    pub total: usize,
    pub left: usize,
    pub last_end: Option<TimeOfDay>,
}

pub fn today(schedule: &Schedule, day: Weekday, now: TimeOfDay) -> Today {
    let blocks: Vec<_> =
        schedule.blocks().into_iter().filter(|b| b.day == day && schedule.week.contains(&b.day)).collect();
    Today {
        total: blocks.len(),
        left: blocks.iter().filter(|b| b.end > now).count(),
        last_end: blocks.iter().map(|b| b.end).max(),
    }
}

/// The bundled sample schedule, moved onto `week` (its 1st day → the week's 1st day, …).
pub fn sample_for_week(week: &[Weekday]) -> Schedule {
    let mut sample = dili_storage::parse_schedule(include_str!("../assets/sample-schedule.toml"))
        .expect("bundled sample schedule is valid");
    let map = |d: &Weekday| sample_week_position(d).and_then(|p| week.get(p).copied());
    for course in &mut sample.courses {
        for meeting in &mut course.meetings {
            meeting.days = meeting.days.iter().filter_map(map).collect();
        }
        course.meetings.retain(|m| !m.days.is_empty());
    }
    sample.week = week.to_vec();
    sample
}

fn sample_week_position(day: &Weekday) -> Option<usize> {
    WEEK_PRESETS[0].iter().position(|d| d == day)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sample_is_valid_on_every_preset_week() {
        for week in WEEK_PRESETS {
            let s = sample_for_week(week);
            assert!(s.validate().is_empty(), "{week:?}: {:?}", s.validate());
            assert!(clashes(&s).is_empty(), "sample should have no clashes");
            assert_eq!(s.courses.len(), 7);
        }
    }

    #[test]
    fn sample_moves_to_monday_week() {
        let s = sample_for_week(WEEK_PRESETS[1]);
        let days: Vec<_> = s.courses[0].meetings[0].days.clone();
        assert_eq!(days, vec![Weekday::Mon, Weekday::Wed, Weekday::Fri]);
    }

    fn kind_at(day: Weekday, time: &str) -> StatusView {
        let s = sample_for_week(WEEK_PRESETS[0]);
        status(&s, day, time.parse().unwrap(), &Format::new("en", None, false), 0)
    }

    #[test]
    fn status_says_what_comes_next() {
        // Sunday 8:20: CS 201 now, then MATH 202 at 9:00.
        let now = kind_at(Weekday::Sun, "08:20");
        assert_eq!(now.kind, StatusKind::Now);
        assert_eq!((now.then_course, now.then_start.as_str()), (1, "9:00 AM"));

        // Sunday 13:20: STAT 210 is the last class today.
        assert_eq!(kind_at(Weekday::Sun, "13:20").then_course, -1);

        // Sunday 10:00: free until CS 230 at 11:00.
        let next = kind_at(Weekday::Sun, "10:00");
        assert_eq!((next.kind, next.until_total, next.until_minutes.as_str()), (StatusKind::NextToday, 60, "0"));
        assert_eq!(next.until_hours.as_str(), "1");

        // Sunday 15:00: done, next class Monday.
        let done = kind_at(Weekday::Sun, "15:00");
        assert_eq!((done.kind, done.days_ahead), (StatusKind::DoneToday, 1));

        // Friday: no classes at all today.
        assert_eq!(kind_at(Weekday::Fri, "10:00").kind, StatusKind::DayOff);
    }

    #[test]
    fn counts_todays_classes() {
        let s = sample_for_week(WEEK_PRESETS[0]);
        let t = today(&s, Weekday::Sun, "10:00".parse().unwrap());
        assert_eq!((t.total, t.left), (4, 2));
        assert_eq!(t.last_end.unwrap().to_string(), "13:50");
        assert_eq!(today(&s, Weekday::Fri, "10:00".parse().unwrap()).total, 0);
    }

    #[test]
    fn recognises_presets() {
        assert_eq!(week_preset(WEEK_PRESETS[2]), 2);
        assert_eq!(week_preset(&[Weekday::Sat]), -1);
    }
}
