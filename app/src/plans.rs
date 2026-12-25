//! The plan editor's draft: a template or a plan being changed, and turning it into a
//! `dili_core::Plan` (or saying what's missing).

use dili_core::{CourseColor, Plan, PlanProblem as Problem, TimeOfDay, Weekday, days_after, weekday_of};
use jiff::civil::{Date, DateTime};

use crate::PlanProblem;

/// A template: its emoji, colour, usual time (minutes) and whether it's a weekly thing.
struct Template {
    emoji: &'static str,
    color: CourseColor,
    start: u16,
    end: u16,
    weekly: bool,
}

/// In the order of their numbers in the UI: outing, study, gym, work.
const TEMPLATES: [Template; 4] = [
    Template { emoji: "🍔", color: CourseColor::Magenta, start: 18 * 60, end: 21 * 60, weekly: false },
    Template { emoji: "📚", color: CourseColor::Blue, start: 18 * 60, end: 19 * 60 + 30, weekly: true },
    Template { emoji: "🏋️", color: CourseColor::Red, start: 17 * 60, end: 18 * 60 + 30, weekly: true },
    Template { emoji: "💼", color: CourseColor::Violet, start: 16 * 60, end: 20 * 60, weekly: true },
];

/// The reminder choices offered, in minutes.
pub const LEADS: [u16; 3] = [10, 30, 60];

#[derive(Debug, Clone, PartialEq)]
pub struct PlanDraft {
    /// The plan being edited, or `None` for a new one.
    pub index: Option<usize>,
    pub kind: Option<usize>,
    pub color: CourseColor,
    pub hue: Option<u16>,
    pub weekly: bool,
    pub days: [bool; 7],
    pub dates: Vec<Date>,
    pub start: TimeOfDay,
    pub end: TimeOfDay,
    pub leads: Vec<u16>,
    /// When the editor opened: nothing can be planned before it.
    pub now: DateTime,
    /// The start and length were chosen (by where it was double-clicked, or by hand), so a
    /// template doesn't change the start (or the length) any more.
    start_chosen: bool,
    length_chosen: bool,
    weekly_chosen: bool,
    original: Option<Plan>,
}

fn at(minutes: u16) -> TimeOfDay {
    TimeOfDay::from_minutes(minutes % dili_core::DAY).unwrap_or(TimeOfDay::MIDNIGHT)
}

impl PlanDraft {
    /// A new plan, on `date` at `start` when it was double-clicked there. `defaults`: the
    /// app's usual reminders.
    pub fn new(date: Option<Date>, start: Option<TimeOfDay>, defaults: &[u16], now: DateTime) -> PlanDraft {
        let mut days = [false; 7];
        // A day of the week that's already gone means the next one.
        let day = date.map(|d| if d < now.date() { days_after(d, 7) } else { d });
        if let Some(day) = day {
            days[weekday_of(day).index()] = true;
        }
        let from = start.unwrap_or(at(17 * 60));
        PlanDraft {
            index: None,
            kind: None,
            color: CourseColor::Gray,
            hue: None,
            weekly: true,
            days,
            dates: day.into_iter().collect(),
            start: from,
            end: at(from.minutes() + 60),
            leads: defaults.to_vec(),
            now,
            start_chosen: start.is_some(),
            length_chosen: false,
            weekly_chosen: false,
            original: None,
        }
    }

    pub fn edit(index: usize, plan: &Plan, defaults: &[u16], now: DateTime) -> PlanDraft {
        let mut days = [false; 7];
        plan.days.iter().for_each(|d| days[d.index()] = true);
        PlanDraft {
            index: Some(index),
            kind: None,
            color: plan.color,
            hue: plan.hue,
            weekly: plan.is_weekly(),
            days,
            dates: plan.dates.clone(),
            start: plan.start,
            end: plan.end,
            leads: plan.reminders.clone().unwrap_or_else(|| defaults.to_vec()),
            now,
            start_chosen: true,
            length_chosen: true,
            weekly_chosen: true,
            original: Some(plan.clone()),
        }
    }

