//! Turns the schedule into the ready-to-show data the UI expects
//! (formatted times, column numbers, clash flags). No UI calls happen here.

use std::{collections::HashSet, fmt::Write};

use dili_core::{
    Agenda, AttendanceConfig, AttendanceLimit, DAY, DayOff, EventLead, Happening, Outlook, Platform, Schedule,
    TimeOfDay, Weekday, What, clashes, days_after, days_between, lanes, weekday_of,
};
use dili_i18n::Format;
use jiff::civil::{Date, DateTime};
use slint::{ModelRc, SharedString, VecModel};

use crate::{
    AgendaItem, AttendanceCourseView, BlockView, CalendarCell, CalendarDay, CourseView, DayInfo, EventView,
    MeetingView, SessionView, StatusKind, StatusView, UnconfirmedView,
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
/// The courses' come first, then the custom events', then the plans'.
pub fn custom_hues(agenda: Agenda) -> Vec<u16> {
    let courses = agenda.schedule.courses.iter().filter_map(|c| c.hue);
    let events = agenda.schedule.events.iter().filter_map(|e| e.hue);
    courses.chain(events).chain(agenda.plans.iter().filter_map(|p| p.hue)).collect()
}

/// Theme's colour index for each plan (see [`custom_hues`]).
pub fn plan_colors(agenda: Agenda) -> Vec<i32> {
    let schedule = agenda.schedule;
    let before = schedule.courses.iter().filter(|c| c.hue.is_some()).count()
        + schedule.events.iter().filter(|e| e.hue.is_some()).count();
    let mut next = 10 + before as i32;
    let slot = |p: &dili_core::Plan| match p.hue {
        Some(_) => {
            next += 1;
            next - 1
        }
        None => p.color.index() as i32,
    };
    agenda.plans.iter().map(slot).collect()
}

/// Position of an emoji in [`crate::emoji_list::EMOJI`], or -1 (none, or one the app doesn't have).
pub fn emoji_index(emoji: Option<&str>) -> i32 {
    emoji.and_then(|e| crate::emoji_list::EMOJI.iter().position(|x| *x == e)).map_or(-1, |i| i as i32)
}

/// The dates on the timetable.
#[derive(Debug, Clone, PartialEq)]
pub struct Shown {
    /// One per column: the study week, and any other day of that week with a plan.
    pub week: Vec<Date>,
    /// The Day view's days: from the day after the previous week's last study day to this
    /// week's last column (Sun–Thu: Friday … Thursday, or Friday … Friday with a plan then).
    pub window: Vec<Date>,
    /// The day the "now" line is on: today, or yesterday while its class runs past midnight.
    pub now_day: Date,
}

/// The week on screen: the current one, moved by `shift` weeks. Once this week's columns are
/// over, the current week is the next one (but not while something that started yesterday
/// is still running).
pub fn shown(agenda: Agenda, today: Date, now: TimeOfDay, shift: i64) -> Shown {
    let now_day = agenda.running(today, now).map_or(today, |h| h.date);
    let columns = |start: Date| -> Vec<Date> {
        let days = agenda.columns(start);
        (0..7).map(|n| days_after(start, n)).filter(|d| days.contains(&weekday_of(*d))).collect()
    };
    let mut start = agenda.schedule.week_start(now_day);
    if columns(start).last().is_some_and(|last| *last < now_day) {
        start = days_after(start, 7);
    }
    let week = columns(days_after(start, shift * 7));
    let study = week.iter().rev().find(|d| agenda.schedule.week.contains(&weekday_of(**d)));
    let window = match (study.or(week.last()), week.last()) {
        (Some(&study), Some(&last)) => (-6..=days_between(study, last)).map(|n| days_after(study, n)).collect(),
        _ => Vec::new(),
    };
    Shown { week, window, now_day }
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
pub fn month_cells(agenda: Agenda, page: &[Date], month: i8, today: Date, fmt: &Format) -> Vec<CalendarCell> {
    let schedule = agenda.schedule;
    let colors = color_indices(schedule);
    let plan_colors = plan_colors(agenda);
    page.iter()
        .map(|&date| {
            let holiday = match schedule.day_off(date) {
                Some(DayOff::Holiday(i)) => Some(i),
                _ => None,
            };
            // Classes and weekly plans as squares, plans on chosen dates by name.
            let mut dots: Vec<i32> = schedule.classes_on(date).iter().map(|b| colors[b.course]).collect();
            let classes = dots.len() as i32;
            let on_day = || agenda.plans.iter().enumerate().filter(|(_, p)| p.occurs_on(date));
            dots.extend(on_day().filter(|(_, p)| p.is_weekly()).map(|(i, _)| plan_colors[i]));
            let once = on_day().filter(|(_, p)| !p.is_weekly()).map(|(i, _)| plan_index(schedule, i)).collect();
            CalendarCell {
                number: fmt.number(date.day().into()).into(),
                outside: date.month() != month,
                today: date == today,
                past: date < today,
                free: !schedule.week.contains(&weekday_of(date)),
                dots: model(dots),
                classes,
                events: model(exams_on(schedule, date)),
                plans: model(once),
                holiday: holiday.map_or(-1, |i| i as i32),
                holiday_start: holiday.is_some_and(|i| schedule.events[i].date == date),
                holiday_end: holiday.is_some_and(|i| schedule.events[i].last_day() == date),
            }
        })
        .collect()
}

/// Plans stand after the courses in the UI's list: plan `i` has this index there.
pub fn plan_index(schedule: &Schedule, i: usize) -> i32 {
    (schedule.courses.len() + i) as i32
}

/// The chosen date for the calendar's side panel. What's called off is listed too, crossed out.
pub fn calendar_day(agenda: Agenda, date: Date, today: Date, fmt: &Format) -> CalendarDay {
    let schedule = agenda.schedule;
    let (off, _) = off(schedule, date);
    let day = weekday_of(date);
    let week_of = schedule.week_start(date).to_string();
    let classes = if off == 0 && schedule.week.contains(&day) { schedule.blocks() } else { Vec::new() };
    let on_day = schedule.events.iter().enumerate().filter(|(_, e)| e.covers(date));
    let classes = classes.iter().filter(|b| b.day == day).map(|b| {
        let cancelled = schedule.is_cancelled(&schedule.courses[b.course].code, day, b.start, &week_of);
        (b.start, b.course as i32, cancelled)
    });
    let plans = agenda.plans.iter().enumerate().filter(|(_, p)| p.falls_on(date));
    let plans = plans.map(|(i, p)| (p.start, plan_index(schedule, i), !p.occurs_on(date)));
    let mut rows: Vec<(TimeOfDay, i32, bool)> = classes.chain(plans).collect();
    rows.sort();
    CalendarDay {
        weekday: day.index() as i32,
        title: fmt.day_month(date.month() as u8, date.day() as u8).into(),
        offset: days_between(today, date) as i32,
        off,
        events: model(on_day.map(|(i, _)| i as i32).collect()),
        classes: model(
            rows.into_iter()
                .map(|(start, course, cancelled)| AgendaItem {
                    course,
                    time: fmt.time(start.minutes().into()).into(),
                    cancelled,
                })
                .collect(),
        ),
    }
}

/// What the platform of a course's or a class's link is called ("" for one we don't know).
fn platform(link: Option<&str>) -> SharedString {
    link.and_then(|l| Platform::of(l).name()).unwrap_or("").into()
}

/// The courses, then the plans (see [`plan_index`]).
pub fn courses(agenda: Agenda, lang: &str, fmt: &Format, today: Date, attendance: AttendanceConfig) -> Vec<CourseView> {
    let schedule = agenda.schedule;
    let colors = color_indices(schedule);
    let plan_colors = plan_colors(agenda);
    let plans = agenda.plans.iter().enumerate().map(|(i, p)| CourseView {
        name: p.name.as_str().into(),
        color: plan_colors[i],
        emoji: emoji_index(p.emoji.as_deref()),
        meetings: model(plan_times(p, fmt, today)),
        plan: true,
        weekly: p.is_weekly(),
        initials: p.name.chars().take(1).collect::<String>().into(),
        room: p.place.as_deref().unwrap_or("").into(),
        ..Default::default()
    });
    let courses = schedule.courses.iter().enumerate().map(|(i, c)| {
        let att = schedule.course_attendance(i, attendance);
        CourseView {
            code: c.code.as_str().into(),
            name: c.name.get(lang).into(),
            color: colors[i],
            emoji: emoji_index(c.emoji.as_deref()),
            classes: c.meetings.iter().flat_map(|m| &m.days).filter(|d| schedule.week.contains(d)).count() as i32,
            crn: fmt.digits(c.crn.as_deref().unwrap_or("")).into(),
            section: c.section.as_deref().unwrap_or("").into(),
            units: c.units.map(|u| fmt.number(u.into())).unwrap_or_default().into(),
            units_count: c.units.map_or(0, i32::from),
            instructor: c.instructor.as_deref().unwrap_or("").into(),
            meetings: model(
                c.meetings
                    .iter()
                    .map(|m| MeetingView {
                        days: model(m.days.iter().map(|d| d.index() as i32).collect()),
                        date: SharedString::default(),
                        time: range(fmt, m.start, m.end).into(),
                        room: m.room.as_deref().unwrap_or("").into(),
                        online: c.online || m.online,
                    })
                    .collect(),
            ),
            hidden: c.is_hidden(),
            hidden_reason: c.hidden.as_deref().unwrap_or("").into(),
            initials: initials(&c.code).into(),
            plan: false,
            weekly: true,
            room: SharedString::default(),
            online: c.online,
            some_online: c.online || c.meetings.iter().any(|m| m.online),
            link: c.link.as_deref().and_then(dili_core::clean_link).is_some(),
            platform: platform(c.link.as_deref().and_then(dili_core::clean_link).as_deref()),
            attendance_tracked: att.tracked && !c.is_hidden(),
            attendance_left: att.remaining,
            attendance_tier: i32::from(att.tier),
        }
    });
    courses.chain(plans).collect()
}

/// Ready-to-show models for the Attendance page: unconfirmed queue, per-course cards, and
/// `(total_attended, total_absent, total_excused)` across the semester.
pub fn attendance_views(
    schedule: &Schedule,
    lang: &str,
    fmt: &Format,
    now: DateTime,
    config: AttendanceConfig,
) -> (Vec<UnconfirmedView>, Vec<AttendanceCourseView>, (i32, i32, i32)) {
    let today = now.date();
    let colors = color_indices(schedule);
    let unconfirmed: Vec<UnconfirmedView> = schedule
        .unconfirmed_sessions(now, config)
        .into_iter()
        .filter_map(|s| {
            let c = schedule.courses.get(s.course)?;
            Some(UnconfirmedView {
                course: s.course as i32,
                code: s.code.into(),
                name: c.name.get(lang).into(),
                color: colors[s.course],
                emoji: emoji_index(c.emoji.as_deref()),
                date_iso: s.date.to_string().into(),
                offset: days_between(today, s.date) as i32,
                weekday: weekday_of(s.date).index() as i32,
                date: fmt.day_month(s.date.month() as u8, s.date.day() as u8).into(),
                time: fmt.clock(s.start.minutes().into()).into(),
                start: s.start.minutes().into(),
            })
        })
        .collect();

    let (mut total_attended, mut total_absent, mut total_excused) = (0i32, 0i32, 0i32);
    let mut cards: Vec<AttendanceCourseView> = schedule
        .courses
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let att = schedule.course_attendance(i, config);
            if !c.is_hidden() {
                total_attended += att.attended as i32;
                total_absent += att.effective_absences as i32;
                total_excused += att.excused as i32;
            }
            let (limit_kind, limit_value) = match att.limit {
                AttendanceLimit::Off => (0, 0),
                AttendanceLimit::Percent { value } => (1, i32::from(value)),
                AttendanceLimit::Count { value } => (2, i32::from(value)),
            };
            let fill = if !att.tracked || att.max_absences == 0 {
                if att.effective_absences > 0 { 1.0 } else { 0.0 }
            } else {
                (att.effective_absences as f32 / att.max_absences as f32).clamp(0.0, 1.0)
            };
            let sessions: Vec<SessionView> = schedule
                .course_sessions(i, now)
                .into_iter()
                .take(40)
                .map(|s| SessionView {
                    date_iso: s.date.to_string().into(),
                    offset: days_between(today, s.date) as i32,
                    weekday: weekday_of(s.date).index() as i32,
                    date: fmt.day_month(s.date.month() as u8, s.date.day() as u8).into(),
                    time: fmt.clock(s.start.minutes().into()).into(),
                    start: s.start.minutes().into(),
                    status: s.status.map_or(-1, |st| st.index() as i32),
                })
                .collect();
            AttendanceCourseView {
                course: i as i32,
                code: c.code.as_str().into(),
                name: c.name.get(lang).into(),
                color: colors[i],
                emoji: emoji_index(c.emoji.as_deref()),
                hidden: c.is_hidden(),
                tracked: att.tracked,
                limit_kind,
                limit_value,
                max_absences: att.max_absences as i32,
                total_sessions: att.total_sessions as i32,
                whole_semester: att.whole_semester,
                attended: att.attended as i32,
                lates: att.lates as i32,
                absent: att.absent as i32,
                excused: att.excused as i32,
                already_missed: att.already_missed as i32,
                effective_absences: att.effective_absences as i32,
                remaining: att.remaining,
                tier: i32::from(att.tier),
                fill,
                sessions: model(sessions),
            }
        })
        .collect();
    // Active tracked courses first, then active untracked, then hidden.
    cards.sort_by_key(|c| (c.hidden, !c.tracked, c.course));
    (unconfirmed, cards, (total_attended, total_absent, total_excused))
}

