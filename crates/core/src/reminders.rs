//! Which "class soon" reminders are due right now.

use jiff::civil::Date;

use crate::{Block, DAY, Schedule, TimeOfDay, days_after};

/// A class that should be announced now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DueReminder {
    pub block: Block,
    /// The day it starts: today, or tomorrow for a class just after midnight.
    pub date: Date,
    /// The reminder setting that made it due (minutes before class).
    pub lead: u16,
    /// Minutes until the class starts (0 = starting now).
    pub minutes_to_start: u16,
}

/// Classes that start within one of their reminder lead times.
///
/// A course uses its own `reminders` if set, otherwise `defaults`. When several
/// lead times of one class are due at once (e.g. the app was just opened), only
/// the closest one is returned, so the student gets one notification, not three.
pub fn due_reminders(schedule: &Schedule, today: Date, now: TimeOfDay, defaults: &[u16]) -> Vec<DueReminder> {
    let tomorrow = days_after(today, 1);
    let on = |date: Date, ahead: u16| schedule.classes_on(date).into_iter().map(move |b| (b, date, ahead));
    on(today, 0)
        .filter(|(b, ..)| b.start >= now)
        .chain(on(tomorrow, DAY))
        .filter_map(|(block, date, ahead)| {
            let course = &schedule.courses[block.course];
            let leads = course.reminders.as_deref().unwrap_or(defaults);
            let minutes_to_start = block.start.minutes() + ahead - now.minutes();
            let lead = leads.iter().copied().filter(|&lead| lead > 0 && minutes_to_start <= lead).min()?;
            Some(DueReminder { block, date, lead, minutes_to_start })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Course, CourseColor, Meeting, Weekday};
    use Weekday::*;

    fn t(s: &str) -> TimeOfDay {
        s.parse().unwrap()
    }

    fn course(code: &str, start: &str, reminders: Option<Vec<u16>>) -> Course {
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
            reminders,
            hidden: None,
            hue: None,
            emoji: None,
            attendance_limit: None,
            already_missed: 0,
            meetings: vec![Meeting {
                days: vec![Sun, Tue],
                start: t(start),
                end: t("23:00"),
                room: None,
                link: None,
                online: false,
            }],
        }
    }

    fn schedule() -> Schedule {
        Schedule {
            week: vec![Sun, Mon, Tue, Wed, Thu],
            courses: vec![
                course("A", "10:00", None),
                course("B", "11:00", Some(vec![30])),
                course("C", "10:05", Some(vec![])),
            ],
            ..Default::default()
        }
    }

    fn on(day: i8) -> Date {
        jiff::civil::date(2026, 12, day) // the 13th is a Sunday
    }

    fn due(now: &str, defaults: &[u16]) -> Vec<(String, u16, u16)> {
        let s = schedule();
        due_reminders(&s, on(13), t(now), defaults)
            .into_iter()
            .map(|d| (s.courses[d.block.course].code.clone(), d.lead, d.minutes_to_start))
            .collect()
    }

    #[test]
    fn reminds_within_the_lead_time() {
        assert!(due("09:49", &[10]).is_empty());
        assert_eq!(due("09:50", &[10]), vec![("A".into(), 10, 10)]);
        assert_eq!(due("10:00", &[10]), vec![("A".into(), 10, 0)]);
        assert!(due("10:01", &[10]).is_empty(), "class already started");
    }

    #[test]
    fn course_settings_override_the_default() {
        // B reminds 30 min before; C never reminds.
        assert_eq!(due("10:30", &[10]), vec![("B".into(), 30, 30)]);
        assert!(due("10:04", &[60]).iter().all(|(code, ..)| code != "C"));
    }

    #[test]
    fn several_due_leads_give_one_reminder() {
        assert_eq!(due("09:55", &[30, 10, 5]), vec![("A".into(), 5, 5)]);
    }

    #[test]
    fn nothing_on_days_off() {
        assert!(due_reminders(&schedule(), on(18), t("09:55"), &[10]).is_empty());
        assert!(due_reminders(&schedule(), on(14), t("09:55"), &[10]).is_empty());
    }

    #[test]
    fn a_class_just_after_midnight_reminds_the_evening_before() {
        let mut s = schedule();
        s.courses = vec![course("N", "00:10", None)]; // Sunday and Tuesday
        s.courses[0].meetings[0].end = t("01:00");
        assert!(due_reminders(&s, on(14), t("23:59"), &[10]).is_empty());
        let due = due_reminders(&s, on(14), t("23:50"), &[30]);
        assert_eq!((due[0].minutes_to_start, due[0].date), (20, on(15)));
        assert!(due_reminders(&s, on(13), t("23:50"), &[30]).is_empty());
    }
}
