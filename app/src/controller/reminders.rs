//! Reminders and notifications: checking what's due, sending toasts, pausing, snoozing,
//! settling after edits, and handling notification clicks.

use super::*;

impl Controller {
    /// The reminders an older version sent were named otherwise.
    pub(super) fn upgrade_sent_reminders(&self) {
        let mut st = self.state.borrow_mut();
        let State { settings, semesters, .. } = &mut *st;
        let events = semesters.semesters.iter().flat_map(|s| &s.schedule.events);
        if dili_core::upgrade_sent(&mut settings.event_reminders_sent, events) {
            let _ = st.save_settings();
        }
    }

    /// Events and lines of the checklist that are new or moved, and reminders that were just turned
    /// on, don't remind about moments that had already passed: a quiz added for tomorrow doesn't
    /// announce itself right away.
    pub(super) fn settle_reminders(&self, before: &Semesters) {
        let mut st = self.state.borrow_mut();
        let now = st.clock.now();
        let at = moment(now.date, now.time);
        let empty = st.empty_schedule();
        let before_sched = before.running_index(at).map(|i| &before.semesters[i].schedule).unwrap_or(&empty);
        self.settle_classes(
            &st,
            (Agenda { schedule: before_sched, plans: &before.plans }, &st.settings.reminders.before),
        );
        let known: Vec<String> = before.semesters.iter().flat_map(|s| &s.schedule.events).map(|e| e.key()).collect();
        // Only its name changed: a snoozed reminder is still about it.
        let is_same = |a: &dili_core::Event, b: &dili_core::Event| {
            (a.kind, &a.course, a.date, a.time) == (b.kind, &b.course, b.date, b.time)
        };
        let events = || st.semesters.semesters.iter().flat_map(|s| &s.schedule.events);
        for old in before.semesters.iter().flat_map(|s| &s.schedule.events).filter(|old| !events().any(|e| e == *old)) {
            let gone = !events().any(|e| e.key() == old.key());
            let new = events().find(|e| is_same(old, e) && !known.contains(&e.key()));
            if let Some(new) = new.filter(|_| gone) {
                self.reminders.borrow_mut().rename_event(&old.key(), new.key());
            }
        }
        // The reminders there were, sent or not.
        let old_events = before.semesters.iter().flat_map(|s| &s.schedule.events);
        let mut known: std::collections::HashSet<String> = old_events.flat_map(|e| e.reminder_keys()).collect();
        known.extend(before.todos.iter().flat_map(|t| t.reminder_keys(before_sched, at)));
        let live_sched = st.running_schedule().unwrap_or(&empty);
        let mut passed: Vec<String> = events().filter(|e| e.kind.is_timed()).flat_map(|e| e.passed_keys(at)).collect();
        passed.extend(st.semesters.todos.iter().flat_map(|t| t.passed_keys(live_sched, at)));
        // A snoozed one still has to come back, whatever it's called now.
        passed.retain(|key| !known.contains(key) && !self.reminders.borrow().is_snoozed(key));
        if !passed.is_empty() {
            st.settings.event_reminders_sent.extend(passed);
            let _ = st.save_settings();
        }
    }

    /// The same for classes and plans, which only remember what they sent until the app closes.
    /// `before`: what was planned, and the default lead times.
    pub(super) fn settle_classes(&self, st: &State, before: crate::reminders::Plan) {
        let now = st.clock.now();
        let empty = st.empty_schedule();
        let schedule = st.running_schedule().unwrap_or(&empty);
        let after = (Agenda { schedule, plans: &st.semesters.plans }, &st.settings.reminders.before[..]);
        self.reminders.borrow_mut().settle(now.date, now.time, before, after);
    }

    /// Whether "Pause for today" was pressed on that date.
    pub(super) fn paused_today(&self, settings: &Settings, date: jiff::civil::Date) -> bool {
        settings.reminders.paused_on.as_deref() == Some(date.to_string().as_str())
    }

    pub(super) fn toggle_pause(&self) {
        let now = self.state.borrow().clock.now().date;
        let today = now.to_string();
        if !self.paused_today(&self.state.borrow().settings, now) {
            // Quiet for today starts now.
            self.stop_alarm();
        }
        self.update_settings(|s| {
            s.reminders.paused_on = match s.reminders.paused_on.as_deref() {
                Some(d) if d == today => None,
                _ => Some(today),
            }
        });
    }

