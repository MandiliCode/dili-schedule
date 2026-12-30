//! The checklist: its lines on screen, the panel to add or change one, ticking, and reminders.

use dili_core::{Deadline, Entry, Group, Source, Todo};

use super::*;
use crate::todos::Line;

/// How many lines the week's side panel shows.
const NEXT: usize = 3;

/// How long a line takes to be crossed out on screen (see `Ticking` in `checklist.slint`).
const CROSS_OUT: Duration = Duration::from_millis(480);

/// A line on screen: which one it is, and everything it shows.
pub(super) struct Shown {
    id: String,
    looks: String,
}

impl Controller {
    /// Opens the page; `write` puts the cursor in the box for a new line.
    /// Keeps any half-written new line when coming back to the page.
    pub(super) fn open_checklist(&self, write: bool) {
        self.with_ui(|ui| {
            let app = ui.global::<App>();
            app.set_picked(-1);
            app.set_calendar_open(false);
            app.set_attendance_open(false);
            app.set_checklist_open(true);
            app.set_settings_open(false);
        });
        let keep_new = self.todo_draft.borrow().as_ref().is_some_and(|d| d.line.is_none());
        if keep_new {
            if let Some(d) = self.todo_draft.borrow_mut().as_mut() {
                d.now = self.moment_now();
            }
            self.show_todo_draft();
        } else {
            self.set_todo_draft(TodoDraft::new(self.moment_now()), "");
        }
        if write {
            self.write_todo();
        }
    }

    /// Sidebar quick-add: adds an unticked item due Today (no specific time, no course).
    pub(super) fn quick_add_todo(&self, text: &str) {
        let text = text.trim();
        if text.is_empty() {
            return;
        }
        let today = self.state.borrow().clock.now().date;
        let todo = Todo {
            text: text.to_owned(),
            course: None,
            due: dili_core::Due::Date { date: today, time: None },
            reminders: None,
            ticked: None,
            ticked_for: None,
        };
        if self.commit(|s| {
            s.todos.push(todo);
            true
        }) {
            self.play_effect(Effect::Save);
        }
    }

    /// Puts the cursor in the panel's text box (once it's there).
    fn write_todo(&self) {
        // In a narrow window the panel is folded away.
        self.with_ui(|ui| {
            let app = ui.global::<App>();
            app.set_sidebar_open(app.get_narrow());
        });
        slint::Timer::single_shot(Duration::from_millis(60), || {
            if let Some(c) = current() {
                c.with_ui(|ui| {
                    let e = ui.global::<TodoEditor>();
                    e.set_focus_text(e.get_focus_text().wrapping_add(1));
                });
            }
        });
    }

    /// "Add to the checklist" on a class or a course.
    pub(super) fn todo_for_course(&self, course: i32) {
        self.open_checklist(true);
        self.set_todo_draft(TodoDraft::for_course(course.max(0) as usize, self.moment_now()), "");
    }

    /// Loads a line into the panel to change it.
    pub(super) fn edit_todo(&self, index: i32) {
        let Some(entry) = self.entry(index) else { return };
        let now = self.moment_now();
        let (draft, text) = {
            let st = self.state.borrow();
            let schedule = st.schedule();
            match Line::at(entry.source, &st.semesters) {
                Some(Line::Todo(todo)) => (TodoDraft::edit(&todo, schedule, now), todo.text),
                Some(Line::Assignment(event)) => {
                    let text = event.title.clone().unwrap_or_else(|| self.event_kind_name(&event));
                    (TodoDraft::edit_assignment(&event, schedule, now), text)
                }
                None => return,
            }
        };
        self.with_ui(|ui| ui.global::<App>().set_checklist_open(true));
        self.set_todo_draft(draft, &text);
        self.write_todo();
    }

    fn event_kind_name(&self, event: &dili_core::Event) -> String {
        self.ui.upgrade().map(|ui| ui.global::<Words>().invoke_event_kind(event.kind as i32).into()).unwrap_or_default()
    }