    /// Fills in a template: its colour, and its usual time and rhythm unless they were chosen.
    /// Returns its emoji.
    pub fn pick(&mut self, kind: usize) -> Option<&'static str> {
        let t = TEMPLATES.get(kind)?;
        self.kind = Some(kind);
        (self.color, self.hue) = (t.color, None);
        if !self.start_chosen {
            self.start = at(t.start);
        }
        if !self.length_chosen {
            self.end = at(self.start.minutes() + t.end - t.start);
        }
        if !self.weekly_chosen {
            self.weekly = t.weekly;
        }
        Some(t.emoji)
    }

    pub fn set_weekly(&mut self, weekly: bool) {
        self.weekly = weekly;
        self.weekly_chosen = true;
    }

    /// Moving the start keeps the length; a chosen end sets it.
    pub fn set_time(&mut self, end: bool, minutes: u16) {
        if end {
            self.end = at(minutes);
            self.length_chosen = true;
        } else {
            let length = (self.end.minutes() + dili_core::DAY - self.start.minutes()) % dili_core::DAY;
            self.start = at(minutes);
            self.end = at(minutes + length);
            self.start_chosen = true;
        }
    }

    /// Adds a date, or takes it off again.
    pub fn toggle_date(&mut self, date: Date) {
        match self.dates.iter().position(|d| *d == date) {
            Some(i) => {
                self.dates.remove(i);
            }
            None => self.dates.push(date),
        }
        self.dates.sort();
    }

    pub fn toggle_lead(&mut self, minutes: u16) {
        match self.leads.iter().position(|m| *m == minutes) {
            Some(i) => {
                self.leads.remove(i);
            }
            None => self.leads.push(minutes),
        }
        self.leads.sort_unstable_by(|a, b| b.cmp(a));
    }

    /// Everything in the window, to notice changes. What was chosen on the other side of
    /// "Every week / Certain dates" counts too: it would be lost as well.
    pub fn fingerprint(&self, name: &str, place: &str, emoji: Option<&str>) -> String {
        let mut leads = self.leads.clone();
        leads.sort_unstable();
        format!(
            "{}|{}|{emoji:?}|{:?}|{:?}|{}|{:?}|{:?}|{:?}|{:?}|{leads:?}",
            name.trim(),
            place.trim(),
            // With a hue of its own, the preset doesn't show.
            self.hue.is_none().then_some(self.color),
            self.hue,
            self.weekly,
            self.days,
            self.dates,
            self.start,
            self.end,
        )
    }

    /// The plan as it is now, finished or not.
    pub fn plan(&self, name: &str, place: &str, emoji: Option<&str>, defaults: &[u16]) -> Plan {
        let text = |s: &str| Some(s.trim().to_owned()).filter(|s| !s.is_empty());
        let mut plan = Plan {
            name: name.trim().to_owned(),
            emoji: emoji.map(str::to_owned),
            // A hue also keeps the closest preset, like a course's.
            color: self.hue.map_or(self.color, CourseColor::closest),
            hue: self.hue,
            days: Weekday::ALL.into_iter().filter(|d| self.weekly && self.days[d.index()]).collect(),
            dates: if self.weekly { Vec::new() } else { self.dates.clone() },
            start: self.start,
            end: self.end,
            place: text(place),
            // The usual choice isn't written down, so it follows the setting.
            reminders: (self.leads != defaults).then(|| self.leads.clone()),
            skipped: self.original.as_ref().map(|p| p.skipped.clone()).unwrap_or_default(),
        };
        plan.skipped.retain(|d| plan.days.contains(&weekday_of(*d)));
        plan.tidy(self.now.date());
        plan
    }

    pub fn build(&self, name: &str, place: &str, emoji: Option<&str>, defaults: &[u16]) -> Result<Plan, PlanProblem> {
        let plan = self.plan(name, place, emoji, defaults);
        match plan.problems().first() {
            Some(Problem::MissingName) => return Err(PlanProblem::NoName),
            Some(Problem::NoDays) if self.weekly => return Err(PlanProblem::NoDays),
            Some(Problem::NoDays) => return Err(PlanProblem::NoDates),
            Some(Problem::EndNotAfterStart) => return Err(PlanProblem::NoLength),
            None => {}
        }
        // Only times it didn't already have can be in the past, so an old plan can be renamed.
        let had = |d: &Date| {
            self.original.as_ref().is_some_and(|p| (p.start, p.end) == (plan.start, plan.end) && p.dates.contains(d))
        };
        let gone = |d: &Date| {
            let end = days_after(*d, i64::from(plan.end_minutes() / dili_core::DAY));
            end.at(plan.end.hour() as i8, plan.end.minute() as i8, 0, 0) <= self.now
        };
        if plan.dates.iter().any(|d| gone(d) && !had(d)) {
            return Err(PlanProblem::Past);
        }
        Ok(plan)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(s: &str) -> TimeOfDay {
        s.parse().unwrap()
    }

    /// Tuesday 22 December 2026, 16:20.
    fn now() -> DateTime {
        jiff::civil::date(2026, 12, 22).at(16, 20, 0, 0)
    }

    fn on(day: i8) -> Date {
        jiff::civil::date(2026, 12, day)
    }

    #[test]
    fn only_real_changes_count() {
        let mut d = PlanDraft::new(Some(on(25)), None, &[30, 10], now());
        let base = d.fingerprint("Gym", "", None);
        assert_eq!(d.fingerprint("Gym ", " ", None), base);
        assert_ne!(d.fingerprint("Gym", "Main hall", None), base);
        d.toggle_lead(30);
        assert_ne!(d.fingerprint("Gym", "", None), base);
        d.toggle_lead(30);
        assert_eq!(d.fingerprint("Gym", "", None), base);
        d.set_time(true, 20 * 60);
        assert_ne!(d.fingerprint("Gym", "", None), base);
    }

    #[test]
    fn templates_fill_in_what_was_not_chosen() {
        let mut d = PlanDraft::new(None, None, &[10], now());
        assert_eq!(d.pick(2), Some("🏋️"));
        assert_eq!((d.start, d.end, d.weekly), (t("17:00"), t("18:30"), true));
        d.pick(0);
        assert_eq!((d.start, d.end, d.weekly), (t("18:00"), t("21:00"), false));
        // Double-clicked on Friday at 20:00: the time and the day stay, the length is the outing's.
        let mut d = PlanDraft::new(Some(on(25)), Some(t("20:00")), &[10], now());
        d.pick(0);
        assert_eq!((d.start, d.end), (t("20:00"), t("23:00")));
        assert_eq!((d.dates.clone(), d.days[5]), (vec![on(25)], true));
        d.set_time(true, 23 * 60);
        d.set_weekly(true);
        d.pick(1);
        assert_eq!((d.end, d.weekly), (t("23:00"), true));
        // Moving the start keeps the length.
        d.set_time(false, 21 * 60);
        assert_eq!((d.start, d.end), (t("21:00"), t("00:00")));
    }

    #[test]
    fn templates_match_the_pictures_in_the_window() {
        let slint = include_str!("../ui/plan.slint");
        let numbers: Vec<String> =
            TEMPLATES.iter().map(|t| crate::view::emoji_index(Some(t.emoji)).to_string()).collect();
        assert!(slint.contains(&format!("emoji: [{}][k]", numbers.join(", "))), "{numbers:?}");
    }

    #[test]
    fn a_day_that_is_gone_means_the_next_one() {
        // Double-clicked on this week's Sunday, two days ago.
        let d = PlanDraft::new(Some(on(20)), Some(t("18:00")), &[], now());
        assert_eq!((d.dates.clone(), d.days[0]), (vec![on(27)], true));
        assert!(d.build("Gym", "", None, &[]).unwrap().is_weekly());
    }

    #[test]
    fn says_what_is_missing() {
        let mut d = PlanDraft::new(None, None, &[10], now());
        assert_eq!(d.build(" ", "", None, &[10]), Err(PlanProblem::NoName));
        assert_eq!(d.build("Gym", "", None, &[10]), Err(PlanProblem::NoDays));
        d.set_weekly(false);
        assert_eq!(d.build("Gym", "", None, &[10]), Err(PlanProblem::NoDates));
        d.toggle_date(on(23));
        d.set_time(true, 17 * 60);
        assert_eq!(d.build("Gym", "", None, &[10]), Err(PlanProblem::NoLength));
        d.set_time(true, 18 * 60);
        let plan = d.build(" Gym ", " Fitness Time ", Some("🏋️"), &[10]).unwrap();
        assert_eq!((plan.name.as_str(), plan.place.as_deref(), plan.reminders), ("Gym", Some("Fitness Time"), None));
        d.toggle_lead(60);
        assert_eq!(d.build("Gym", "", None, &[10]).unwrap().reminders, Some(vec![60, 10]));
    }

    #[test]
    fn nothing_in_the_past_but_old_plans_can_be_renamed() {
        let mut d = PlanDraft::new(Some(on(22)), Some(t("14:00")), &[], now());
        d.set_weekly(false);
        assert_eq!(d.build("Nap", "", None, &[]), Err(PlanProblem::Past)); // 14:00–15:00
        d.set_time(true, 17 * 60); // still running
        let plan = d.build("Nap", "", None, &[]).unwrap();
        let later = on(24).at(9, 0, 0, 0);
        let mut old = PlanDraft::edit(0, &plan, &[], later);
        assert_eq!(old.build("Long nap", "", None, &[]).unwrap().name, "Long nap");
        old.set_time(false, 13 * 60);
        assert_eq!(old.build("Long nap", "", None, &[]), Err(PlanProblem::Past));
    }
}
