use jiff::{Span, civil::Date};

use crate::{Schedule, TimeOfDay, Weekday};

/// Minutes in a day.
pub const DAY: u16 = 24 * 60;
const WEEK: i32 = 7 * DAY as i32;

/// One class on one day: a meeting expanded per weekday.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Block {
    /// Index into `Schedule::courses`.
    pub course: usize,
    /// Index into that course's `meetings`.
    pub meeting: usize,
    /// The day it starts on.
    pub day: Weekday,
    pub start: TimeOfDay,
    /// On the next day when it's earlier than `start` (see [`Block::end_minutes`]).
    pub end: TimeOfDay,
}

impl Block {
    /// Whether the class runs past midnight.
    pub fn is_overnight(&self) -> bool {
        self.end < self.start
    }

    /// The end in minutes since the midnight before the class: past 24:00 (1440) when it
    /// ends on the next day, so 01:00 is 1500.
    pub fn end_minutes(&self) -> u16 {
        self.end.minutes() + if self.is_overnight() { DAY } else { 0 }
    }

    pub fn overlaps(&self, other: &Block) -> bool {
        let span = |b: &Block| {
            let day = b.day.index() as i32 * i32::from(DAY);
            (day + i32::from(b.start.minutes()), day + i32::from(b.end_minutes()))
        };
        let ((a0, a1), (b0, b1)) = (span(self), span(other));
        // A Saturday night class can run into Sunday: the week goes around.
        [-WEEK, 0, WEEK].iter().any(|shift| a0 < b1 + shift && b0 + shift < a1)
    }
}

/// Why a day has no classes although the week says it could.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DayOff {
    /// A holiday (index into `Schedule::events`).
    Holiday(usize),
    BeforeSemester,
    AfterSemester,
}

/// The weekday a date falls on.
pub fn weekday_of(date: Date) -> Weekday {
    Weekday::from_index(date.weekday().to_sunday_zero_offset() as usize)
}

/// `n` days after `date` (before it when negative).
pub fn days_after(date: Date, n: i64) -> Date {
    date.checked_add(Span::new().days(n)).unwrap_or(date)
}

/// Whole days from `from` to `to`.
pub fn days_between(from: Date, to: Date) -> i64 {
    from.until(to).map_or(0, |s| i64::from(s.get_days()))
}

impl Schedule {
    /// All class blocks of courses that aren't hidden, sorted by day of week then start time.
    pub fn blocks(&self) -> Vec<Block> {
        let mut blocks = self.all_blocks();
        blocks.retain(|b| !self.courses[b.course].is_hidden());
        blocks
    }

    /// All class blocks, hidden courses included (to show them faded), sorted like [`Schedule::blocks`].
    pub fn all_blocks(&self) -> Vec<Block> {
        let mut blocks: Vec<Block> = self
            .courses
            .iter()
            .enumerate()
            .flat_map(|(course, c)| {
                c.meetings.iter().enumerate().flat_map(move |(meeting, m)| {
                    m.days.iter().map(move |&day| Block { course, meeting, day, start: m.start, end: m.end })
                })
            })
            .collect();
        blocks.sort_by_key(|b| (b.day, b.start, b.end_minutes(), b.course));
        blocks
    }

    /// Whether `date` is off: a holiday, or outside the semester's dates.
    pub fn day_off(&self, date: Date) -> Option<DayOff> {
        if let Some(i) = self.events.iter().position(|e| !e.kind.is_timed() && e.covers(date)) {
            return Some(DayOff::Holiday(i));
        }
        if self.starts.is_some_and(|s| date < s) {
            return Some(DayOff::BeforeSemester);
        }
        self.ends.is_some_and(|e| date > e).then_some(DayOff::AfterSemester)
    }

    /// The first study day of the week `date` is in (cancelled classes are stored with it).
    pub fn week_start(&self, date: Date) -> Date {
        let first = self.week.first().copied().unwrap_or(Weekday::Sun);
        days_after(date, -(((weekday_of(date).index() + 7 - first.index()) % 7) as i64))
    }

    /// The classes that really start on `date`, by start time: none on days off, and without
    /// hidden courses or classes cancelled that week.
    pub fn classes_on(&self, date: Date) -> Vec<Block> {
        let day = weekday_of(date);
        if !self.week.contains(&day) || self.day_off(date).is_some() {
            return Vec::new();
        }
        let week_of = self.week_start(date).to_string();
        let mut blocks = self.blocks();
        blocks.retain(|b| b.day == day && !self.is_cancelled(&self.courses[b.course].code, day, b.start, &week_of));
        blocks
    }

