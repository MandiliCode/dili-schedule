use std::collections::BTreeMap;

use jiff::civil::{Date, DateTime};
use serde::{Deserialize, Serialize};

use crate::{AttendanceLimit, AttendanceRecord, Event, Plan, ScheduleError, TimeOfDay, Todo, Weekday, days_between};

/// Every semester the student keeps, and which one is shown.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Semesters {
    #[serde(default)]
    pub active: usize,
    pub semesters: Vec<Semester>,
    /// The student's own blocks, whatever the semester (see [`Plan`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub plans: Vec<Plan>,
    /// The checklist (see [`Todo`]), whatever the semester.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub todos: Vec<Todo>,
}

impl Default for Semesters {
    fn default() -> Self {
        Semesters { active: 0, semesters: vec![Semester::default()], plans: Vec::new(), todos: Vec::new() }
    }
}

impl Semesters {
    /// One semester holding `schedule` (used when upgrading old single-schedule files).
    pub fn single(schedule: Schedule) -> Semesters {
        Semesters { semesters: vec![Semester { name: Semester::default().name, schedule }], ..Semesters::default() }
    }

    /// The semester being shown. There is always at least one.
    pub fn current(&self) -> &Semester {
        &self.semesters[self.active.min(self.semesters.len() - 1)]
    }

    pub fn current_mut(&mut self) -> &mut Semester {
        if self.semesters.is_empty() {
            self.semesters.push(Semester::default());
        }
        self.active = self.active.min(self.semesters.len() - 1);
        &mut self.semesters[self.active]
    }

    /// Adds a semester and switches to it.
    pub fn add(&mut self, semester: Semester) {
        self.semesters.push(semester);
        self.active = self.semesters.len() - 1;
    }

    /// Removes a semester, unless it's the last one, cleaning up checklist items tied only to
    /// its courses. Returns whether it was removed.
    pub fn remove(&mut self, index: usize) -> bool {
        if self.semesters.len() <= 1 || index >= self.semesters.len() {
            return false;
        }
        let removed = self.semesters.remove(index);
        let old_codes: Vec<String> = removed.schedule.courses.iter().map(|c| c.code.clone()).collect();
        if self.active > index || self.active >= self.semesters.len() {
            self.active = self.active.saturating_sub(1);
        }
        self.prune_course_todos(&old_codes, None);
        true
    }

    /// Nothing in it yet: no courses, events, plans or things to do.
    pub fn is_blank(&self) -> bool {
        let schedules = || self.semesters.iter().map(|s| &s.schedule);
        self.plans.is_empty()
            && self.todos.is_empty()
            && schedules().all(|s| s.courses.is_empty() && s.events.is_empty())
    }

    /// Fixes up anything a hand-edited file could get wrong.
    pub fn repair(&mut self) {
        if self.semesters.is_empty() {
            self.semesters.push(Semester::default());
        }
        self.active = self.active.min(self.semesters.len() - 1);
    }

    /// Which semester is really running at `now`, by date.
    ///
    /// A dated semester runs from its first day until its last day of classes or its last
    /// non-dropped timed event (whichever is later), ending when the next semester starts.
    /// If none matches by date and the active semester was saved without dates, that semester
    /// keeps working as before until given dates; otherwise it's semester break (`None`).
    pub fn running_index(&self, now: DateTime) -> Option<usize> {
        let mut best: Option<(Date, usize)> = None;
        for (i, sem) in self.semesters.iter().enumerate() {
            let Some((starts, _)) = sem.dates().filter(|(s, e)| s <= e) else { continue };
            let next_start = self
                .semesters
                .iter()
                .filter_map(|other| other.dates().filter(|(s, e)| s <= e).map(|(s, _)| s))
                .filter(|&s| s > starts)
                .min();
            if sem.is_active_at(now, next_start) && best.is_none_or(|(b, _)| starts >= b) {
                best = Some((starts, i));
            }
        }
        if let Some((_, i)) = best {
            return Some(i);
        }
        (!self.current().has_dates()).then_some(self.active.min(self.semesters.len() - 1))
    }

    /// The next dated semester starting after `today`, with how many days until it starts.
    pub fn next_semester(&self, today: Date) -> Option<(usize, i64)> {
        self.semesters
            .iter()
            .enumerate()
            .filter_map(|(i, s)| {
                let (starts, ends) = s.dates()?;
                (starts <= ends && starts > today).then_some((i, starts))
            })
            .min_by_key(|(_, starts)| *starts)
            .map(|(i, starts)| (i, days_between(today, starts)))
    }

