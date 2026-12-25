//! Attendance tracking and "Can I skip?" calculations.
//!
//! Pure rules with no UI or clock access: every calculation takes `now` and [`AttendanceConfig`]
//! explicitly so it can be unit-tested deterministically.

use jiff::{
    Span,
    civil::{Date, DateTime},
};
use serde::{Deserialize, Serialize};

use crate::{Course, DAY, Schedule, TimeOfDay, days_after, days_between, weekday_of};

/// How many absences a course allows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum AttendanceLimit {
    /// Attendance tracking is off for this course (or globally).
    Off,
    /// Maximum share of scheduled sessions allowed to miss (e.g. `25` = 25% DN rule).
    Percent { value: u8 },
    /// Fixed maximum number of absences allowed (e.g. `4`).
    Count { value: u16 },
}

impl Default for AttendanceLimit {
    fn default() -> Self {
        AttendanceLimit::Percent { value: 25 }
    }
}

impl AttendanceLimit {
    pub fn is_off(self) -> bool {
        matches!(self, AttendanceLimit::Off)
    }
}

/// How one class session went.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AttendanceStatus {
    Attended,
    Late,
    Absent,
    Excused,
    Cancelled,
}

impl AttendanceStatus {
    pub const ALL: [AttendanceStatus; 5] = [
        AttendanceStatus::Attended,
        AttendanceStatus::Late,
        AttendanceStatus::Absent,
        AttendanceStatus::Excused,
        AttendanceStatus::Cancelled,
    ];

    pub fn index(self) -> usize {
        match self {
            AttendanceStatus::Attended => 0,
            AttendanceStatus::Late => 1,
            AttendanceStatus::Absent => 2,
            AttendanceStatus::Excused => 3,
            AttendanceStatus::Cancelled => 4,
        }
    }

    pub fn from_index(i: usize) -> Option<AttendanceStatus> {
        Self::ALL.get(i).copied()
    }
}

/// One recorded class session in [`Schedule::attendance`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttendanceRecord {
    pub code: String,
    pub date: Date,
    pub start: TimeOfDay,
    pub status: AttendanceStatus,
}

/// Global attendance rules from Settings, passed into pure `core` calculations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AttendanceConfig {
    pub default_limit: AttendanceLimit,
    /// How many lates count as 1 absence (`0` = lates are just noted and never count as an absence).
    pub lates_per_absence: u8,
}

impl Default for AttendanceConfig {
    fn default() -> Self {
        AttendanceConfig { default_limit: AttendanceLimit::default(), lates_per_absence: 3 }
    }
}

/// One concrete occurrence of a class on a specific date.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClassSession {
    pub course: usize,
    pub code: String,
    pub date: Date,
    pub start: TimeOfDay,
    pub end: TimeOfDay,
    /// `None` = Unconfirmed (class ended, student hasn't answered yet).
    pub status: Option<AttendanceStatus>,
}

/// Computed attendance summary for one course ("Can I skip?").
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CourseAttendance {
    /// Whether attendance tracking is active for this course.
    pub tracked: bool,
    pub limit: AttendanceLimit,
    /// Maximum absences allowed before breaching the limit.
    pub max_absences: u32,
    /// Total scheduled sessions across the semester (minus holidays & cancelled),
    /// or sessions held so far when a legacy semester has no start/end dates.
    pub total_sessions: u32,
    /// True when `total_sessions` spans the whole semester; false on an undated fallback.
    pub whole_semester: bool,
    pub attended: u32,
    pub lates: u32,
    pub absent: u32,
    pub excused: u32,
    pub cancelled: u32,
    pub already_missed: u32,
    /// `absent + already_missed + lates / lates_per_absence`.
    pub effective_absences: u32,
    /// `max_absences as i32 - effective_absences as i32` (negative means over the limit).
    pub remaining: i32,
    /// 0 = calm, 1 = warning (1 skip left), 2 = danger (0 left or over).
    pub tier: u8,
}

/// End moment of a class starting on `date` at `start` and ending at `end`
/// (handles overnight classes where `end < start`).
pub fn session_end(date: Date, start: TimeOfDay, end: TimeOfDay) -> DateTime {
    let end_date = if end < start { days_after(date, 1) } else { date };
    end_date.at(end.hour() as i8, end.minute() as i8, 0, 0)
}

/// Start moment of a class on `date` at `start`.
pub fn session_start(date: Date, start: TimeOfDay) -> DateTime {
    date.at(start.hour() as i8, start.minute() as i8, 0, 0)
}