    pub(super) fn check_reminders(&self, now: &Now) {
        let fires = {
            let st = self.state.borrow();
            let r = &st.settings.reminders;
            if !r.enabled || self.paused_today(&st.settings, now.date) {
                return;
            }
            // Only the running semester reminds about classes; plans still remind during a break.
            let empty = st.empty_schedule();
            let schedule = st.running_schedule().unwrap_or(&empty);
            let agenda = Agenda { schedule, plans: &st.semesters.plans };
            self.reminders.borrow_mut().check(now.date, now.time, agenda, &r.before)
        };
        for fire in fires {
            self.send_reminder(&fire, None);
        }
        self.check_event_reminders(now);
        self.check_attendance_prompts(now);
    }

    /// Reminders for quizzes, exams and the checklist. The ones sent are saved, so restarting
    /// the app doesn't repeat them; one missed while the app was closed comes when it opens, and
    /// one held back by "Pause for today" in the morning (see [`dili_core::waits_for_morning`]).
    fn check_event_reminders(&self, now: &Now) {
        let at = moment(now.date, now.time);
        let (events, todos, keys) = {
            let st = self.state.borrow();
            let empty = st.empty_schedule();
            let running = st.running_schedule();
            let schedule = running.unwrap_or(&empty);
            let mut engine = self.reminders.borrow_mut();
            let (snoozed_events, snoozed_todos) = (engine.snoozed_events(at), engine.snoozed_todos(at));
            // Snoozed ones count as not sent (so a restart doesn't lose them), but wait their time.
            let sent = |key: &str| st.settings.event_reminders_sent.iter().any(|s| s == key) || engine.is_snoozed(key);
            let after_pause = self.paused_today(&st.settings, days_after(now.date, -1));
            let waits = |since, start| after_pause && dili_core::waits_for_morning(since, start, at);
            let due_events = running.map(|s| dili_core::due_events(s, at, sent)).unwrap_or_default();
            let (held, due_events): (Vec<_>, Vec<_>) =
                due_events.into_iter().partition(|d| waits(d.since, schedule.events[d.event].moment()));
            let ahead = |e: &dili_core::Event| e.done.is_none() && e.moment() > at;
            let find = |key: &String| schedule.events.iter().position(|e| e.key() == *key && ahead(e));
            let mut events: Vec<usize> = due_events.iter().map(|d| d.event).collect();
            for event in snoozed_events.iter().filter_map(find) {
                if !events.contains(&event) && held.iter().all(|h| h.event != event) {
                    events.push(event);
                }
            }
            let due_todos = st.semesters.due_todos_for(schedule, at, sent);
            let (held, due_todos): (Vec<_>, Vec<_>) = due_todos.into_iter().partition(|d| waits(d.since, d.moment()));
            let find = |key: &String| {
                let mut todos = st.semesters.todos.iter();
                todos.find_map(|t| t.find(key, schedule, at).map(|deadline| (t.clone(), deadline)))
            };
            let due = |d: &dili_core::DueTodo| Some((st.semesters.todos.get(d.todo)?.clone(), d.deadline));
            let mut todos: Vec<(dili_core::Todo, dili_core::Deadline)> = due_todos.iter().filter_map(due).collect();
            let held: Vec<_> = held.iter().filter_map(due).collect();
            for todo in snoozed_todos.iter().filter_map(find) {
                if !todos.contains(&todo) && !held.contains(&todo) {
                    todos.push(todo);
                }
            }
            let keys: Vec<String> =
                due_events.into_iter().flat_map(|d| d.keys).chain(due_todos.into_iter().flat_map(|d| d.keys)).collect();
            let events: Vec<_> = events.iter().filter_map(|i| schedule.events.get(*i).cloned()).collect();
            (events, todos, keys)
        };
        if !keys.is_empty() {
            let mut st = self.state.borrow_mut();
            // Forget the ones about what's over or gone.
            let events = st.semesters.semesters.iter().flat_map(|s| &s.schedule.events);
            let mut ahead: Vec<String> = events.filter(|e| e.moment() > at).map(|e| e.key()).collect();
            let empty = st.empty_schedule();
            let schedule = st.running_schedule().unwrap_or(&empty);
            ahead.extend(st.semesters.todos.iter().flat_map(|t| t.keys(schedule, at)));
            let sent = &mut st.settings.event_reminders_sent;
            sent.extend(keys);
            sent.retain(|k| ahead.iter().any(|key| k.starts_with(key.as_str())));
            sent.sort();
            sent.dedup();
            let result = st.save_settings();
            drop(st);
            self.saved_settings(result);
        }
        self.announce(&events, &todos, now);
    }