    /// Another semester whose dates overlap `[starts, ends]`, ignoring `ignore` (the one being edited).
    pub fn overlapping(&self, starts: Date, ends: Date, ignore: Option<usize>) -> Option<usize> {
        self.semesters.iter().enumerate().find_map(|(i, sem)| {
            if Some(i) == ignore {
                return None;
            }
            let (s, e) = sem.dates().filter(|(s, e)| s <= e)?;
            (starts <= e && s <= ends).then_some(i)
        })
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Semester {
    pub name: String,
    #[serde(flatten)]
    pub schedule: Schedule,
}

impl Semester {
    /// Whether both the first and last day of classes are set.
    pub fn has_dates(&self) -> bool {
        self.schedule.starts.is_some() && self.schedule.ends.is_some()
    }

    /// `(starts, ends)` when both dates are set.
    pub fn dates(&self) -> Option<(Date, Date)> {
        Some((self.schedule.starts?, self.schedule.ends?))
    }

    /// Whether `now` falls in this semester: from `starts` until `ends` or its last non-dropped
    /// exam/assignment (whichever is later), ending as soon as `next_start` arrives.
    pub fn is_active_at(&self, now: DateTime, next_start: Option<Date>) -> bool {
        let Some((starts, ends)) = self.dates().filter(|(s, e)| s <= e) else {
            return false;
        };
        if now.date() < starts || next_start.is_some_and(|n| now.date() >= n) {
            return false;
        }
        if now.date() <= ends {
            return true;
        }
        self.schedule.events.iter().any(|e| {
            e.kind.is_timed()
                && !e.course.as_deref().is_some_and(|c| self.schedule.is_dropped_code(c))
                && e.moment() > now
        })
    }
}

impl Default for Semester {
    fn default() -> Self {
        Semester { name: "Semester 1".into(), schedule: Schedule::default() }
    }
}

/// The whole weekly timetable.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Schedule {
    /// Days shown as columns, in order (for example Sun–Thu or Mon–Fri).
    pub week: Vec<Weekday>,
    /// The first and the last day of classes, when the student set them: outside them there
    /// are no classes and no reminders (exams after the last day still count).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub starts: Option<Date>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ends: Option<Date>,
    #[serde(default)]
    pub courses: Vec<Course>,
    /// Classes called off for one study week (see [`Cancelled`]). Only the current week's
    /// are kept; older ones are dropped by [`Schedule::prune_cancelled`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cancelled: Vec<Cancelled>,
    /// Classes of in-person courses that are the other way round for one study week: online
    /// instead of in a room, or back in the room. Kept and dropped like `cancelled`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub switched: Vec<Cancelled>,
    /// Quizzes, exams and holidays, in date order (see [`Schedule::sort_events`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub events: Vec<Event>,
    /// Date when attendance tracking began for this semester (classes before it are skipped
    /// by the unconfirmed queue; set automatically to today when upgrading mid-semester).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attendance_since: Option<Date>,
    /// Recorded attendance statuses for past class sessions.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attendance: Vec<AttendanceRecord>,
}

impl Default for Schedule {
    fn default() -> Self {
        Schedule {
            week: vec![Weekday::Sun, Weekday::Mon, Weekday::Tue, Weekday::Wed, Weekday::Thu],
            starts: None,
            ends: None,
            courses: Vec::new(),
            cancelled: Vec::new(),
            switched: Vec::new(),
            events: Vec::new(),
            attendance_since: None,
            attendance: Vec::new(),
        }
    }
}

/// One class called off in one study week: the course (by code), the day and the start time.
/// `week_of` is the date of that week's first study day, "2026-12-13", so the entry means
/// nothing once that week is over.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cancelled {
    pub code: String,
    pub day: Weekday,
    pub start: TimeOfDay,
    pub week_of: String,
}