    /// The class running at this moment and the date it started on: today, or yesterday
    /// for one that runs past midnight.
    pub fn running(&self, date: Date, now: TimeOfDay) -> Option<(Block, Date)> {
        let now = now.minutes();
        let today = self.classes_on(date).into_iter().find(|b| b.start.minutes() <= now && now < b.end_minutes());
        if let Some(b) = today {
            return Some((b, date));
        }
        let yesterday = days_after(date, -1);
        self.classes_on(yesterday).into_iter().find(|b| now + DAY < b.end_minutes()).map(|b| (b, yesterday))
    }
}

/// What is happening at a given moment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// No classes at all.
    Empty,
    /// A class is running. `started` is its date (yesterday's when it runs past midnight).
    Now { block: Block, started: Date, minutes_left: u16 },
    /// The next class starts `days_ahead` days from today (0 = later today).
    Next { block: Block, days_ahead: u16 },
    /// There are classes, but none ahead: the semester is over.
    Over,
}

/// How far ahead to look for the next class (a long break).
pub(crate) const LOOK_AHEAD: u16 = 200;

/// The class happening now, or the next one coming up.
pub fn status(schedule: &Schedule, date: Date, now: TimeOfDay) -> Status {
    if schedule.blocks().is_empty() {
        return Status::Empty;
    }
    if let Some((block, started)) = schedule.running(date, now) {
        let passed = now.minutes() + if started < date { DAY } else { 0 };
        return Status::Now { block, started, minutes_left: block.end_minutes() - passed };
    }
    for days_ahead in 0..=LOOK_AHEAD {
        let mut on_day = schedule.classes_on(days_after(date, days_ahead.into())).into_iter();
        if let Some(block) = on_day.find(|b| days_ahead > 0 || b.start > now) {
            return Status::Next { block, days_ahead };
        }
    }
    Status::Over
}

/// Two classes that overlap in time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Clash {
    pub a: Block,
    pub b: Block,
}

/// Every pair of overlapping classes on the schedule's study days.
pub fn clashes(schedule: &Schedule) -> Vec<Clash> {
    let blocks: Vec<Block> = schedule.blocks().into_iter().filter(|b| schedule.week.contains(&b.day)).collect();
    let mut out = Vec::new();
    for (i, a) in blocks.iter().enumerate() {
        for b in blocks[i + 1..].iter().filter(|b| a.overlaps(b)) {
            out.push(Clash { a: *a, b: *b });
        }
    }
    out
}

/// Places blocks that overlap side by side: for each (start, end) in minutes, its lane and how
/// many lanes its group shares. Blocks that don't overlap anything get (0, 1).
pub fn lanes(spans: &[(u16, u16)]) -> Vec<(usize, usize)> {
    let mut order: Vec<usize> = (0..spans.len()).collect();
    order.sort_by_key(|&i| (spans[i].0, std::cmp::Reverse(spans[i].1), i));
    let mut out = vec![(0, 1); spans.len()];
    // The group of blocks being placed, and when each of its lanes is free again.
    let (mut group, mut free): (Vec<usize>, Vec<u16>) = (Vec::new(), Vec::new());
    let close = |group: &mut Vec<usize>, free: &mut Vec<u16>, out: &mut Vec<(usize, usize)>| {
        group.drain(..).for_each(|i| out[i].1 = free.len());
        free.clear();
    };
    for i in order {
        let (start, end) = spans[i];
        if free.iter().all(|&f| f <= start) {
            close(&mut group, &mut free, &mut out);
        }
        let lane = free.iter().position(|&f| f <= start).unwrap_or(free.len());
        if lane == free.len() {
            free.push(end);
        } else {
            free[lane] = end;
        }
        out[i].0 = lane;
        group.push(i);
    }
    close(&mut group, &mut free, &mut out);
    out
}

/// Whole hours the timetable should show: (first, last), e.g. (8, 17). More than 24 when a
/// class runs past midnight. Falls back to 8–16 when there are no classes.
pub fn hour_range(schedule: &Schedule) -> (u16, u16) {
    hour_range_of(&schedule.blocks())
}

/// The hours the timetable needs to show these blocks.
pub fn hour_range_of(blocks: &[Block]) -> (u16, u16) {
    hour_range_of_spans(blocks.iter().map(|b| (b.start.minutes(), b.end_minutes())))
}

