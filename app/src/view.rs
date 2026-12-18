//! Turns the schedule into the ready-to-show data the UI expects
//! (formatted times, column numbers, clash flags). No UI calls happen here.

use std::collections::HashSet;

use dili_core::{Schedule, Status, TimeOfDay, Weekday, clashes};
use dili_i18n::Format;
use slint::{ModelRc, SharedString, VecModel};

use crate::{BlockView, CourseView, DayInfo, MeetingView, StatusKind, StatusView};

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
pub fn custom_hues(schedule: &Schedule) -> Vec<u16> {
    schedule.courses.iter().filter_map(|c| c.hue).collect()
}

/// Position of an emoji in [`crate::emoji_list::EMOJI`], or -1 (none, or one the app doesn't have).
pub fn emoji_index(emoji: Option<&str>) -> i32 {
    emoji.and_then(|e| crate::emoji_list::EMOJI.iter().position(|x| *x == e)).map_or(-1, |i| i as i32)
}

/// The date of the shown study week's first day ("2026-12-13"): cancellations belong to it.
/// Once this week's study days are over, that's next week (like the timetable).
pub fn week_of(week: &[Weekday], today: Weekday, date: jiff::civil::Date) -> String {
    let offset = week_offsets(week, today).first().copied().unwrap_or(0);
    date.checked_add(jiff::Span::new().days(offset)).unwrap_or(date).to_string()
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

/// One day as the UI sees it: its date, whether it's past, and its classes.
/// `column` is its column in the week, or `None` for a day without classes (e.g. Friday).
fn day_info(
    column: Option<usize>,
    offset: i64,
    today: Weekday,
    date: jiff::civil::Date,
    blocks: &[BlockView],
    fmt: &Format,
) -> DayInfo {
    let d = date.checked_add(jiff::Span::new().days(offset)).unwrap_or(date);
    let mut on_day: Vec<i32> = match column {
        Some(c) => (0..blocks.len()).filter(|&i| blocks[i].column == c as i32).map(|i| i as i32).collect(),
        None => Vec::new(),
    };
    on_day.sort_by_key(|&i| blocks[i as usize].start);
    let agenda: Vec<i32> = on_day.iter().copied().filter(|&i| !blocks[i as usize].hidden).collect();
    DayInfo {
        weekday: today.plus(offset.rem_euclid(7) as usize).index() as i32,
        number: fmt.number(d.day().into()).into(),
        date: fmt.date(d.year().into(), d.month() as u8, d.day() as u8).into(),
        state: offset.signum() as i32,
        column: column.map_or(-1, |c| c as i32),
        blocks: model(on_day),
        agenda: model(agenda),
    }
}

/// The columns of the week with their dates, and which classes fall on each.
/// `blocks` is the list given to the UI (see [`blocks`]).
pub fn days(
    schedule: &Schedule,
    blocks: &[BlockView],
    today: Weekday,
    date: jiff::civil::Date,
    fmt: &Format,
) -> Vec<DayInfo> {
    week_offsets(&schedule.week, today)
        .into_iter()
        .enumerate()
        .map(|(column, offset)| day_info(Some(column), offset, today, date, blocks, fmt))
        .collect()
}

/// The Day view's seven days: from the day after the previous week's last study day
/// to this week's last one (Sun–Thu: Friday … Thursday). Always contains today.
/// Returns the days and today's position among them.
pub fn day_window(
    schedule: &Schedule,
    blocks: &[BlockView],
    today: Weekday,
    date: jiff::civil::Date,
    fmt: &Format,
) -> (Vec<DayInfo>, usize) {
    let offsets = week_offsets(&schedule.week, today);
    let last = offsets.iter().copied().max().unwrap_or(6);
    let days = (last - 6..=last)
        .map(|offset| {
            let column = offsets.iter().position(|o| *o == offset);
            day_info(column, offset, today, date, blocks, fmt)
        })
        .collect();
    (days, (6 - last) as usize)
}

/// Class blocks on days that are part of the week, with overlapping ones flagged.
/// `with_hidden`: include hidden courses (shown faded). `week_of`: the shown week, for
/// classes cancelled in it (see [`week_of`]).
pub fn blocks(schedule: &Schedule, fmt: &Format, with_hidden: bool, week_of: &str) -> Vec<BlockView> {
    let clashing: HashSet<(usize, usize, Weekday)> =
        clashes(schedule).iter().flat_map(|c| [c.a, c.b]).map(|b| (b.course, b.meeting, b.day)).collect();

    let all = if with_hidden { schedule.all_blocks() } else { schedule.blocks() };
    all.into_iter()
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
                time_short: fmt.clock_range(b.start.minutes().into(), b.end.minutes().into()).into(),
                start_short: fmt.clock(b.start.minutes().into()).into(),
                room: meeting.room.as_deref().unwrap_or("").into(),
                clash: clashing.contains(&(b.course, b.meeting, b.day)),
                hidden: schedule.courses[b.course].is_hidden(),
                cancelled: schedule.is_cancelled(&schedule.courses[b.course].code, b.day, b.start, week_of),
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
            let length = f32::from((block.end.minutes() - block.start.minutes()).max(1));
            let progress = (f32::from(now.minutes() - block.start.minutes()) / length).clamp(0.0, 1.0);
            StatusView {
                room: room(schedule, &block),
                progress,
                percent: format!("{}%", fmt.number((progress * 100.0).round() as i64)).into(),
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
                room: room(schedule, &block),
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

fn room(schedule: &Schedule, block: &dili_core::Block) -> SharedString {
    schedule.courses[block.course].meetings[block.meeting].room.as_deref().unwrap_or("").into()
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
        let blocks = blocks(&s, &fmt, false, "");
        let date = jiff::civil::date(2026, 12, 15); // a Tuesday
        let days = days(&s, &blocks, Weekday::Tue, date, &fmt);
        assert_eq!(days.len(), 5);
        assert_eq!((days[0].number.as_str(), days[0].state), ("13", -1));
        assert_eq!((days[2].date.as_str(), days[2].state), ("15 December 2026", 0));
        let starts: Vec<i32> = days[2].blocks.iter().map(|i| blocks[i as usize].start).collect();
        assert!(starts.windows(2).all(|w| w[0] <= w[1]) && !starts.is_empty());
        assert!(days[2].blocks.iter().all(|i| blocks[i as usize].column == 2));
    }

    #[test]
    fn day_window_runs_from_friday_to_thursday() {
        let s = sample_for_week(WEEK_PRESETS[0]);
        let fmt = Format::new("en", None, false);
        let blocks = blocks(&s, &fmt, false, "");
        // Friday 18 Dec: the week on screen is next week, so Fri 18 … Thu 24, today first.
        let (days, today) = day_window(&s, &blocks, Weekday::Fri, jiff::civil::date(2026, 12, 18), &fmt);
        let nums: Vec<&str> = days.iter().map(|d| d.number.as_str()).collect();
        assert_eq!(nums, ["18", "19", "20", "21", "22", "23", "24"]);
        assert_eq!((today, days[0].column, days[1].column, days[2].column), (0, -1, -1, 0));
        assert!(days[0].blocks.row_count() == 0 && days[2].blocks.row_count() > 0);
        // Tuesday 15 Dec: Fri 11 … Thu 17, today in the middle.
        let (days, today) = day_window(&s, &blocks, Weekday::Tue, jiff::civil::date(2026, 12, 15), &fmt);
        assert_eq!((days[0].number.as_str(), today, days[today].state), ("11", 4, 0));
        assert_eq!(days[0].weekday, Weekday::Fri.index() as i32);
    }

    #[test]
    fn hidden_blocks_are_faded_not_in_the_agenda() {
        let mut s = sample_for_week(WEEK_PRESETS[0]);
        s.courses[0].hidden = Some("finished".into());
        let fmt = Format::new("en", None, false);
        assert_eq!(blocks(&s, &fmt, false, "").iter().filter(|b| b.course == 0).count(), 0);
        let with = blocks(&s, &fmt, true, "");
        assert!(with.iter().filter(|b| b.course == 0).all(|b| b.hidden));
        let days = days(&s, &with, Weekday::Sun, jiff::civil::date(2026, 12, 13), &fmt);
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