    fn set_todo_draft(&self, draft: TodoDraft, text: &str) {
        *self.todo_draft.borrow_mut() = Some(draft);
        self.with_ui(|ui| {
            let e = ui.global::<TodoEditor>();
            e.set_text(text.into());
            e.set_problem(TodoProblem::None);
        });
        self.show_todo_draft();
    }

    /// Back to an empty panel.
    pub(super) fn clear_todo_draft(&self) {
        self.set_todo_draft(TodoDraft::new(self.moment_now()), "");
    }

    /// The lists changed under the panel (any change, Undo, another semester, a reload): what's in it stays,
    /// unless it's about a line that's gone. `before` is the schedule it was filled in with.
    pub(super) fn refit_todo_draft(&self, before: &Schedule) {
        let fits = {
            let st = self.state.borrow();
            self.todo_draft.borrow_mut().as_mut().is_none_or(|d| d.refit(before, &st.semesters))
        };
        if fits {
            self.show_todo_draft();
        } else {
            self.clear_todo_draft();
        }
    }

    pub(super) fn edit_todo_draft(&self, change: impl FnOnce(&mut TodoDraft)) {
        {
            let mut draft = self.todo_draft.borrow_mut();
            let Some(draft) = draft.as_mut() else { return };
            // The page can stay open for hours.
            draft.now = self.moment_now();
            change(draft);
        }
        self.with_ui(|ui| ui.global::<TodoEditor>().set_problem(TodoProblem::None));
        self.show_todo_draft();
    }

    pub(super) fn show_todo_draft(&self) {
        let fmt = self.format();
        let st = self.state.borrow();
        let schedule = st.schedule();
        let draft = self.todo_draft.borrow();
        let Some(d) = draft.as_ref() else { return };
        let next = d.next_class(schedule).filter(|_| d.course.is_some());
        let leads = d.leads_now(schedule);
        let choices = || EventLead::CHOICES.iter().take(crate::todos::LEADS);
        let too_late = d.is_too_late(schedule);
        self.with_ui(|ui| {
            let e = ui.global::<TodoEditor>();
            if too_late && !e.get_too_late() {
                e.set_late_v(self.phrases.borrow_mut().next("todo-late"));
            }
            e.set_too_late(too_late);
            e.set_leads_gone(view::model(choices().map(|l| d.is_gone(*l, schedule)).collect()));
            e.set_editing(d.line.is_some());
            e.set_course(d.course.map_or(-1, |i| i as i32));
            e.set_when(d.when as i32);
            e.set_date(fmt.date(d.date.year().into(), d.date.month() as u8, d.date.day() as u8).into());
            e.set_weekday(dili_core::weekday_of(d.date).index() as i32);
            e.set_time(d.time.map(|t| fmt.time(t.minutes().into())).unwrap_or_default().into());
            e.set_minutes(d.time.map_or(-1, |t| t.minutes().into()));
            e.set_day_order(view::model(plans::day_order(schedule, fmt.language.right_to_left)));
            e.set_days(view::model(d.days.to_vec()));
            e.set_leads(view::model(choices().map(|l| leads.contains(l)).collect()));
            e.set_assignment(d.assignment);
            e.set_has_next(next.is_some());
            if let Some((date, time)) = next {
                e.set_next_offset(days_between(d.now.date(), date) as i32);
                e.set_next_weekday(dili_core::weekday_of(date).index() as i32);
                e.set_next_date(fmt.day_month(date.month() as u8, date.day() as u8).into());
                e.set_next_time(time.map(|t| fmt.time(t.minutes().into())).unwrap_or_default().into());
            }
        });
    }