/// The hours needed for these (start, end) minutes, classes and plans alike.
pub fn hour_range_of_spans(spans: impl IntoIterator<Item = (u16, u16)>) -> (u16, u16) {
    let whole = spans.into_iter().reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)));
    whole.map_or((8, 16), |(first, last)| (first / 60, last.div_ceil(60)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Course, CourseColor, Meeting};

    fn t(s: &str) -> TimeOfDay {
        s.parse().unwrap()
    }

    fn course(code: &str, days: &[Weekday], start: &str, end: &str) -> Course {
        Course {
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
            hidden: None,
            hue: None,
            emoji: None,
            attendance_limit: None,
            already_missed: 0,
            meetings: vec![Meeting {
                days: days.to_vec(),
                start: t(start),
                end: t(end),
                room: None,
                link: None,
                online: false,
            }],
        }
    }

    fn sample() -> Schedule {
        use Weekday::*;
        Schedule {
            week: vec![Sun, Mon, Tue, Wed, Thu],
            courses: vec![
                course("A", &[Sun, Tue], "09:00", "09:50"),
                course("B", &[Sun], "11:00", "12:15"),
                course("C", &[Wed], "13:00", "14:40"),
            ],
            ..Default::default()
        }
    }

    /// A date in the week of Sunday 13 December 2026.
    fn on(day: Weekday) -> Date {
        jiff::civil::date(2026, 12, 13 + day.index() as i8)
    }

    #[test]
    fn finds_class_in_progress() {
        let s = sample();
        match status(&s, on(Weekday::Sun), t("09:20")) {
            Status::Now { block, minutes_left, .. } => {
                assert_eq!(s.courses[block.course].code, "A");
                assert_eq!(minutes_left, 30);
            }
            other => panic!("{other:?}"),
        }
        // The end minute itself is no longer "now".
        assert!(matches!(status(&s, on(Weekday::Sun), t("09:50")), Status::Next { .. }));
    }

    #[test]
    fn finds_next_class_later_today_and_on_later_days() {
        let s = sample();
        let Status::Next { block, days_ahead } = status(&s, on(Weekday::Sun), t("10:00")) else { panic!() };
        assert_eq!((s.courses[block.course].code.as_str(), days_ahead), ("B", 0));

        let Status::Next { block, days_ahead } = status(&s, on(Weekday::Sun), t("13:00")) else { panic!() };
        assert_eq!((s.courses[block.course].code.as_str(), days_ahead), ("A", 2));

        // Thursday evening → Sunday morning.
        let Status::Next { days_ahead, .. } = status(&s, on(Weekday::Thu), t("20:00")) else { panic!() };
        assert_eq!(days_ahead, 3);
    }

    #[test]
    fn wraps_a_full_week_for_a_single_class() {
        use Weekday::*;
        let s =
            Schedule { week: vec![Sun], courses: vec![course("A", &[Sun], "09:00", "10:00")], ..Default::default() };
        let Status::Next { days_ahead, .. } = status(&s, on(Sun), t("11:00")) else { panic!() };
        assert_eq!(days_ahead, 7);
        assert_eq!(status(&Schedule::default(), on(Sun), t("11:00")), Status::Empty);
    }

    #[test]
    fn detects_clashes() {
        use Weekday::*;
        let mut s = sample();
        assert!(clashes(&s).is_empty());
        s.courses.push(course("D", &[Sun, Wed], "11:30", "12:00"));
        s.courses.push(course("E", &[Sun], "12:15", "13:00")); // touches B's end: no clash
        let found = clashes(&s);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].a.day, Sun);
    }

    #[test]
    fn overlapping_blocks_stand_side_by_side() {
        assert_eq!(lanes(&[]), []);
        // Touching isn't overlapping.
        assert_eq!(lanes(&[(60, 120), (120, 180)]), [(0, 1), (0, 1)]);
        // The third fits under the first again; the last one is on its own.
        assert_eq!(lanes(&[(60, 120), (90, 200), (130, 180), (300, 360)]), [(0, 2), (1, 2), (0, 2), (0, 1)]);
        // Three at once, given in any order.
        assert_eq!(lanes(&[(80, 100), (60, 120), (70, 110)]), [(2, 3), (0, 3), (1, 3)]);
    }

    #[test]
    fn hour_range_covers_all_classes() {
        assert_eq!(hour_range(&sample()), (9, 15));
        assert_eq!(hour_range(&Schedule::default()), (8, 16));
    }

    #[test]
    fn classes_can_run_past_midnight() {
        use Weekday::*;
        let mut s = sample();
        s.courses.push(course("N", &[Tue], "23:30", "01:00"));
        assert_eq!(hour_range(&s), (9, 25));
        // Tuesday 23:50, then Wednesday 00:20: the same class, started on Tuesday.
        let Status::Now { started, minutes_left, .. } = status(&s, on(Tue), t("23:50")) else { panic!() };
        assert_eq!((started, minutes_left), (on(Tue), 70));
        let Status::Now { block, started, minutes_left } = status(&s, on(Wed), t("00:20")) else { panic!() };
        assert_eq!((s.courses[block.course].code.as_str(), started, minutes_left), ("N", on(Tue), 40));
        assert!(matches!(status(&s, on(Wed), t("01:00")), Status::Next { days_ahead: 0, .. }));
        // It clashes with a class early the next day, and not with one late the same day before it.
        s.courses.push(course("E", &[Wed], "00:30", "01:30"));
        s.courses.push(course("L", &[Tue], "22:00", "23:30"));
        let found = clashes(&s);
        assert_eq!(found.len(), 1);
        assert_eq!((found[0].a.course, found[0].b.course), (3, 4));
    }

    #[test]
    fn saturday_night_runs_into_sunday() {
        use Weekday::*;
        let block = |day, start, end| Block { course: 0, meeting: 0, day, start: t(start), end: t(end) };
        assert!(block(Sat, "23:00", "02:00").overlaps(&block(Sun, "01:00", "03:00")));
        assert!(block(Sun, "01:00", "03:00").overlaps(&block(Sat, "23:00", "02:00")));
        assert!(!block(Sat, "23:00", "01:00").overlaps(&block(Sun, "01:00", "03:00")));
    }

    #[test]
    fn holidays_and_semester_dates_have_no_classes() {
        use Weekday::*;
        let mut s = sample();
        s.starts = Some(on(Mon));
        s.ends = Some(days_after(on(Sun), 14)); // Sunday two weeks later
        s.events.push(crate::Event {
            kind: crate::EventKind::Holiday,
            course: None,
            title: Some("Break".into()),
            date: on(Wed),
            until: Some(days_after(on(Wed), 7)),
            done: None,
            time: None,
            room: None,
            color: None,
            hue: None,
            emoji: None,
            reminders: None,
        });
        assert_eq!(s.day_off(on(Sun)), Some(DayOff::BeforeSemester));
        assert!(s.classes_on(on(Sun)).is_empty());
        assert_eq!(s.classes_on(on(Tue)).len(), 1);
        assert_eq!(s.day_off(on(Thu)), Some(DayOff::Holiday(0)));
        // After Tuesday's class, the next one is after the holiday: Sunday 27 December.
        let Status::Next { days_ahead, .. } = status(&s, on(Tue), t("12:00")) else { panic!() };
        assert_eq!(days_ahead, 12);
        // The last day of classes counts, the day after doesn't.
        assert_eq!(s.classes_on(days_after(on(Sun), 14)).len(), 2);
        assert_eq!(s.day_off(days_after(on(Sun), 15)), Some(DayOff::AfterSemester));
        assert_eq!(status(&s, days_after(on(Sun), 15), t("08:00")), Status::Over);
    }

    #[test]
    fn cancelled_classes_only_miss_their_own_week() {
        use Weekday::*;
        let mut s = sample();
        s.toggle_cancelled("A", Tue, t("09:00"), "2026-12-13");
        assert!(s.classes_on(on(Tue)).is_empty());
        assert_eq!(s.classes_on(days_after(on(Tue), 7)).len(), 1);
        assert_eq!(s.week_start(on(Thu)), on(Sun));
        assert_eq!(days_between(on(Sun), on(Thu)), 4);
    }

    #[test]
    fn hidden_courses_are_left_out() {
        use Weekday::*;
        let mut s = sample();
        s.courses[2].hidden = Some("finished".into());
        // No blocks, no status, no clashes, and the hours shrink.
        assert!(s.blocks().iter().all(|b| b.course != 2));
        assert!(matches!(status(&s, on(Wed), t("13:30")), Status::Next { days_ahead: 4, .. }));
        assert_eq!(hour_range(&s), (9, 13));
        s.courses.push(course("D", &[Sun], "11:30", "12:00"));
        assert_eq!(clashes(&s).len(), 1);
        s.courses[3].hidden = Some(String::new());
        assert!(clashes(&s).is_empty());
        // Shown faded, they still need their hours.
        assert_eq!(s.all_blocks().len(), s.blocks().len() + 2);
        assert_eq!(hour_range_of(&s.all_blocks()), (9, 15));
    }

    #[test]
    fn clashes_ignores_off_week_days() {
        use Weekday::*;
        let mut s = sample();
        s.courses.push(course("D", &[Sun], "09:15", "09:45")); // overlaps A on Sun
        assert_eq!(clashes(&s).len(), 1);
        s.week = vec![Mon, Tue, Wed, Thu, Fri];
        assert!(clashes(&s).is_empty(), "Sunday is outside the study week");
    }
}