impl Schedule {
    /// Every problem in the schedule; empty when it is valid.
    pub fn validate(&self) -> Vec<ScheduleError> {
        let mut errors = Vec::new();
        for course in &self.courses {
            let name = || course.code.clone();
            for m in &course.meetings {
                if m.days.is_empty() {
                    errors.push(ScheduleError::NoDays { course: name() });
                }
                if m.end == m.start {
                    errors.push(ScheduleError::EndBeforeStart { course: name(), start: m.start, end: m.end });
                }
                for &day in &m.days {
                    if !self.week.contains(&day) {
                        errors.push(ScheduleError::DayNotInWeek { course: name(), day });
                    }
                }
            }
        }
        errors
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Course {
    /// Short code shown on the class blocks, e.g. "CS 101".
    pub code: String,
    pub name: LocalizedText,
    #[serde(default)]
    pub color: CourseColor,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub crn: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub section: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub units: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub instructor: Option<String>,
    /// Minutes before class to remind. `None` = the app's default; empty = no reminders.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reminders: Option<Vec<u16>>,
    #[serde(default)]
    pub meetings: Vec<Meeting>,
    /// Hidden for a while, with a reason (may be empty). A hidden course stays in the
    /// course list but is left out of the timetable, the status card and reminders.
    /// Known reasons are stored as keys (`finished`, `dropped`, `break`) and translated by the UI.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hidden: Option<String>,
    /// A custom colour picked on the hue ring, 0–359 (OKLCH hue). `color` then holds the
    /// closest preset, which older versions of the app show instead.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hue: Option<u16>,
    /// An optional emoji shown with the course, e.g. "🧪".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub emoji: Option<String>,
    /// The link to its online classes (see [`crate::clean_link`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<String>,
    /// An online course: every class of it is online.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub online: bool,
    /// Per-course attendance limit (`None` = use the default in Settings).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attendance_limit: Option<AttendanceLimit>,
    /// Absences already missed before attendance tracking started (mid-semester catch-up).
    #[serde(default, skip_serializing_if = "is_zero_u16")]
    pub already_missed: u16,
}

fn is_zero_u16(n: &u16) -> bool {
    *n == 0
}

impl Course {
    pub fn is_hidden(&self) -> bool {
        self.hidden.is_some()
    }

    /// Hidden because the student dropped it (stops exam and assignment reminders too).
    pub fn is_dropped(&self) -> bool {
        self.hidden.as_deref() == Some("dropped")
    }
}

impl Schedule {
    /// Whether every course with `code` in this schedule is hidden as "Dropped".
    pub fn is_dropped_code(&self, code: &str) -> bool {
        let mut matching = self.courses.iter().filter(|c| c.code == code);
        matching.next().is_some_and(|first| first.is_dropped() && matching.all(Course::is_dropped))
    }
}

/// One weekly time slot, repeated on each of `days`. An `end` earlier than `start` is on the
/// next day (23:30–01:00).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Meeting {
    pub days: Vec<Weekday>,
    pub start: TimeOfDay,
    pub end: TimeOfDay,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub room: Option<String>,
    /// This class time's own link, instead of the course's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<String>,
    /// Online every week, in a course that isn't.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub online: bool,
}

/// A text in one language for everyone, or one text per language code.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum LocalizedText {
    Plain(String),
    PerLanguage(BTreeMap<String, String>),
}

impl LocalizedText {
    /// Text for `lang`, else English, else any language, else "".
    pub fn get(&self, lang: &str) -> &str {
        match self {
            LocalizedText::Plain(s) => s,
            LocalizedText::PerLanguage(map) => {
                map.get(lang).or_else(|| map.get("en")).or_else(|| map.values().next()).map_or("", String::as_str)
            }
        }
    }
}

impl LocalizedText {
    /// Sets the text for `lang`. A single text stays single; per-language texts keep the other languages.
    pub fn set(&mut self, lang: &str, text: &str) {
        match self {
            LocalizedText::Plain(s) => *s = text.to_owned(),
            LocalizedText::PerLanguage(map) => {
                map.insert(lang.to_owned(), text.to_owned());
            }
        }
    }
}

impl LocalizedText {
    /// The text written for exactly this language (no fallback); `None` for a single text.
    /// Whether there's a name meant for `lang` itself (a single plain name counts for every language).
    pub fn has_own(&self, lang: &str) -> bool {
        match self {
            LocalizedText::Plain(_) => true,
            LocalizedText::PerLanguage(map) => map.get(lang).is_some_and(|n| !n.trim().is_empty()),
        }
    }

    pub fn exact(&self, lang: &str) -> Option<&str> {
        match self {
            LocalizedText::Plain(_) => None,
            LocalizedText::PerLanguage(map) => map.get(lang).map(String::as_str),
        }
    }