    pub(super) fn save_todo(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let e = ui.global::<TodoEditor>();
        let built = {
            let st = self.state.borrow();
            let mut draft = self.todo_draft.borrow_mut();
            let Some(d) = draft.as_mut() else { return };
            let now = st.clock.now();
            d.now = moment(now.date, now.time);
            // The box was just emptied by saving: that's Enter pressed twice.
            let just_saved = self.todo_saved.get().is_some_and(|at| at.elapsed().as_millis() < 500);
            if just_saved && d.line.is_none() && e.get_text().trim().is_empty() {
                return;
            }
            d.build(&e.get_text(), st.schedule()).map(|built| (d.line.clone(), built))
        };
        let (line, built) = match built {
            Ok(built) => built,
            Err(problem) => {
                e.set_problem_v(self.phrases.borrow_mut().next("todo-problem"));
                return e.set_problem(problem);
            }
        };
        let is_new = line.is_none();
        let changed = self.commit(|s| {
            let source = line.as_ref().and_then(|line| line.find(s));
            // It stays where it is, unless it moves between the checklist's own lines and the calendar.
            let changed = match (source, built) {
                (Some(Source::Todo(i)), Built::Todo(todo)) => replace_at(&mut s.todos, i, todo),
                (Some(Source::Assignment(i)), Built::Assignment(event)) => {
                    replace_at(&mut s.current_mut().schedule.events, i, event)
                }
                (source, built) => {
                    if let Some(source) = source {
                        remove_line(s, source);
                    }
                    match built {
                        Built::Todo(todo) => s.todos.push(todo),
                        Built::Assignment(event) => s.current_mut().schedule.events.push(event),
                    }
                    true
                }
            };
            s.current_mut().schedule.sort_events();
            changed
        });
        if changed {
            self.play_effect(Effect::Save);
        }
        self.clear_todo_draft();
        self.todo_saved.set(Some(std::time::Instant::now()));
        // Ready for the next one.
        if is_new {
            self.write_todo();
        }
    }

    pub(super) fn delete_todo(&self, source: Source) {
        let text = self.source_text(source);
        let deleted = self.commit_with_toast(
            |s| {
                remove_line(s, source);
                true
            },
            ToastKind::TodoDeleted,
            &shorten(&text),
        );
        if deleted {
            self.play_effect(Effect::Delete);
        }
    }

    /// Delete in the panel: the line it's about, wherever that is now.
    pub(super) fn delete_edited_todo(&self) {
        let line = self.todo_draft.borrow().as_ref().and_then(|d| d.line.clone());
        self.clear_todo_draft();
        let source = line.and_then(|line| line.find(&self.state.borrow().semesters));
        if let Some(source) = source {
            self.delete_todo(source);
        }
    }

    pub(super) fn entry(&self, index: i32) -> Option<Entry> {
        let now = self.moment_now();
        self.state.borrow().semesters.checklist(now).get(usize::try_from(index).ok()?).copied()
    }

    fn source_text(&self, source: Source) -> String {
        match Line::at(source, &self.state.borrow().semesters) {
            Some(Line::Todo(todo)) => todo.text,
            Some(Line::Assignment(event)) => self.event_subject(&event),
            None => String::new(),
        }
    }

    /// Ticks a line of the checklist, or unticks it. It's saved right away; what follows waits
    /// until the line is crossed out: the short list lets go of it, and the last one for today
    /// gets confetti.
    pub(super) fn tick_todo(&self, index: i32) {
        let Some(entry) = self.entry(index) else { return };
        let motion = self.motion.get().unwrap_or_else(dili_platform::animations_enabled);
        let pause = if motion { CROSS_OUT } else { Duration::from_millis(60) };
        self.tick_timer.start(slint::TimerMode::SingleShot, pause, || {
            if let Some(c) = current() {
                c.after_tick();
            }
        });
        self.tick_source(entry.source, None);
        if entry.ticked {
            self.last_tick.set(false);
        } else if is_for_today(&entry) {
            self.last_tick.set(true);
        }
    }

    fn after_tick(&self) {
        self.show_next_todos();
        let left = self.state.borrow().semesters.checklist(self.moment_now());
        if self.last_tick.replace(false) && !left.iter().any(|e| is_for_today(e) && !e.ticked) {
            self.celebrate_list();
        }
    }

    pub(super) fn celebrate_list(&self) {
        let motion = self.motion.get().unwrap_or_else(dili_platform::animations_enabled);
        if motion && self.state.borrow().settings.class_moments {
            self.show_moment(4, "");
        }
    }