impl Schedule {
    /// Effective limit for `course`: its own override, or the app default.
    pub fn effective_limit(&self, course: &Course, config: AttendanceConfig) -> AttendanceLimit {
        course.attendance_limit.unwrap_or(config.default_limit)
    }

    /// Recorded status for one class session, if the student answered it.
    pub fn attendance_for(&self, code: &str, date: Date, start: TimeOfDay) -> Option<AttendanceStatus> {
        self.attendance.iter().find(|r| r.code == code && r.date == date && r.start == start).map(|r| r.status)
    }

    /// Records or updates the attendance status for a class session.
    /// Returns `false` when it already had that exact status.
    pub fn set_attendance(&mut self, code: &str, date: Date, start: TimeOfDay, status: AttendanceStatus) -> bool {
        if let Some(rec) = self.attendance.iter_mut().find(|r| r.code == code && r.date == date && r.start == start) {
            if rec.status == status {
                return false;
            }
            rec.status = status;
        } else {
            self.attendance.push(AttendanceRecord { code: code.to_owned(), date, start, status });
            self.attendance.sort_by(|a, b| (a.date, a.start, &a.code).cmp(&(b.date, b.start, &b.code)));
        }
        true
    }

    /// Removes a recorded status (returns it to Unconfirmed). Returns `false` if none existed.
    pub fn clear_attendance(&mut self, code: &str, date: Date, start: TimeOfDay) -> bool {
        let before = self.attendance.len();
        self.attendance.retain(|r| !(r.code == code && r.date == date && r.start == start));
        self.attendance.len() != before
    }

    /// The first date from which unconfirmed prompts are generated.
    /// Clamped to `starts` when the semester begins in the future.
    pub fn tracking_start(&self, today: Date) -> Date {
        let base = self.attendance_since.unwrap_or(today);
        match self.starts {
            Some(starts) if starts > base => starts,
            _ => base,
        }
    }

    /// Total non-cancelled class sessions for `course` across the whole semester
    /// (minus holidays, week-cancellations, and sessions marked `Cancelled`).
    /// Falls back to recorded non-cancelled sessions + `already_missed` on undated legacy semesters.
    pub fn course_total_sessions(&self, course: &Course) -> (u32, bool) {
        if let (Some(starts), Some(ends)) = (self.starts, self.ends)
            && starts <= ends
        {
            let span = days_between(starts, ends).min(366);
            let mut total = 0u32;
            for offset in 0..=span {
                let d = days_after(starts, offset);
                if self.day_off(d).is_some() {
                    continue;
                }
                let day = weekday_of(d);
                let week_of = self.week_start(d).to_string();
                for m in &course.meetings {
                    if !m.days.contains(&day) {
                        continue;
                    }
                    if self.is_cancelled(&course.code, day, m.start, &week_of) {
                        continue;
                    }
                    if self.attendance_for(&course.code, d, m.start) == Some(AttendanceStatus::Cancelled) {
                        continue;
                    }
                    total += 1;
                }
            }
            return (total, true);
        }
        let recorded =
            self.attendance.iter().filter(|r| r.code == course.code && r.status != AttendanceStatus::Cancelled).count()
                as u32;
        (recorded + u32::from(course.already_missed), false)
    }

    /// Computes attendance totals and remaining skips for `course_idx`.
    pub fn course_attendance(&self, course_idx: usize, config: AttendanceConfig) -> CourseAttendance {
        let Some(course) = self.courses.get(course_idx) else {
            return CourseAttendance {
                tracked: false,
                limit: AttendanceLimit::Off,
                max_absences: 0,
                total_sessions: 0,
                whole_semester: false,
                attended: 0,
                lates: 0,
                absent: 0,
                excused: 0,
                cancelled: 0,
                already_missed: 0,
                effective_absences: 0,
                remaining: 0,
                tier: 0,
            };
        };
        let limit = self.effective_limit(course, config);
        let tracked = !limit.is_off();
        let (mut attended, mut lates, mut absent, mut excused, mut cancelled) = (0u32, 0u32, 0u32, 0u32, 0u32);
        for rec in self.attendance.iter().filter(|r| r.code == course.code) {
            match rec.status {
                AttendanceStatus::Attended => attended += 1,
                AttendanceStatus::Late => lates += 1,
                AttendanceStatus::Absent => absent += 1,
                AttendanceStatus::Excused => excused += 1,
                AttendanceStatus::Cancelled => cancelled += 1,
            }
        }
        let already_missed = u32::from(course.already_missed);
        let late_penalty = if config.lates_per_absence > 0 { lates / u32::from(config.lates_per_absence) } else { 0 };
        let effective_absences = absent + already_missed + late_penalty;
        let (total_sessions, whole_semester) = self.course_total_sessions(course);
        let max_absences = match limit {
            AttendanceLimit::Off => 0,
            AttendanceLimit::Percent { value } => (total_sessions * u32::from(value)) / 100,
            AttendanceLimit::Count { value } => u32::from(value),
        };
        let remaining = max_absences as i32 - effective_absences as i32;
        let tier = if !tracked {
            0
        } else if remaining <= 0 {
            2
        } else if remaining == 1 {
            1
        } else {
            0
        };
        CourseAttendance {
            tracked,
            limit,
            max_absences,
            total_sessions,
            whole_semester,
            attended,
            lates,
            absent,
            excused,
            cancelled,
            already_missed,
            effective_absences,
            remaining,
            tier,
        }
    }

