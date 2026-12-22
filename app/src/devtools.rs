//! The dev options' test schedule: a bit of everything, around today. Add something here (and
//! a button in ui/devtools.slint) whenever a new feature needs trying out.

use dili_core::{
    Course, CourseColor, Due, Event, EventKind, EventLead, LocalizedText, Meeting, Plan, Schedule, Semesters,
    TimeOfDay, Todo, Weekday, days_after, weekday_of,
};
use jiff::civil::{Date, DateTime};

fn at(hour: u16, minute: u16) -> TimeOfDay {
    TimeOfDay::new(hour, minute).unwrap_or(TimeOfDay::MIDNIGHT)
}

fn course(code: &str, name: &str, color: CourseColor, days: Vec<Weekday>, start: TimeOfDay, end: TimeOfDay) -> Course {
    Course {
        code: code.into(),
        name: LocalizedText::from(name),
        color,
        crn: None,
        link: None,
        online: false,
        section: None,
        units: Some(3),
        instructor: None,
        reminders: None,
        meetings: vec![Meeting { days, start, end, room: Some("Lab 4".into()), link: None, online: false }],
        hidden: None,
        hue: None,
        emoji: None,
    }
}

fn event(kind: EventKind, course: Option<&str>, date: Date, time: Option<TimeOfDay>) -> Event {
    Event {
        kind,
        course: course.map(Into::into),
        title: None,
        date,
        until: None,
        done: None,
        time,
        room: None,
        color: None,
        hue: None,
        emoji: None,
        reminders: None,
    }
}

/// The sample schedule plus: a class past midnight, a clash, a hidden course, a cancelled
/// class, every kind of event (four on one day), a holiday and semester dates.
pub fn test_schedule(week: &[Weekday], today: Date) -> Schedule {
    let mut s = crate::view::sample_for_week(week);
    let day = |n: i64| days_after(today, n);
    let study_day = |date: Date| Some(weekday_of(date)).filter(|d| week.contains(d));

    // Late tonight (or on the week's first days when today is off).
    let mut nights = vec![week[0]];
    nights.extend(study_day(today).filter(|d| *d != week[0]));
    s.courses.push(course("NET 320", "Networks Lab", CourseColor::Red, nights, at(23, 30), at(1, 0)));
    // On top of the week's first class.
    let first = s.blocks().first().map_or(at(9, 0), |b| b.start);
    let clash_end = TimeOfDay::from_minutes(first.minutes() + 60).unwrap_or(at(10, 0));
    let mut clash = course("BUS 101", "Marketing", CourseColor::Gray, vec![week[0]], first, clash_end);
    clash.hue = Some(200);
    clash.emoji = Some("💡".into());
    s.courses.push(clash);
    let mut hidden =
        course("HIST 110", "History", CourseColor::Yellow, vec![week[week.len() - 1]], at(15, 0), at(16, 15));
    hidden.hidden = Some("finished".into());
    s.courses.push(hidden);

    // One of this week's later classes is off.
    let start = s.week_start(today);
    if let Some(b) = s.blocks().iter().rev().find(|b| b.start < at(20, 0)).copied() {
        let code = s.courses[b.course].code.clone();
        s.toggle_cancelled(&code, b.day, b.start, &start.to_string());
    }

    let codes: Vec<String> = s.courses.iter().map(|c| c.code.clone()).collect();
    let code = |i: usize| codes.get(i).map(String::as_str);
    let mut events = vec![
        event(EventKind::Quiz, code(0), day(-5), Some(at(9, 0))),
        event(EventKind::Assignment, code(1), today, Some(at(23, 59))),
        event(EventKind::Quiz, code(2), day(1), Some(at(11, 0))),
        event(EventKind::Midterm, code(1), day(3), Some(at(18, 0))),
        event(EventKind::Quiz, code(3), day(3), None),
        event(EventKind::Assignment, code(0), day(3), Some(at(23, 59))),
        event(EventKind::Final, code(4), day(40), Some(at(8, 0))),
    ];
    events[5].title = Some("Project 2".into());
    let mut custom = event(EventKind::Custom, None, day(3), Some(at(16, 30)));
    custom.title = Some("Dentist".into());
    custom.hue = Some(330);
    custom.emoji = Some("💊".into());
    custom.reminders = Some(vec![EventLead::Minutes(60), EventLead::Minutes(10)]);
    events.push(custom);
    let mut holiday = event(EventKind::Holiday, None, days_after(start, 8), None);
    holiday.title = Some("Test holiday".into());
    holiday.until = Some(days_after(start, 9));
    events.push(holiday);
    s.events = events;
    s.sort_events();
    s.starts = Some(day(-90));
    s.ends = Some(day(35));
    s
}

fn plan(name: &str, emoji: &str, color: CourseColor, start: TimeOfDay, end: TimeOfDay) -> Plan {
    Plan {
        name: name.into(),
        emoji: Some(emoji.into()),
        color,
        hue: None,
        days: Vec::new(),
        dates: Vec::new(),
        start,
        end,
        place: None,
        reminders: None,
        skipped: Vec::new(),
    }
}

fn todo(text: &str, course: Option<&str>, due: Due) -> Todo {
    Todo { text: text.into(), course: course.map(Into::into), due, reminders: None, ticked: None, ticked_for: None }
}