    /// Shows a notification. If that fails there's nothing to answer, so its sound stops, too.
    pub(super) fn show_notification(&self, toast: &Toast) {
        if let Err(e) = dili_platform::show_toast(toast, Arc::new(on_notification_click)) {
            self.stop_reminder_sound();
            self.warn(Some(Warning::Other(e)));
            return;
        }
        // It rings when the app plays its sound, or Windows does.
        if toast.alarm && (self.reminder_sounding.get() || toast.sound.is_some()) {
            self.alarms.borrow_mut().push(toast.tag.clone());
            self.show_ringing();
        }
    }

    /// One notification each, or a single one when there are many (the app was closed for a while).
    pub(super) fn announce(
        &self,
        events: &[dili_core::Event],
        todos: &[(dili_core::Todo, dili_core::Deadline)],
        now: &Now,
    ) {
        let count = events.len() + todos.len();
        if count <= 2 {
            events.iter().for_each(|e| self.send_event_reminder(e, now));
            todos.iter().for_each(|(t, deadline)| self.send_todo_reminder(t, *deadline));
            return;
        }
        let Some(ui) = self.ui.upgrade() else { return };
        let fmt = self.format();
        let messages = ui.global::<Messages>();
        let day = |d: jiff::civil::Date| fmt.day_month(d.month() as u8, d.day() as u8);
        let mut lines: Vec<String> =
            events.iter().map(|e| format!("{} ({})", self.event_subject(e), day(e.date))).collect();
        let r = {
            let st = self.state.borrow();
            lines.extend(todos.iter().map(|(t, (date, _))| format!("{} ({})", t.text, day(*date))));
            st.settings.reminders.clone()
        };
        let toast = Toast {
            tag: "events".into(),
            title: messages.invoke_events_title(count as i32, fmt.number(count as i64).into()).into(),
            body: lines.join(if fmt.language.right_to_left { "، " } else { ", " }),
            launch: if events.is_empty() { "open-checklist" } else { "open" }.into(),
            alarm: false,
            sound: self.ring(&dili_storage::ReminderSettings { style: ReminderStyle::Notification, ..r }),
            actions: Vec::new(),
        };
        self.show_notification(&toast);
    }

    fn send_event_reminder(&self, event: &dili_core::Event, now: &Now) {
        let Some(ui) = self.ui.upgrade() else { return };
        let fmt = self.format();
        let lang = self.language();
        let st = self.state.borrow();
        let empty = st.empty_schedule();
        let schedule = st.running_schedule().unwrap_or(&empty);
        let code = event.course.clone().unwrap_or_default();
        let days = days_between(now.date, event.date);
        let minutes = event.time.map_or(-1, |t| i32::from(t.minutes()) - i32::from(now.time.minutes()));
        let variant = self.phrases.borrow_mut().next("reminder-event");
        let messages = ui.global::<Messages>();
        let title = messages.invoke_event_title(
            self.event_subject(event).into(),
            days as i32,
            minutes,
            fmt.number(minutes.into()).into(),
            variant,
        );
        let name = schedule.courses.iter().find(|c| c.code == code).map(|c| c.name.get(lang).to_owned());
        let mut body: Vec<String> = name.into_iter().collect();
        if days > 1 {
            body.push(fmt.day_month(event.date.month() as u8, event.date.day() as u8));
        }
        body.extend(event.time.map(|t| fmt.time(t.minutes().into())));
        body.extend(event.room.clone());
        let r = st.settings.reminders.clone();
        let key = event.key();
        drop(st);
        let mut actions = vec![Action {
            label: messages.invoke_snooze_label(r.snooze.into(), fmt.number(r.snooze.into()).into()).into(),
            argument: Some(format!("snooze-event|{key}")),
        }];
        // Assignments are on the checklist: tick them from here.
        if event.kind == EventKind::Assignment {
            actions.insert(
                0,
                Action { label: messages.invoke_done_label().into(), argument: Some(format!("done|{key}")) },
            );
        }
        let alarm = r.style == ReminderStyle::Alarm;
        if alarm {
            actions.push(Action { label: String::new(), argument: None });
        }
        let toast = Toast {
            tag: toast_tag(&key),
            title: title.into(),
            body: body.join("  ·  "),
            launch: "open".into(),
            alarm,
            sound: self.ring(&r),
            actions,
        };
        self.show_notification(&toast);
    }