/// A plan's days or dates, as the card shows them: its weekdays in one line, or its next dates.
fn plan_times(p: &dili_core::Plan, fmt: &Format, today: Date) -> Vec<MeetingView> {
    let time: SharedString = range(fmt, p.start, p.end).into();
    if p.is_weekly() {
        let days: Vec<i32> = p.days.iter().map(|d| d.index() as i32).collect();
        return vec![MeetingView { days: model(days), time, ..Default::default() }];
    }
    // The next few; when they're all over, the last ones.
    let ahead = p.dates.iter().filter(|d| **d >= today).count().max(1);
    let from = p.dates.len().saturating_sub(ahead);
    let dates = p.dates[from..].iter().take(4).map(|d| MeetingView {
        days: model(vec![weekday_of(*d).index() as i32]),
        date: fmt.day_month(d.month() as u8, d.day() as u8).into(),
        time: time.clone(),
        ..Default::default()
    });
    dates.collect()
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

/// Days as the UI sees them: their dates, whether they're past, and what's on. `blocks` is the
/// list given to the UI (see [`blocks`]); `week` its columns' dates.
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
            // No column for a day with nothing on (e.g. Friday).
            let column = week.iter().position(|d| *d == date).map_or(-1, |c| c as i32);
            let study = schedule.week.contains(&weekday_of(date));
            let offset = days_between(today, date) as i32;
            let mut on_day: Vec<i32> =
                (0..blocks.len()).filter(|&i| blocks[i].offset == offset).map(|i| i as i32).collect();
            on_day.sort_by_key(|&i| (blocks[i as usize].start, blocks[i as usize].lane));
            let agenda: Vec<i32> = on_day.iter().copied().filter(|&i| !blocks[i as usize].hidden).collect();
            let plans = agenda.iter().filter(|&&i| blocks[i as usize].plan).count() as i32;
            // Friday isn't a study day anyway: no need to call it a holiday there, unless it is one.
            let (off, holiday) = match off(schedule, date) {
                (reason, _) if !study && reason != 1 => (0, SharedString::default()),
                other => other,
            };
            DayInfo {
                weekday: weekday_of(date).index() as i32,
                number: fmt.number(date.day().into()).into(),
                date: fmt.date(date.year().into(), date.month() as u8, date.day() as u8).into(),
                state: offset.signum(),
                offset,
                column,
                weekend: !study,
                classes: agenda.len() as i32 - plans,
                plans,
                blocks: model(on_day),
                agenda: model(agenda),
                events: model(exams_on(schedule, date)),
                off,
                holiday,
            }
        })
        .collect()
}