/// Adds online classes, plans and a checklist to the current semester: weekly and one-time
/// plans (one on the weekend, one over a class), and something in every part of the checklist.
pub fn add_extras(s: &mut Semesters, now: DateTime, arabic: bool) {
    let say = |en: &'static str, ar: &'static str| if arabic { ar } else { en };
    let today = now.date();
    let schedule = &mut s.current_mut().schedule;

    // The second course is online, with a link; the first can switch to online, without one.
    if let Some(c) = schedule.courses.get_mut(1) {
        c.online = true;
        c.link = Some("https://teams.microsoft.com/l/meetup-join/dili-test".into());
    }
    let week = schedule.week.clone();
    let start = schedule.week_start(today);
    let weekend: Vec<Date> = (0..7).map(|n| days_after(start, n)).filter(|d| !week.contains(&weekday_of(*d))).collect();
    let codes: Vec<String> = schedule.courses.iter().map(|c| c.code.clone()).collect();
    let code = |i: usize| codes.get(i).map(String::as_str);
    // Right over one of the week's last classes.
    let over = schedule.blocks().into_iter().rev().find(|b| b.start < at(18, 0));
    let (over_day, over) = over.map_or((week[0], at(12, 0)), |b| (b.day, b.start));

    let mut gym = plan(say("Gym", "نادي"), "🏋️", CourseColor::Red, at(17, 0), at(18, 15));
    gym.days = vec![week[0], week[week.len() / 2]];
    let mut study = plan(say("Study", "مذاكرة"), "📚", CourseColor::Aqua, over, at(18, 30));
    study.end = TimeOfDay::from_minutes(study.start.minutes() + 90).unwrap_or(at(18, 30));
    study.days = vec![over_day];
    study.place = Some(say("Library", "المكتبة").into());
    s.plans = vec![gym, study];
    if let Some(date) = weekend.iter().find(|d| **d >= today) {
        let mut outing =
            plan(say("Dinner with the guys", "عشاء مع الشباب"), "🍔", CourseColor::Orange, at(16, 30), at(18, 30));
        outing.dates = vec![*date];
        outing.place = Some(say("The usual place", "المكان المعتاد").into());
        s.plans.push(outing);
    }
    // Tonight, past midnight.
    let mut late = plan(say("Movie night", "سهرة فيلم"), "🍿", CourseColor::Magenta, at(22, 30), at(0, 45));
    late.dates = vec![days_after(today, 1)];
    s.plans.push(late);

    let on = |n: i64, time: Option<TimeOfDay>| Due::Date { date: days_after(today, n), time };
    s.todos = vec![
        todo(say("Print the lab report", "اطبع تقرير المعمل"), code(1), on(-1, None)),
        todo(say("Return the library book", "رجّع كتاب المكتبة"), None, on(0, at(22, 0).into())),
        todo(say("Read chapter 4", "اقرأ الفصل الرابع"), code(0), Due::BeforeClass { since: now }),
        todo(
            say("Review the week", "راجع الأسبوع"),
            None,
            Due::Weekly { days: vec![weekday_of(days_after(today, 2))], time: at(20, 0).into() },
        ),
        todo(say("Pay for the trip", "ادفع حق الرحلة"), None, on(12, None)),
        todo(say("Find a better backpack", "دوّر شنطة أحسن"), None, Due::Someday),
    ];
}

#[cfg(test)]
mod tests {
    use super::*;
    use dili_core::clashes;

    #[test]
    fn the_extras_have_everything() {
        for week in crate::view::WEEK_PRESETS {
            for n in 0..7 {
                let now = jiff::civil::date(2026, 12, 13 + n).at(11, 20, 0, 0);
                let mut s = Semesters::default();
                s.current_mut().schedule = test_schedule(week, now.date());
                add_extras(&mut s, now, n % 2 == 0);
                assert!(s.plans.iter().all(|p| p.problems().is_empty()));
                assert!(s.plans.iter().all(|p| crate::view::emoji_index(p.emoji.as_deref()) >= 0));
                let agenda = dili_core::Agenda { schedule: &s.current().schedule, plans: &s.plans };
                assert!(!agenda.plan_clashes(now.date()).is_empty());
                let list = s.checklist(now);
                for group in [0, 1, 4] {
                    assert!(list.iter().any(|e| e.group as i32 == group), "group {group} on day {n}");
                }
                assert!(s.current().schedule.courses.iter().any(|c| c.online && c.link.is_some()));
            }
        }
    }

    #[test]
    fn the_test_schedule_has_everything() {
        for week in crate::view::WEEK_PRESETS {
            for n in 0..7 {
                let today = jiff::civil::date(2026, 12, 13 + n);
                let s = test_schedule(week, today);
                assert!(s.validate().is_empty());
                assert!(!clashes(&s).is_empty() && !s.cancelled.is_empty());
                assert!(s.courses.iter().any(|c| c.is_hidden()));
                assert!(s.blocks().iter().any(|b| b.is_overnight()));
                for kind in EventKind::ALL {
                    assert!(s.events.iter().any(|e| e.kind == kind), "{kind:?}");
                }
                assert!(
                    s.events.iter().all(|e| e.emoji.is_none() || crate::view::emoji_index(e.emoji.as_deref()) >= 0)
                );
            }
        }
    }
}