    /// `day`: which of a weekly line's days it's done for, when a notification was about that one.
    fn tick_source(&self, source: Source, day: Option<jiff::civil::Date>) {
        let now = self.moment_now();
        let mut ticked = false;
        let before = Line::at(source, &self.state.borrow().semesters);
        self.commit(|s| {
            match source {
                Source::Todo(i) => {
                    let schedule = s.current().schedule.clone();
                    let Some(todo) = s.todos.get_mut(i) else { return false };
                    match day.filter(|_| todo.is_weekly()) {
                        Some(day) => {
                            todo.tick_for(day, now.date());
                            ticked = true;
                        }
                        None => ticked = todo.toggle(&schedule, now),
                    }
                }
                Source::Assignment(i) => {
                    let Some(event) = s.current_mut().schedule.events.get_mut(i) else { return false };
                    ticked = event.done.is_none();
                    event.done = ticked.then_some(now.date());
                }
            }
            // Ticked while it's in the panel: that's still the same line.
            if let Some(draft) = self.todo_draft.borrow_mut().as_mut()
                && draft.line.is_some()
                && draft.line == before
            {
                draft.line = Line::at(source, s);
            }
            true
        });
        if ticked {
            self.show_toast(ToastKind::Ticked, "", true);
        }
    }

    /// "Done" on a notification: `key` names the line (see [`Todo::key`] and `Event::key`). Two
    /// lines can be exactly alike: it's the first one that isn't done. Already ticked: nothing
    /// happens. Changed or gone: the checklist opens, to look for it.
    pub(super) fn done_from_notification(&self, key: &str) {
        let now = self.moment_now();
        let (todo_found, event_found) = {
            let st = self.state.borrow();
            let empty = st.empty_schedule();
            let schedule = st.running_schedule().unwrap_or(&empty);
            let mut todos = st.semesters.todos.iter().enumerate();
            let todo = todos.find_map(|(i, t)| t.find(key, schedule, now).map(|(day, _)| (Source::Todo(i), Some(day))));
            let event = st.running_semester_index().and_then(|sem| {
                st.semesters.semesters[sem]
                    .schedule
                    .events
                    .iter()
                    .position(|e| e.key() == key && e.done.is_none())
                    .map(|i| (sem, i))
            });
            (todo, event)
        };
        let is_there = || [Subject::Todo(key.into()), Subject::Event(key.into())].iter().any(|s| self.is_there(s));
        if let Some((source, day)) = todo_found {
            self.tick_source(source, day);
        } else if let Some((sem, i)) = event_found {
            let mut ticked = false;
            self.commit(|s| {
                let Some(event) = s.semesters.get_mut(sem).and_then(|s| s.schedule.events.get_mut(i)) else {
                    return false;
                };
                ticked = event.done.is_none();
                event.done = ticked.then_some(now.date());
                true
            });
            if ticked {
                self.show_toast(ToastKind::Ticked, "", true);
            }
        } else if !is_there() {
            self.show_window();
            self.open_checklist(false);
        }
    }

