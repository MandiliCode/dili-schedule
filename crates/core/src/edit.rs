//! Rules for changing a schedule: checking a course before saving it, moving or resizing one
//! class without disturbing the rest of its course, and what goes along when a course changes
//! or is deleted.

use jiff::civil::Date;

use crate::{Cancelled, Course, Meeting, Schedule, Semesters, TimeOfDay, Weekday, days_after};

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
                o.start == m.start
                    && o.end == m.end
                    && o.room == m.room
                    && o.link == m.link
                    && o.online == m.online
                    && !m.days.iter().any(|d| o.days.contains(d))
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

/// A class of a course that starts at another time after an edit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClassMove {
    pub day: Weekday,
    pub from: TimeOfDay,
    pub to: TimeOfDay,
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
        if from == to && start == m.start && end == m.end {
            return false;
        }
        let Some(pos) = m.days.iter().position(|d| *d == from) else { return false };

        m.days.remove(pos);
        let moved = Meeting { days: vec![to], start, end, ..m.clone() };
        let (code, old_start) = (c.code.clone(), m.start);
        c.meetings.push(moved);
        c.tidy(&week);
        // This week's online class stays online at its new time, and a cancelled one cancelled.
        let weekly = self.cancelled.iter_mut().chain(&mut self.switched);
        for s in weekly.filter(|s| s.code == code && s.day == from && s.start == old_start) {
            (s.day, s.start) = (to, start);
        }
        true
    }

    /// Another study week. What's called off or online for one week is stored with the first
    /// day of that week, which may be another one now.
    pub fn change_week(&mut self, week: Vec<Weekday>) {
        let first_day = |week: &[Weekday]| week.first().map_or(0, |d| d.index());
        let (was, is) = (first_day(&self.week), first_day(&week));
        self.week = week;
        let into_week = |day: Weekday, first: usize| ((day.index() + 7 - first) % 7) as i64;
        for c in self.cancelled.iter_mut().chain(&mut self.switched) {
            let Ok(start) = c.week_of.parse::<Date>() else { continue };
            c.week_of = days_after(start, into_week(c.day, was) - into_week(c.day, is)).to_string();
        }
    }

    /// Whether a course besides `index` has this code too (a lecture and its lab can share one).
    fn is_shared(&self, code: &str, index: usize) -> bool {
        self.courses.iter().enumerate().any(|(i, c)| i != index && c.code == code)
    }

    /// Changes what's stored for single weeks along with course `index`, which is still the old
    /// one here.
    fn follow_course(&mut self, index: usize, new: &Course, moves: &[ClassMove]) {
        let Some(old) = self.courses.get(index) else { return };
        let shared = self.is_shared(&old.code, index);
        // The classes of a course that shares the code keep theirs.
        let of_another = |day, start| {
            let others = self.courses.iter().enumerate().filter(|(i, c)| *i != index && c.code == old.code);
            others.flat_map(|(_, c)| &c.meetings).any(|m| m.days.contains(&day) && m.start == start)
        };
        let follow = |c: &mut Cancelled, is_switch: bool| -> bool {
            if c.code != old.code || of_another(c.day, c.start) {
                return true;
            }
            let Some(was) = meeting_at(old, c.day, c.start) else {
                if !shared {
                    c.code.clone_from(&new.code);
                }
                return true;
            };
            c.code.clone_from(&new.code);
            let Some(start) = new_start(old, new, moves, c.day, c.start) else { return true };
            c.start = start;
            // It means "not as usual": with another usual, the week follows that.
            !is_switch || meeting_at(new, c.day, start).is_none_or(|m| m.online == was.online)
        };
        let (mut cancelled, mut switched) = (self.cancelled.clone(), self.switched.clone());
        cancelled.retain_mut(|c| follow(c, false));
        switched.retain_mut(|c| follow(c, true));
        (self.cancelled, self.switched) = (cancelled, switched);
    }

    /// Swaps all the courses for others (the sample, or none). What belongs to the old ones goes
    /// with them; holidays and events without a course are the student's own, and stay.
    pub fn replace_courses(&mut self, courses: Vec<Course>) {
        self.courses = courses;
        self.cancelled.clear();
        self.switched.clear();
        self.attendance.clear();
        self.attendance_since = None;
        self.events.retain(|e| !e.kind.is_timed() || e.course.is_none());
    }
}