    /// A course name from the editor: `main` in `lang`, plus names typed for other languages.
    /// Empty ones are dropped (they fall back to another name). One name left → a single text.
    pub fn with_names(original: Option<&LocalizedText>, lang: &str, main: &str, others: &[(&str, &str)]) -> Self {
        let mut map = match original {
            Some(LocalizedText::PerLanguage(map)) => map.clone(),
            _ => BTreeMap::new(),
        };
        map.insert(lang.to_owned(), main.trim().to_owned());
        for (other, text) in others {
            match text.trim() {
                "" => map.remove(*other),
                text => map.insert((*other).to_owned(), text.to_owned()),
            };
        }
        if map.len() == 1 { LocalizedText::Plain(main.trim().to_owned()) } else { LocalizedText::PerLanguage(map) }
    }
}

impl From<&str> for LocalizedText {
    fn from(s: &str) -> Self {
        LocalizedText::Plain(s.to_owned())
    }
}

/// Course color names. The UI maps each to a light and a dark shade.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CourseColor {
    #[default]
    Gray,
    Violet,
    Aqua,
    Orange,
    Magenta,
    Blue,
    Yellow,
    Green,
    Red,
}

impl CourseColor {
    pub const ALL: [CourseColor; 9] = [
        CourseColor::Gray,
        CourseColor::Violet,
        CourseColor::Aqua,
        CourseColor::Orange,
        CourseColor::Magenta,
        CourseColor::Blue,
        CourseColor::Yellow,
        CourseColor::Green,
        CourseColor::Red,
    ];

    /// Position in [`CourseColor::ALL`]; the UI's color tables use the same order.
    pub fn index(self) -> usize {
        self as usize
    }

    /// The preset's hue on the colour ring (OKLCH, degrees); `None` for gray.
    pub fn hue(self) -> Option<u16> {
        match self {
            CourseColor::Gray => None,
            CourseColor::Violet => Some(288),
            CourseColor::Aqua => Some(167),
            CourseColor::Orange => Some(46),
            CourseColor::Magenta => Some(357),
            CourseColor::Blue => Some(253),
            CourseColor::Yellow => Some(85),
            CourseColor::Green => Some(135),
            CourseColor::Red => Some(27),
        }
    }

    /// The preset closest to a custom hue (never gray).
    pub fn closest(hue: u16) -> CourseColor {
        CourseColor::ALL
            .into_iter()
            .filter_map(|c| c.hue().map(|h| (c, hue_distance(h, hue))))
            .min_by_key(|&(_, d)| d)
            .map_or(CourseColor::Gray, |(c, _)| c)
    }
}

/// Degrees between two hues around the ring, 0–180.
pub fn hue_distance(a: u16, b: u16) -> u16 {
    let d = (i32::from(a % 360) - i32::from(b % 360)).unsigned_abs() as u16;
    d.min(360 - d)
}

/// How close two hues can be before the courses look alike on the timetable.
pub const SIMILAR_HUE: u16 = 15;

impl Course {
    /// The hue this course is drawn with: its custom hue, or its preset's.
    pub fn effective_hue(&self) -> Option<u16> {
        self.hue.or(self.color.hue())
    }

    /// Whether this course's colour looks the same as `other`'s: the same preset, or hues
    /// within [`SIMILAR_HUE`] degrees of each other (gray only matches gray).
    pub fn looks_like(&self, color: CourseColor, hue: Option<u16>) -> bool {
        let theirs = hue.or(color.hue());
        match (self.effective_hue(), theirs) {
            (Some(a), Some(b)) => hue_distance(a, b) <= SIMILAR_HUE,
            (None, None) => true,
            _ => false,
        }
    }
}

impl Schedule {
    /// Whether the class of `code` on `day` at `start` is called off in the week of `week_of`.
    pub fn is_cancelled(&self, code: &str, day: Weekday, start: TimeOfDay, week_of: &str) -> bool {
        self.cancelled.iter().any(|c| c.is(code, day, start, week_of))
    }

    /// Whether this class is online in the week of `week_of`.
    pub fn is_online(&self, block: &crate::Block, week_of: &str) -> bool {
        let Some(course) = self.courses.get(block.course) else { return false };
        let every_week = course.meetings.get(block.meeting).is_some_and(|m| m.online);
        course.online || every_week != self.switched.iter().any(|c| c.is(&course.code, block.day, block.start, week_of))
    }

