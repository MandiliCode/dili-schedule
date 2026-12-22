//! Turns the schedule into the ready-to-show data the UI expects
//! (formatted times, column numbers, clash flags). No UI calls happen here.

use std::collections::HashSet;

use dili_core::{
    DAY, DayOff, EventLead, Schedule, Status, TimeOfDay, Weekday, clashes, days_after, days_between, weekday_of,
};
use dili_i18n::Format;
use jiff::civil::{Date, DateTime};
use slint::{ModelRc, SharedString, VecModel};

use crate::{
    AgendaItem, BlockView, CalendarCell, CalendarDay, CourseView, DayInfo, EventView, MeetingView, StatusKind,
    StatusView,
};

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

/// "8:00 – 8:50 AM"; "11:30 PM – 1:00 AM +1" when it ends on the next day (the marks
/// around it keep "+1" in one piece in Arabic).
fn range(fmt: &Format, start: TimeOfDay, end: TimeOfDay) -> String {
    let text = fmt.range(start.minutes().into(), end.minutes().into());
    if end < start { format!("{text} \u{200e}+{}\u{200e}", fmt.number(1)) } else { text }
}

/// Theme's colour index for each course: its preset (0–8), or for a custom hue its own
/// slot after the editor's draft (10, 11, … in course order; see [`custom_hues`]).
pub fn color_indices(schedule: &Schedule) -> Vec<i32> {
    let mut next = 10;
    schedule
        .courses
        .iter()
        .map(|c| match c.hue {
            Some(_) => {
                next += 1;
                next - 1
            }
            None => c.color.index() as i32,
        })
        .collect()
}

/// The custom hues in Theme's slot order after the draft (slot 10, 11, …).
/// The courses' come first, then the custom events'.
pub fn custom_hues(schedule: &Schedule) -> Vec<u16> {
    let courses = schedule.courses.iter().filter_map(|c| c.hue);
    courses.chain(schedule.events.iter().filter_map(|e| e.hue)).collect()
}

/// Position of an emoji in [`crate::emoji_list::EMOJI`], or -1 (none, or one the app doesn't have).
pub fn emoji_index(emoji: Option<&str>) -> i32 {
    emoji.and_then(|e| crate::emoji_list::EMOJI.iter().position(|x| *x == e)).map_or(-1, |i| i as i32)
}

/// The dates on the timetable.
#[derive(Debug, Clone, PartialEq)]
pub struct Shown {
    /// One per column of the study week.
    pub week: Vec<Date>,
    /// The Day view's seven days: from the day after the previous week's last study day to
    /// this week's last one (Sun–Thu: Friday … Thursday).
    pub window: Vec<Date>,
    /// The day the "now" line is on: today, or yesterday while its class runs past midnight.
    pub now_day: Date,
}

/// The week on screen: the current one, moved by `shift` weeks. Once this week's study days
/// are over, the current week is the next one (but not while a class that started yesterday
/// is still running).
pub fn shown(schedule: &Schedule, today: Date, now: TimeOfDay, shift: i64) -> Shown {
    let now_day = schedule.running(today, now).map_or(today, |(_, started)| started);
    let offsets = week_offsets(&schedule.week, weekday_of(now_day));
    let last = offsets.iter().copied().max().unwrap_or(6);
    let at = |offset: i64| days_after(now_day, offset + shift * 7);
    Shown { week: offsets.iter().copied().map(at).collect(), window: (last - 6..=last).map(at).collect(), now_day }
}

/// `off` for the UI: 0 a normal day, 1 a holiday, 2 before the semester, 3 after it; and
/// the holiday's name.
pub fn off(schedule: &Schedule, date: Date) -> (i32, SharedString) {
    match schedule.day_off(date) {
        None => (0, SharedString::default()),
        Some(DayOff::Holiday(i)) => (1, schedule.events[i].title.as_deref().unwrap_or("").into()),
        Some(DayOff::BeforeSemester) => (2, SharedString::default()),
        Some(DayOff::AfterSemester) => (3, SharedString::default()),
    }
}

