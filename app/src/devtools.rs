//! The dev options' test schedule: a bit of everything, around today. Add something here (and
//! a button in ui/devtools.slint) whenever a new feature needs trying out.

use dili_core::{
    AttendanceLimit, AttendanceStatus, Course, CourseColor, Due, Event, EventKind, EventLead, LocalizedText, Meeting,
    Plan, Schedule, Semesters, TimeOfDay, Todo, Weekday, days_after, days_between, weekday_of,
};
use jiff::civil::{Date, DateTime};

const WORST_TOML: &str = include_str!("../assets/worst-schedule.toml");
/// The Sunday of the week `worst-schedule.toml` is written around (Sun 20 Dec 2026).
const WORST_ANCHOR: Date = jiff::civil::date(2026, 12, 20);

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
        attendance_limit: None,
        already_missed: 0,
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
    // Sample attendance: tracking started 10 days ago so a couple of recent classes are
    // Unconfirmed, while earlier ones show calm, 1-left (warning), 0-left (danger), late & excused.
    s.attendance_since = Some(day(-10));
    if let Some(c0) = s.courses.get_mut(0) {
        c0.already_missed = 1;
    }
    if let Some(c1) = s.courses.get_mut(1) {
        c1.attendance_limit = Some(AttendanceLimit::Count { value: 4 });
        c1.already_missed = 3; // 1 left (warning)
    }
    if let Some(c2) = s.courses.get_mut(2) {
        c2.attendance_limit = Some(AttendanceLimit::Count { value: 3 });
        c2.already_missed = 3; // 0 left (danger)
    }
    // Mark classes from 10..=3 days ago so the last 2 days leave Unconfirmed items to test.
    for days_ago in 3_u16..=10 {
        let d = day(-i64::from(days_ago));
        for (idx, b) in s.classes_on(d).into_iter().enumerate() {
            let code = s.courses[b.course].code.clone();
            let status = match (usize::from(days_ago) + idx) % 6 {
                0 => AttendanceStatus::Late,
                1 => AttendanceStatus::Excused,
                2 => AttendanceStatus::Absent,
                _ => AttendanceStatus::Attended,
            };
            s.set_attendance(&code, d, b.start, status);
        }
    }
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

/// The bundled worst-case dataset (3 semesters, 13 courses, 5-lane clashes, 14 events, 4 plans,
/// 60 checklist lines), with every date moved from Sun 20 Dec 2026 to the week of `today`.
pub fn worst_schedule(today: Date) -> Semesters {
    let mut semesters = dili_storage::parse_semesters(WORST_TOML).expect("bundled worst-schedule.toml must parse");
    // Semester 0's week starts on Sunday, so `shift` is always a multiple of 7 days and keeps
    // every weekday alignment (Tuesday 5-lane clashes, Thursday cancelled/switched, Friday plan).
    let week_start = semesters.current().schedule.week_start(today);
    let shift = days_between(WORST_ANCHOR, week_start);
    let move_date = |d: Date| days_after(d, shift);
    let move_week_of = |w: &mut String| {
        if let Ok(d) = w.parse::<Date>() {
            *w = move_date(d).to_string();
        }
    };
    let move_dt = |dt: DateTime| move_date(dt.date()).at(dt.hour(), dt.minute(), dt.second(), dt.subsec_nanosecond());

    for sem in &mut semesters.semesters {
        let s = &mut sem.schedule;
        s.starts = s.starts.map(move_date);
        s.ends = s.ends.map(move_date);
        for c in &mut s.cancelled {
            move_week_of(&mut c.week_of);
        }
        for c in &mut s.switched {
            move_week_of(&mut c.week_of);
        }
        for e in &mut s.events {
            e.date = move_date(e.date);
            e.until = e.until.map(move_date);
            e.done = e.done.map(move_date);
        }
        s.sort_events();
    }
    for plan in &mut semesters.plans {
        for d in &mut plan.dates {
            *d = move_date(*d);
        }
        for d in &mut plan.skipped {
            *d = move_date(*d);
        }
    }
    for todo in &mut semesters.todos {
        match &mut todo.due {
            Due::Date { date, .. } => *date = move_date(*date),
            Due::BeforeClass { since } => *since = move_dt(*since),
            Due::Weekly { .. } | Due::Someday => {}
        }
        todo.ticked = todo.ticked.map(move_date);
        todo.ticked_for = todo.ticked_for.map(move_date);
    }
    semesters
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

    #[test]
    fn the_worst_schedule_has_everything() {
        for today in [
            jiff::civil::date(2026, 12, 20),
            jiff::civil::date(2026, 12, 22),
            jiff::civil::date(2026, 12, 26),
            jiff::civil::date(2027, 3, 10),
        ] {
            let s = worst_schedule(today);
            assert_eq!(s.semesters.len(), 3);
            assert_eq!(s.current().schedule.courses.len(), 13);
            assert_eq!(s.plans.len(), 4);
            assert_eq!(s.todos.len(), 60);
            for sem in &s.semesters {
                assert!(sem.schedule.validate().is_empty(), "invalid semester {}", sem.name);
                assert!(
                    sem.schedule
                        .courses
                        .iter()
                        .all(|c| c.emoji.is_none() || crate::view::emoji_index(c.emoji.as_deref()) >= 0)
                );
                assert!(
                    sem.schedule
                        .events
                        .iter()
                        .all(|e| e.emoji.is_none() || crate::view::emoji_index(e.emoji.as_deref()) >= 0)
                );
            }
            assert!(s.plans.iter().all(|p| p.problems().is_empty()));
            assert!(s.plans.iter().all(|p| p.emoji.is_none() || crate::view::emoji_index(p.emoji.as_deref()) >= 0));

            let sched = &s.current().schedule;
            let week_start = sched.week_start(today);
            assert_eq!(weekday_of(week_start), Weekday::Sun);
            let tue = days_after(week_start, 2);
            let thu = days_after(week_start, 4);
            let fri = days_after(week_start, 5);
            assert_eq!(sched.cancelled[0].week_of, week_start.to_string());
            assert_eq!(sched.switched[0].week_of, week_start.to_string());
            // Five events land on Tuesday, and the skipped weekly plan lands on Thursday.
            assert_eq!(sched.events.iter().filter(|e| e.date == tue).count(), 5);
            assert!(s.plans[0].skipped.contains(&thu));
            assert!(s.plans[1].dates.contains(&fri));
            // BeforeClass `since` shifted to Tuesday of this week.
            assert!(s.todos.iter().any(|t| matches!(t.due, Due::BeforeClass { since } if since.date() == tue)));
            // Checklist covers Overdue, Today, ThisWeek, Later and Someday on Tuesday 11:20.
            let list = s.checklist(tue.at(11, 20, 0, 0));
            for group in [0, 1, 2, 3, 4] {
                assert!(list.iter().any(|e| e.group as i32 == group), "missing checklist group {group} for {today}");
            }
        }
    }
}
