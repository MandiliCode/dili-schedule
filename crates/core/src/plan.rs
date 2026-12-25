//! Plans: the student's own blocks for things other than classes (study, gym, work, outings),
//! every week or on chosen dates. They belong to the student, not to a semester, so they go on
//! during holidays and between semesters.

use jiff::civil::Date;
use serde::{Deserialize, Serialize};

use crate::{Block, CourseColor, DAY, LOOK_AHEAD, Schedule, TimeOfDay, Weekday, days_after, days_between, weekday_of};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Plan {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub emoji: Option<String>,
    #[serde(default)]
    pub color: CourseColor,
    /// A custom colour, like a course's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hue: Option<u16>,
    /// Every week on these days…
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub days: Vec<Weekday>,
    /// …or only on these dates.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dates: Vec<Date>,
    pub start: TimeOfDay,
    /// On the next day when it's earlier than `start`, like a class.
    pub end: TimeOfDay,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<String>,
    /// Minutes before it starts. `None` = the app's default; empty = no reminders.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reminders: Option<Vec<u16>>,
    /// Dates a weekly plan is called off.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skipped: Vec<Date>,
}

/// Something that stops a plan from being saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlanProblem {
    MissingName,
    /// Neither a day of the week nor a date.
    NoDays,
    EndNotAfterStart,
}

impl Plan {
    pub fn is_weekly(&self) -> bool {
        !self.days.is_empty()
    }

    /// Whether it's planned to start on `date` (called off or not).
    pub fn falls_on(&self, date: Date) -> bool {
        self.days.contains(&weekday_of(date)) || self.dates.contains(&date)
    }

    /// Whether it really starts on `date`.
    pub fn occurs_on(&self, date: Date) -> bool {
        self.falls_on(date) && !self.skipped.contains(&date)
    }

    /// The end in minutes since the midnight before it starts (see [`Block::end_minutes`]).
    pub fn end_minutes(&self) -> u16 {
        self.end.minutes() + if self.end < self.start { DAY } else { 0 }
    }

    /// Whether every date it had is over.
    pub fn is_past(&self, today: Date) -> bool {
        !self.is_weekly() && self.dates.iter().all(|&d| d < today)
    }

    pub fn problems(&self) -> Vec<PlanProblem> {
        let mut out = Vec::new();
        if self.name.trim().is_empty() {
            out.push(PlanProblem::MissingName);
        }
        if self.days.is_empty() && self.dates.is_empty() {
            out.push(PlanProblem::NoDays);
        }
        if self.end == self.start {
            out.push(PlanProblem::EndNotAfterStart);
        }
        out
    }

    /// Puts days and dates in order without repeats, and forgets called-off dates before `today`.
    pub fn tidy(&mut self, today: Date) {
        self.name = self.name.trim().to_owned();
        self.days.sort();
        self.days.dedup();
        self.dates.sort();
        self.dates.dedup();
        self.skipped.retain(|&d| d >= days_after(today, -7));
        self.skipped.sort();
        self.skipped.dedup();
    }

    /// Calls it off on one date, or brings it back. Returns whether it's called off now.
    pub fn toggle_skipped(&mut self, date: Date) -> bool {
        if let Some(i) = self.skipped.iter().position(|&d| d == date) {
            self.skipped.remove(i);
            return false;
        }
        self.skipped.push(date);
        true
    }
}