pub fn events(schedule: &Schedule, lang: &str, now: DateTime, fmt: &Format) -> Vec<EventView> {
    let colors = color_indices(schedule);
    let md = |d: Date| (d.month() as u8, d.day() as u8);
    // Custom events with a hue have slots after the courses' (see `custom_hues`).
    let mut slot = 10 + schedule.courses.iter().filter(|c| c.hue.is_some()).count() as i32;
    schedule
        .events
        .iter()
        .map(|e| {
            let course = schedule.courses.iter().position(|c| Some(&c.code) == e.course.as_ref());
            let minutes = e.time.map(|t| u32::from(t.minutes()));
            let own_color = match (e.hue, e.color) {
                (Some(_), _) => {
                    slot += 1;
                    Some(slot - 1)
                }
                (None, color) => color.map(|c| c.index() as i32),
            };
            EventView {
                kind: e.kind as i32,
                course: course.map_or(-1, |i| i as i32),
                color: own_color.or(course.map(|i| colors[i])).unwrap_or(0),
                emoji: emoji_index(e.emoji.as_deref()),
                code: e.course.as_deref().unwrap_or("").into(),
                name: course.map(|i| schedule.courses[i].name.get(lang)).unwrap_or("").into(),
                title: e.title.as_deref().unwrap_or("").into(),
                time: minutes.map(|m| fmt.time(m)).unwrap_or_default().into(),
                time_short: minutes.map(|m| fmt.clock(m)).unwrap_or_default().into(),
                date: fmt.day_range(md(e.date), md(e.last_day())).into(),
                room: e.room.as_deref().unwrap_or("").into(),
                offset: days_between(now.date(), e.date) as i32,
                past: if e.kind.is_timed() { e.moment() <= now } else { e.last_day() < now.date() },
                leads: model(EventLead::CHOICES.iter().map(|l| e.leads().contains(l)).collect()),
            }
        })
        .collect()
}

/// Quizzes and exams on a date (indices into the schedule's events).
fn exams_on(schedule: &Schedule, date: Date) -> Vec<i32> {
    let on_day = schedule.events.iter().enumerate().filter(|(_, e)| e.kind.is_timed() && e.date == date);
    on_day.map(|(i, _)| i as i32).collect()
}

/// The calendar's page for these dates (see `events::month_page`).
pub fn month_cells(schedule: &Schedule, page: &[Date], month: i8, today: Date, fmt: &Format) -> Vec<CalendarCell> {
    let colors = color_indices(schedule);
    page.iter()
        .map(|&date| {
            let holiday = match schedule.day_off(date) {
                Some(DayOff::Holiday(i)) => Some(i),
                _ => None,
            };
            CalendarCell {
                number: fmt.number(date.day().into()).into(),
                outside: date.month() != month,
                today: date == today,
                past: date < today,
                free: !schedule.week.contains(&weekday_of(date)),
                dots: model(schedule.classes_on(date).iter().map(|b| colors[b.course]).collect()),
                events: model(exams_on(schedule, date)),
                holiday: holiday.map_or(-1, |i| i as i32),
                holiday_start: holiday.is_some_and(|i| schedule.events[i].date == date),
                holiday_end: holiday.is_some_and(|i| schedule.events[i].last_day() == date),
            }
        })
        .collect()
}

/// The chosen date for the calendar's side panel. Cancelled classes are listed too, crossed out.
pub fn calendar_day(schedule: &Schedule, date: Date, today: Date, fmt: &Format) -> CalendarDay {
    let (off, _) = off(schedule, date);
    let day = weekday_of(date);
    let week_of = schedule.week_start(date).to_string();
    let classes = if off == 0 && schedule.week.contains(&day) { schedule.blocks() } else { Vec::new() };
    let on_day = schedule.events.iter().enumerate().filter(|(_, e)| e.covers(date));
    CalendarDay {
        weekday: day.index() as i32,
        title: fmt.day_month(date.month() as u8, date.day() as u8).into(),
        offset: days_between(today, date) as i32,
        off,
        events: model(on_day.map(|(i, _)| i as i32).collect()),
        classes: model(
            classes
                .iter()
                .filter(|b| b.day == day)
                .map(|b| AgendaItem {
                    course: b.course as i32,
                    time: fmt.time(b.start.minutes().into()).into(),
                    cancelled: schedule.is_cancelled(&schedule.courses[b.course].code, day, b.start, &week_of),
                })
                .collect(),
        ),
    }
}

