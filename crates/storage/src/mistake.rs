//! Finds the line of a file that's wrong.

use dili_core::{AttendanceRecord, Cancelled, Course, Event, Plan, Schedule, Todo, Weekday};
use jiff::civil::Date;
use serde::{Deserialize, de::IgnoredAny};

/// A mistake in a file that was edited by hand.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mistake {
    /// Counting from 1, and what's written there. `None` when it isn't about one line.
    pub line: Option<(usize, String)>,
    /// The parser's own words (in English).
    pub detail: String,
}

/// The schedule file once more, spelled out. `Semester` and the file itself are read as "this
/// field, plus everything in there", and then the parser forgets where it was: asked for a wrong
/// time, it only names the semester's first line.
#[derive(Deserialize)]
struct FileForm {
    #[serde(rename = "active")]
    _active: Option<usize>,
    #[serde(rename = "semesters")]
    _semesters: Vec<SemesterForm>,
    #[serde(rename = "plans")]
    _plans: Option<Vec<Plan>>,
    #[serde(rename = "todos")]
    _todos: Option<Vec<Todo>>,
}

#[derive(Deserialize)]
struct SemesterForm {
    #[serde(rename = "name")]
    _name: String,
    #[serde(rename = "week")]
    _week: Vec<Weekday>,
    #[serde(rename = "starts")]
    _starts: Option<Date>,
    #[serde(rename = "ends")]
    _ends: Option<Date>,
    #[serde(rename = "courses")]
    _courses: Option<Vec<Course>>,
    #[serde(rename = "cancelled")]
    _cancelled: Option<Vec<Cancelled>>,
    #[serde(rename = "switched")]
    _switched: Option<Vec<Cancelled>>,
    #[serde(rename = "events")]
    _events: Option<Vec<Event>>,
    #[serde(rename = "attendance_since")]
    _attendance_since: Option<Date>,
    #[serde(rename = "attendance")]
    _attendance: Option<Vec<AttendanceRecord>>,
}

impl Mistake {
    pub(crate) fn new(text: &str, error: &toml::de::Error) -> Mistake {
        let line = error.span().map(|span| {
            let start = text.floor_char_boundary(span.start.min(text.len()));
            let number = text[..start].matches('\n').count();
            (number + 1, text.lines().nth(number).unwrap_or_default().trim().to_owned())
        });
        // An empty line says nothing, and neither does the end of the file.
        Mistake { line: line.filter(|(_, written)| !written.is_empty()), detail: error.message().trim().to_owned() }
    }

    /// The same for the schedule file, looking closer.
    pub(crate) fn in_schedule(text: &str, version: u32, error: &toml::de::Error) -> Mistake {
        // Not even TOML: nothing to look closer at.
        if let Err(e) = toml::from_str::<IgnoredAny>(text) {
            return Mistake::new(text, &e);
        }
        let closer =
            if version < 2 { toml::from_str::<Schedule>(text).err() } else { toml::from_str::<FileForm>(text).err() };
        Mistake::new(text, closer.as_ref().unwrap_or(error))
    }
}