    /// `style`: instead of the one in Settings (dev options).
    pub(super) fn send_reminder(&self, fire: &Fire, style: Option<ReminderStyle>) {
        let Some(ui) = self.ui.upgrade() else { return };
        let fmt = self.format();
        let lang = self.language();
        let st = self.state.borrow();
        let empty = st.empty_schedule();
        let schedule = st.running_schedule().unwrap_or(&empty);
        let messages = ui.global::<Messages>();
        // What it's called, what stands under that, and what its Snooze and Join mean.
        let class = format!("{}|{}", fire.date, fire.start.minutes());
        let (subject, name, place, snooze, join) = match fire.about {
            About::Class { course, meeting } => {
                let Some(c) = schedule.courses.get(course) else { return };
                let day = dili_core::weekday_of(fire.date);
                let block = dili_core::Block { course, meeting, day, start: fire.start, end: fire.start };
                let online = schedule.is_online(&block, &schedule.week_start(fire.date).to_string());
                let room = c.meetings.get(meeting).and_then(|m| m.room.clone());
                let place = if online { Some(messages.invoke_online().into()) } else { room };
                let join = online && schedule.link_for(course, meeting).is_some();
                (
                    c.code.clone(),
                    Some(c.name.get(lang).to_owned()),
                    place,
                    format!("snooze|{class}|{}", c.code),
                    join.then(|| format!("join|{class}|{}", c.code)),
                )
            }
            About::Plan(plan) => {
                let Some(p) = st.semesters.plans.get(plan) else { return };
                (p.name.clone(), None, p.place.clone(), format!("snooze-plan|{class}|{}", p.name), None)
            }
        };
        let variant =
            self.phrases.borrow_mut().next(if fire.minutes_to_start == 0 { "reminder-now" } else { "reminder" });

        let title = messages.invoke_reminder_title(
            subject.as_str().into(),
            fire.minutes_to_start,
            fmt.number(fire.minutes_to_start.into()).into(),
            variant,
        );
        let mut body: Vec<String> = name.into_iter().collect();
        body.push(fmt.time(fire.start.minutes().into()));
        body.extend(place);
        let mut r = st.settings.reminders.clone();
        r.style = style.unwrap_or(r.style);
        let mut actions = vec![Action {
            label: messages.invoke_snooze_label(r.snooze.into(), fmt.number(r.snooze.into()).into()).into(),
            argument: Some(snooze),
        }];
        if join.is_some() {
            actions.insert(0, Action { label: messages.invoke_join_label().into(), argument: join });
        }
        if r.style == ReminderStyle::Alarm {
            actions.push(Action { label: String::new(), argument: None });
        }
        let reminders = r;
        let tag = format!("{}-{subject}", fire.start.minutes()).chars().take(60).collect();
        let title = title.to_string();
        drop(st);
        let toast = Toast {
            tag,
            title,
            body: body.join("  ·  "),
            launch: "open".into(),
            alarm: reminders.style == ReminderStyle::Alarm,
            sound: self.ring(&reminders),
            actions,
        };
        self.show_notification(&toast);
    }

    pub(super) fn send_test_reminder(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let messages = ui.global::<Messages>();
        let r = self.state.borrow().settings.reminders.clone();
        let alarm = r.style == ReminderStyle::Alarm;
        let toast = Toast {
            tag: "test".into(),
            title: messages.invoke_test_title().into(),
            body: messages.invoke_test_body().into(),
            launch: "open".into(),
            alarm,
            sound: self.ring(&r),
            actions: if alarm { vec![Action { label: String::new(), argument: None }] } else { Vec::new() },
        };
        self.show_notification(&toast);
    }