/// `rtl`: list each meeting's days right-to-left, so they read correctly in Arabic.
pub fn courses(schedule: &Schedule, lang: &str, fmt: &Format, rtl: bool) -> Vec<CourseView> {
    let colors = color_indices(schedule);
    schedule
        .courses
        .iter()
        .enumerate()
        .map(|(i, c)| CourseView {
            code: c.code.as_str().into(),
            name: c.name.get(lang).into(),
            color: colors[i],
            emoji: emoji_index(c.emoji.as_deref()),
            classes: c.meetings.iter().flat_map(|m| &m.days).filter(|d| schedule.week.contains(d)).count() as i32,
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
            hidden: c.is_hidden(),
            hidden_reason: c.hidden.as_deref().unwrap_or("").into(),
            initials: initials(&c.code).into(),
        })
        .collect()
}

/// The first two letters of a course code ("CS 201" → "CS"), for the Day view's tile.
pub fn initials(code: &str) -> String {
    code.split_whitespace().next().unwrap_or("").chars().filter(|c| c.is_alphanumeric()).take(2).collect()
}

/// Sum of all courses' units (hidden ones too: they still count for the semester), or `None`.
pub fn total_units(schedule: &Schedule) -> Option<u32> {
    let units: Vec<u32> = schedule.courses.iter().filter_map(|c| c.units).map(u32::from).collect();
    (!units.is_empty()).then(|| units.iter().sum())
}

/// Where each column of the week falls: days from today (negative = already past).
/// Shows the current study week; once all of its study days are over, the next one.
pub fn week_offsets(week: &[Weekday], today: Weekday) -> Vec<i64> {
    let Some(first) = week.first() else { return Vec::new() };
    let pos = |d: Weekday| ((d.index() + 7 - first.index()) % 7) as i64;
    let today_pos = pos(today);
    let last = week.iter().map(|d| pos(*d)).max().unwrap_or(0);
    let shift = if today_pos > last { 7 } else { 0 };
    week.iter().map(|d| pos(*d) - today_pos + shift).collect()
}

/// Days as the UI sees them: their dates, whether they're past, and their classes and exams.
/// `blocks` is the list given to the UI (see [`blocks`]); `week` its columns' dates.
pub fn days(
    schedule: &Schedule,
    dates: &[Date],
    week: &[Date],
    blocks: &[BlockView],
    today: Date,
    fmt: &Format,
) -> Vec<DayInfo> {
    dates
        .iter()
        .map(|&date| {
            // No column for a day without classes (e.g. Friday).
            let column = week.iter().position(|d| *d == date).map_or(-1, |c| c as i32);
            let mut on_day: Vec<i32> =
                (0..blocks.len()).filter(|&i| blocks[i].column == column).map(|i| i as i32).collect();
            on_day.sort_by_key(|&i| blocks[i as usize].start);
            let agenda: Vec<i32> = on_day.iter().copied().filter(|&i| !blocks[i as usize].hidden).collect();
            let offset = days_between(today, date) as i32;
            // Friday isn't a study day anyway: no need to call it a holiday there, unless it is one.
            let (off, holiday) = match off(schedule, date) {
                (reason, _) if column < 0 && reason != 1 => (0, SharedString::default()),
                other => other,
            };
            DayInfo {
                weekday: weekday_of(date).index() as i32,
                number: fmt.number(date.day().into()).into(),
                date: fmt.date(date.year().into(), date.month() as u8, date.day() as u8).into(),
                state: offset.signum(),
                offset,
                column,
                blocks: model(on_day),
                agenda: model(agenda),
                events: model(exams_on(schedule, date)),
                off,
                holiday,
            }
        })
        .collect()
}

