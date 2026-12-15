use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::{ScheduleError, TimeOfDay, Weekday};

/// The whole weekly timetable.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Schedule {
    /// Days shown as columns, in order (for example Sun–Thu or Mon–Fri).
    pub week: Vec<Weekday>,
    #[serde(default)]
    pub courses: Vec<Course>,
}

impl Default for Schedule {
    fn default() -> Self {
        Schedule {
            week: vec![Weekday::Sun, Weekday::Mon, Weekday::Tue, Weekday::Wed, Weekday::Thu],
            courses: Vec::new(),
        }
    }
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
                if m.end <= m.start {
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
    #[serde(default)]
    pub meetings: Vec<Meeting>,
}

/// One weekly time slot, repeated on each of `days`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Meeting {
    pub days: Vec<Weekday>,
    pub start: TimeOfDay,
    pub end: TimeOfDay,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub room: Option<String>,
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
    fn validation_finds_problems() {
        let mut s = Schedule::default();
        s.courses.push(Course {
            code: "X 1".into(),
            name: "X".into(),
            color: CourseColor::Gray,
            crn: None,
            section: None,
            units: None,
            instructor: None,
            meetings: vec![Meeting {
                days: vec![Weekday::Fri],
                start: "10:00".parse().unwrap(),
                end: "09:00".parse().unwrap(),
                room: None,
            }],
        });
        assert_eq!(s.validate().len(), 2);
    }
}