/// Moves one block of a plan (the one on `from`) to another date and/or time, for good: a
/// weekly plan's weekday, or one of its chosen dates. Its other days stay where they are, so
/// the plan can split in two; a part moved back joins the rest again. Returns false if nothing
/// changed. The moved part stays at `index`.
pub fn move_plan(plans: &mut Vec<Plan>, index: usize, from: Date, to: Date, start: TimeOfDay, end: TimeOfDay) -> bool {
    let Some(plan) = plans.get(index).filter(|p| p.falls_on(from) && start != end) else { return false };
    if from == to && (start, end) == (plan.start, plan.end) {
        return false;
    }
    let (mut moved, mut rest) = (plan.clone(), plan.clone());
    (moved.start, moved.end) = (start, end);
    if plan.is_weekly() {
        let (from, to) = (weekday_of(from), weekday_of(to));
        rest.days.retain(|&d| d != from);
        moved.days = vec![to];
        // A date it's called off belongs to its old weekday.
        moved.skipped.clear();
        rest.skipped.retain(|&d| weekday_of(d) != from);
    } else {
        rest.dates.retain(|&d| d != from);
        moved.dates = vec![to];
    }
    // Every part of the plan at the same time is one plan.
    let same = |a: &Plan, b: &Plan| {
        let bare = |p: &Plan| Plan { days: Vec::new(), dates: Vec::new(), skipped: Vec::new(), ..p.clone() };
        a.is_weekly() == b.is_weekly() && bare(a) == bare(b)
    };
    let join = |into: &mut Plan, part: &Plan| {
        into.days.extend(&part.days);
        into.dates.extend(&part.dates);
        into.skipped.extend(&part.skipped);
    };
    plans.remove(index);
    let has_rest = rest.is_weekly() || !rest.dates.is_empty();
    let mut others = std::mem::take(plans);
    let mut at = index;
    let mut i = 0;
    others.retain(|p| {
        let joins = same(p, &moved);
        if joins {
            join(&mut moved, p);
            at -= usize::from(i < index);
        }
        i += 1;
        !joins
    });
    if has_rest && same(&rest, &moved) {
        join(&mut moved, &rest);
    } else if has_rest {
        others.insert(at, rest);
    }
    for list in [&mut moved.dates, &mut moved.skipped] {
        list.sort();
        list.dedup();
    }
    moved.days.sort();
    moved.days.dedup();
    others.insert(at, moved);
    *plans = others;
    true
}

/// What a [`Happening`] is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum What {
    Class(Block),
    /// Index into the plans.
    Plan(usize),
}

/// A class or a plan on one date.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Happening {
    pub what: What,
    /// The day it starts.
    pub date: Date,
    pub start: TimeOfDay,
    /// Since the midnight before it starts; past 1440 when it ends on the next day.
    pub end_minutes: u16,
}

impl Happening {
    fn class(block: Block, date: Date) -> Happening {
        Happening { what: What::Class(block), date, start: block.start, end_minutes: block.end_minutes() }
    }

    fn plan(index: usize, plan: &Plan, date: Date) -> Happening {
        Happening { what: What::Plan(index), date, start: plan.start, end_minutes: plan.end_minutes() }
    }

    pub fn is_plan(&self) -> bool {
        matches!(self.what, What::Plan(_))
    }

    pub fn overlaps(&self, other: &Happening) -> bool {
        let shift = days_between(self.date, other.date) * i64::from(DAY);
        let (a0, a1) = (i64::from(self.start.minutes()), i64::from(self.end_minutes));
        let (b0, b1) = (i64::from(other.start.minutes()) + shift, i64::from(other.end_minutes) + shift);
        a0 < b1 && b0 < a1
    }
}

/// What is happening, classes and plans together (the plain [`crate::Status`] knows classes only).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outlook {
    /// No classes and no plans at all.
    Empty,
    Now {
        what: Happening,
        minutes_left: u16,
    },
    /// The next one starts `days_ahead` days from today (0 = later today).
    Next {
        what: Happening,
        days_ahead: u16,
    },
    /// Nothing ahead.
    Over,
}

/// Two things at the same time, at least one of them a plan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlanClash {
    pub plan: usize,
    pub with: What,
}

/// A plan to announce now, like [`crate::DueReminder`] for classes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DuePlan {
    pub plan: usize,
    pub date: Date,
    pub lead: u16,
    pub minutes_to_start: u16,
}

/// Classes and plans seen as one.
#[derive(Debug, Clone, Copy)]
pub struct Agenda<'a> {
    pub schedule: &'a Schedule,
    pub plans: &'a [Plan],
}