    /// Makes an in-person course's class online for that week, or puts it back in its room.
    pub fn toggle_switched(&mut self, code: &str, day: Weekday, start: TimeOfDay, week_of: &str) {
        toggle(&mut self.switched, code, day, start, week_of);
    }

    /// Calls a class off for that week, or brings it back. Returns whether it's cancelled now.
    pub fn toggle_cancelled(&mut self, code: &str, day: Weekday, start: TimeOfDay, week_of: &str) -> bool {
        toggle(&mut self.cancelled, code, day, start, week_of)
    }

    /// Drops cancellations (and online switches) of weeks before `week_of`. Returns whether
    /// anything was dropped.
    pub fn prune_cancelled(&mut self, week_of: &str) -> bool {
        let before = self.cancelled.len() + self.switched.len();
        self.cancelled.retain(|c| c.week_of.as_str() >= week_of);
        self.switched.retain(|c| c.week_of.as_str() >= week_of);
        self.cancelled.len() + self.switched.len() < before
    }
}

impl Cancelled {
    fn is(&self, code: &str, day: Weekday, start: TimeOfDay, week_of: &str) -> bool {
        self.code == code && self.day == day && self.start == start && self.week_of == week_of
    }
}

/// Puts one class of one week on the list, or takes it off. Returns whether it's on it now.
fn toggle(list: &mut Vec<Cancelled>, code: &str, day: Weekday, start: TimeOfDay, week_of: &str) -> bool {
    let before = list.len();
    list.retain(|c| !c.is(code, day, start, week_of));
    if list.len() < before {
        return false;
    }
    list.push(Cancelled { code: code.to_owned(), day, start, week_of: week_of.to_owned() });
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn localized_text_falls_back_to_english() {
        let t = LocalizedText::PerLanguage(BTreeMap::from([
            ("en".into(), "Databases".into()),
            ("ar".into(), "قواعد البيانات".into()),
        ]));
        assert_eq!(t.get("ar"), "قواعد البيانات");
        assert_eq!(t.get("id"), "Databases");
        assert_eq!(LocalizedText::from("Physics").get("ar"), "Physics");
    }

    #[test]
    fn has_own_name_per_language() {
        let t =
            LocalizedText::PerLanguage(BTreeMap::from([("en".into(), "Databases".into()), ("id".into(), " ".into())]));
        assert!(t.has_own("en"));
        assert!(!t.has_own("ar"));
        assert!(!t.has_own("id"));
        assert!(LocalizedText::from("Physics").has_own("ar"));
    }

    #[test]
    fn setting_a_name_keeps_other_languages() {
        let mut t =
            LocalizedText::PerLanguage(BTreeMap::from([("en".into(), "DB".into()), ("ar".into(), "قواعد".into())]));
        t.set("en", "Databases");
        assert_eq!((t.get("en"), t.get("ar")), ("Databases", "قواعد"));
        let mut p = LocalizedText::from("Physics");
        p.set("ar", "فيزياء");
        assert_eq!(p, LocalizedText::from("فيزياء"));
    }

    #[test]
    fn semesters_always_keep_one() {
        let mut s = Semesters::default();
        assert!(!s.remove(0));
        s.add(Semester { name: "Spring".into(), schedule: Schedule::default() });
        assert_eq!(s.active, 1);
        assert!(s.remove(1));
        assert_eq!((s.active, s.semesters.len()), (0, 1));
    }

    #[test]
    fn reads_a_schedule_file() {
        let s: Schedule = toml::from_str(
            r#"
            week = ["Sun", "Mon", "Tue", "Wed", "Thu"]

            [[courses]]
            code = "CS 101"
            name = { en = "Intro to Programming", ar = "مقدمة في البرمجة" }
            color = "violet"
            units = 3

            [[courses.meetings]]
            days = ["Sun", "Tue"]
            start = "09:00"
            end = "09:50"
            room = "B12-101"
            "#,
        )
        .unwrap();
        assert_eq!(s.courses[0].color, CourseColor::Violet);
        assert_eq!(s.courses[0].meetings[0].end.to_string(), "09:50");
        assert!(s.validate().is_empty());
    }

    #[test]
    fn names_per_language() {
        // A single name gets an Arabic one next to it.
        let n = LocalizedText::with_names(
            Some(&"Data Structures".into()),
            "en",
            "Data Structures",
            &[("ar", "هياكل البيانات"), ("id", " ")],
        );
        assert_eq!((n.get("en"), n.get("ar"), n.get("id")), ("Data Structures", "هياكل البيانات", "Data Structures"));
        assert_eq!(n.exact("id"), None);
        // Clearing the other names makes it a single text again.
        let back = LocalizedText::with_names(Some(&n), "en", "Data Structures", &[("ar", ""), ("id", "")]);
        assert_eq!(back, LocalizedText::Plain("Data Structures".into()));
        // Editing in Arabic keeps the English name.
        let ar = LocalizedText::with_names(Some(&n), "ar", "هياكل", &[("en", "Data Structures"), ("id", "")]);
        assert_eq!((ar.get("ar"), ar.get("en")), ("هياكل", "Data Structures"));
    }

    #[test]
    fn hidden_survives_a_round_trip() {
        let mut s = Schedule::default();
        s.courses.push(Course {
            code: "ART 105".into(),
            name: "Design".into(),
            color: CourseColor::Yellow,
            crn: None,
            link: None,
            online: false,
            section: None,
            units: None,
            instructor: None,
            reminders: None,
            hidden: Some("finished".into()),
            hue: None,
            emoji: None,
            attendance_limit: None,
            already_missed: 0,
            meetings: Vec::new(),
        });
        let text = toml::to_string(&s).unwrap();
        assert!(text.contains("hidden = \"finished\""));
        let back: Schedule = toml::from_str(&text).unwrap();
        assert_eq!(back, s);
        // Not written at all when the course is visible.
        s.courses[0].hidden = None;
        assert!(!toml::to_string(&s).unwrap().contains("hidden"));
    }

    #[test]
    fn validation_finds_problems() {
        let mut s = Schedule::default();
        s.courses.push(Course {
            code: "X 1".into(),
            name: "X".into(),
            color: CourseColor::Gray,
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
                days: vec![Weekday::Fri],
                start: "10:00".parse().unwrap(),
                end: "10:00".parse().unwrap(),
                room: None,
                link: None,
                online: false,
            }],
        });
        assert_eq!(s.validate().len(), 2);
        // An earlier end is on the next day.
        s.courses[0].meetings[0].end = "09:00".parse().unwrap();
        assert_eq!(s.validate().len(), 1);
    }

    fn plain(code: &str, color: CourseColor, hue: Option<u16>) -> Course {
        Course {
            code: code.into(),
            name: "x".into(),
            color,
            crn: None,
            link: None,
            online: false,
            section: None,
            units: None,
            instructor: None,
            reminders: None,
            hidden: None,
            hue,
            emoji: None,
            attendance_limit: None,
            already_missed: 0,
            meetings: vec![Meeting {
                days: vec![Weekday::Sun, Weekday::Tue],
                start: "09:00".parse().unwrap(),
                end: "09:50".parse().unwrap(),
                room: None,
                link: None,
                online: false,
            }],
        }
    }

    #[test]
    fn hues_and_lookalikes() {
        assert_eq!(hue_distance(350, 10), 20);
        assert_eq!(hue_distance(10, 350), 20);
        assert_eq!(hue_distance(0, 180), 180);
        assert_eq!(CourseColor::closest(250), CourseColor::Blue);
        assert_eq!(CourseColor::closest(5), CourseColor::Magenta);
        let blue = plain("A", CourseColor::Blue, None);
        assert!(blue.looks_like(CourseColor::Blue, None));
        assert!(blue.looks_like(CourseColor::Blue, Some(260))); // custom hue next to the preset
        assert!(!blue.looks_like(CourseColor::Blue, Some(200)));
        assert!(!blue.looks_like(CourseColor::Gray, None));
        assert!(plain("B", CourseColor::Gray, None).looks_like(CourseColor::Gray, None));
    }

    #[test]
    fn cancelling_a_class_for_one_week() {
        let mut s = Schedule::default();
        s.courses.push(plain("CS 1", CourseColor::Blue, None));
        let nine = "09:00".parse().unwrap();
        assert!(s.toggle_cancelled("CS 1", Weekday::Tue, nine, "2026-12-13"));
        assert!(s.is_cancelled("CS 1", Weekday::Tue, nine, "2026-12-13"));
        assert!(!s.is_cancelled("CS 1", Weekday::Tue, nine, "2026-12-20"));
        // Only Tuesday is taken out that week; Sunday stays.
        assert!(!s.is_cancelled("CS 1", Weekday::Sun, nine, "2026-12-13"));
        // Saved and loaded again.
        let text = toml::to_string(&s).unwrap();
        assert!(text.contains("[[cancelled]]"));
        assert_eq!(toml::from_str::<Schedule>(&text).unwrap(), s);
        // Next week it's dropped; toggling again brings a class back.
        assert!(!s.toggle_cancelled("CS 1", Weekday::Tue, nine, "2026-12-13"));
        s.toggle_cancelled("CS 1", Weekday::Sun, nine, "2026-12-13");
        assert!(s.prune_cancelled("2026-12-20"));
        assert!(s.cancelled.is_empty());
        assert!(!toml::to_string(&s).unwrap().contains("cancelled"));
    }

    #[test]
    fn running_semester_follows_dates_exams_and_breaks() {
        use crate::{Event, EventKind};
        let d = jiff::civil::date;
        let at = |y, m, day, h, min| d(y, m, day).at(h, min, 0, 0);
        let mut fall = Semester {
            name: "Fall".into(),
            schedule: Schedule { starts: Some(d(2026, 9, 1)), ends: Some(d(2026, 12, 15)), ..Default::default() },
        };
        fall.schedule.events.push(Event {
            kind: EventKind::Final,
            course: Some("CS 201".into()),
            title: None,
            date: d(2026, 12, 22),
            until: None,
            done: None,
            time: Some("14:00".parse().unwrap()),
            room: None,
            color: None,
            hue: None,
            emoji: None,
            reminders: None,
        });
        let spring = Semester {
            name: "Spring".into(),
            schedule: Schedule { starts: Some(d(2027, 1, 10)), ends: Some(d(2027, 5, 1)), ..Default::default() },
        };
        let mut all = Semesters { active: 1, semesters: vec![fall, spring], ..Default::default() };

        // Before Fall: break, Spring isn't first, Fall starts in 7 days.
        assert_eq!(all.running_index(at(2026, 8, 25, 9, 0)), None);
        assert_eq!(all.next_semester(d(2026, 8, 25)), Some((0, 7)));
        // During Fall, even while viewing Spring (active = 1).
        assert_eq!(all.running_index(at(2026, 10, 10, 9, 0)), Some(0));
        // After classes end (Dec 15) but before the final (Dec 22 14:00): Fall is still current.
        assert_eq!(all.running_index(at(2026, 12, 18, 10, 0)), Some(0));
        assert_eq!(all.running_index(at(2026, 12, 22, 13, 59)), Some(0));
        // Once the final is over: semester break, Spring starts in 19 days.
        assert_eq!(all.running_index(at(2026, 12, 22, 14, 0)), None);
        assert_eq!(all.next_semester(d(2026, 12, 22)), Some((1, 19)));
        // Spring starts: Spring is current (even if Fall somehow had a later exam).
        all.semesters[0].schedule.events[0].date = d(2027, 1, 15);
        assert_eq!(all.running_index(at(2027, 1, 10, 8, 0)), Some(1));

        // Overlap detection.
        assert_eq!(all.overlapping(d(2026, 12, 1), d(2026, 12, 31), None), Some(0));
        assert_eq!(all.overlapping(d(2026, 12, 1), d(2026, 12, 31), Some(0)), None);
        assert_eq!(all.overlapping(d(2026, 12, 16), d(2027, 1, 9), None), None);

        // Legacy dateless semester keeps working while active.
        let legacy = Semesters::default();
        assert_eq!(legacy.running_index(at(2026, 12, 25, 9, 0)), Some(0));
    }

    #[test]
    fn dropped_course_check_handles_shared_codes() {
        let mut s = Schedule::default();
        let mut dropped = plain("CS 201", CourseColor::Blue, None);
        dropped.hidden = Some("dropped".into());
        let mut finished = plain("MATH 101", CourseColor::Green, None);
        finished.hidden = Some("finished".into());
        s.courses = vec![dropped, finished];
        assert!(s.is_dropped_code("CS 201"));
        assert!(!s.is_dropped_code("MATH 101"));
        assert!(!s.is_dropped_code("UNKNOWN"));
        // If another section with the same code is still active, don't drop its exams.
        s.courses.push(plain("CS 201", CourseColor::Blue, None));
        assert!(!s.is_dropped_code("CS 201"));
    }
}
