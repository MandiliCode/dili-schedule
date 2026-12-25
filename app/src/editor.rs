//! The course editor's draft: what's in the form while the user types, and
//! turning it into a `Course` (or saying what's missing).

use dili_core::{ClassMove, Course, CourseColor, LocalizedText, Meeting, Schedule, TimeOfDay, Weekday, clashes};
use dili_i18n::Format;

use crate::{EditorProblem, MeetingDraft};

/// One class time as typed in the form.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DraftMeeting {
    pub days: [bool; 7],
    pub start: String,
    pub end: String,
    pub room: String,
    /// This class time's own online link, as typed.
    pub link: String,
    /// Online every week.
    pub online: bool,
    /// Which of the course's class times it was when the editor opened; `None` for a new row.
    pub was: Option<usize>,
    /// Removed; its row is still folding away. It counts for nothing any more.
    pub gone: bool,
}

impl DraftMeeting {
    pub fn from_meeting(m: &Meeting, fmt: &Format) -> DraftMeeting {
        let mut days = [false; 7];
        for d in &m.days {
            days[d.index()] = true;
        }
        DraftMeeting {
            days,
            start: fmt.time(m.start.minutes().into()),
            end: fmt.time(m.end.minutes().into()),
            room: m.room.clone().unwrap_or_default(),
            link: m.link.clone().unwrap_or_default(),
            online: m.online,
            was: None,
            gone: false,
        }
    }

    fn times(&self) -> (Option<TimeOfDay>, Option<TimeOfDay>) {
        (TimeOfDay::parse_flexible(&self.start), TimeOfDay::parse_flexible(&self.end))
    }

    /// The row as the UI shows it, with red marks on times that can't be read.
    pub fn view(&self) -> MeetingDraft {
        let (start, end) = self.times();
        MeetingDraft {
            days: crate::view::model(self.days.to_vec()),
            start: self.start.as_str().into(),
            end: self.end.as_str().into(),
            room: self.room.as_str().into(),
            start_min: start.map_or(-1, |t| t.minutes().into()),
            end_min: end.map_or(-1, |t| t.minutes().into()),
            // An empty box isn't an error until Save is pressed.
            start_ok: self.start.trim().is_empty() || start.is_some(),
            end_ok: self.end.trim().is_empty() || end.is_some(),
            order_ok: match (start, end) {
                (Some(s), Some(e)) => e != s,
                _ => true,
            },
            online: self.online,
            link: self.link.as_str().into(),
            link_ok: typed_link(&self.link).is_ok(),
            leaving: self.gone,
            next_day: matches!((start, end), (Some(s), Some(e)) if e < s),
        }
    }

    fn to_meeting(&self) -> Result<Meeting, EditorProblem> {
        let days: Vec<Weekday> = Weekday::ALL.into_iter().filter(|d| self.days[d.index()]).collect();
        if days.is_empty() {
            return Err(EditorProblem::NoDays);
        }
        let (Some(start), Some(end)) = self.times() else { return Err(EditorProblem::BadTime) };
        // An end earlier than the start is on the next day.
        if end == start {
            return Err(EditorProblem::EndBeforeStart);
        }
        let room = Some(self.room.trim().to_owned()).filter(|r| !r.is_empty());
        let link = typed_link(&self.link)?;
        Ok(Meeting { days, start, end, room, link, online: self.online })
    }
}

/// A link box: empty, a link ready to save, or something that isn't one.
pub fn typed_link(text: &str) -> Result<Option<String>, EditorProblem> {
    if text.trim().is_empty() {
        return Ok(None);
    }
    dili_core::clean_link(text).map(Some).ok_or(EditorProblem::BadLink)
}

/// The text fields of the form.
#[derive(Debug, Clone, Default)]
pub struct DraftFields {
    pub code: String,
    pub name: String,
    pub color: usize,
    /// A custom colour from the hue ring (then `color` is ignored).
    pub hue: Option<u16>,
    /// The course's emoji, e.g. "🧪".
    pub emoji: Option<String>,
    pub crn: String,
    pub section: String,
    pub units: String,
    pub instructor: String,
    /// An online course, and its link as typed.
    pub online: bool,
    pub link: String,
    /// 0 = the app's default, 1 = custom (`reminder_custom`), 2 = off.
    pub reminder_mode: i32,
    pub reminder_custom: String,
    /// Names typed for the other languages: (language code, name). Empty = not set.
    pub other_names: Vec<(String, String)>,
    /// Attendance limit override: 0 = default, 1 = percent, 2 = count, 3 = off.
    pub attendance_mode: i32,
    pub attendance_percent: u8,
    pub attendance_count: u16,
    /// Absences already missed before attendance tracking started.
    pub already_missed: u16,
}

/// Everything the editor is working on.
#[derive(Debug, Clone)]
pub struct Draft {
    /// The course being edited, or `None` for a new one.
    pub index: Option<usize>,
    /// That course as it was. It's found again by this when saving, wherever it is by then; and
    /// its names in other languages are kept when one is edited.
    pub original: Option<Course>,
    pub meetings: Vec<DraftMeeting>,
}

