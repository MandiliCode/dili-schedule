//! Rules for changing a schedule: checking a course before saving it, and
//! moving or resizing one class without disturbing the rest of its course.

use crate::{Course, Meeting, Schedule, TimeOfDay, Weekday};

/// Something that stops a course from being saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CourseProblem {
    MissingCode,
    MissingName,
    /// A class time with no day ticked (index into `meetings`).
    NoDays {
        meeting: usize,
    },
    /// A class time that ends exactly when it starts (an earlier end is on the next day).
    EndNotAfterStart {
        meeting: usize,
    },
}

impl Course {
    /// Everything that must be fixed before saving; empty when the course is fine.
    pub fn problems(&self, lang: &str) -> Vec<CourseProblem> {
        let mut out = Vec::new();
        if self.code.trim().is_empty() {
            out.push(CourseProblem::MissingCode);
        }
        if self.name.get(lang).trim().is_empty() {
            out.push(CourseProblem::MissingName);
        }
        for (meeting, m) in self.meetings.iter().enumerate() {
            if m.days.is_empty() {
                out.push(CourseProblem::NoDays { meeting });
            }
            if m.end == m.start {
                out.push(CourseProblem::EndNotAfterStart { meeting });
            }
        }
        out
    }

    /// Puts meetings in a clean shape: days in week order without repeats,
    /// meetings with the same time, room and link merged, empty meetings dropped,
    /// and meetings sorted by their first day and start time.
    pub fn tidy(&mut self, week: &[Weekday]) {
        let order = |d: &Weekday| week.iter().position(|w| w == d).unwrap_or(7 + d.index());
        let mut merged: Vec<Meeting> = Vec::new();
        for m in self.meetings.drain(..) {
            match merged.iter_mut().find(|o| {
                o.start == m.start && o.end == m.end && o.room == m.room && o.link == m.link && o.online == m.online
            }) {
                Some(o) => o.days.extend(m.days),
                None => merged.push(m),
            }
        }
        for m in &mut merged {
            m.days.sort_by_key(order);
            m.days.dedup();
        }
        merged.retain(|m| !m.days.is_empty());
        merged.sort_by_key(|m| (m.days.first().map(order), m.start));
        self.meetings = merged;
    }
}

impl Schedule {
    /// Moves one class (the `from` day of one meeting) to another day and/or time.
    /// The meeting's other days stay where they are. Returns false if nothing matched
    /// or the new times are invalid.
    pub fn move_class(
        &mut self,
        course: usize,
        meeting: usize,
        from: Weekday,
        to: Weekday,
        start: TimeOfDay,
        end: TimeOfDay,
    ) -> bool {
        if end == start || !self.week.contains(&to) {
            return false;
        }
        let week = self.week.clone();
        let Some(c) = self.courses.get_mut(course) else { return false };
        let Some(m) = c.meetings.get_mut(meeting) else { return false };
        let Some(pos) = m.days.iter().position(|d| *d == from) else { return false };

        m.days.remove(pos);
        let moved = Meeting { days: vec![to], start, end, ..m.clone() };
        let (code, old_start) = (c.code.clone(), m.start);
        c.meetings.push(moved);
        c.tidy(&week);
        // This week's online class stays online at its new time.
        for s in self.switched.iter_mut().filter(|s| s.code == code && s.day == from && s.start == old_start) {
            (s.day, s.start) = (to, start);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CourseColor;
    use Weekday::*;

    fn t(s: &str) -> TimeOfDay {
        s.parse().unwrap()
    }

    fn course() -> Course {
        Course {
            code: "CS 1".into(),
            name: "Intro".into(),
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
            meetings: vec![Meeting {
                days: vec![Sun, Tue, Thu],
                start: t("08:00"),
                end: t("08:50"),
                room: None,
                link: None,
                online: false,
            }],
        }
    }

    fn schedule() -> Schedule {
        Schedule { week: vec![Sun, Mon, Tue, Wed, Thu], courses: vec![course()], ..Default::default() }
    }

    #[test]
    fn finds_problems() {
        let mut c = course();
        assert!(c.problems("en").is_empty());
        c.code = " ".into();
        c.meetings[0].days.clear();
        c.meetings[0].end = t("08:00");
        assert_eq!(
            c.problems("en"),
            vec![
                CourseProblem::MissingCode,
                CourseProblem::NoDays { meeting: 0 },
                CourseProblem::EndNotAfterStart { meeting: 0 }
            ]
        );
    }

    #[test]
    fn moving_one_day_splits_the_meeting() {
        let mut s = schedule();
        assert!(s.move_class(0, 0, Sun, Sun, t("09:00"), t("09:50")));
        let m = &s.courses[0].meetings;
        assert_eq!(m.len(), 2);
        assert_eq!((m[0].days.clone(), m[0].start), (vec![Sun], t("09:00")));
        assert_eq!((m[1].days.clone(), m[1].start), (vec![Tue, Thu], t("08:00")));
    }

    #[test]
    fn moving_back_merges_again() {
        let mut s = schedule();
        s.move_class(0, 0, Sun, Mon, t("08:00"), t("08:50"));
        assert_eq!(s.courses[0].meetings[0].days, vec![Mon, Tue, Thu]);
        s.move_class(0, 0, Mon, Sun, t("08:00"), t("08:50"));
        assert_eq!(s.courses[0].meetings, course().meetings);
    }

    #[test]
    fn rejects_bad_moves() {
        let mut s = schedule();
        assert!(!s.move_class(0, 0, Mon, Sun, t("08:00"), t("08:50"))); // no class on Monday
        assert!(!s.move_class(0, 0, Sun, Fri, t("08:00"), t("08:50"))); // Friday isn't a study day
        assert!(!s.move_class(0, 0, Sun, Sun, t("09:00"), t("09:00"))); // no length
        assert_eq!(s, schedule());
    }

    #[test]
    fn tidy_sorts_and_drops_empty_meetings() {
        let mut c = course();
        c.meetings = vec![
            Meeting {
                days: vec![Thu, Sun, Sun],
                start: t("10:00"),
                end: t("11:00"),
                room: None,
                link: None,
                online: false,
            },
            Meeting { days: vec![], start: t("12:00"), end: t("13:00"), room: None, link: None, online: false },
            Meeting { days: vec![Mon], start: t("10:00"), end: t("11:00"), room: None, link: None, online: false },
        ];
        c.tidy(&[Sun, Mon, Tue, Wed, Thu]);
        assert_eq!(c.meetings.len(), 1);
        assert_eq!(c.meetings[0].days, vec![Sun, Mon, Thu]);
    }
}
