use crate::{Schedule, TimeOfDay, Weekday};

/// One class on one day: a meeting expanded per weekday.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Block {
    /// Index into `Schedule::courses`.
    pub course: usize,
    /// Index into that course's `meetings`.
    pub meeting: usize,
    pub day: Weekday,
    pub start: TimeOfDay,
    pub end: TimeOfDay,
}

impl Block {
    pub fn overlaps(&self, other: &Block) -> bool {
        self.day == other.day && self.start < other.end && other.start < self.end
    }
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
        blocks.sort_by_key(|b| (b.day, b.start, b.end, b.course));
        blocks
    }
}

/// What is happening at a given moment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// No classes at all.
    Empty,
    /// A class is running.
    Now { block: Block, minutes_left: u16 },
    /// The next class starts `days_ahead` days from today (0 = later today).
    Next { block: Block, days_ahead: u8 },
}

/// The class happening now, or the next one coming up.
pub fn status(schedule: &Schedule, today: Weekday, now: TimeOfDay) -> Status {
    let blocks = schedule.blocks();

    if let Some(b) = blocks.iter().find(|b| b.day == today && b.start <= now && now < b.end) {
        return Status::Now { block: *b, minutes_left: b.end.minutes() - now.minutes() };
    }

    // Look up to a full week ahead; day 7 is today next week (classes already past today).
    for days_ahead in 0..=7u8 {
        let day = today.plus(days_ahead as usize);
        let next = blocks.iter().filter(|b| b.day == day && (days_ahead > 0 || b.start > now)).min_by_key(|b| b.start);
        if let Some(b) = next {
            return Status::Next { block: *b, days_ahead };
        }
    }
    Status::Empty
}

/// Two classes that overlap in time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Clash {
    pub a: Block,
    pub b: Block,
}

/// Every pair of overlapping classes.
pub fn clashes(schedule: &Schedule) -> Vec<Clash> {
    let blocks = schedule.blocks();
    let mut out = Vec::new();
    for (i, a) in blocks.iter().enumerate() {
        // Sorted by (day, start): once a block starts after `a` ends, or on
        // another day, nothing further can overlap `a`.
        for b in blocks[i + 1..].iter().take_while(|b| b.day == a.day && b.start < a.end) {
            out.push(Clash { a: *a, b: *b });
        }
    }
    out
}

/// Whole hours the timetable should show: (first, last), e.g. (8, 17).
/// Falls back to 8–16 when there are no classes.
pub fn hour_range(schedule: &Schedule) -> (u16, u16) {
    hour_range_of(&schedule.blocks())
}

/// The hours the timetable needs to show these blocks.
pub fn hour_range_of(blocks: &[Block]) -> (u16, u16) {
    let first = blocks.iter().map(|b| b.start.minutes()).min();
    let last = blocks.iter().map(|b| b.end.minutes()).max();
    match (first, last) {
        (Some(first), Some(last)) => (first / 60, last.div_ceil(60)),
        _ => (8, 16),
    }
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
            section: None,
            units: None,
            instructor: None,
            reminders: None,
            hidden: None,
            hue: None,
            emoji: None,
            meetings: vec![Meeting { days: days.to_vec(), start: t(start), end: t(end), room: None }],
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
            cancelled: Vec::new(),
        }
    }

    #[test]
    fn finds_class_in_progress() {
        let s = sample();
        match status(&s, Weekday::Sun, t("09:20")) {
            Status::Now { block, minutes_left } => {
                assert_eq!(s.courses[block.course].code, "A");
                assert_eq!(minutes_left, 30);
            }
            other => panic!("{other:?}"),
        }
        // The end minute itself is no longer "now".
        assert!(matches!(status(&s, Weekday::Sun, t("09:50")), Status::Next { .. }));
    }

    #[test]
    fn finds_next_class_later_today_and_on_later_days() {
        let s = sample();
        let Status::Next { block, days_ahead } = status(&s, Weekday::Sun, t("10:00")) else { panic!() };
        assert_eq!((s.courses[block.course].code.as_str(), days_ahead), ("B", 0));

        let Status::Next { block, days_ahead } = status(&s, Weekday::Sun, t("13:00")) else { panic!() };
        assert_eq!((s.courses[block.course].code.as_str(), days_ahead), ("A", 2));

        // Thursday evening → Sunday morning.
        let Status::Next { days_ahead, .. } = status(&s, Weekday::Thu, t("20:00")) else { panic!() };
        assert_eq!(days_ahead, 3);
    }

    #[test]
    fn wraps_a_full_week_for_a_single_class() {
        use Weekday::*;
        let s =
            Schedule { week: vec![Sun], courses: vec![course("A", &[Sun], "09:00", "10:00")], cancelled: Vec::new() };
        let Status::Next { days_ahead, .. } = status(&s, Sun, t("11:00")) else { panic!() };
        assert_eq!(days_ahead, 7);
        assert_eq!(status(&Schedule::default(), Sun, t("11:00")), Status::Empty);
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
    fn hour_range_covers_all_classes() {
        assert_eq!(hour_range(&sample()), (9, 15));
        assert_eq!(hour_range(&Schedule::default()), (8, 16));
    }

    #[test]
    fn hidden_courses_are_left_out() {
        use Weekday::*;
        let mut s = sample();
        s.courses[2].hidden = Some("finished".into());
        // No blocks, no status, no clashes, and the hours shrink.
        assert!(s.blocks().iter().all(|b| b.course != 2));
        assert!(matches!(status(&s, Wed, t("13:30")), Status::Next { days_ahead: 4, .. }));
        assert_eq!(hour_range(&s), (9, 13));
        s.courses.push(course("D", &[Sun], "11:30", "12:00"));
        assert_eq!(clashes(&s).len(), 1);
        s.courses[3].hidden = Some(String::new());
        assert!(clashes(&s).is_empty());
        // Shown faded, they still need their hours.
        assert_eq!(s.all_blocks().len(), s.blocks().len() + 2);
        assert_eq!(hour_range_of(&s.all_blocks()), (9, 15));
    }
}