/// Everything on the timetable: the classes on its columns, and the plans on its columns and the
/// Day view's days, with overlapping ones flagged and side by side.
/// `with_hidden`: include hidden courses (shown faded). Days off have no classes, and what's
/// called off is marked.
pub fn blocks(agenda: Agenda, fmt: &Format, with_hidden: bool, shown: &Shown, today: Date) -> Vec<BlockView> {
    let schedule = agenda.schedule;
    let week = &shown.week;
    let clashing: HashSet<(usize, usize, Weekday)> =
        clashes(schedule).iter().flat_map(|c| [c.a, c.b]).map(|b| (b.course, b.meeting, b.day)).collect();
    let times = |start: TimeOfDay, end: TimeOfDay| BlockView {
        start: start.minutes().into(),
        end: i32::from(end.minutes()) + if end < start { i32::from(DAY) } else { 0 },
        time: fmt.range(start.minutes().into(), end.minutes().into()).into(),
        time_short: fmt.clock_range(start.minutes().into(), end.minutes().into()).into(),
        start_short: fmt.clock(start.minutes().into()).into(),
        lanes: 1,
        ..Default::default()
    };

    let all = if with_hidden { schedule.all_blocks() } else { schedule.blocks() };
    let classes = all.into_iter().filter_map(|b| {
        let column = week.iter().position(|d| weekday_of(*d) == b.day && schedule.week.contains(&b.day))?;
        let date = week[column];
        if schedule.day_off(date).is_some() {
            return None;
        }
        let week_of = schedule.week_start(date).to_string();
        let course = &schedule.courses[b.course];
        // A quiz or exam of this course that starts during this class.
        let exam = schedule.events.iter().find(|e| {
            e.kind.is_timed()
                && e.date == date
                && e.course.as_ref() == Some(&course.code)
                && e.time.is_some_and(|t| b.start <= t && t.minutes() < b.end_minutes())
        });
        let online = schedule.is_online(&b, &week_of);
        let link = schedule.link_for(b.course, b.meeting).filter(|_| online);
        Some(BlockView {
            course: b.course as i32,
            meeting: b.meeting as i32,
            column: column as i32,
            offset: days_between(today, date) as i32,
            weekly: true,
            room: course.meetings[b.meeting].room.as_deref().unwrap_or("").into(),
            clash: clashing.contains(&(b.course, b.meeting, b.day)),
            hidden: course.is_hidden(),
            cancelled: schedule.is_cancelled(&course.code, b.day, b.start, &week_of),
            exam: exam.map_or(0, |e| e.kind as i32 + 1),
            online,
            link: link.is_some(),
            platform: platform(link.as_deref()),
            ..times(b.start, b.end)
        })
    });
    let mut out: Vec<BlockView> = classes.collect();

    let mut dates: Vec<Date> = week.iter().chain(&shown.window).copied().collect();
    dates.sort();
    dates.dedup();
    for date in dates {
        for (i, p) in agenda.plans.iter().enumerate().filter(|(_, p)| p.falls_on(date)) {
            out.push(BlockView {
                course: plan_index(schedule, i),
                column: week.iter().position(|d| *d == date).map_or(-1, |c| c as i32),
                offset: days_between(today, date) as i32,
                room: p.place.as_deref().unwrap_or("").into(),
                plan: true,
                weekly: p.is_weekly(),
                cancelled: !p.occurs_on(date),
                ..times(p.start, p.end)
            });
        }
    }
    place(&mut out);
    out
}