    /// Puts the checklist on screen, when something about it changed.
    pub(super) fn refresh_todos(&self) {
        let fmt = self.format();
        let now = self.moment_now();
        let st = self.state.borrow();
        let schedule = st.schedule();
        let entries = st.semesters.checklist(now);
        let colors = view::color_indices(schedule);
        let mut ids = Vec::with_capacity(entries.len());
        let todos: Vec<TodoView> = entries
            .iter()
            .enumerate()
            .filter_map(|(i, entry)| {
                let first = i == 0 || entries[i - 1].group != entry.group;
                let (text, code, repeat, days) = match Line::at(entry.source, &st.semesters)? {
                    Line::Todo(todo) => {
                        let (repeat, days) = match &todo.due {
                            dili_core::Due::Date { .. } => (0, Vec::new()),
                            dili_core::Due::BeforeClass { .. } => (1, Vec::new()),
                            dili_core::Due::Weekly { days, .. } => (2, days.iter().map(|d| d.index() as i32).collect()),
                            dili_core::Due::Someday => (3, Vec::new()),
                        };
                        // The same line, ticked or not.
                        ids.push(format!("{:?}", Todo { ticked: None, ticked_for: None, ..todo.clone() }));
                        (todo.text, todo.course, repeat, days)
                    }
                    Line::Assignment(event) => {
                        let text = event.title.clone().unwrap_or_else(|| self.event_kind_name(&event));
                        let event = dili_core::Event { done: None, ..event };
                        ids.push(format!("{event:?}"));
                        (text, event.course, 0, Vec::new())
                    }
                };
                let color = schedule.courses.iter().position(|c| Some(&c.code) == code.as_ref());
                let base = TodoView {
                    text: text.into(),
                    code: code.unwrap_or_default().into(),
                    color: color.map_or(-1, |c| colors[c]),
                    group: entry.group as i32,
                    first,
                    ticked: entry.ticked,
                    repeat,
                    days: view::model(days),
                    ..Default::default()
                };
                let Some((date, time)) = entry.deadline else { return Some(base) };
                Some(TodoView {
                    offset: days_between(now.date(), date) as i32,
                    weekday: dili_core::weekday_of(date).index() as i32,
                    date: fmt.day_month(date.month() as u8, date.day() as u8).into(),
                    time: time.map(|t| fmt.time(t.minutes().into())).unwrap_or_default().into(),
                    ..base
                })
            })
            .collect();
        drop(st);
        let count = |group: i32| todos.iter().filter(|t| !t.ticked && t.group == group).count() as i32;
        let (open, late, today) = (todos.iter().filter(|t| !t.ticked).count() as i32, count(0), count(1));
        let same_lines = self.todos_shown.borrow().iter().map(|s| &s.id).eq(&ids);
        if !same_lines {
            // The short list points into the long one.
            self.todos_next.set_vec(Vec::new());
        }
        sync_lines(&self.todo_rows, &mut self.todos_shown.borrow_mut(), todos, ids);
        self.with_ui(|ui| {
            let app = ui.global::<App>();
            app.set_todos_open(open);
            app.set_todos_late(late);
            app.set_todos_today(today);
        });
        // While a line is being crossed out it stays.
        if !same_lines || !self.tick_timer.running() {
            self.show_next_todos();
        }
    }

    /// The side panel's short list: the first few that aren't ticked.
    fn show_next_todos(&self) {
        let next: Vec<i32> =
            self.todo_rows.iter().enumerate().filter(|(_, t)| !t.ticked).take(NEXT).map(|(i, _)| i as i32).collect();
        let model = &self.todos_next;
        for i in (0..model.row_count()).rev() {
            if model.row_data(i).is_some_and(|old| !next.contains(&old)) {
                model.remove(i);
            }
        }
        for (i, line) in next.iter().enumerate() {
            if model.row_data(i) != Some(*line) {
                model.insert(i, *line);
            }
        }
        while model.row_count() > next.len() {
            model.remove(model.row_count() - 1);
        }
    }

    /// `date` and `time`: the deadline it's about (a weekly line has several).
    pub(super) fn send_todo_reminder(&self, todo: &Todo, (date, time): Deadline) {
        let Some(ui) = self.ui.upgrade() else { return };
        let fmt = self.format();
        let now = self.moment_now();
        let key = todo.key((date, time));
        let r = self.state.borrow().settings.reminders.clone();
        let messages = ui.global::<Messages>();
        let days = days_between(now.date(), date) as i32;
        let variant = self.phrases.borrow_mut().next("reminder-todo");
        let mut body: Vec<String> = todo.course.clone().into_iter().collect();
        if days > 1 {
            body.push(fmt.day_month(date.month() as u8, date.day() as u8));
        }
        body.extend(time.map(|t| fmt.time(t.minutes().into())));
        let alarm = r.style == ReminderStyle::Alarm;
        let mut actions = vec![
            Action { label: messages.invoke_done_label().into(), argument: Some(format!("done|{key}")) },
            Action {
                label: messages.invoke_snooze_label(r.snooze.into(), fmt.number(r.snooze.into()).into()).into(),
                argument: Some(format!("snooze-todo|{key}")),
            },
        ];
        if alarm {
            actions.push(Action { label: String::new(), argument: None });
        }
        let toast = Toast {
            tag: toast_tag(&key),
            title: messages.invoke_todo_title(todo.text.as_str().into(), days, variant).into(),
            body: body.join("  ·  "),
            launch: "open-checklist".into(),
            alarm,
            sound: self.ring(&r),
            actions,
        };
        self.show_notification(&toast);
    }
}