impl Draft {
    /// The class times it has: all rows but the ones folding away.
    pub fn kept(&self) -> impl Iterator<Item = &DraftMeeting> {
        self.meetings.iter().filter(|m| !m.gone)
    }

    /// Takes a class time out, though its row stays a moment longer. Not the last one.
    pub fn drop_meeting(&mut self, row: usize) -> bool {
        let others = self.meetings.iter().enumerate().any(|(i, m)| i != row && !m.gone);
        match self.meetings.get_mut(row) {
            Some(m) if others && !m.gone => {
                m.gone = true;
                true
            }
            _ => false,
        }
    }

    /// Where the course being edited is now; `None` for a new one, or when it's gone.
    pub fn place(&self, schedule: &Schedule) -> Option<usize> {
        let same = |c: &Course| Some(c) == self.original.as_ref();
        self.index.filter(|i| schedule.courses.get(*i).is_some_and(same)).or(schedule.courses.iter().position(same))
    }

    /// When the classes the course had start now, for the days their row still has.
    pub fn moves(&self) -> Vec<ClassMove> {
        let Some(original) = &self.original else { return Vec::new() };
        let mut moves = Vec::new();
        for row in self.kept() {
            let Some(old) = row.was.and_then(|i| original.meetings.get(i)) else { continue };
            let Some(to) = row.times().0 else { continue };
            let days = old.days.iter().filter(|d| row.days[d.index()]);
            moves.extend(days.map(|&day| ClassMove { day, from: old.start, to }));
        }
        moves
    }

    pub fn new_course() -> Draft {
        Draft { index: None, original: None, meetings: vec![DraftMeeting::default()] }
    }

    pub fn edit_course(index: usize, course: &Course, fmt: &Format) -> (Draft, DraftFields) {
        let draft = Draft {
            index: Some(index),
            original: Some(course.clone()),
            meetings: course
                .meetings
                .iter()
                .enumerate()
                .map(|(i, m)| DraftMeeting { was: Some(i), ..DraftMeeting::from_meeting(m, fmt) })
                .collect(),
        };
        let fields = DraftFields {
            code: course.code.clone(),
            name: String::new(), // filled by the caller in the current language
            color: course.color.index(),
            hue: course.hue,
            emoji: course.emoji.clone(),
            crn: course.crn.clone().unwrap_or_default(),
            section: course.section.clone().unwrap_or_default(),
            // No hours saved counts as 0 (the editor always shows a number).
            units: fmt.number(course.units.unwrap_or(0).into()),
            instructor: course.instructor.clone().unwrap_or_default(),
            online: course.online,
            link: course.link.clone().unwrap_or_default(),
            reminder_mode: match &course.reminders {
                None => 0,
                Some(leads) if leads.is_empty() => 2,
                Some(_) => 1,
            },
            reminder_custom: course
                .reminders
                .as_deref()
                .unwrap_or(&[])
                .iter()
                .map(|m| fmt.number((*m).into()))
                .collect::<Vec<_>>()
                .join(", "),
            other_names: Vec::new(), // filled by the caller
            attendance_mode: match course.attendance_limit {
                None => 0,
                Some(dili_core::AttendanceLimit::Percent { .. }) => 1,
                Some(dili_core::AttendanceLimit::Count { .. }) => 2,
                Some(dili_core::AttendanceLimit::Off) => 3,
            },
            attendance_percent: match course.attendance_limit {
                Some(dili_core::AttendanceLimit::Percent { value }) => value,
                _ => 25,
            },
            attendance_count: match course.attendance_limit {
                Some(dili_core::AttendanceLimit::Count { value }) => value,
                _ => 4,
            },
            already_missed: course.already_missed,
        };
        (draft, fields)
    }

    /// The finished course, or the first thing that needs fixing.
    pub fn build(&self, f: &DraftFields, lang: &str, week: &[Weekday]) -> Result<Course, EditorProblem> {
        if f.code.trim().is_empty() {
            return Err(EditorProblem::MissingCode);
        }
        if f.name.trim().is_empty() {
            return Err(EditorProblem::MissingName);
        }
        let meetings = self.kept().map(DraftMeeting::to_meeting).collect::<Result<Vec<_>, _>>()?;
        // An empty box means 0 hours.
        let units = match digits_to_ascii(f.units.trim()).as_str() {
            "" => Some(0),
            u => Some(u.parse::<u8>().map_err(|_| EditorProblem::BadUnits)?),
        };
        let others: Vec<(&str, &str)> =
            f.other_names.iter().filter(|(l, _)| l != lang).map(|(l, n)| (l.as_str(), n.as_str())).collect();
        let name = LocalizedText::with_names(self.original.as_ref().map(|c| &c.name), lang, f.name.trim(), &others);
        let reminders = match f.reminder_mode {
            1 => Some(parse_minutes(&f.reminder_custom).ok_or(EditorProblem::BadReminders)?),
            2 => Some(Vec::new()),
            _ => None,
        };
        let optional = |s: &str| Some(s.trim().to_owned()).filter(|s| !s.is_empty());
        let attendance_limit = match f.attendance_mode {
            1 => Some(dili_core::AttendanceLimit::Percent { value: f.attendance_percent.clamp(1, 100) }),
            2 => Some(dili_core::AttendanceLimit::Count { value: f.attendance_count }),
            3 => Some(dili_core::AttendanceLimit::Off),
            _ => None,
        };
        let mut course = Course {
            code: f.code.trim().to_owned(),
            name,
            // A custom hue also keeps the closest preset, which older versions show instead.
            color: match f.hue {
                Some(h) => CourseColor::closest(h),
                None => CourseColor::ALL[f.color.min(CourseColor::ALL.len() - 1)],
            },
            crn: optional(&f.crn),
            link: typed_link(&f.link)?,
            online: f.online,
            section: optional(&f.section),
            units,
            instructor: optional(&f.instructor),
            reminders,
            meetings,
            hidden: None,
            hue: f.hue.map(|h| h % 360),
            emoji: f.emoji.clone().filter(|e| !e.is_empty()),
            attendance_limit,
            already_missed: f.already_missed,
        };
        course.tidy(week);
        Ok(course)
    }