fn meeting_at(course: &Course, day: Weekday, start: TimeOfDay) -> Option<&Meeting> {
    course.meetings.iter().find(|m| m.days.contains(&day) && m.start == start)
}

/// When the class that was on `day` at `start` starts now. `moves` knows; without a word there,
/// the classes that aren't at their old time are matched in order. `None` when it can't be told
/// which one became which.
fn new_start(old: &Course, new: &Course, moves: &[ClassMove], day: Weekday, start: TimeOfDay) -> Option<TimeOfDay> {
    let known = |m: &&ClassMove| m.day == day;
    if let Some(m) = moves.iter().filter(known).find(|m| m.from == start) {
        return Some(m.to);
    }
    let starts = |c: &Course| {
        let mut all: Vec<_> = c.meetings.iter().filter(|m| m.days.contains(&day)).map(|m| m.start).collect();
        all.sort_unstable();
        all
    };
    let (mut was, mut is) = (starts(old), starts(new));
    was.retain(|s| !moves.iter().filter(known).any(|m| m.from == *s));
    is.retain(|s| !moves.iter().filter(known).any(|m| m.to == *s));
    if is.contains(&start) {
        return Some(start);
    }
    let gone: Vec<_> = was.iter().filter(|s| !is.contains(s)).collect();
    let added: Vec<_> = is.iter().filter(|s| !was.contains(s)).collect();
    if gone.len() != added.len() {
        return None;
    }
    gone.iter().position(|s| **s == start).and_then(|i| added.get(i)).map(|s| **s)
}

impl Semesters {
    /// Puts `course` in the place of the current semester's course `index`, with everything
    /// that's about it: cancelled and online classes, quizzes and exams, and the checklist.
    /// `moves`: which of its classes start at another time (or the same), as far as that's known.
    pub fn replace_course(&mut self, index: usize, course: Course, moves: &[ClassMove]) {
        let schedule = &mut self.current_mut().schedule;
        let Some(old) = schedule.courses.get(index).cloned() else { return };
        schedule.follow_course(index, &course, moves);
        let code = course.code.clone();
        let rename = code != old.code && !schedule.is_shared(&old.code, index);
        // Editing keeps the course hidden if it was.
        schedule.courses[index] = Course { hidden: old.hidden, ..course };
        if rename {
            let events = schedule.events.iter_mut().map(|e| &mut e.course);
            events.filter(|c| c.as_ref() == Some(&old.code)).for_each(|c| *c = Some(code.clone()));
            for rec in schedule.attendance.iter_mut().filter(|r| r.code == old.code) {
                rec.code.clone_from(&code);
            }
            let todos = self.todos.iter_mut().map(|t| &mut t.course);
            todos.filter(|c| c.as_ref() == Some(&old.code)).for_each(|c| *c = Some(code.clone()));
        }
    }

    /// Deletes the current semester's course `index`, its quizzes and exams, and what's about it
    /// on the checklist, unless another course has the same code (for the checklist: in any
    /// semester).
    pub fn remove_course(&mut self, index: usize) -> bool {
        let schedule = &mut self.current_mut().schedule;
        if index >= schedule.courses.len() {
            return false;
        }
        let gone = schedule.courses.remove(index);
        let has_code = |s: &Schedule| s.courses.iter().any(|c| c.code == gone.code);
        if !has_code(schedule) {
            schedule.events.retain(|e| e.course.as_ref() != Some(&gone.code));
            schedule.attendance.retain(|r| r.code != gone.code);
        }
        self.prune_course_todos(&[gone.code], None);
        true
    }

    /// Replaces the current semester's courses (for the sample schedule or an empty schedule),
    /// clearing checklist items linked to the old courses unless another semester still has them.
    pub fn replace_courses(&mut self, courses: Vec<Course>) {
        let active = self.active.min(self.semesters.len() - 1);
        let old_codes: Vec<String> = self.semesters[active].schedule.courses.iter().map(|c| c.code.clone()).collect();
        self.semesters[active].schedule.replace_courses(courses);
        self.prune_course_todos(&old_codes, Some(active));
    }