/// Class blocks on days that are part of the week, with overlapping ones flagged.
/// `with_hidden`: include hidden courses (shown faded). `week`: the dates on screen (see
/// [`shown`]): days off have no classes, and cancelled ones are marked.
pub fn blocks(schedule: &Schedule, fmt: &Format, with_hidden: bool, week: &[Date]) -> Vec<BlockView> {
    let off: Vec<bool> = week.iter().map(|d| schedule.day_off(*d).is_some()).collect();
    let week_of = week.first().map(|d| schedule.week_start(*d).to_string()).unwrap_or_default();
    let clashing: HashSet<(usize, usize, Weekday)> =
        clashes(schedule).iter().flat_map(|c| [c.a, c.b]).map(|b| (b.course, b.meeting, b.day)).collect();

    let all = if with_hidden { schedule.all_blocks() } else { schedule.blocks() };
    all.into_iter()
        .filter_map(|b| {
            let column = schedule.week.iter().position(|d| *d == b.day)?;
            if off.get(column).copied().unwrap_or(false) {
                return None;
            }
            let course = &schedule.courses[b.course];
            let meeting = &course.meetings[b.meeting];
            // A quiz or exam of this course that starts during this class.
            let exam = schedule.events.iter().find(|e| {
                e.kind.is_timed()
                    && Some(&e.date) == week.get(column)
                    && e.course.as_ref() == Some(&course.code)
                    && e.time.is_some_and(|t| b.start <= t && t.minutes() < b.end_minutes())
            });
            Some(BlockView {
                course: b.course as i32,
                meeting: b.meeting as i32,
                column: column as i32,
                start: b.start.minutes().into(),
                end: b.end_minutes().into(),
                time: fmt.range(b.start.minutes().into(), b.end.minutes().into()).into(),
                time_short: fmt.clock_range(b.start.minutes().into(), b.end.minutes().into()).into(),
                start_short: fmt.clock(b.start.minutes().into()).into(),
                room: meeting.room.as_deref().unwrap_or("").into(),
                clash: clashing.contains(&(b.course, b.meeting, b.day)),
                hidden: course.is_hidden(),
                cancelled: schedule.is_cancelled(&course.code, b.day, b.start, &week_of),
                exam: exam.map_or(0, |e| e.kind as i32 + 1),
            })
        })
        .collect()
}

pub fn hour_labels(first: u16, last: u16, fmt: &Format) -> Vec<SharedString> {
    (first..=last).map(|h| fmt.hour(h.into()).into()).collect()
}

/// The status card's content. `variant` picks the day's phrasing (e.g. the day of the year).
pub fn status(schedule: &Schedule, today: Date, now: TimeOfDay, fmt: &Format, variant: u32) -> StatusView {
    let time = |t: TimeOfDay| SharedString::from(fmt.time(t.minutes().into()));
    let todays = schedule.classes_on(today);
    let (off, holiday) = off(schedule, today);
    let base = StatusView { variant: variant as i32, then_course: -1, course: -1, off, holiday, ..Default::default() };
    match dili_core::status(schedule, today, now) {
        Status::Empty => StatusView { kind: StatusKind::Empty, course: 0, ..base },
        Status::Over => StatusView { kind: StatusKind::OnBreak, off: if off == 0 { 3 } else { off }, ..base },
        Status::Now { block, started, minutes_left } => {
            // The next class today that starts once this one is over.
            let end = if started < today { block.end.minutes() } else { block.end_minutes() };
            let then = todays.iter().filter(|b| b.start.minutes() >= end).min_by_key(|b| b.start);
            let length = (block.end_minutes() - block.start.minutes()).max(1);
            let progress = (f32::from(length.saturating_sub(minutes_left)) / f32::from(length)).clamp(0.0, 1.0);
            StatusView {
                room: room(schedule, &block),
                progress,
                percent: format!("{}%", fmt.number((progress * 100.0).round() as i64)).into(),
                kind: StatusKind::Now,
                course: block.course as i32,
                minutes_left: fmt.number(minutes_left.into()).into(),
                start: time(block.start),
                end: time(block.end),
                weekday: weekday_of(today).index() as i32,
                then_course: then.map_or(-1, |b| b.course as i32),
                then_start: then.map(|b| time(b.start)).unwrap_or_default(),
                ..base
            }
        }
        Status::Next { block, days_ahead } => {
            let date = days_after(today, days_ahead.into());
            let kind = match days_ahead {
                0 => StatusKind::NextToday,
                _ if off > 0 => StatusKind::OnBreak,
                _ if !todays.is_empty() => StatusKind::DoneToday,
                _ => StatusKind::DayOff,
            };
            let until = if days_ahead == 0 { block.start.minutes() - now.minutes() } else { 0 };
            StatusView {
                kind,
                room: room(schedule, &block),
                course: block.course as i32,
                start: time(block.start),
                end: time(block.end),
                days_ahead: days_ahead.into(),
                date: if days_ahead > 6 { fmt.day_month(date.month() as u8, date.day() as u8) } else { String::new() }
                    .into(),
                weekday: weekday_of(date).index() as i32,
                until_total: until.into(),
                until_hours: fmt.number((until / 60).into()).into(),
                until_minutes: fmt.number(if until >= 60 { until % 60 } else { until }.into()).into(),
                ..base
            }
        }
    }
}