impl Agenda<'_> {
    /// Everything that really starts on `date`, by start time (a class before a plan).
    pub fn on(&self, date: Date) -> Vec<Happening> {
        let mut out: Vec<Happening> =
            self.schedule.classes_on(date).into_iter().map(|b| Happening::class(b, date)).collect();
        out.extend(self.plans_on(date));
        out.sort_by_key(|h| (h.start, h.is_plan(), h.end_minutes));
        out
    }

    fn plans_on(&self, date: Date) -> impl Iterator<Item = Happening> {
        let on_date = self.plans.iter().enumerate().filter(move |(_, p)| p.occurs_on(date));
        on_date.map(move |(i, p)| Happening::plan(i, p, date))
    }

    /// What's running now: a class wins over a plan, and today's over one that began yesterday.
    pub fn running(&self, date: Date, now: TimeOfDay) -> Option<Happening> {
        let yesterday = days_after(date, -1);
        let now = now.minutes();
        let today = self.on(date).into_iter().filter(|h| h.start.minutes() <= now && now < h.end_minutes);
        let late = self.on(yesterday).into_iter().filter(|h| now + DAY < h.end_minutes);
        today.chain(late).min_by_key(Happening::is_plan)
    }

    pub fn outlook(&self, date: Date, now: TimeOfDay) -> Outlook {
        if self.plans.is_empty() && self.schedule.blocks().is_empty() {
            return Outlook::Empty;
        }
        if let Some(what) = self.running(date, now) {
            let passed = now.minutes() + if what.date < date { DAY } else { 0 };
            return Outlook::Now { what, minutes_left: what.end_minutes - passed };
        }
        for days_ahead in 0..=LOOK_AHEAD {
            let mut on_day = self.on(days_after(date, days_ahead.into())).into_iter();
            if let Some(what) = on_day.find(|h| days_ahead > 0 || h.start > now) {
                return Outlook::Next { what, days_ahead };
            }
        }
        Outlook::Over
    }

    /// The weekdays the week starting on `week_start` shows: the study days, and any other day
    /// that has a plan that week.
    pub fn columns(&self, week_start: Date) -> Vec<Weekday> {
        (0..7)
            .map(|n| days_after(week_start, n))
            .filter(|&d| self.schedule.week.contains(&weekday_of(d)) || self.plans.iter().any(|p| p.falls_on(d)))
            .map(weekday_of)
            .collect()
    }

    /// Everything one plan overlaps from `today` on: classes, then other plans.
    pub fn clashes_of(&self, plan: usize, today: Date) -> Vec<PlanClash> {
        let Some(p) = self.plans.get(plan) else { return Vec::new() };
        let mut found: Vec<What> = Vec::new();
        let mut add = |what: What| {
            if !found.contains(&what) {
                found.push(what);
            }
        };
        // Weekly against weekly: the week as such, whatever holidays or cancellations it has.
        let semester_goes_on = self.schedule.ends.is_none_or(|e| today <= e);
        for mine in weekly_blocks(p) {
            if semester_goes_on {
                self.schedule.blocks().into_iter().filter(|b| mine.overlaps(b)).for_each(|b| add(What::Class(b)));
            }
            for (i, other) in self.plans.iter().enumerate().filter(|(i, _)| *i != plan) {
                if weekly_blocks(other).any(|b| mine.overlaps(&b)) {
                    add(What::Plan(i));
                }
            }
        }
        // Chosen dates: what's really on that day, the night before and the morning after.
        for &date in p.dates.iter().filter(|&&d| d >= today) {
            let mine = Happening::plan(plan, p, date);
            let near = (-1..=1).flat_map(|n| self.on(days_after(date, n)));
            near.filter(|h| h.what != What::Plan(plan) && mine.overlaps(h)).for_each(|h| add(h.what));
        }
        // A weekly plan against others' chosen dates.
        if p.is_weekly() {
            for (i, other) in self.plans.iter().enumerate().filter(|(i, _)| *i != plan) {
                for &date in other.dates.iter().filter(|&&d| d >= today) {
                    let theirs = Happening::plan(i, other, date);
                    let mut near = (-1..=1).map(|n| days_after(date, n)).filter(|&d| p.occurs_on(d));
                    if near.any(|d| Happening::plan(plan, p, d).overlaps(&theirs)) {
                        add(What::Plan(i));
                    }
                }
            }
        }
        found.sort_by_key(|w| match *w {
            What::Class(b) => (0, b.course, b.day.index(), b.start.minutes()),
            What::Plan(i) => (1, i, 0, 0),
        });
        found.into_iter().map(|with| PlanClash { plan, with }).collect()
    }

    /// Every overlap that has a plan in it.
    pub fn plan_clashes(&self, today: Date) -> Vec<PlanClash> {
        let all = (0..self.plans.len()).flat_map(|i| self.clashes_of(i, today));
        // Two plans find each other: keep one of the pair.
        all.filter(|c| !matches!(c.with, What::Plan(other) if other < c.plan)).collect()
    }

    /// Plans that start within one of their reminder lead times (the closest one, once each).
    pub fn due_plans(&self, today: Date, now: TimeOfDay, defaults: &[u16]) -> Vec<DuePlan> {
        let mut out = Vec::new();
        for (date, ahead) in [(today, 0), (days_after(today, 1), DAY)] {
            for (plan, p) in self.plans.iter().enumerate().filter(|(_, p)| p.occurs_on(date)) {
                let Some(minutes_to_start) = (p.start.minutes() + ahead).checked_sub(now.minutes()) else { continue };
                let leads = p.reminders.as_deref().unwrap_or(defaults);
                let lead = leads.iter().copied().filter(|&lead| lead > 0 && minutes_to_start <= lead).min();
                out.extend(lead.map(|lead| DuePlan { plan, date, lead, minutes_to_start }));
            }
        }
        out
    }
}