/// Gives overlapping blocks of a day their lanes, and flags the plans that overlap something
/// (and what they overlap, on the evening before too).
fn place(blocks: &mut [BlockView]) {
    let mut offsets: Vec<i32> = blocks.iter().map(|b| b.offset).collect();
    offsets.sort_unstable();
    offsets.dedup();
    for offset in offsets {
        let on_day: Vec<usize> = (0..blocks.len()).filter(|&i| blocks[i].offset == offset).collect();
        let spans: Vec<(u16, u16)> = on_day.iter().map(|&i| (blocks[i].start as u16, blocks[i].end as u16)).collect();
        for (&i, (lane, count)) in on_day.iter().zip(lanes(&spans)) {
            (blocks[i].lane, blocks[i].lanes) = (lane as i32, count as i32);
        }
    }
    let span = |b: &BlockView| (b.offset * i32::from(DAY) + b.start, b.offset * i32::from(DAY) + b.end);
    let counts = |b: &BlockView| !b.hidden && !b.cancelled;
    for i in 0..blocks.len() {
        for j in 0..blocks.len() {
            let (a, b) = (&blocks[i], &blocks[j]);
            let (x, y) = (span(a), span(b));
            if i != j && a.plan && counts(a) && counts(b) && x.0 < y.1 && y.0 < x.1 {
                blocks[i].clash = true;
                blocks[j].clash = true;
            }
        }
    }
}

/// The hours the timetable needs: the whole week's classes, and the plans on screen. At least
/// eight, so there's room to add something around a single plan.
pub fn hours(agenda: Agenda, with_hidden: bool, shown: &Shown) -> (u16, u16) {
    let schedule = agenda.schedule;
    let classes = if with_hidden { schedule.all_blocks() } else { schedule.blocks() };
    let on_screen = agenda.plans.iter().filter(|p| shown.week.iter().chain(&shown.window).any(|d| p.falls_on(*d)));
    let (first, last) = dili_core::hour_range_of_spans(
        classes
            .iter()
            .map(|b| (b.start.minutes(), b.end_minutes()))
            .chain(on_screen.map(|p| (p.start.minutes(), p.end_minutes()))),
    );
    let last = last.max((first + 8).min(24));
    (first.min(last - 8), last)
}

