//! Dili Schedule core: the data model and the schedule rules.
//!
//! Nothing here knows about the UI, files or Windows, so every rule can be
//! unit-tested on its own. The app passes "now" in; this crate never reads a clock.

#![forbid(unsafe_code)]

mod code;
mod edit;
mod event;
mod model;
mod reminders;
mod schedule;
mod time;

pub use code::{CodeParts, MAX_CODE_DIGITS, MAX_CODE_LETTERS};
pub use edit::CourseProblem;
pub use event::{DueEvent, Event, EventKind, EventLead, due_events};
pub use model::{
    Cancelled, Course, CourseColor, LocalizedText, Meeting, SIMILAR_HUE, Schedule, Semester, Semesters, hue_distance,
};
pub use reminders::{DueReminder, due_reminders};
pub use schedule::{
    Block, Clash, DAY, DayOff, Status, clashes, days_after, days_between, hour_range, hour_range_of, status, weekday_of,
};
pub use time::{TimeOfDay, Weekday};

/// Problems found when checking a schedule.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ScheduleError {
    #[error("{course}: class ends ({end}) when it starts ({start})")]
    EndBeforeStart { course: String, start: TimeOfDay, end: TimeOfDay },
    #[error("{course}: meets on {day}, which is not one of the week's days")]
    DayNotInWeek { course: String, day: Weekday },
    #[error("{course}: a meeting has no days")]
    NoDays { course: String },
}