    /// A best-effort course from an unfinished form (bad rows skipped), to check for clashes while typing.
    fn partial(&self) -> Course {
        Course {
            code: String::new(),
            name: LocalizedText::from(""),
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
            meetings: self.kept().filter_map(|m| m.to_meeting().ok()).collect(),
        }
    }

    /// Classes of other courses this draft would overlap: (other course, day, other class's start), and the count.
    pub fn clashes(&self, schedule: &Schedule) -> Option<(usize, Weekday, TimeOfDay, usize)> {
        let mut trial = schedule.clone();
        let me = match self.index {
            Some(i) if i < trial.courses.len() => {
                trial.courses[i] = self.partial();
                i
            }
            _ => {
                trial.courses.push(self.partial());
                trial.courses.len() - 1
            }
        };
        let mine: Vec<_> = clashes(&trial)
            .into_iter()
            .filter_map(|c| match (c.a.course == me, c.b.course == me) {
                (true, false) => Some(c.b),
                (false, true) => Some(c.a),
                _ => None,
            })
            .collect();
        mine.first().map(|b| (b.course, b.day, b.start, mine.len()))
    }
}

/// More credit hours than this in one semester gets a friendly comment in the editor.
pub const HEAVY_HOURS: u32 = 21;

/// More credit hours than this for one course gets its own friendly comment…
pub const BIG_COURSE_HOURS: u32 = 3;
/// …and from this many on, a shocked one instead.
pub const HUGE_COURSE_HOURS: u32 = 6;

/// A class starting from 20:00 until 04:00 gets a late-night comment.
const LATE_FROM: u16 = 20 * 60;
const LATE_UNTIL: u16 = 4 * 60;

/// When the first class time that starts late at night starts (in the draft's order).
pub fn late_start<'a>(meetings: impl Iterator<Item = &'a DraftMeeting>) -> Option<TimeOfDay> {
    meetings
        .filter_map(|m| TimeOfDay::parse_flexible(&m.start))
        .find(|t| !(LATE_UNTIL..LATE_FROM).contains(&t.minutes()))
}

/// The editor's friendly comments (not warnings). They share one slot.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fun {
    /// Another course wears the same colour.
    Twin = 1,
    /// More than 21 credit hours this semester.
    Heavy = 2,
    /// More than 3 credit hours for this course.
    Big = 3,
    /// A class starts late at night.
    Late = 4,
    /// 6 credit hours or more for this course (instead of `Big`).
    Huge = 5,
}

impl Fun {
    /// When one change brings up several comments at once, the highest one shows.
    fn priority(self) -> u8 {
        match self {
            Fun::Late | Fun::Twin => 0,
            Fun::Big => 1,
            Fun::Heavy => 2,
            Fun::Huge => 3,
        }
    }
}

/// A slot for fun comments: it shows the one that came up last (of several at once, the one
/// with the highest priority). A comment comes up
/// when it starts to apply or when what it mentions changes (another twin, another total),
/// and then picks a fresh phrasing.
#[derive(Default)]
pub struct FunSlot {
    /// What applies now, oldest first: the comment, what it mentions, its phrasing.
    notes: Vec<(Fun, String, i32)>,
}

impl FunSlot {
    /// `now` lists the comments that apply now with what they mention; `phrasing` picks a
    /// new phrasing for a comment that just came up.
    pub fn update(&mut self, now: &[(Fun, String)], mut phrasing: impl FnMut(Fun) -> i32) {
        self.notes.retain(|(kind, value, _)| now.iter().any(|(k, v)| k == kind && v == value));
        let mut now: Vec<_> = now.iter().collect();
        now.sort_by_key(|(kind, _)| kind.priority());
        for (kind, value) in now {
            if !self.notes.iter().any(|(k, _, _)| k == kind) {
                self.notes.push((*kind, value.clone(), phrasing(*kind)));
            }
        }
    }

    /// The comment to show: (kind, what it mentions, phrasing).
    pub fn shown(&self) -> Option<&(Fun, String, i32)> {
        self.notes.last()
    }

