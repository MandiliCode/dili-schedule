//! Which "class soon" reminders are due right now.

use crate::{Block, Schedule, TimeOfDay, Weekday};

/// A class that should be announced now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DueReminder {
    pub block: Block,
    /// The reminder setting that made it due (minutes before class).
    pub lead: u16,
    /// Minutes until the class starts (0 = starting now).
    pub minutes_to_start: u16,
}

/// Classes today that start within one of their reminder lead times.
///
/// A course uses its own `reminders` if set, otherwise `defaults`. When several
/// lead times of one class are due at once (e.g. the app was just opened), only
/// the closest one is returned, so the student gets one notification, not three.
pub fn due_reminders(schedule: &Schedule, today: Weekday, now: TimeOfDay, defaults: &[u16]) -> Vec<DueReminder> {
    if !schedule.week.contains(&today) {
        return Vec::new();
    }
    schedule
        .blocks()
        .into_iter()
        .filter(|b| b.day == today && b.start >= now)
        .filter_map(|block| {
            let course = &schedule.courses[block.course];
            let leads = course.reminders.as_deref().unwrap_or(defaults);
            let minutes_to_start = block.start.minutes() - now.minutes();
            leads.iter().copied().filter(|&lead| lead > 0 && minutes_to_start <= lead).min().map(|lead| DueReminder {
                block,
                lead,
                minutes_to_start,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Course, CourseColor, Meeting};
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
            section: None,
            units: None,
            instructor: None,
            reminders,
            hidden: None,
            hue: None,
            emoji: None,
            meetings: vec![Meeting { days: vec![Sun, Tue], start: t(start), end: t("23:00"), room: None }],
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
            cancelled: Vec::new(),
        }
    }

    fn due(now: &str, defaults: &[u16]) -> Vec<(String, u16, u16)> {
        let s = schedule();
        due_reminders(&s, Sun, t(now), defaults)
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
        assert!(due_reminders(&schedule(), Fri, t("09:55"), &[10]).is_empty());
        assert!(due_reminders(&schedule(), Mon, t("09:55"), &[10]).is_empty());
    }
}