    /// A click on one of our notifications (already back on the UI thread).
    pub(super) fn notification_clicked(&self, argument: &str) {
        // Any answer to a reminder (a click, Snooze, Dismiss, swiped away) stops its sound.
        self.stop_reminder_sound();
        if argument.starts_with(dili_platform::DISMISSED) {
            return;
        }
        let mut parts = argument.splitn(2, '|');
        let subject = match (parts.next(), parts.next()) {
            (Some("snooze"), Some(class)) => snoozed_class(class),
            (Some("snooze-event"), Some(key)) => Some(Subject::Event(key.to_owned())),
            (Some("snooze-todo"), Some(key)) => Some(Subject::Todo(key.to_owned())),
            (Some("snooze-plan"), Some(plan)) => snoozed_class(plan).and_then(|s| match s {
                Subject::Class { code, date, start } => Some(Subject::Plan { name: code, date, start }),
                _ => None,
            }),
            (Some("join"), Some(class)) => return self.join_from_notification(class),
            (Some("done"), Some(key)) => return self.done_from_notification(key),
            (Some("att"), Some(rest)) => return self.attendance_from_notification(rest),
            (Some("open-attendance"), None) => {
                self.show_window();
                return self.open_attendance();
            }
            (Some("open-checklist"), None) => {
                self.show_window();
                return self.open_checklist(false);
            }
            _ => return self.show_window(),
        };
        match subject {
            Some(subject) if self.is_there(&subject) => self.snooze(subject),
            // It was changed or deleted since: better the app than a button that does nothing.
            _ => self.show_window(),
        }
    }

    /// Whether what a notification was about is still as it was then.
    pub(super) fn is_there(&self, subject: &Subject) -> bool {
        let st = self.state.borrow();
        let empty = st.empty_schedule();
        let (schedule, now) = (st.running_schedule().unwrap_or(&empty), st.clock.now());
        match subject {
            Subject::Class { code, date, start } => {
                let mut classes = schedule.classes_on(*date).into_iter();
                classes.any(|b| b.start == *start && schedule.courses[b.course].code == *code)
            }
            Subject::Plan { name, date, start } => {
                st.semesters.plans.iter().any(|p| p.name == *name && p.start == *start && p.occurs_on(*date))
            }
            Subject::Event(key) => schedule.events.iter().any(|e| e.key() == *key),
            Subject::Todo(key) => {
                st.semesters.todos.iter().any(|t| t.keys(schedule, moment(now.date, now.time)).contains(key))
            }
        }
    }

    /// Reminds about it again in a few minutes. Quizzes, exams and the checklist count as not
    /// reminded until then: if the app is closed in the meantime, they come when it opens.
    fn snooze(&self, subject: Subject) {
        let result = {
            let mut st = self.state.borrow_mut();
            let (now, minutes) = (st.clock.now(), st.settings.reminders.snooze);
            let result = match &subject {
                Subject::Event(key) | Subject::Todo(key) => {
                    let is_other = |r: &String| r.rsplit_once(' ').is_none_or(|(about, _)| about != key);
                    st.settings.event_reminders_sent.retain(is_other);
                    st.save_settings()
                }
                _ => Ok(()),
            };
            self.reminders.borrow_mut().snooze(moment(now.date, now.time), minutes, subject);
            result
        };
        self.saved_settings(result);
    }
}

/// "2026-12-23|10|CS 201" from a snooze button: the class's date, start and course.
pub(super) fn snoozed_class(argument: &str) -> Option<Subject> {
    let mut parts = argument.splitn(3, '|');
    let date = parts.next()?.parse().ok()?;
    let start = TimeOfDay::from_minutes(parts.next()?.parse().ok()?)?;
    Some(Subject::Class { code: parts.next()?.to_owned(), date, start })
}

/// What names a notification in Windows (at most 64 characters): one about the same thing
/// replaces it, one about something else doesn't, however long their names are.
pub(super) fn toast_tag(key: &str) -> String {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    key.hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}

/// Called by Windows (on a background thread) when a notification or its button is clicked.
pub(super) fn on_notification_click(argument: String) {
    let _ = slint::invoke_from_event_loop(move || {
        if let Some(c) = CURRENT.with(|current| current.borrow().upgrade()) {
            c.notification_clicked(&argument);
        }
    });
}