/// A dashed line around a rounded box, as SVG path commands: `w`×`h`, corner radius `r`.
/// The dashes are stretched a little so that a whole number of them fits.
pub fn dashed_outline(w: f32, h: f32, r: f32) -> String {
    const DASH: f32 = 5.0;
    const GAP: f32 = 4.0;
    let r = r.min(w / 2.0).min(h / 2.0).max(0.0);
    let (across, down, corner) = (w - 2.0 * r, h - 2.0 * r, r * std::f32::consts::FRAC_PI_2);
    let total = 2.0 * (across + down) + 4.0 * corner;
    if !total.is_finite() || total <= 0.0 {
        return String::new();
    }
    // Clockwise from the top left corner's end: side, corner, side, …
    let sides = [
        (across, (r, 0.0), (1.0, 0.0), (w - r, r)),
        (down, (w, r), (0.0, 1.0), (w - r, h - r)),
        (across, (w - r, h), (-1.0, 0.0), (r, h - r)),
        (down, (0.0, h - r), (0.0, -1.0), (r, r)),
    ];
    let point = |mut d: f32| {
        for (k, (len, from, dir, centre)) in sides.iter().enumerate() {
            if d <= *len {
                return (from.0 + dir.0 * d, from.1 + dir.1 * d);
            }
            d -= len;
            if d <= corner {
                let a = (k as f32 - 1.0) * std::f32::consts::FRAC_PI_2 + d / r;
                return (centre.0 + r * a.cos(), centre.1 + r * a.sin());
            }
            d -= corner;
        }
        (r, 0.0)
    };
    let count = (total / (DASH + GAP)).round().max(1.0);
    let step = total / count;
    let dash = step * DASH / (DASH + GAP);
    let mut path = String::new();
    for n in 0..count as usize {
        // Three pieces each, so the ones on a corner bend.
        for k in 0..=3u8 {
            let (x, y) = point(n as f32 * step + dash * f32::from(k) / 3.0);
            let _ = write!(path, "{} {x:.2} {y:.2} ", if k == 0 { 'M' } else { 'L' });
        }
    }
    path
}

/// Progress arc for `HoldRing` (30×30 viewbox, radius 13.5), built in Rust so locales that use a
/// comma as decimal separator never break the SVG path commands.
pub fn hold_ring_path(progress: f32) -> String {
    if !progress.is_finite() || progress <= 0.01 {
        return "M 15 1.5".to_owned();
    }
    let p = progress.clamp(0.0, 0.999);
    let sweep = p * std::f32::consts::TAU;
    let large = i32::from(p > 0.5);
    let x = 15.0 + 13.5 * sweep.sin();
    let y = 15.0 - 13.5 * sweep.cos();
    format!("M 15 1.5 A 13.5 13.5 0 {large} 1 {x:.2} {y:.2}")
}

/// Draining border path around a toast (`w`×`h`), built in Rust so locales with comma decimals
/// draw it properly. Opens at the top middle and drains clockwise (mirrored in RTL).
pub fn toast_border_path(w: f32, h: f32, left: f32, rtl: bool) -> String {
    const INSET: f32 = 3.25;
    const R: f32 = 9.0;
    if !w.is_finite() || !h.is_finite() || !left.is_finite() || left <= 0.002 {
        return String::new();
    }
    let across = (w - 2.0 * INSET - 2.0 * R).max(0.0);
    let down = (h - 2.0 * INSET - 2.0 * R).max(0.0);
    let corner = R * std::f32::consts::FRAC_PI_2;
    let total = 2.0 * across + 2.0 * down + 4.0 * corner;
    if total <= 0.0 {
        return String::new();
    }
    let d = left.clamp(0.0, 1.0) * total;
    let x_at = |x: f32| if rtl { w - x } else { x };
    let mut path = format!("M {:.2} {:.2}", x_at(w / 2.0), INSET);
    let push_side = |path: &mut String, x: f32, y: f32, dx: f32, dy: f32, len: f32, use_len: f32| {
        if use_len <= 0.0 {
            return;
        }
        let u = use_len.min(len);
        let _ = write!(path, " L {:.2} {:.2}", x_at(x + dx * u), y + dy * u);
    };
    let sweep = i32::from(rtl);
    let push_turn = |path: &mut String, cx: f32, cy: f32, from_deg: f32, use_len: f32| {
        if use_len <= 0.0 {
            return;
        }
        let a = (from_deg - (use_len / corner).min(1.0) * 90.0).to_radians();
        let _ = write!(path, " A {R:.2} {R:.2} 0 0 {sweep} {:.2} {:.2}", x_at(cx + R * a.cos()), cy + R * a.sin());
    };
    let l = INSET + R;
    let t = INSET + R;
    let rr = w - INSET - R;
    let b = h - INSET - R;
    let s1 = across / 2.0;
    let s2 = s1 + corner;
    let s3 = s2 + down;
    let s4 = s3 + corner;
    let s5 = s4 + across;
    let s6 = s5 + corner;
    let s7 = s6 + down;
    let s8 = s7 + corner;
    push_side(&mut path, w / 2.0, INSET, -1.0, 0.0, across / 2.0, d);
    push_turn(&mut path, l, t, 270.0, d - s1);
    push_side(&mut path, INSET, t, 0.0, 1.0, down, d - s2);
    push_turn(&mut path, l, b, 180.0, d - s3);
    push_side(&mut path, l, h - INSET, 1.0, 0.0, across, d - s4);
    push_turn(&mut path, rr, b, 90.0, d - s5);
    push_side(&mut path, w - INSET, b, 0.0, -1.0, down, d - s6);
    push_turn(&mut path, rr, t, 0.0, d - s7);
    push_side(&mut path, rr, INSET, -1.0, 0.0, across / 2.0, d - s8);
    path
}

pub fn hour_labels(first: u16, last: u16, fmt: &Format) -> Vec<SharedString> {
    (first..=last).map(|h| fmt.hour(h.into()).into()).collect()
}

/// How long before an online class its Join button shows up on the status card.
const JOIN_EARLY: u16 = 10;