    pub fn clear(&mut self) {
        self.notes.clear();
    }
}

/// The credit hours typed for this course (Arabic digits too), 0 when empty or unreadable.
pub fn course_hours(units: &str) -> u32 {
    digits_to_ascii(units.trim()).parse::<u32>().unwrap_or(0)
}

/// Everything the student can change in the editor, as one comparable string, so the editor
/// knows whether anything changed since it opened (a click outside then asks before closing).
pub fn fingerprint<'a>(fields: &DraftFields, meetings: impl IntoIterator<Item = &'a DraftMeeting>) -> String {
    let meetings: Vec<_> = meetings.into_iter().collect();
    let mut names: Vec<&(String, String)> = fields.other_names.iter().filter(|(_, n)| !n.trim().is_empty()).collect();
    names.sort();
    let custom = if fields.reminder_mode == 1 { fields.reminder_custom.trim() } else { "" };
    format!(
        "{}|{}|{}|{:?}|{:?}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{:?}|{:?}",
        fields.code.trim(),
        fields.name.trim(),
        if fields.hue.is_some() { 99 } else { fields.color },
        fields.hue,
        fields.emoji,
        fields.crn.trim(),
        fields.section.trim(),
        course_hours(&fields.units),
        fields.instructor.trim(),
        fields.online,
        fields.link.trim(),
        fields.reminder_mode,
        custom,
        fields.attendance_mode,
        fields.attendance_percent,
        fields.attendance_count,
        fields.already_missed,
        names,
        meetings,
    )
}

/// The semester's credit hours with `units` (as typed in the editor) in place of the course
/// being edited (`index`; `None` for a new course). Hidden courses count, like the sidebar total.
pub fn total_with(schedule: &Schedule, index: Option<usize>, units: &str) -> u32 {
    let others: u32 = schedule
        .courses
        .iter()
        .enumerate()
        .filter(|(i, _)| Some(*i) != index)
        .filter_map(|(_, c)| c.units)
        .map(u32::from)
        .sum();
    others + course_hours(units)
}

/// The code of another course in the same semester that already uses `code`,
/// skipping the course being edited (`#7` friendly non-blocking note).
pub fn code_twin(schedule: &Schedule, index: Option<usize>, code: &str) -> Option<String> {
    let code = code.trim();
    if code.is_empty() {
        return None;
    }
    schedule
        .courses
        .iter()
        .enumerate()
        .find(|(i, c)| Some(*i) != index && c.code.eq_ignore_ascii_case(code))
        .map(|(_, c)| c.code.clone())
}

/// The code of another course that already wears this colour (or one that looks the same),
/// skipping the course being edited.
pub fn color_twin(schedule: &Schedule, index: Option<usize>, color: CourseColor, hue: Option<u16>) -> Option<String> {
    schedule
        .courses
        .iter()
        .enumerate()
        .find(|(i, c)| Some(*i) != index && c.looks_like(color, hue))
        .map(|(_, c)| c.code.clone())
}

/// A color the schedule isn't using yet (so new courses look different), else the next in line.
pub fn unused_color(schedule: &Schedule) -> usize {
    CourseColor::ALL
        .iter()
        .skip(1) // gray is the fallback, not a first pick
        .position(|c| !schedule.courses.iter().any(|other| other.looks_like(*c, None)))
        .map_or(1 + schedule.courses.len() % (CourseColor::ALL.len() - 1), |i| i + 1)
}

/// "30, 10" → [30, 10] (largest first, no repeats). Accepts Arabic digits and commas.
/// `None` if empty or anything isn't a number from 1 to 1440 (a day).
/// The reminder chips in the editor: 5, 10 and 15 minutes plus any other time already chosen.
/// Returns (minutes, chosen), shortest first.
pub fn reminder_chips(custom: &str) -> Vec<(u16, bool)> {
    let chosen = parse_minutes(custom).unwrap_or_default();
    let mut all: Vec<u16> = [5, 10, 15].into_iter().chain(chosen.iter().copied()).collect();
    all.sort_unstable();
    all.dedup();
    all.into_iter().map(|m| (m, chosen.contains(&m))).collect()
}

/// Turns one reminder time on or off (`on = None` toggles) and writes the list back, e.g. "30, 10".
pub fn set_reminder(custom: &str, minutes: u16, on: Option<bool>) -> String {
    let mut chosen = parse_minutes(custom).unwrap_or_default();
    let has = chosen.contains(&minutes);
    match on.unwrap_or(!has) {
        true if !has => chosen.push(minutes),
        false => chosen.retain(|m| *m != minutes),
        _ => {}
    }
    chosen.sort_unstable_by(|a, b| b.cmp(a));
    chosen.iter().map(u16::to_string).collect::<Vec<_>>().join(", ")
}