/// A weekly plan as class blocks (their course and meeting mean nothing), to compare weeks.
fn weekly_blocks(plan: &Plan) -> impl Iterator<Item = Block> {
    plan.days.iter().map(|&day| Block { course: usize::MAX, meeting: 0, day, start: plan.start, end: plan.end })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Course, Event, EventKind, Meeting};
    use Weekday::*;

    fn t(s: &str) -> TimeOfDay {
        s.parse().unwrap()
    }

    /// Sunday 13 December 2026 is day 13.
    fn on(day: i8) -> Date {
        jiff::civil::date(2026, 12, day)
    }

    fn plan(name: &str, days: &[Weekday], dates: &[Date], start: &str, end: &str) -> Plan {
        Plan {
            name: name.into(),
            emoji: None,
            color: CourseColor::Red,
            hue: None,
            days: days.to_vec(),
            dates: dates.to_vec(),
            start: t(start),
            end: t(end),
            place: None,
            reminders: None,
            skipped: Vec::new(),
        }
    }

    /// CS 1 on Sunday and Tuesday, 9:00–9:50.
    fn schedule() -> Schedule {
        let meeting =
            Meeting { days: vec![Sun, Tue], start: t("09:00"), end: t("09:50"), room: None, link: None, online: false };
        Schedule {
            courses: vec![Course {
                code: "CS 1".into(),
                name: "Intro".into(),
                color: CourseColor::Blue,
                crn: None,
                section: None,
                units: None,
                instructor: None,
                reminders: None,
                hidden: None,
                hue: None,
                emoji: None,
                link: None,
                online: false,
                attendance_limit: None,
                already_missed: 0,
                meetings: vec![meeting],
            }],
            ..Default::default()
        }
    }

    fn holiday(date: Date) -> Event {
        Event {
            kind: EventKind::Holiday,
            course: None,
            title: None,
            date,
            until: None,
            time: None,
            room: None,
            color: None,
            hue: None,
            emoji: None,
            reminders: None,
            done: None,
        }
    }

    #[test]
    fn plans_go_on_during_holidays() {
        let mut s = schedule();
        s.events.push(holiday(on(13)));
        let plans = [plan("Gym", &[Sun], &[], "17:00", "18:30")];
        let a = Agenda { schedule: &s, plans: &plans };
        assert_eq!(a.on(on(13)).len(), 1);
        assert!(a.on(on(13))[0].is_plan());
        // A week later the class is back, before the plan.
        assert_eq!(a.on(on(20)).iter().map(Happening::is_plan).collect::<Vec<_>>(), [false, true]);
    }

    #[test]
    fn the_outlook_counts_plans_like_classes() {
        let s = schedule();
        let plans = [plan("Study", &[Sun], &[], "09:30", "11:00"), plan("Outing", &[], &[on(18)], "20:00", "01:00")];
        let a = Agenda { schedule: &s, plans: &plans };
        // While both run, the class is the one shown; then the plan.
        let Outlook::Now { what, minutes_left } = a.outlook(on(13), t("09:40")) else { panic!() };
        assert_eq!((what.is_plan(), minutes_left), (false, 10));
        let Outlook::Now { what, minutes_left } = a.outlook(on(13), t("10:00")) else { panic!() };
        assert_eq!((what.is_plan(), minutes_left), (true, 60));
        // Thursday: the next thing is Friday's outing, which runs past midnight.
        let Outlook::Next { what, days_ahead } = a.outlook(on(17), t("12:00")) else { panic!() };
        assert_eq!((what.what, days_ahead), (What::Plan(1), 1));
        let Outlook::Now { what, minutes_left } = a.outlook(on(19), t("00:30")) else { panic!() };
        assert_eq!((what.date, minutes_left), (on(18), 30));
        // Nothing at all, and nothing left.
        let empty = Schedule::default();
        assert_eq!(Agenda { schedule: &empty, plans: &[] }.outlook(on(13), t("09:00")), Outlook::Empty);
        assert_eq!(Agenda { schedule: &empty, plans: &plans[1..] }.outlook(on(20), t("09:00")), Outlook::Over);
    }

    #[test]
    fn a_weekend_plan_gets_its_own_column() {
        let s = schedule();
        let plans = [plan("Outing", &[], &[on(18)], "20:00", "23:00")];
        let a = Agenda { schedule: &s, plans: &plans };
        assert_eq!(a.columns(on(13)), [Sun, Mon, Tue, Wed, Thu, Fri]);
        assert_eq!(a.columns(on(20)), [Sun, Mon, Tue, Wed, Thu]);
    }

    #[test]
    fn calling_a_plan_off_for_one_day() {
        let mut p = plan("Gym", &[Sun, Thu], &[], "17:00", "18:00");
        assert!(p.toggle_skipped(on(17)));
        assert!(!p.occurs_on(on(17)) && p.falls_on(on(17)));
        assert!(p.occurs_on(on(13)) && p.occurs_on(on(24)));
        assert!(!p.toggle_skipped(on(17)));
        assert!(p.occurs_on(on(17)));
        p.toggle_skipped(on(17));
        p.tidy(on(30));
        assert!(p.skipped.is_empty());
    }

    #[test]
    fn plans_clash_with_classes_and_each_other() {
        let s = schedule();
        let plans = [
            plan("Gym", &[Sun, Mon], &[], "09:30", "10:30"),
            plan("Outing", &[], &[on(14)], "10:00", "12:00"), // a Monday
            plan("Study", &[Sun], &[], "10:30", "11:00"),     // touches the gym: no clash
        ];
        let a = Agenda { schedule: &s, plans: &plans };
        let found = a.plan_clashes(on(13));
        assert_eq!(found.len(), 2, "{found:?}");
        assert!(matches!(found[0], PlanClash { plan: 0, with: What::Class(b) } if b.day == Sun));
        assert_eq!(found[1], PlanClash { plan: 0, with: What::Plan(1) });
        // The outing finds the gym as well, and only until its day is over.
        assert_eq!(a.clashes_of(1, on(13)), [PlanClash { plan: 1, with: What::Plan(0) }]);
        assert!(a.clashes_of(1, on(15)).is_empty());
    }

    #[test]
    fn a_dated_plan_only_clashes_with_what_is_really_on() {
        let mut s = schedule();
        let plans = [plan("Dentist", &[], &[on(15)], "09:15", "10:00")];
        assert_eq!(Agenda { schedule: &s, plans: &plans }.clashes_of(0, on(13)).len(), 1);
        s.toggle_cancelled("CS 1", Tue, t("09:00"), "2026-12-13");
        assert!(Agenda { schedule: &s, plans: &plans }.clashes_of(0, on(13)).is_empty());
        // After the semester, weekly plans are free of its classes.
        let gym = [plan("Gym", &[Sun], &[], "09:00", "10:00")];
        assert_eq!(Agenda { schedule: &s, plans: &gym }.clashes_of(0, on(13)).len(), 1);
        s.ends = Some(on(12));
        assert!(Agenda { schedule: &s, plans: &gym }.clashes_of(0, on(13)).is_empty());
    }

    #[test]
    fn an_overnight_plan_clashes_with_the_next_morning() {
        let mut s = schedule();
        s.courses[0].meetings[0].start = t("00:30");
        let plans = [plan("Outing", &[], &[on(14)], "22:00", "01:00")]; // Monday night
        let found = Agenda { schedule: &s, plans: &plans }.clashes_of(0, on(13));
        assert!(matches!(found[..], [PlanClash { with: What::Class(b), .. }] if b.day == Tue));
    }

    #[test]
    fn plans_remind_like_classes() {
        let s = Schedule::default();
        let mut plans =
            vec![plan("Gym", &[Sun], &[], "17:00", "18:00"), plan("Late", &[], &[on(14)], "00:10", "01:00")];
        let due = |plans: &[Plan], now: &str| Agenda { schedule: &s, plans }.due_plans(on(13), t(now), &[30, 10]);
        assert!(due(&plans, "16:29").is_empty());
        assert_eq!(due(&plans, "16:55"), [DuePlan { plan: 0, date: on(13), lead: 10, minutes_to_start: 5 }]);
        assert!(due(&plans, "17:01").is_empty());
        // Just after midnight: the evening before.
        assert_eq!(due(&plans, "23:50"), [DuePlan { plan: 1, date: on(14), lead: 30, minutes_to_start: 20 }]);
        plans[0].reminders = Some(vec![]);
        assert!(due(&plans, "16:55").is_empty());
    }

    #[test]
    fn moving_a_plan_moves_only_that_day() {
        let gym = plan("Gym", &[Sun, Thu], &[], "17:00", "18:00");
        let mut plans = vec![plan("Work", &[Mon], &[], "16:00", "20:00"), gym.clone()];
        // Sunday's to Monday an hour later: Thursday's stays.
        assert!(move_plan(&mut plans, 1, on(13), on(14), t("18:00"), t("19:00")));
        assert_eq!((plans[1].days.as_slice(), plans[1].start), ([Mon].as_slice(), t("18:00")));
        assert_eq!((plans[2].days.as_slice(), plans[2].start), ([Thu].as_slice(), t("17:00")));
        // Back again: one plan, as before.
        assert!(move_plan(&mut plans, 1, on(14), on(13), t("17:00"), t("18:00")));
        assert_eq!(plans, [plans[0].clone(), gym]);
        // Nowhere, or a day it isn't on.
        assert!(!move_plan(&mut plans, 1, on(13), on(13), t("17:00"), t("18:00")));
        assert!(!move_plan(&mut plans, 1, on(14), on(13), t("17:00"), t("18:00")));
    }

    #[test]
    fn moving_one_of_a_plans_dates() {
        let mut plans = vec![plan("Outing", &[], &[on(18), on(25)], "20:00", "23:00")];
        assert!(move_plan(&mut plans, 0, on(18), on(19), t("20:00"), t("23:00")));
        assert_eq!(plans.len(), 1);
        assert_eq!(plans[0].dates, [on(19), on(25)]);
        // Later only on the 25th: two plans, the moved one first.
        assert!(move_plan(&mut plans, 0, on(25), on(25), t("21:00"), t("23:30")));
        assert_eq!((plans[0].dates.as_slice(), plans[1].dates.as_slice()), ([on(25)].as_slice(), [on(19)].as_slice()));
    }

    #[test]
    fn plans_are_checked_and_tidied() {
        let mut p = plan(" ", &[], &[], "10:00", "10:00");
        assert_eq!(p.problems(), [PlanProblem::MissingName, PlanProblem::NoDays, PlanProblem::EndNotAfterStart]);
        p = plan(" Gym ", &[Thu, Sun, Thu], &[], "17:00", "18:00");
        p.tidy(on(13));
        assert_eq!((p.name.as_str(), p.days.as_slice()), ("Gym", [Sun, Thu].as_slice()));
        assert!(p.problems().is_empty() && !p.is_past(on(30)));
        assert!(plan("Out", &[], &[on(12)], "17:00", "18:00").is_past(on(13)));
    }
}