    /// Ended sessions of tracked, non-hidden courses since `tracking_start` that have no recorded
    /// status yet. Ordered most recent first.
    pub fn unconfirmed_sessions(&self, now: DateTime, config: AttendanceConfig) -> Vec<ClassSession> {
        let start_date = self.tracking_start(now.date());
        let end_date = match self.ends {
            Some(ends) if ends < now.date() => ends,
            _ => now.date(),
        };
        if start_date > end_date {
            return Vec::new();
        }
        let span = days_between(start_date, end_date).min(366);
        let mut out = Vec::new();
        for offset in 0..=span {
            let d = days_after(start_date, offset);
            for block in self.classes_on(d) {
                let course = &self.courses[block.course];
                if self.effective_limit(course, config).is_off() {
                    continue;
                }
                if session_end(d, block.start, block.end) > now {
                    continue;
                }
                if self.attendance_for(&course.code, d, block.start).is_some() {
                    continue;
                }
                out.push(ClassSession {
                    course: block.course,
                    code: course.code.clone(),
                    date: d,
                    start: block.start,
                    end: block.end,
                    status: None,
                });
            }
        }
        out.sort_by(|a, b| (b.date, b.start, &a.code).cmp(&(a.date, a.start, &b.code)));
        out
    }

    /// Ended sessions for `course_idx` (both recorded and unconfirmed since `tracking_start`),
    /// ordered most recent first.
    pub fn course_sessions(&self, course_idx: usize, now: DateTime) -> Vec<ClassSession> {
        let Some(course) = self.courses.get(course_idx) else { return Vec::new() };
        let start_date = self.tracking_start(now.date());
        let end_date = match self.ends {
            Some(ends) if ends < now.date() => ends,
            _ => now.date(),
        };
        let mut out: Vec<ClassSession> = Vec::new();
        if start_date <= end_date {
            let span = days_between(start_date, end_date).min(366);
            for offset in 0..=span {
                let d = days_after(start_date, offset);
                if self.day_off(d).is_some() {
                    continue;
                }
                let day = weekday_of(d);
                let week_of = self.week_start(d).to_string();
                for m in &course.meetings {
                    if !m.days.contains(&day) {
                        continue;
                    }
                    if session_end(d, m.start, m.end) > now {
                        continue;
                    }
                    let status = self.attendance_for(&course.code, d, m.start);
                    // Skip classes cancelled for that week unless explicitly recorded in attendance.
                    if status.is_none() && self.is_cancelled(&course.code, day, m.start, &week_of) {
                        continue;
                    }
                    out.push(ClassSession {
                        course: course_idx,
                        code: course.code.clone(),
                        date: d,
                        start: m.start,
                        end: m.end,
                        status,
                    });
                }
            }
        }
        // Include any explicit records for this course that fall before `start_date`.
        for rec in self.attendance.iter().filter(|r| r.code == course.code) {
            if !out.iter().any(|s| s.date == rec.date && s.start == rec.start) {
                let end = course.meetings.iter().find(|m| m.start == rec.start).map_or_else(
                    || TimeOfDay::from_minutes((rec.start.minutes() + 50) % DAY).unwrap_or(rec.start),
                    |m| m.end,
                );
                out.push(ClassSession {
                    course: course_idx,
                    code: course.code.clone(),
                    date: rec.date,
                    start: rec.start,
                    end,
                    status: Some(rec.status),
                });
            }
        }
        out.sort_by_key(|a| std::cmp::Reverse((a.date, a.start)));
        out
    }