pub fn parse_minutes(text: &str) -> Option<Vec<u16>> {
    let text = digits_to_ascii(text);
    let mut out: Vec<u16> = text
        .split([',', '،', ' ', ';'])
        .filter(|p| !p.trim().is_empty())
        .map(|p| p.trim().parse::<u16>().ok().filter(|m| (1..=1440).contains(m)))
        .collect::<Option<_>>()?;
    out.sort_unstable_by(|a, b| b.cmp(a));
    out.dedup();
    (!out.is_empty()).then_some(out)
}

fn digits_to_ascii(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '٠'..='٩' => char::from(b'0' + (c as u32 - '٠' as u32) as u8),
            _ => c,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view::{WEEK_PRESETS, sample_for_week};
    use Weekday::*;

    fn meeting(start: &str) -> DraftMeeting {
        DraftMeeting {
            days: [false; 7],
            start: start.into(),
            end: String::new(),
            room: String::new(),
            link: String::new(),
            online: false,
            was: None,
            gone: false,
        }
    }

    #[test]
    fn late_night_classes() {
        let at = |s: &[&str]| late_start(s.iter().map(|t| meeting(t)).collect::<Vec<_>>().iter()).map(|t| t.minutes());
        assert_eq!(at(&["08:00", "19:59"]), None);
        assert_eq!(at(&["08:00", "20:00"]), Some(20 * 60));
        assert_eq!(at(&["23:30"]), Some(23 * 60 + 30));
        assert_eq!(at(&["03:59"]), Some(3 * 60 + 59));
        assert_eq!(at(&["04:00"]), None);
        assert_eq!(at(&["", "9:30 PM"]), Some(21 * 60 + 30));
    }

    #[test]
    fn fun_slot_shows_the_latest() {
        let mut slot = FunSlot::default();
        let mut n = 0;
        let mut pick = |_| {
            n += 1;
            n
        };
        slot.update(&[(Fun::Twin, "CS 201".into())], &mut pick);
        assert_eq!(slot.shown().map(|s| (s.0, s.2)), Some((Fun::Twin, 1)));
        // A second comment comes up: it takes the slot.
        slot.update(&[(Fun::Twin, "CS 201".into()), (Fun::Big, "4".into())], &mut pick);
        assert_eq!(slot.shown().map(|s| (s.0, s.2)), Some((Fun::Big, 2)));
        // The twin changes: it comes up again, with a new phrasing.
        slot.update(&[(Fun::Twin, "MATH 202".into()), (Fun::Big, "4".into())], &mut pick);
        assert_eq!(slot.shown().map(|s| (s.0, s.1.as_str(), s.2)), Some((Fun::Twin, "MATH 202", 3)));
        // Nothing new: nothing changes.
        slot.update(&[(Fun::Twin, "MATH 202".into()), (Fun::Big, "4".into())], &mut pick);
        assert_eq!(slot.shown().map(|s| s.2), Some(3));
        // The latest goes away: the one before it shows again (same phrasing as before).
        slot.update(&[(Fun::Big, "4".into())], &mut pick);
        assert_eq!(slot.shown().map(|s| (s.0, s.2)), Some((Fun::Big, 2)));
        // It goes and comes back: a new phrasing.
        slot.update(&[], &mut pick);
        assert!(slot.shown().is_none());
        slot.update(&[(Fun::Big, "4".into())], &mut pick);
        assert_eq!(slot.shown().map(|s| s.2), Some(4));
    }

    #[test]
    fn several_comments_at_once_show_the_most_important() {
        let all = [(Fun::Huge, "6".to_owned()), (Fun::Heavy, "24".to_owned()), (Fun::Late, "8:00 PM".to_owned())];
        let mut slot = FunSlot::default();
        slot.update(&all, |_| 0);
        assert_eq!(slot.shown().map(|s| s.0), Some(Fun::Huge));
        slot.clear();
        slot.update(&all[1..], |_| 0);
        assert_eq!(slot.shown().map(|s| s.0), Some(Fun::Heavy));
        // Coming up later still beats a higher priority.
        slot.update(&[(Fun::Heavy, "24".into()), (Fun::Late, "9:00 PM".into())], |_| 0);
        assert_eq!(slot.shown().map(|s| s.0), Some(Fun::Late));
    }

    #[test]
    fn hours_typed_in_any_digits() {
        assert_eq!(course_hours(" 4 "), 4);
        assert_eq!(course_hours("٤"), 4);
        assert_eq!(course_hours(""), 0);
        assert_eq!(course_hours("three"), 0);
    }

    #[test]
    fn fingerprint_notices_real_changes_only() {
        let fields = DraftFields {
            code: "CS 201".into(),
            name: "Data Structures".into(),
            units: "3".into(),
            other_names: vec![("en".into(), String::new()), ("ar".into(), "هياكل".into())],
            ..Default::default()
        };
        let meetings = vec![DraftMeeting::default()];
        let base = fingerprint(&fields, &meetings);
        // Spaces, the order of the other names and empty names don't count.
        let same = DraftFields {
            code: " CS 201 ".into(),
            units: "٣".into(),
            other_names: vec![("ar".into(), "هياكل".into()), ("id".into(), " ".into())],
            ..fields.clone()
        };
        assert_eq!(fingerprint(&same, &meetings), base);
        // A custom reminder text only counts in custom mode.
        let hidden_text = DraftFields { reminder_custom: "30".into(), ..fields.clone() };
        assert_eq!(fingerprint(&hidden_text, &meetings), base);
        // Real changes do.
        assert_ne!(fingerprint(&DraftFields { name: "Algorithms".into(), ..fields.clone() }, &meetings), base);
        assert_ne!(fingerprint(&DraftFields { emoji: Some("📚".into()), ..fields.clone() }, &meetings), base);
        let moved = vec![DraftMeeting { room: "Lab 3".into(), ..Default::default() }];
        assert_ne!(fingerprint(&fields, &moved), base);
    }

    fn fmt() -> Format {
        Format::new("en", None, false)
    }

    #[test]
    fn editing_a_course_keeps_its_links() {
        let fmt = &Format::new("en", None, false);
        let mut course = crate::view::sample_for_week(crate::view::WEEK_PRESETS[0]).courses[0].clone();
        course.link = Some("https://zoom.us/j/1".into());
        course.meetings[0].link = Some("https://meet.google.com/abc".into());
        let (draft, mut fields) = Draft::edit_course(0, &course, fmt);
        fields.name = "New name".into();
        let saved = draft.build(&fields, "en", crate::view::WEEK_PRESETS[0]).unwrap();
        assert_eq!((&saved.link, &saved.meetings[0].link), (&course.link, &course.meetings[0].link));
        // What isn't a link is pointed out; without https it's completed.
        fields.link = "room 5".into();
        assert_eq!(draft.build(&fields, "en", crate::view::WEEK_PRESETS[0]), Err(EditorProblem::BadLink));
        fields.link = "teams.microsoft.com/l/1".into();
        let saved = draft.build(&fields, "en", crate::view::WEEK_PRESETS[0]).unwrap();
        assert_eq!(saved.link.as_deref(), Some("https://teams.microsoft.com/l/1"));
    }

    fn fields(code: &str, name: &str) -> DraftFields {
        DraftFields { code: code.into(), name: name.into(), color: 2, ..Default::default() }
    }

    fn week() -> Vec<Weekday> {
        vec![Sun, Mon, Tue, Wed, Thu]
    }

    /// A new course with a class on that day, maybe from that time.
    fn new_on(day: Option<Weekday>, start: Option<TimeOfDay>) -> Draft {
        let mut d = Draft::new_course();
        if let Some(day) = day {
            d.meetings[0].days[day.index()] = true;
        }
        if let Some(start) = start {
            d.meetings[0].start = fmt().time(start.minutes().into());
            d.meetings[0].end = fmt().time((start.minutes() + 50).into());
        }
        d
    }

    #[test]
    fn online_and_links() {
        let mut d = new_on(Some(Mon), TimeOfDay::new(10, 0));
        let mut f = fields("CS 1", "Intro");
        f.link = " teams.microsoft.com/l/meetup-join/1 ".into();
        let c = d.build(&f, "en", &week()).unwrap();
        assert_eq!(c.link.as_deref(), Some("https://teams.microsoft.com/l/meetup-join/1"));
        assert!(!c.online);
        // One class time can be online with a link of its own.
        d.meetings[0].online = true;
        d.meetings[0].link = "https://zoom.us/j/5".into();
        let c = d.build(&f, "en", &week()).unwrap();
        assert!(c.meetings[0].online);
        assert_eq!(c.meetings[0].link.as_deref(), Some("https://zoom.us/j/5"));
        let (back, mut fields) = Draft::edit_course(0, &c, &fmt());
        fields.name = "Intro".into();
        assert_eq!((back.meetings[0].online, back.meetings[0].link.as_str()), (true, "https://zoom.us/j/5"));
        assert_eq!(back.build(&fields, "en", &week()).unwrap(), c);
        // Only web addresses.
        d.meetings[0].link = "file:///C:/Windows/notepad.exe".into();
        assert_eq!(d.build(&f, "en", &week()).unwrap_err(), EditorProblem::BadLink);
        d.meetings[0].link.clear();
        f.link = "my link".into();
        assert_eq!(d.build(&f, "en", &week()).unwrap_err(), EditorProblem::BadLink);
    }

    #[test]
    fn builds_a_new_course() {
        let mut d = new_on(Some(Mon), Some(TimeOfDay::new(10, 0).unwrap()));
        assert_eq!((d.meetings[0].start.as_str(), d.meetings[0].end.as_str()), ("10:00 AM", "10:50 AM"));
        d.meetings[0].room = " Lab 2 ".into();
        let mut f = fields(" CS 1 ", "Intro");
        f.units = "٣".into();
        let c = d.build(&f, "en", &week()).unwrap();
        assert_eq!(c.code, "CS 1");
        assert_eq!(c.units, Some(3));
        assert_eq!(c.color, CourseColor::Aqua);
        assert_eq!(c.meetings[0].days, vec![Mon]);
        assert_eq!(c.meetings[0].room.as_deref(), Some("Lab 2"));
    }

    #[test]
    fn reports_the_first_problem() {
        let d = Draft::new_course();
        assert_eq!(d.build(&fields("", "x"), "en", &week()).unwrap_err(), EditorProblem::MissingCode);
        assert_eq!(d.build(&fields("A", " "), "en", &week()).unwrap_err(), EditorProblem::MissingName);
        assert_eq!(d.build(&fields("A", "B"), "en", &week()).unwrap_err(), EditorProblem::NoDays);

        let mut d = new_on(Some(Sun), None);
        d.meetings[0].start = "9".into();
        d.meetings[0].end = "nine".into();
        assert_eq!(d.build(&fields("A", "B"), "en", &week()).unwrap_err(), EditorProblem::BadTime);
        d.meetings[0].end = "9:00".into();
        assert_eq!(d.build(&fields("A", "B"), "en", &week()).unwrap_err(), EditorProblem::EndBeforeStart);
        assert!(!d.meetings[0].view().next_day);
        // Earlier than the start: the next day.
        d.meetings[0].end = "8:00".into();
        assert!(d.meetings[0].view().next_day);
        assert!(d.build(&fields("A", "B"), "en", &week()).is_ok());
        d.meetings[0].end = "10".into();
        let mut f = fields("A", "B");
        f.units = "three".into();
        assert_eq!(d.build(&f, "en", &week()).unwrap_err(), EditorProblem::BadUnits);
    }

    #[test]
    fn editing_keeps_other_languages_and_round_trips() {
        let schedule = crate::view::sample_for_week(&week());
        let (draft, mut f) = Draft::edit_course(0, &schedule.courses[0], &fmt());
        f.name = "Data Structures I".into();
        let c = draft.build(&f, "en", &week()).unwrap();
        assert_eq!(c.name.get("en"), "Data Structures I");
        assert_eq!(c.name.get("ar"), "هياكل البيانات");
        assert_eq!(c.meetings, schedule.courses[0].meetings);
        assert_eq!(c.instructor, schedule.courses[0].instructor);
    }

    #[test]
    fn finds_clashes_while_typing() {
        let schedule = crate::view::sample_for_week(&week());
        let mut d = new_on(Some(Sun), Some(TimeOfDay::new(8, 30).unwrap()));
        let (other, day, _, count) = d.clashes(&schedule).unwrap();
        assert_eq!((schedule.courses[other].code.as_str(), day, count), ("CS 201", Sun, 2)); // CS 201 and MATH 202
        d.meetings[0].start = "17:00".into();
        d.meetings[0].end = "18:00".into();
        assert!(d.clashes(&schedule).is_none());
    }

    #[test]
    fn reads_reminder_minutes() {
        assert_eq!(parse_minutes("10, 30"), Some(vec![30, 10]));
        assert_eq!(parse_minutes("١٥ ، ٥"), Some(vec![15, 5]));
        assert_eq!(parse_minutes("5 5"), Some(vec![5]));
        assert_eq!(parse_minutes(""), None);
        assert_eq!(parse_minutes("0"), None);
        assert_eq!(parse_minutes("ten"), None);
    }

    #[test]
    fn reminder_choice_round_trips() {
        let d = new_on(Some(Sun), Some(TimeOfDay::new(9, 0).unwrap()));
        let mut f = fields("A", "B");
        assert_eq!(d.build(&f, "en", &week()).unwrap().reminders, None);
        f.reminder_mode = 2;
        assert_eq!(d.build(&f, "en", &week()).unwrap().reminders, Some(vec![]));
        f.reminder_mode = 1;
        f.reminder_custom = "5, 20".into();
        let c = d.build(&f, "en", &week()).unwrap();
        assert_eq!(c.reminders, Some(vec![20, 5]));
        let (_, back) = Draft::edit_course(0, &c, &fmt());
        assert_eq!((back.reminder_mode, back.reminder_custom.as_str()), (1, "20, 5"));
        f.reminder_custom = "soon".into();
        assert_eq!(d.build(&f, "en", &week()).unwrap_err(), EditorProblem::BadReminders);
    }

    #[test]
    fn picks_an_unused_color() {
        let schedule = crate::view::sample_for_week(&week());
        // The sample uses violet, blue, orange, aqua, magenta, green and yellow.
        assert_eq!(CourseColor::ALL[unused_color(&schedule)], CourseColor::Red);
    }

    #[test]
    fn reminder_chips_toggle() {
        assert_eq!(reminder_chips(""), vec![(5, false), (10, false), (15, false)]);
        let s = set_reminder("", 10, None);
        assert_eq!(s, "10");
        let s = set_reminder(&s, 45, Some(true));
        assert_eq!(s, "45, 10");
        assert_eq!(reminder_chips(&s), vec![(5, false), (10, true), (15, false), (45, true)]);
        assert_eq!(set_reminder(&s, 10, None), "45");
        assert_eq!(set_reminder("45", 45, Some(true)), "45");
    }

    #[test]
    fn other_names_are_kept() {
        let (mut d, mut f) = (new_on(Some(Mon), None), fields("CS 1", "Data Structures"));
        d.meetings[0].start = "10:00".into();
        d.meetings[0].end = "10:50".into();
        f.other_names = vec![("ar".into(), "هياكل".into()), ("id".into(), String::new())];
        let c = d.build(&f, "en", &week()).unwrap();
        assert_eq!((c.name.get("ar"), c.name.get("id")), ("هياكل", f.name.as_str()));
    }

    #[test]
    fn heavy_semester_total() {
        let schedule = crate::view::sample_for_week(&[Sun, Mon, Tue, Wed, Thu]);
        let all: u32 = schedule.courses.iter().filter_map(|c| c.units).map(u32::from).sum();
        assert_eq!(total_with(&schedule, None, "3"), all + 3);
        assert_eq!(total_with(&schedule, None, ""), all);
        let first = u32::from(schedule.courses[0].units.unwrap_or(0));
        assert_eq!(total_with(&schedule, Some(0), "٥"), all - first + 5);
    }

    #[test]
    fn colour_twins() {
        let schedule = crate::view::sample_for_week(&[Sun, Mon, Tue, Wed, Thu]);
        let c0 = &schedule.courses[0];
        // Picking the first course's colour for a new course finds it…
        assert_eq!(color_twin(&schedule, None, c0.color, c0.hue).as_deref(), Some(c0.code.as_str()));
        // …but not when editing that course itself (unless another one shares it).
        let others_share = schedule.courses.iter().skip(1).any(|c| c.looks_like(c0.color, c0.hue));
        assert_eq!(color_twin(&schedule, Some(0), c0.color, c0.hue).is_some(), others_share);
        // A custom hue right next to a preset counts too.
        let near = c0.color.hue().map(|h| (h + 5) % 360);
        assert!(color_twin(&schedule, None, CourseColor::Gray, near).is_some());
    }

    #[test]
    fn the_edited_course_is_found_again() {
        let fmt = Format::new("en", None, false);
        let mut s = sample_for_week(WEEK_PRESETS[0]);
        let (draft, _) = Draft::edit_course(2, &s.courses[2], &fmt);
        assert_eq!(draft.place(&s), Some(2));
        // Another one was deleted: it stands earlier.
        s.courses.remove(0);
        assert_eq!(draft.place(&s), Some(1));
        // Two exactly alike: the one that was opened.
        let copy = s.courses[1].clone();
        s.courses.insert(0, copy);
        assert_eq!(draft.place(&s), Some(2));
        // Gone, or never there.
        s.courses.retain(|c| Some(c) != draft.original.as_ref());
        assert_eq!(draft.place(&s), None);
        assert_eq!(Draft::new_course().place(&s), None);
    }

    #[test]
    fn rows_know_where_their_classes_went() {
        let fmt = Format::new("en", None, false);
        let mut course = sample_for_week(WEEK_PRESETS[0]).courses[0].clone();
        let t = |s: &str| s.parse::<TimeOfDay>().unwrap();
        let on = |days: &[Weekday], start: &str, end: &str| Meeting {
            days: days.to_vec(),
            start: t(start),
            end: t(end),
            ..course.meetings[0].clone()
        };
        course.meetings = vec![on(&[Mon, Wed], "09:00", "09:50"), on(&[Wed], "11:00", "11:50")];
        let (mut draft, _) = Draft::edit_course(0, &course, &fmt);
        // Both two hours later, Monday not any more, and a new row at the old time.
        (draft.meetings[0].start, draft.meetings[0].end) = ("11:00".into(), "11:50".into());
        (draft.meetings[1].start, draft.meetings[1].end) = ("13:00".into(), "13:50".into());
        draft.meetings[0].days[Mon.index()] = false;
        draft.meetings.push(DraftMeeting { was: None, ..draft.meetings[0].clone() });
        let moves = [("09:00", "11:00"), ("11:00", "13:00")].map(|(a, b)| ClassMove { day: Wed, from: t(a), to: t(b) });
        assert_eq!(draft.moves(), moves);
        assert_eq!(Draft::new_course().moves(), []);
    }

    #[test]
    fn a_removed_class_time_counts_for_nothing_while_its_row_folds_away() {
        let schedule = sample_for_week(WEEK_PRESETS[0]);
        let fmt = dili_i18n::Format::new("en", Some(true), false);
        let (mut draft, mut fields) = Draft::edit_course(0, &schedule.courses[0], &fmt);
        fields.name = "Data Structures".into();
        let baseline = fingerprint(&fields, draft.kept());
        draft.meetings.push(DraftMeeting { days: [true; 7], end: "22:00".into(), ..meeting("21:00") });
        let row = draft.meetings.len() - 1;
        assert!(draft.drop_meeting(row));
        assert!(!draft.drop_meeting(row), "a second click");
        assert!(draft.meetings[row].view().leaving);
        assert_eq!(fingerprint(&fields, draft.kept()), baseline);
        assert_eq!(late_start(draft.kept()), None);
        let saved = draft.build(&fields, "en", &schedule.week).unwrap();
        assert_eq!(saved.meetings, schedule.courses[0].meetings);
        // The last one stays.
        for row in 0..row {
            draft.drop_meeting(row);
        }
        assert_eq!(draft.kept().count(), 1);
    }
}