    /// Removes checklist items tied to any of `codes` when no semester (other than `ignore`,
    /// if given) still has a course with that code.
    pub fn prune_course_todos(&mut self, codes: &[String], ignore: Option<usize>) {
        if codes.is_empty() {
            return;
        }
        self.todos.retain(|t| {
            let Some(code) = t.course.as_deref() else { return true };
            !codes.iter().any(|c| c == code)
                || self
                    .semesters
                    .iter()
                    .enumerate()
                    .any(|(i, s)| Some(i) != ignore && s.schedule.courses.iter().any(|c| c.code == code))
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CourseColor, Event, EventKind};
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
            attendance_limit: None,
            already_missed: 0,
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
    fn replacing_the_courses_keeps_holidays_and_own_events() {
        let event = |kind, course: Option<&str>, title: &str| Event {
            kind,
            course: course.map(Into::into),
            title: Some(title.into()),
            date: jiff::civil::date(2026, 12, 24),
            until: None,
            time: None,
            room: None,
            color: None,
            hue: None,
            emoji: None,
            reminders: None,
            done: None,
        };
        let mut s = schedule();
        s.starts = Some(jiff::civil::date(2026, 9, 1));
        s.toggle_cancelled("CS 1", Sun, t("08:00"), "2026-12-20");
        s.events = vec![
            event(EventKind::Holiday, None, "Break"),
            event(EventKind::Quiz, Some("CS 1"), "Quiz"),
            event(EventKind::Custom, Some("CS 1"), "Study group"),
            event(EventKind::Custom, None, "Dentist"),
        ];
        let titles = |s: &Schedule| s.events.iter().filter_map(|e| e.title.clone()).collect::<Vec<_>>();

        let mut sample = s.clone();
        sample.replace_courses(vec![Course { code: "CS 2".into(), ..course() }]);
        assert_eq!(titles(&sample), ["Break", "Dentist"]);
        assert_eq!((sample.courses[0].code.as_str(), sample.courses.len()), ("CS 2", 1));
        assert_eq!((sample.starts, &sample.week), (s.starts, &s.week));

        s.replace_courses(Vec::new());
        assert_eq!(titles(&s), ["Break", "Dentist"]);
        assert!(s.courses.is_empty() && s.cancelled.is_empty());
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

    fn meeting(days: &[Weekday], start: &str, end: &str) -> Meeting {
        Meeting { days: days.to_vec(), start: t(start), end: t(end), room: None, link: None, online: false }
    }

    /// The lecture (Sunday and Wednesday at 9:00) and its lab (Tuesday at 13:00), both "CS 1",
    /// each with an exam, and a line about them on the checklist.
    fn lecture_and_lab() -> Semesters {
        let lecture = Course { meetings: vec![meeting(&[Sun, Wed], "09:00", "09:50")], ..course() };
        let lab = Course { meetings: vec![meeting(&[Tue], "13:00", "14:50")], ..course() };
        let mut s = Semesters::single(Schedule { courses: vec![lecture, lab], ..Default::default() });
        s.current_mut().schedule.events = toml::from_str::<Schedule>(
            "week = [\"Sun\"]\n[[events]]\nkind = \"midterm\"\ncourse = \"CS 1\"\ndate = \"2026-12-24\"\n",
        )
        .unwrap()
        .events;
        s.todos = toml::from_str::<Semesters>(
            "active = 0\n[[semesters]]\nname = \"x\"\nweek = [\"Sun\"]\n[[todos]]\ntext = \"Coat\"\ncourse = \"CS 1\"\ndue = \"someday\"\n",
        )
        .unwrap()
        .todos;
        s
    }

    fn about(s: &Semesters) -> (Vec<&str>, Vec<&str>) {
        let events = s.current().schedule.events.iter().filter_map(|e| e.course.as_deref());
        (events.collect(), s.todos.iter().filter_map(|t| t.course.as_deref()).collect())
    }

    #[test]
    fn a_shared_code_keeps_the_other_courses_things() {
        let mut s = lecture_and_lab();
        // Deleting or renaming the lab leaves the lecture's exam alone.
        let lab = s.current().schedule.courses[1].clone();
        s.replace_course(1, Course { code: "CS 1L".into(), ..lab }, &[]);
        assert_eq!(about(&s), (vec!["CS 1"], vec!["CS 1"]));
        let mut s = lecture_and_lab();
        assert!(s.remove_course(1));
        assert_eq!(about(&s), (vec!["CS 1"], vec!["CS 1"]));
        // Now it's the only one: its things go along.
        let lecture = s.current().schedule.courses[0].clone();
        s.replace_course(0, Course { code: "CS 2".into(), ..lecture }, &[]);
        assert_eq!(about(&s), (vec!["CS 2"], vec!["CS 2"]));
        assert!(s.remove_course(0) && !s.remove_course(0));
        assert_eq!(about(&s), (vec![], vec![]));
    }

    #[test]
    fn a_new_code_only_takes_its_own_weekly_changes() {
        let mut s = lecture_and_lab();
        let schedule = &mut s.current_mut().schedule;
        schedule.toggle_cancelled("CS 1", Wed, t("09:00"), "2026-12-20");
        schedule.toggle_cancelled("CS 1", Tue, t("13:00"), "2026-12-20");
        let lab = schedule.courses[1].clone();
        s.replace_course(1, Course { code: "CS 1L".into(), hidden: Some("break".into()), ..lab }, &[]);
        let schedule = &s.current().schedule;
        assert!(schedule.is_cancelled("CS 1", Wed, t("09:00"), "2026-12-20"));
        assert!(schedule.is_cancelled("CS 1L", Tue, t("13:00"), "2026-12-20"));
        // The editor doesn't know about hiding: it stays as it was.
        assert_eq!(schedule.courses[1].hidden, None);
    }

    #[test]
    fn a_cancelled_class_stays_cancelled_at_its_new_time() {
        let mut s = lecture_and_lab();
        s.current_mut().schedule.toggle_cancelled("CS 1", Wed, t("09:00"), "2026-12-20");
        let mut later = s.current().schedule.courses[0].clone();
        later.meetings = vec![meeting(&[Sun], "09:00", "09:50"), meeting(&[Wed], "09:30", "10:20")];
        s.replace_course(0, later.clone(), &[]);
        assert!(s.current().schedule.is_cancelled("CS 1", Wed, t("09:30"), "2026-12-20"));
        // Two classes that day, both moved: in order.
        later.meetings = vec![meeting(&[Wed], "10:00", "10:50"), meeting(&[Wed], "15:00", "15:50")];
        s.replace_course(0, later.clone(), &[]);
        s.current_mut().schedule.toggle_cancelled("CS 1", Wed, t("15:00"), "2026-12-27");
        later.meetings = vec![meeting(&[Wed], "16:00", "16:50"), meeting(&[Wed], "11:00", "11:50")];
        s.replace_course(0, later, &[]);
        assert!(s.current().schedule.is_cancelled("CS 1", Wed, t("16:00"), "2026-12-27"));
        // The editor knows better: the first one took the second one's old time.
        let mut s = lecture_and_lab();
        let mut both = s.current().schedule.courses[0].clone();
        both.meetings = vec![meeting(&[Wed], "09:00", "09:50"), meeting(&[Wed], "11:00", "11:50")];
        s.replace_course(0, both.clone(), &[]);
        s.current_mut().schedule.toggle_cancelled("CS 1", Wed, t("09:00"), "2026-12-20");
        both.meetings = vec![meeting(&[Wed], "11:00", "11:50"), meeting(&[Wed], "13:00", "13:50")];
        let to = |from: &str, to: &str| ClassMove { day: Wed, from: t(from), to: t(to) };
        s.replace_course(0, both, &[to("09:00", "11:00"), to("11:00", "13:00")]);
        let cancelled = |at: &str| s.current().schedule.is_cancelled("CS 1", Wed, t(at), "2026-12-20");
        assert!(cancelled("11:00") && !cancelled("13:00"));
    }

    #[test]
    fn a_dragged_class_stays_cancelled() {
        let mut s = lecture_and_lab();
        s.current_mut().schedule.toggle_cancelled("CS 1", Tue, t("13:00"), "2026-12-27");
        let schedule = &mut s.current_mut().schedule;
        assert!(schedule.move_class(1, 0, Tue, Thu, t("12:00"), t("12:50")));
        assert!(schedule.is_cancelled("CS 1", Thu, t("12:00"), "2026-12-27"));
    }

    #[test]
    fn online_every_week_keeps_this_week_online() {
        let mut s = lecture_and_lab();
        s.current_mut().schedule.toggle_switched("CS 1", Tue, t("13:00"), "2026-12-20");
        let online = |s: &Semesters, week_of: &str| {
            let schedule = &s.current().schedule;
            let lab = schedule.blocks().into_iter().find(|b| b.course == 1).unwrap();
            schedule.is_online(&lab, week_of)
        };
        assert!(online(&s, "2026-12-20") && !online(&s, "2026-12-27"));
        let mut lab = s.current().schedule.courses[1].clone();
        lab.meetings[0].online = true;
        s.replace_course(1, lab.clone(), &[]);
        assert!(online(&s, "2026-12-20") && online(&s, "2026-12-27"));
        // One week in its room after all; a change that has nothing to do with it keeps that.
        s.current_mut().schedule.toggle_switched("CS 1", Tue, t("13:00"), "2026-12-20");
        lab.meetings[0].start = t("13:10");
        s.replace_course(1, lab, &[]);
        assert!(!online(&s, "2026-12-20") && online(&s, "2026-12-27"));
    }

    #[test]
    fn another_study_week_keeps_what_is_cancelled() {
        let mut s = lecture_and_lab();
        let schedule = &mut s.current_mut().schedule;
        let sunday = schedule.week_start(jiff::civil::date(2026, 12, 23)).to_string();
        assert_eq!(sunday, "2026-12-20");
        schedule.toggle_cancelled("CS 1", Wed, t("09:00"), &sunday);
        schedule.toggle_switched("CS 1", Sun, t("09:00"), &sunday);
        let before = schedule.clone();
        let wednesday = jiff::civil::date(2026, 12, 23);
        schedule.change_week(vec![Mon, Tue, Wed, Thu, Fri]);
        assert_eq!(schedule.courses, before.courses);
        assert_eq!(schedule.events, before.events);
        assert!(schedule.classes_on(wednesday).is_empty());
        assert!(schedule.is_cancelled("CS 1", Wed, t("09:00"), "2026-12-21"));
        // Sunday 20 December belongs to the week before now.
        assert_eq!(schedule.switched[0].week_of, "2026-12-14");
        schedule.change_week(before.week.clone());
        assert_eq!(*schedule, before);
    }

    #[test]
    fn dropping_on_same_course_same_time_keeps_both_and_clashes() {
        let mut s = schedule(); // CS 1 on Sun, Tue, Thu 08:00–08:50
        assert!(s.move_class(0, 0, Sun, Tue, t("08:00"), t("08:50")));
        let tue_blocks: Vec<_> = s.blocks().into_iter().filter(|b| b.day == Tue).collect();
        assert_eq!(tue_blocks.len(), 2, "both Tuesday classes must be kept");
        assert_eq!(crate::clashes(&s).len(), 1, "overlapping same-course classes count as a clash");
        // No-op drop onto the exact same slot returns false.
        assert!(!s.move_class(0, 0, Tue, Tue, t("08:00"), t("08:50")));
    }

    #[test]
    fn replacing_courses_and_deleting_semester_clean_linked_todos() {
        let mut s = lecture_and_lab();
        // Add an unlinked todo alongside the CS 1 todo.
        let unlinked = crate::Todo {
            text: "Buy coffee".into(),
            course: None,
            due: crate::Due::Someday,
            reminders: None,
            ticked: None,
            ticked_for: None,
        };
        s.todos.push(unlinked.clone());

        // Replacing with empty schedule removes CS 1 todo, keeps unlinked todo.
        let mut cleared = s.clone();
        cleared.replace_courses(Vec::new());
        assert_eq!(cleared.todos, vec![unlinked.clone()]);

        // Replacing with a sample that ALSO has "CS 1" still removes old CS 1 to-dos.
        let mut sampled = s.clone();
        sampled.replace_courses(vec![course()]);
        assert_eq!(sampled.todos, vec![unlinked.clone()]);

        // Deleting a semester cleans todos tied only to its courses, keeping ones shared with another semester.
        let mut two = s.clone();
        two.add(crate::Semester {
            name: "Semester 2".into(),
            schedule: Schedule { courses: vec![Course { code: "MATH 1".into(), ..course() }], ..Default::default() },
        });
        two.todos.push(crate::Todo { course: Some("MATH 1".into()), ..unlinked.clone() });
        assert!(two.remove(1));
        assert!(two.todos.iter().any(|t| t.course.as_deref() == Some("CS 1")));
        assert!(!two.todos.iter().any(|t| t.course.as_deref() == Some("MATH 1")));
        assert!(two.todos.iter().any(|t| t.course.is_none()));
    }
}