/// The status card's content. `variant` picks the day's phrasing (e.g. the day of the year).
/// `same_semester`: false when the UI is showing another semester (falls back to preset colours
/// because `Theme`'s custom hue slots belong to the viewed semester).
pub fn status(
    agenda: Agenda,
    lang: &str,
    same_semester: bool,
    today: Date,
    now: TimeOfDay,
    fmt: &Format,
    variant: u32,
) -> StatusView {
    let schedule = agenda.schedule;
    let time = |minutes: u16| SharedString::from(fmt.time(minutes.into()));
    let todays = agenda.on(today);
    let (off, holiday) = off(schedule, today);
    let course_colors = color_indices(schedule);
    let plan_colors = plan_colors(agenda);
    let base = StatusView {
        variant: variant as i32,
        then_course: -1,
        course: -1,
        meeting: -1,
        emoji: -1,
        off,
        holiday,
        ..Default::default()
    };
    let index = |h: &Happening| match h.what {
        What::Class(b) => b.course as i32,
        What::Plan(i) => plan_index(schedule, i),
    };
    let info = |h: &Happening| match h.what {
        What::Class(b) => {
            let c = &schedule.courses[b.course];
            let color = if same_semester { course_colors[b.course] } else { c.color.index() as i32 };
            (c.code.clone(), c.name.get(lang).to_owned(), color, emoji_index(c.emoji.as_deref()), false)
        }
        What::Plan(i) => {
            let p = &agenda.plans[i];
            let color = if same_semester { plan_colors[i] } else { p.color.index() as i32 };
            (String::new(), p.name.clone(), color, emoji_index(p.emoji.as_deref()), true)
        }
    };
    // What's the same for something running and something coming up.
    let about = |h: &Happening| {
        let (code, name, color, emoji, plan) = info(h);
        let (room, online, link, meeting) = match h.what {
            What::Class(b) => {
                let online = schedule.is_online(&b, &schedule.week_start(h.date).to_string());
                let link = schedule.link_for(b.course, b.meeting).filter(|_| online);
                (schedule.courses[b.course].meetings[b.meeting].room.as_deref(), online, link, b.meeting as i32)
            }
            What::Plan(i) => (agenda.plans[i].place.as_deref(), false, None, -1),
        };
        StatusView {
            room: room.unwrap_or("").into(),
            online,
            platform: platform(link.as_deref()),
            join: link.is_some(),
            course: index(h),
            meeting,
            start: time(h.start.minutes()),
            end: time(h.end_minutes),
            code: code.into(),
            name: name.into(),
            color,
            emoji,
            plan,
            ..base.clone()
        }
    };
    match agenda.outlook(today, now) {
        Outlook::Empty => StatusView { kind: StatusKind::Empty, course: 0, ..base },
        Outlook::Over => StatusView { kind: StatusKind::OnBreak, off: if off == 0 { 3 } else { off }, ..base },
        Outlook::Now { what, minutes_left } => {
            // The next one today that starts once this one is over.
            let end = if what.date < today { what.end_minutes.saturating_sub(DAY) } else { what.end_minutes };
            let then = todays.iter().find(|h| h.start.minutes() >= end);
            let (then_code, then_name, then_color, _, then_plan) = then.map(info).unwrap_or_default();
            let length = (what.end_minutes - what.start.minutes()).max(1);
            let progress = (f32::from(length.saturating_sub(minutes_left)) / f32::from(length)).clamp(0.0, 1.0);
            StatusView {
                progress,
                percent: format!("{}%", fmt.number((progress * 100.0).round() as i64)).into(),
                kind: StatusKind::Now,
                minutes_left: fmt.number(minutes_left.into()).into(),
                weekday: weekday_of(today).index() as i32,
                then_course: then.map_or(-1, index),
                then_start: then.map(|h| time(h.start.minutes())).unwrap_or_default(),
                then_code: then_code.into(),
                then_name: then_name.into(),
                then_color,
                then_plan,
                ..about(&what)
            }
        }
        Outlook::Next { what, days_ahead } => {
            let kind = match days_ahead {
                0 => StatusKind::NextToday,
                _ if off > 0 && todays.is_empty() => StatusKind::OnBreak,
                _ if !todays.is_empty() => StatusKind::DoneToday,
                _ => StatusKind::DayOff,
            };
            let until = if days_ahead == 0 { what.start.minutes() - now.minutes() } else { 0 };
            let next = about(&what);
            StatusView {
                kind,
                days_ahead: days_ahead.into(),
                date: if days_ahead > 6 {
                    fmt.day_month(what.date.month() as u8, what.date.day() as u8)
                } else {
                    String::new()
                }
                .into(),
                weekday: weekday_of(what.date).index() as i32,
                until_total: until.into(),
                until_hours: fmt.number((until / 60).into()).into(),
                until_minutes: fmt.number(if until >= 60 { until % 60 } else { until }.into()).into(),
                join: next.join && days_ahead == 0 && until <= JOIN_EARLY,
                ..next
            }
        }
    }
}

/// Today: how many classes and plans aren't over yet, and when the last one ends (minutes
/// since midnight; past 24:00 for one that ends tomorrow).
pub struct Today {
    pub classes_left: usize,
    pub plans_left: usize,
    pub last_end: Option<u16>,
}