    /// Marks every currently unconfirmed session as `Attended`. Returns how many were updated.
    pub fn mark_all_attended(&mut self, now: DateTime, config: AttendanceConfig) -> usize {
        let pending = self.unconfirmed_sessions(now, config);
        let mut count = 0;
        for s in pending {
            if self.set_attendance(&s.code, s.date, s.start, AttendanceStatus::Attended) {
                count += 1;
            }
        }
        count
    }

    /// Tracked, non-hidden, non-cancelled classes that ended within the last `window_minutes`
    /// and don't have a recorded attendance status yet. Used for live post-class notifications.
    pub fn recently_ended_unconfirmed(
        &self,
        now: DateTime,
        window_minutes: i64,
        config: AttendanceConfig,
    ) -> Vec<ClassSession> {
        let cutoff = now.checked_sub(Span::new().minutes(window_minutes.max(1))).unwrap_or(now);
        // Check today and yesterday (for overnight classes ending just after midnight).
        let mut out = Vec::new();
        for d in [days_after(now.date(), -1), now.date()] {
            if d < self.tracking_start(now.date()) {
                continue;
            }
            for block in self.classes_on(d) {
                let course = &self.courses[block.course];
                if self.effective_limit(course, config).is_off() {
                    continue;
                }
                let end = session_end(d, block.start, block.end);
                if end > now || end < cutoff {
                    continue;
                }
                if self.attendance_for(&course.code, d, block.start).is_some() {
                    continue;
                }
                out.push(ClassSession {
                    course: block.course,
                    code: course.code.clone(),
                    date: d,
                    start: block.start,
                    end: block.end,
                    status: None,
                });
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CourseColor, Event, EventKind, LocalizedText, Meeting, Weekday};

    fn at(h: u16, m: u16) -> TimeOfDay {
        TimeOfDay::new(h, m).unwrap()
    }

    fn make_course(code: &str, days: Vec<Weekday>, start: TimeOfDay, end: TimeOfDay) -> Course {
        Course {
            code: code.into(),
            name: LocalizedText::from(code),
            color: CourseColor::Violet,
            crn: None,
            section: None,
            units: Some(3),
            instructor: None,
            reminders: None,
            meetings: vec![Meeting { days, start, end, room: None, link: None, online: false }],
            hidden: None,
            hue: None,
            emoji: None,
            link: None,
            online: false,
            attendance_limit: None,
            already_missed: 0,
        }
    }

    #[test]
    fn whole_semester_percent_excludes_holidays_and_cancelled() {
        // 4 full Sun-Thu weeks: 2026-09-06 (Sun) to 2026-10-01 (Thu).
        // Meets Sun & Tue = 8 scheduled classes.
        let mut s = Schedule {
            week: vec![Weekday::Sun, Weekday::Mon, Weekday::Tue, Weekday::Wed, Weekday::Thu],
            starts: Some(jiff::civil::date(2026, 9, 6)),
            ends: Some(jiff::civil::date(2026, 10, 1)),
            courses: vec![make_course("CS 201", vec![Weekday::Sun, Weekday::Tue], at(8, 0), at(8, 50))],
            attendance_since: Some(jiff::civil::date(2026, 9, 6)),
            ..Schedule::default()
        };
        let cfg = AttendanceConfig::default(); // 25%, 3 lates = 1 absence
        let a = s.course_attendance(0, cfg);
        assert!(a.whole_semester);
        assert_eq!(a.total_sessions, 8);
        assert_eq!(a.max_absences, 2); // floor(8 * 0.25) = 2
        assert_eq!(a.remaining, 2);
        assert_eq!(a.tier, 0);

        // Add a 1-week holiday (2 classes) and mark 1 class cancelled -> 5 total sessions -> floor(5 * 0.25) = 1.
        s.events.push(Event {
            kind: EventKind::Holiday,
            course: None,
            title: Some("Break".into()),
            date: jiff::civil::date(2026, 9, 13),
            until: Some(jiff::civil::date(2026, 9, 17)),
            time: None,
            room: None,
            color: None,
            hue: None,
            emoji: None,
            reminders: None,
            done: None,
        });
        s.set_attendance("CS 201", jiff::civil::date(2026, 9, 6), at(8, 0), AttendanceStatus::Cancelled);
        let a = s.course_attendance(0, cfg);
        assert_eq!(a.total_sessions, 5);
        assert_eq!(a.max_absences, 1);
        assert_eq!(a.remaining, 1);
        assert_eq!(a.tier, 1); // 1 left -> warning
    }

    #[test]
    fn lates_excused_and_already_missed_math() {
        let mut s = Schedule {
            starts: Some(jiff::civil::date(2026, 9, 6)),
            ends: Some(jiff::civil::date(2026, 12, 31)),
            courses: vec![make_course("MATH 202", vec![Weekday::Sun, Weekday::Tue], at(10, 0), at(10, 50))],
            ..Schedule::default()
        };
        s.courses[0].attendance_limit = Some(AttendanceLimit::Count { value: 4 });
        s.courses[0].already_missed = 1;
        // 1 absent + 3 lates (= 1 absence) + 2 excused (= 0) + 1 already_missed = 3 effective absences -> 1 left!
        s.set_attendance("MATH 202", jiff::civil::date(2026, 9, 6), at(10, 0), AttendanceStatus::Absent);
        s.set_attendance("MATH 202", jiff::civil::date(2026, 9, 8), at(10, 0), AttendanceStatus::Late);
        s.set_attendance("MATH 202", jiff::civil::date(2026, 9, 13), at(10, 0), AttendanceStatus::Late);
        s.set_attendance("MATH 202", jiff::civil::date(2026, 9, 15), at(10, 0), AttendanceStatus::Late);
        s.set_attendance("MATH 202", jiff::civil::date(2026, 9, 20), at(10, 0), AttendanceStatus::Excused);
        s.set_attendance("MATH 202", jiff::civil::date(2026, 9, 22), at(10, 0), AttendanceStatus::Excused);

        let a = s
            .course_attendance(0, AttendanceConfig { default_limit: AttendanceLimit::default(), lates_per_absence: 3 });
        assert_eq!(a.max_absences, 4);
        assert_eq!(a.effective_absences, 3);
        assert_eq!(a.remaining, 1);
        assert_eq!(a.excused, 2);
        assert_eq!(a.tier, 1);

        // With lates_per_absence = 0 (just noted), lates don't count -> 2 effective -> 2 left (calm).
        let noted = s
            .course_attendance(0, AttendanceConfig { default_limit: AttendanceLimit::default(), lates_per_absence: 0 });
        assert_eq!(noted.effective_absences, 2);
        assert_eq!(noted.remaining, 2);
        assert_eq!(noted.tier, 0);
    }

    #[test]
    fn unconfirmed_respects_attendance_since_and_mark_all_attended() {
        let mut s = Schedule {
            starts: Some(jiff::civil::date(2026, 9, 6)),
            ends: Some(jiff::civil::date(2026, 12, 31)),
            courses: vec![make_course("CS 201", vec![Weekday::Sun, Weekday::Tue], at(8, 0), at(8, 50))],
            attendance_since: Some(jiff::civil::date(2026, 12, 20)), // mid-semester start on Sun 20 Dec
            ..Schedule::default()
        };
        let cfg = AttendanceConfig::default();
        // On Tue 22 Dec at 09:00, both Sun 20 and Tue 22 have ended (classes before Dec 20 are ignored).
        let now = jiff::civil::date(2026, 12, 22).at(9, 0, 0, 0);
        let unc = s.unconfirmed_sessions(now, cfg);
        assert_eq!(unc.len(), 2);
        assert_eq!(unc[0].date, jiff::civil::date(2026, 12, 22));
        assert_eq!(unc[1].date, jiff::civil::date(2026, 12, 20));

        // Recently ended within 15 minutes at 09:00 -> only Tue 22 (ended 08:50).
        let recent = s.recently_ended_unconfirmed(now, 15, cfg);
        assert_eq!(recent.len(), 1);
        assert_eq!(recent[0].date, jiff::civil::date(2026, 12, 22));

        // Mark all attended clears the queue.
        assert_eq!(s.mark_all_attended(now, cfg), 2);
        assert!(s.unconfirmed_sessions(now, cfg).is_empty());
        assert_eq!(s.mark_all_attended(now, cfg), 0);
    }

    #[test]
    fn off_limit_courses_never_appear_in_unconfirmed() {
        let mut s = Schedule {
            starts: Some(jiff::civil::date(2026, 12, 20)),
            ends: Some(jiff::civil::date(2026, 12, 31)),
            courses: vec![make_course("LAB 101", vec![Weekday::Sun], at(8, 0), at(8, 50))],
            attendance_since: Some(jiff::civil::date(2026, 12, 20)),
            ..Schedule::default()
        };
        s.courses[0].attendance_limit = Some(AttendanceLimit::Off);
        let now = jiff::civil::date(2026, 12, 20).at(10, 0, 0, 0);
        assert!(s.unconfirmed_sessions(now, AttendanceConfig::default()).is_empty());
        assert!(!s.course_attendance(0, AttendanceConfig::default()).tracked);
    }
}