/// Fits a line's text into a message.
pub(super) fn shorten(text: &str) -> String {
    if text.chars().count() <= 40 { text.to_owned() } else { text.chars().take(38).chain(['…']).collect() }
}

fn is_for_today(entry: &Entry) -> bool {
    matches!(entry.group, Group::Overdue | Group::Today)
}

/// Puts `new` in the place of what's there. False when that's the same.
fn replace_at<T: PartialEq>(list: &mut Vec<T>, i: usize, new: T) -> bool {
    match list.get_mut(i) {
        Some(old) if *old == new => return false,
        Some(old) => *old = new,
        None => list.push(new),
    }
    true
}

fn remove_line(semesters: &mut Semesters, source: Source) {
    match source {
        Source::Todo(i) if i < semesters.todos.len() => drop(semesters.todos.remove(i)),
        Source::Assignment(i) if i < semesters.current().schedule.events.len() => {
            drop(semesters.current_mut().schedule.events.remove(i));
        }
        _ => {}
    }
}

/// Updates the lines in place, like `sync_chips`: a line that stays keeps its row (and what's
/// moving in it), so ticking one doesn't disturb the others.
fn sync_lines(model: &VecModel<TodoView>, shown: &mut Vec<Shown>, new: Vec<TodoView>, ids: Vec<String>) {
    for i in (0..shown.len()).rev() {
        if !ids.contains(&shown[i].id) {
            model.remove(i);
            shown.remove(i);
        }
    }
    let count = new.len();
    for (i, (line, id)) in new.into_iter().zip(ids).enumerate() {
        // The model of days inside compares by identity, so lines are compared as text.
        let looks = format!("{line:?}{:?}", line.days.iter().collect::<Vec<_>>());
        match shown.get_mut(i) {
            Some(old) if old.id == id => {
                if old.looks != looks {
                    model.set_row_data(i, line);
                    old.looks = looks;
                }
            }
            _ => {
                model.insert(i, line);
                shown.insert(i, Shown { id, looks });
            }
        }
    }
    while shown.len() > count {
        model.remove(count);
        shown.remove(count);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sync(model: &VecModel<TodoView>, shown: &mut Vec<Shown>, lines: &[(&str, bool)]) {
        let new = lines.iter().map(|(text, ticked)| TodoView {
            text: (*text).into(),
            ticked: *ticked,
            days: view::model(vec![1]),
            ..Default::default()
        });
        sync_lines(model, shown, new.collect(), lines.iter().map(|(text, _)| (*text).to_owned()).collect());
        let now: Vec<_> = model.iter().map(|t| (t.text.to_string(), t.ticked)).collect();
        assert_eq!(now, lines.iter().map(|(text, ticked)| ((*text).to_owned(), *ticked)).collect::<Vec<_>>());
        assert_eq!(shown.len(), lines.len());
    }

    #[test]
    fn lines_update_in_place() {
        let (model, mut shown) = (VecModel::default(), Vec::new());
        sync(&model, &mut shown, &[("A", false), ("B", false), ("C", false)]);
        sync(&model, &mut shown, &[("A", false), ("B", true), ("C", false)]);
        sync(&model, &mut shown, &[("C", false), ("A", true)]);
        // Ticking one leaves the others alone: they're the very same rows (models inside compare by identity).
        let days = |i: usize| model.row_data(i).unwrap().days;
        let (first, second) = (days(0), days(1));
        sync(&model, &mut shown, &[("C", true), ("A", true)]);
        assert!(days(0) != first && days(1) == second);
        // Two lines can be exactly alike.
        sync(&model, &mut shown, &[("A", false), ("A", false), ("C", false), ("A", false)]);
        sync(&model, &mut shown, &[("A", true)]);
        sync(&model, &mut shown, &[]);
    }
}