pub fn today(agenda: Agenda, date: Date, now: TimeOfDay) -> Today {
    let all = agenda.on(date);
    let left = |plan: bool| all.iter().filter(|h| h.is_plan() == plan && h.end_minutes > now.minutes()).count();
    Today { classes_left: left(false), plans_left: left(true), last_end: all.iter().map(|h| h.end_minutes).max() }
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
    fn svg_paths_always_use_dot_decimals() {
        for p in [0.0, 0.01, 0.25, 0.5, 0.75, 1.0] {
            let arc = hold_ring_path(p);
            assert!(arc.starts_with("M 15 1.5"), "{arc}");
            assert!(!arc.contains(','), "arc must not contain commas: {arc}");
        }
        for rtl in [false, true] {
            for left in [0.0, 0.2, 0.5, 1.0] {
                let border = toast_border_path(240.0, 44.0, left, rtl);
                assert!(!border.contains(','), "border must not contain commas: {border}");
                if left > 0.002 {
                    assert!(border.starts_with("M "));
                } else {
                    assert!(border.is_empty());
                }
            }
        }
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

    fn only(schedule: &Schedule) -> Agenda<'_> {
        Agenda { schedule, plans: &[] }
    }

    fn plan(name: &str, days: &[Weekday], dates: &[Date], start: &str, end: &str) -> dili_core::Plan {
        dili_core::Plan {
            name: name.into(),
            emoji: None,
            color: Default::default(),
            hue: None,
            days: days.to_vec(),
            dates: dates.to_vec(),
            start: t(start),
            end: t(end),
            place: None,
            reminders: None,
            skipped: Vec::new(),
        }
    }

    /// The week's columns and blocks as shown at noon on `today`.
    fn week(s: &Schedule, today: Date, with_hidden: bool) -> (Shown, Vec<BlockView>) {
        let shown = shown(only(s), today, t("12:00"), 0);
        let blocks = blocks(only(s), &Format::new("en", None, false), with_hidden, &shown, today);
        (shown, blocks)
    }

    fn kind_at(day: Weekday, time: &str) -> StatusView {
        let s = sample_for_week(WEEK_PRESETS[0]);
        status(only(&s), "en", true, on(day), time.parse().unwrap(), &Format::new("en", None, false), 0)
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
        let seen = today(only(&s), on(Weekday::Sun), t("10:00"));
        assert_eq!((seen.classes_left, seen.plans_left), (2, 0));
        assert_eq!(seen.last_end, Some(13 * 60 + 50));
        // A plan in the evening moves the end of the day.
        let plans = [plan("Gym", &[Weekday::Sun], &[], "17:00", "18:30")];
        let seen = today(Agenda { schedule: &s, plans: &plans }, on(Weekday::Sun), t("14:00"));
        assert_eq!((seen.classes_left, seen.plans_left, seen.last_end), (0, 1, Some(18 * 60 + 30)));
    }

    #[test]
    fn week_shows_this_week_until_its_days_are_over() {
        use Weekday::*;
        let first = |preset: usize, today: Weekday| {
            let s = sample_for_week(WEEK_PRESETS[preset]);
            days_between(on(today), shown(only(&s), on(today), t("12:00"), 0).week[0])
        };
        // Tuesday: Sunday was two days ago.
        assert_eq!((first(0, Tue), first(0, Sun)), (-2, 0));
        // Friday and Saturday: the week is over, so show the next one.
        assert_eq!((first(0, Fri), first(0, Sat)), (2, 1));
        // A Monday week on a Sunday: tomorrow starts the week.
        assert_eq!((first(1, Sun), first(1, Wed)), (1, -2));
    }

    #[test]
    fn a_plan_on_the_weekend_keeps_the_week_open() {
        use Weekday::*;
        let s = sample_for_week(WEEK_PRESETS[0]);
        let plans = [plan("Outing", &[], &[on(Fri)], "20:00", "23:00")];
        let a = Agenda { schedule: &s, plans: &plans };
        let fmt = Format::new("en", None, false);
        for today in [Tue, Fri] {
            let shown = shown(a, on(today), t("12:00"), 0);
            assert_eq!((shown.week.len(), shown.week[5]), (6, on(Fri)), "{today:?}");
            assert_eq!((shown.window.len(), shown.window.last()), (8, Some(&on(Fri))));
            let blocks = blocks(a, &fmt, false, &shown, on(today));
            let info = days(&s, &shown.window, &shown.week, &blocks, on(today), &fmt);
            assert_eq!((info[7].column, info[7].weekend, info[7].plans, info[7].classes), (5, true, 1, 0));
            assert!(!info[6].weekend && info[0].weekend && info[0].column < 0);
        }
        // On Saturday it's over: next week, whose Day view still reaches back to Friday's outing.
        let shown = shown(a, on(Sat), t("12:00"), 0);
        assert_eq!((shown.week.len(), shown.week[0]), (5, days_after(on(Sat), 1)));
        let blocks = blocks(a, &fmt, false, &shown, on(Sat));
        let outing = blocks.iter().find(|b| b.plan).unwrap();
        assert_eq!((outing.column, outing.offset), (-1, -1));
        assert_eq!(hours(a, false, &shown).1, 23);
        // A normal week needs no evening.
        assert!(hours(a, false, &super::shown(a, on(Sat), t("12:00"), 1)).1 < 20);
    }

    #[test]
    fn overlapping_plans_and_classes_stand_side_by_side() {
        use Weekday::*;
        let s = sample_for_week(WEEK_PRESETS[0]); // Sunday: CS 201 8:00–8:50, MATH 202 9:00–9:50
        let mut plans = [plan("Study", &[Sun], &[], "08:30", "09:00"), plan("Work", &[Mon], &[], "20:00", "23:00")];
        let seen = |plans: &[dili_core::Plan]| {
            let a = Agenda { schedule: &s, plans };
            let shown = shown(a, on(Sun), t("07:00"), 0);
            blocks(a, &Format::new("en", None, false), false, &shown, on(Sun))
        };
        let all = seen(&plans);
        let find =
            |all: &[BlockView], course: i32| all.iter().find(|b| b.course == course && b.offset <= 1).cloned().unwrap();
        let (class, study, work) = (find(&all, 0), find(&all, 7), find(&all, 8));
        assert_eq!((class.lane, class.lanes, class.clash), (0, 2, true));
        assert_eq!((study.lane, study.lanes, study.clash), (1, 2, true));
        assert_eq!((work.lane, work.lanes, work.clash, work.column), (0, 1, false, 1));
        assert_eq!((find(&all, 1).lanes, find(&all, 1).clash), (1, false));
        // Called off this Sunday, it no longer clashes, but both stay readable.
        plans[0].skipped = vec![on(Sun)];
        let all = seen(&plans);
        assert!(find(&all, 7).cancelled && !find(&all, 0).clash && find(&all, 0).lanes == 2);
    }

    #[test]
    fn a_single_plan_still_gets_eight_hours() {
        let schedule = Schedule::default();
        let hours_of = |start: &str, end: &str| {
            let plans = [dili_core::Plan {
                name: "Gym".into(),
                emoji: None,
                color: dili_core::CourseColor::Red,
                hue: None,
                days: vec![Weekday::Sat],
                dates: Vec::new(),
                start: start.parse().unwrap(),
                end: end.parse().unwrap(),
                place: None,
                reminders: None,
                skipped: Vec::new(),
            }];
            let agenda = Agenda { schedule: &schedule, plans: &plans };
            hours(agenda, false, &shown(agenda, jiff::civil::date(2026, 12, 22), "11:20".parse().unwrap(), 0))
        };
        assert_eq!(hours_of("10:00", "11:00"), (10, 18));
        assert_eq!(hours_of("17:00", "18:30"), (16, 24));
        assert_eq!(hours_of("23:00", "01:00"), (17, 25));
    }

    #[test]
    fn join_shows_ten_minutes_before_an_online_class() {
        use Weekday::*;
        let mut s = sample_for_week(WEEK_PRESETS[0]);
        s.courses[0].online = true;
        let fmt = Format::new("en", None, false);
        let at = |s: &Schedule, time: &str| status(only(s), "en", true, on(Sun), t(time), &fmt, 0);
        // Online, but no link yet.
        assert_eq!((at(&s, "07:55").online, at(&s, "07:55").join), (true, false));
        s.courses[0].link = Some("https://zoom.us/j/1".into());
        assert!(!at(&s, "07:49").join);
        let soon = at(&s, "07:50");
        assert_eq!((soon.join, soon.platform.as_str(), soon.meeting), (true, "Zoom", 0));
        assert!(at(&s, "08:40").join && !at(&s, "08:55").join);
        // Only this week's class of an in-person course.
        s.courses[0].online = false;
        s.toggle_switched("CS 201", Sun, t("08:00"), "2026-12-13");
        assert!(at(&s, "08:00").join);
        let (_, all) = week(&s, on(Sun), false);
        let online: Vec<_> = all.iter().filter(|b| b.online).map(|b| (b.course, b.column, b.link)).collect();
        assert_eq!(online, [(0, 0, true)]);
    }

    #[test]
    fn dashes_go_around_the_box() {
        let path = dashed_outline(100.0, 50.0, 7.0);
        let numbers: Vec<f32> = path.split_whitespace().filter_map(|p| p.parse().ok()).collect();
        assert!(numbers.chunks(2).all(|p| (-0.01..=100.01).contains(&p[0]) && (-0.01..=50.01).contains(&p[1])));
        assert!(path.starts_with("M 7.00 0.00 "));
        assert_eq!(dashed_outline(0.0, 0.0, 7.0), "");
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
        let shown = super::shown(only(&s), on(Weekday::Tue), t("12:00"), 0);
        assert_eq!((shown.window[0], shown.window[4]), (jiff::civil::date(2026, 12, 11), on(Weekday::Tue)));
        // Two weeks later, the same days of the week.
        let later = super::shown(only(&s), on(Weekday::Tue), t("12:00"), 2);
        assert_eq!(later.week[0], days_after(shown.week[0], 14));
    }

    #[test]
    fn a_class_past_midnight_keeps_its_week_on_screen() {
        let mut s = sample_for_week(WEEK_PRESETS[0]);
        let m = &mut s.courses[0].meetings[0]; // Sunday, Tuesday and Thursday
        (m.days, m.start, m.end) = (vec![Weekday::Thu], t("23:30"), t("01:00"));
        // Friday 00:20: still this week, with the line in Thursday's column at 24:20.
        let friday = on(Weekday::Fri);
        let now = shown(only(&s), friday, t("00:20"), 0);
        assert_eq!((now.now_day, now.week[4]), (on(Weekday::Thu), on(Weekday::Thu)));
        assert_eq!(minutes_since(now.now_day, friday, t("00:20")), 24 * 60 + 20);
        assert_eq!(shown(only(&s), friday, t("01:00"), 0).week[4], days_after(on(Weekday::Thu), 7));
        let fmt = Format::new("en", None, false);
        let st = status(only(&s), "en", true, friday, t("00:20"), &fmt, 0);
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
        let cells = month_cells(only(&s), &page, 12, on(Weekday::Mon), &fmt);
        let at = |d: usize| &cells[d + 1]; // the page starts on 29 November
        assert_eq!((at(14).today, at(15).events.row_count(), at(16).holiday), (true, 1, 1));
        assert_eq!((at(16).holiday_start, at(16).holiday_end, at(17).holiday_end), (true, false, true));
        assert_eq!((at(16).dots.row_count(), at(18).free, cells[0].outside), (0, true, true));

        let seen = super::events(&s, "en", on(Weekday::Mon).at(12, 0, 0, 0), &fmt);
        assert_eq!(
            (seen[0].offset, seen[0].time_short.as_str(), seen[1].date.as_str()),
            (1, "8:10", "16 – 17 December")
        );
        let day = calendar_day(only(&s), on(Weekday::Wed), on(Weekday::Mon), &fmt);
        assert_eq!((day.off, day.classes.row_count(), day.events.row_count()), (1, 0, 1));
        // On the holiday itself: a break, and the next class is on Sunday.
        let st = status(only(&s), "en", true, on(Weekday::Wed), t("09:00"), &fmt, 0);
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
        assert_eq!(custom_hues(only(&s)), vec![200, 10]);
    }
}