fn room(schedule: &Schedule, block: &dili_core::Block) -> SharedString {
    schedule.courses[block.course].meetings[block.meeting].room.as_deref().unwrap_or("").into()
}

/// Today's classes: how many in total, how many aren't over yet, and when the last one ends
/// (minutes since midnight; past 24:00 for one that ends tomorrow).
pub struct Today {
    pub total: usize,
    pub left: usize,
    pub last_end: Option<u16>,
}

pub fn today(schedule: &Schedule, date: Date, now: TimeOfDay) -> Today {
    let blocks = schedule.classes_on(date);
    Today {
        total: blocks.len(),
        left: blocks.iter().filter(|b| b.end_minutes() > now.minutes()).count(),
        last_end: blocks.iter().map(|b| b.end_minutes()).max(),
    }
}

/// Minutes since the midnight of `day` (past 24:00 once that day is over).
pub fn minutes_since(day: Date, today: Date, now: TimeOfDay) -> i32 {
    days_between(day, today) as i32 * i32::from(DAY) + i32::from(now.minutes())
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
    use slint::Model;

    use super::*;

    #[test]
    fn initials_for_the_day_tile() {
        assert_eq!(initials("CS 201"), "CS");
        assert_eq!(initials("MATH 202"), "MA");
        assert_eq!(initials("رياض 101"), "ري");
        assert_eq!(initials("CS-201L"), "CS");
        assert_eq!(initials(""), "");
    }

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

    /// A date in the week of Sunday 13 December 2026.
    fn on(day: Weekday) -> Date {
        jiff::civil::date(2026, 12, 13 + day.index() as i8)
    }

    fn t(s: &str) -> TimeOfDay {
        s.parse().unwrap()
    }

    /// The week's columns and blocks as shown at noon on `today`.
    fn week(s: &Schedule, today: Date, with_hidden: bool) -> (Shown, Vec<BlockView>) {
        let shown = shown(s, today, t("12:00"), 0);
        let blocks = blocks(s, &Format::new("en", None, false), with_hidden, &shown.week);
        (shown, blocks)
    }

    fn kind_at(day: Weekday, time: &str) -> StatusView {
        let s = sample_for_week(WEEK_PRESETS[0]);
        status(&s, on(day), time.parse().unwrap(), &Format::new("en", None, false), 0)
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
        let t = today(&s, on(Weekday::Sun), "10:00".parse().unwrap());
        assert_eq!((t.total, t.left), (4, 2));
        assert_eq!(t.last_end, Some(13 * 60 + 50));
        assert_eq!(today(&s, on(Weekday::Fri), "10:00".parse().unwrap()).total, 0);
    }

    #[test]
    fn week_shows_this_week_until_its_study_days_are_over() {
        use Weekday::*;
        let sun_thu = WEEK_PRESETS[0];
        // Tuesday: Sunday was two days ago, Thursday is in two days.
        assert_eq!(week_offsets(sun_thu, Tue), vec![-2, -1, 0, 1, 2]);
        assert_eq!(week_offsets(sun_thu, Sun), vec![0, 1, 2, 3, 4]);
        // Friday and Saturday: the week is over, so show the next one.
        assert_eq!(week_offsets(sun_thu, Fri), vec![2, 3, 4, 5, 6]);
        assert_eq!(week_offsets(sun_thu, Sat), vec![1, 2, 3, 4, 5]);
        // A Monday week on a Sunday: tomorrow starts the week.
        assert_eq!(week_offsets(WEEK_PRESETS[1], Sun), vec![1, 2, 3, 4, 5]);
        assert_eq!(week_offsets(WEEK_PRESETS[1], Wed), vec![-2, -1, 0, 1, 2]);
    }

    #[test]
    fn days_list_their_classes_in_order() {
        let s = sample_for_week(WEEK_PRESETS[0]);
        let fmt = Format::new("en", None, false);
        let (shown, blocks) = week(&s, on(Weekday::Tue), false);
        let days = days(&s, &shown.week, &shown.week, &blocks, on(Weekday::Tue), &fmt);
        assert_eq!(days.len(), 5);
        assert_eq!((days[0].number.as_str(), days[0].state, days[0].offset), ("13", -1, -2));
        assert_eq!((days[2].date.as_str(), days[2].state), ("15 December 2026", 0));
        let starts: Vec<i32> = days[2].blocks.iter().map(|i| blocks[i as usize].start).collect();
        assert!(starts.windows(2).all(|w| w[0] <= w[1]) && !starts.is_empty());
        assert!(days[2].blocks.iter().all(|i| blocks[i as usize].column == 2));
    }

    #[test]
    fn day_window_runs_from_friday_to_thursday() {
        let s = sample_for_week(WEEK_PRESETS[0]);
        let fmt = Format::new("en", None, false);
        // Friday 18 Dec: the week on screen is next week, so Fri 18 … Thu 24.
        let (shown, blocks) = week(&s, on(Weekday::Fri), false);
        let info = days(&s, &shown.window, &shown.week, &blocks, on(Weekday::Fri), &fmt);
        let nums: Vec<&str> = info.iter().map(|d| d.number.as_str()).collect();
        assert_eq!(nums, ["18", "19", "20", "21", "22", "23", "24"]);
        assert_eq!((info[0].state, info[0].column, info[1].column, info[2].column), (0, -1, -1, 0));
        assert!(info[0].blocks.row_count() == 0 && info[2].blocks.row_count() > 0);
        // Tuesday 15 Dec: Fri 11 … Thu 17, today in the middle.
        let shown = super::shown(&s, on(Weekday::Tue), t("12:00"), 0);
        assert_eq!((shown.window[0], shown.window[4]), (jiff::civil::date(2026, 12, 11), on(Weekday::Tue)));
        // Two weeks later, the same days of the week.
        let later = super::shown(&s, on(Weekday::Tue), t("12:00"), 2);
        assert_eq!(later.week[0], days_after(shown.week[0], 14));
    }

    #[test]
    fn a_class_past_midnight_keeps_its_week_on_screen() {
        let mut s = sample_for_week(WEEK_PRESETS[0]);
        let m = &mut s.courses[0].meetings[0]; // Sunday, Tuesday and Thursday
        (m.days, m.start, m.end) = (vec![Weekday::Thu], t("23:30"), t("01:00"));
        // Friday 00:20: still this week, with the line in Thursday's column at 24:20.
        let friday = on(Weekday::Fri);
        let now = shown(&s, friday, t("00:20"), 0);
        assert_eq!((now.now_day, now.week[4]), (on(Weekday::Thu), on(Weekday::Thu)));
        assert_eq!(minutes_since(now.now_day, friday, t("00:20")), 24 * 60 + 20);
        assert_eq!(shown(&s, friday, t("01:00"), 0).week[4], days_after(on(Weekday::Thu), 7));
        let fmt = Format::new("en", None, false);
        let st = status(&s, friday, t("00:20"), &fmt, 0);
        assert_eq!((st.kind, st.minutes_left.as_str(), st.percent.as_str()), (StatusKind::Now, "40", "56%"));
        assert_eq!(range(&fmt, t("23:30"), t("01:00")), "11:30 PM – 1:00 AM \u{200e}+1\u{200e}");
    }

    #[test]
    fn events_reach_the_timetable_and_the_calendar() {
        use dili_core::{Event, EventKind};
        let mut s = sample_for_week(WEEK_PRESETS[0]);
        let event = |kind, course: Option<&str>, day, until, time: Option<&str>| Event {
            kind,
            course: course.map(Into::into),
            title: None,
            date: on(day),
            until,
            time: time.map(t),
            room: None,
            color: None,
            hue: None,
            done: None,
            emoji: None,
            reminders: None,
        };
        s.events = vec![
            event(EventKind::Midterm, Some("CS 201"), Weekday::Tue, None, Some("08:10")),
            event(EventKind::Holiday, None, Weekday::Wed, Some(on(Weekday::Thu)), None),
        ];
        let fmt = Format::new("en", None, false);
        let (shown, blocks) = week(&s, on(Weekday::Mon), false);
        // The midterm tags Tuesday's CS 201 class only; Wednesday and Thursday are empty.
        let tagged: Vec<_> = blocks.iter().filter(|b| b.exam > 0).map(|b| (b.course, b.column, b.exam)).collect();
        assert_eq!(tagged, [(0, 2, 2)]);
        assert!(blocks.iter().all(|b| b.column < 3));
        let info = days(&s, &shown.week, &shown.week, &blocks, on(Weekday::Mon), &fmt);
        assert_eq!((info[2].events.row_count(), info[3].off, info[3].blocks.row_count()), (1, 1, 0));

        let page = crate::events::month_page(2026, 12, 0);
        let cells = month_cells(&s, &page, 12, on(Weekday::Mon), &fmt);
        let at = |d: usize| &cells[d + 1]; // the page starts on 29 November
        assert_eq!((at(14).today, at(15).events.row_count(), at(16).holiday), (true, 1, 1));
        assert_eq!((at(16).holiday_start, at(16).holiday_end, at(17).holiday_end), (true, false, true));
        assert_eq!((at(16).dots.row_count(), at(18).free, cells[0].outside), (0, true, true));

        let seen = super::events(&s, "en", on(Weekday::Mon).at(12, 0, 0, 0), &fmt);
        assert_eq!(
            (seen[0].offset, seen[0].time_short.as_str(), seen[1].date.as_str()),
            (1, "8:10", "16 – 17 December")
        );
        let day = calendar_day(&s, on(Weekday::Wed), on(Weekday::Mon), &fmt);
        assert_eq!((day.off, day.classes.row_count(), day.events.row_count()), (1, 0, 1));
        // On the holiday itself: a break, and the next class is on Sunday.
        let st = status(&s, on(Weekday::Wed), t("09:00"), &fmt, 0);
        assert_eq!((st.kind, st.off, st.days_ahead, st.date.as_str()), (StatusKind::OnBreak, 1, 4, ""));
    }

    #[test]
    fn hidden_blocks_are_faded_not_in_the_agenda() {
        let mut s = sample_for_week(WEEK_PRESETS[0]);
        s.courses[0].hidden = Some("finished".into());
        let fmt = Format::new("en", None, false);
        assert_eq!(week(&s, on(Weekday::Sun), false).1.iter().filter(|b| b.course == 0).count(), 0);
        let (shown, with) = week(&s, on(Weekday::Sun), true);
        assert!(with.iter().filter(|b| b.course == 0).all(|b| b.hidden));
        let days = days(&s, &shown.week, &shown.week, &with, on(Weekday::Sun), &fmt);
        assert_eq!(days[0].blocks.row_count(), days[0].agenda.row_count() + 1);
    }

    #[test]
    fn hidden_courses_still_count_their_units() {
        let mut s = sample_for_week(WEEK_PRESETS[0]);
        let all = total_units(&s).unwrap();
        s.courses[0].hidden = Some("finished".into());
        assert_eq!(total_units(&s), Some(all));
        s.courses.iter_mut().for_each(|c| c.units = None);
        assert_eq!(total_units(&s), None);
    }

    #[test]
    fn recognises_presets() {
        assert_eq!(week_preset(WEEK_PRESETS[2]), 2);
        assert_eq!(week_preset(&[Weekday::Sat]), -1);
    }

    #[test]
    fn emoji_lists_match() {
        // ui/emoji.slint lists the images in the same order as EMOJI.
        let slint = include_str!("../ui/emoji.slint");
        assert_eq!(slint.matches("@image-url(").count(), crate::emoji_list::EMOJI.len());
        assert_eq!(emoji_index(Some("📚")), 0);
        assert_eq!(emoji_index(Some("🦄")), -1);
        assert_eq!(emoji_index(None), -1);
    }

    #[test]
    fn custom_colours_get_their_own_slots() {
        let mut s = sample_for_week(&[Weekday::Sun, Weekday::Mon, Weekday::Tue, Weekday::Wed, Weekday::Thu]);
        s.courses[1].hue = Some(200);
        s.courses[3].hue = Some(10);
        let colors = color_indices(&s);
        assert_eq!(colors[1], 10);
        assert_eq!(colors[3], 11);
        assert_eq!(colors[0], s.courses[0].color.index() as i32);
        assert_eq!(custom_hues(&s), vec![200, 10]);
    }
}
