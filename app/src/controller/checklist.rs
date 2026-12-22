//! The checklist: its lines on screen, the panel to add or change one, ticking, and reminders.

use dili_core::{Entry, Group, Source, Todo};

use super::*;

/// How many lines the week's side panel shows.
const NEXT: usize = 3;

impl Controller {
    /// Opens the page; `write` puts the cursor in the box for a new line.
    pub(super) fn open_checklist(&self, write: bool) {
        self.with_ui(|ui| {
            let app = ui.global::<App>();
            app.set_picked(-1);
            app.set_calendar_open(false);
            app.set_checklist_open(true);
            app.set_settings_open(false);
        });
        self.set_todo_draft(TodoDraft::new(self.moment_now()), "");
        if write {
            self.write_todo();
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
            match entry.source {
                Source::Todo(i) => {
                    let todo = &st.semesters.todos[i];
                    (TodoDraft::edit(i, todo, schedule, now), todo.text.clone())
                }
                Source::Assignment(i) => {
                    let event = &schedule.events[i];
                    let text = event.title.clone().unwrap_or_else(|| self.event_kind_name(event));
                    (TodoDraft::edit_assignment(i, event, schedule, now), text)
                }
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
        let leads = d.leads();
        self.with_ui(|ui| {
            let e = ui.global::<TodoEditor>();
            e.set_editing(d.source.is_some());
            e.set_course(d.course.map_or(-1, |i| i as i32));
            e.set_when(d.when as i32);
            e.set_date(fmt.date(d.date.year().into(), d.date.month() as u8, d.date.day() as u8).into());
            e.set_weekday(dili_core::weekday_of(d.date).index() as i32);
            e.set_time(d.time.map(|t| fmt.time(t.minutes().into())).unwrap_or_default().into());
            e.set_minutes(d.time.map_or(-1, |t| t.minutes().into()));
            e.set_day_order(view::model(plans::day_order(schedule, fmt.language.right_to_left)));
            e.set_days(view::model(d.days.to_vec()));
            let on = EventLead::CHOICES.iter().take(crate::todos::LEADS).map(|l| leads.contains(l)).collect();
            e.set_leads(view::model(on));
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
            d.build(&e.get_text(), st.schedule()).map(|built| (d.source, built))
        };
        let (source, built) = match built {
            Ok(built) => built,
            Err(problem) => {
                e.set_problem_v(self.phrases.borrow_mut().next("todo-problem"));
                return e.set_problem(problem);
            }
        };
        let changed = self.commit(|s| {
            // It may move between the checklist's own lines and the calendar.
            match (source, built) {
                (Some(Source::Todo(i)), Built::Todo(todo)) => {
                    let old = &mut s.todos[i];
                    if *old == todo {
                        return false;
                    }
                    *old = todo;
                }
                (Some(Source::Assignment(i)), Built::Assignment(event)) => {
                    let events = &mut s.current_mut().schedule.events;
                    if events[i] == event {
                        return false;
                    }
                    events[i] = event;
                }
                (old, built) => {
                    match old {
                        Some(Source::Todo(i)) => {
                            s.todos.remove(i);
                        }
                        Some(Source::Assignment(i)) => {
                            s.current_mut().schedule.events.remove(i);
                        }
                        None => {}
                    }
                    match built {
                        Built::Todo(todo) => s.todos.push(todo),
                        Built::Assignment(event) => s.current_mut().schedule.events.push(event),
                    }
                }
            }
            s.current_mut().schedule.sort_events();
            true
        });
        if changed {
            self.play_effect(Effect::Save);
        }
        self.clear_todo_draft();
        // Ready for the next one.
        if source.is_none() {
            self.write_todo();
        }
    }

    pub(super) fn delete_todo(&self, source: Source) {
        let text = self.source_text(source);
        let deleted = self.commit_with_toast(
            |s| {
                match source {
                    Source::Todo(i) => drop(s.todos.remove(i)),
                    Source::Assignment(i) => drop(s.current_mut().schedule.events.remove(i)),
                }
                true
            },
            ToastKind::Deleted,
            &shorten(&text),
        );
        if deleted {
            self.clear_todo_draft();
            self.play_effect(Effect::Delete);
        }
    }

    pub(super) fn entry(&self, index: i32) -> Option<Entry> {
        let now = self.moment_now();
        self.state.borrow().semesters.checklist(now).get(usize::try_from(index).ok()?).copied()
    }

    fn source_text(&self, source: Source) -> String {
        let st = self.state.borrow();
        match source {
            Source::Todo(i) => st.semesters.todos[i].text.clone(),
            Source::Assignment(i) => self.event_subject(&st.schedule().events[i]),
        }
    }

    /// Ticks a line of the checklist, or unticks it. The last one for today gets confetti.
    pub(super) fn tick_todo(&self, index: i32) {
        let Some(entry) = self.entry(index) else { return };
        self.tick_source(entry.source);
        let for_today = |e: &Entry| matches!(e.group, Group::Overdue | Group::Today);
        if entry.ticked || !for_today(&entry) {
            return;
        }
        let left = self.state.borrow().semesters.checklist(self.moment_now());
        if !left.iter().any(|e| for_today(e) && !e.ticked) {
            self.celebrate_list();
        }
    }

    pub(super) fn celebrate_list(&self) {
        let motion = self.motion.get().unwrap_or_else(dili_platform::animations_enabled);
        if motion && self.state.borrow().settings.class_moments {
            self.show_moment(4, "");
        }
    }

    fn tick_source(&self, source: Source) {
        let now = self.moment_now();
        let mut ticked = false;
        self.commit(|s| {
            match source {
                Source::Todo(i) => {
                    let schedule = s.current().schedule.clone();
                    ticked = s.todos[i].toggle(&schedule, now);
                }
                Source::Assignment(i) => {
                    let event = &mut s.current_mut().schedule.events[i];
                    ticked = event.done.is_none();
                    event.done = ticked.then_some(now.date());
                }
            }
            true
        });
        if ticked {
            self.show_toast(ToastKind::Ticked, "", true);
        }
    }

    /// "Done" on a notification: `key` names the line (see [`Todo::key`] and `Event::key`).
    pub(super) fn done_from_notification(&self, key: &str) {
        let now = self.moment_now();
        let source = {
            let st = self.state.borrow();
            let schedule = st.schedule();
            let todo = st.semesters.todos.iter().position(|t| t.key(schedule, now).as_deref() == Some(key));
            let event = schedule.events.iter().position(|e| e.key() == key);
            todo.map(Source::Todo).or(event.map(Source::Assignment))
        };
        // Already ticked (or gone): leave it so.
        let open =
            |s: &Source| self.state.borrow().semesters.checklist(now).iter().any(|e| e.source == *s && !e.ticked);
        if let Some(source) = source.filter(open) {
            self.tick_source(source);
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
        let todos: Vec<TodoView> = entries
            .iter()
            .enumerate()
            .map(|(i, entry)| {
                let first = i == 0 || entries[i - 1].group != entry.group;
                let (text, code, repeat, days) = match entry.source {
                    Source::Todo(i) => {
                        let todo = &st.semesters.todos[i];
                        let (repeat, days) = match &todo.due {
                            dili_core::Due::Date { .. } => (0, Vec::new()),
                            dili_core::Due::BeforeClass { .. } => (1, Vec::new()),
                            dili_core::Due::Weekly { days, .. } => (2, days.iter().map(|d| d.index() as i32).collect()),
                            dili_core::Due::Someday => (3, Vec::new()),
                        };
                        (todo.text.clone(), todo.course.clone(), repeat, days)
                    }
                    Source::Assignment(i) => {
                        let event = &schedule.events[i];
                        let text = event.title.clone().unwrap_or_else(|| self.event_kind_name(event));
                        (text, event.course.clone(), 0, Vec::new())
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
                let Some((date, time)) = entry.deadline else { return base };
                TodoView {
                    offset: days_between(now.date(), date) as i32,
                    weekday: dili_core::weekday_of(date).index() as i32,
                    date: fmt.day_month(date.month() as u8, date.day() as u8).into(),
                    time: time.map(|t| fmt.time(t.minutes().into())).unwrap_or_default().into(),
                    ..base
                }
            })
            .collect();
        drop(st);
        // The models inside compare by identity, so the lines are compared as text.
        let key = format!(
            "{}|{}",
            fmt.language.code,
            todos
                .iter()
                .map(|t| {
                    let days: Vec<i32> = t.days.iter().collect();
                    format!("{t:?}{days:?}")
                })
                .collect::<String>()
        );
        if *self.todos_key.borrow() == key {
            return;
        }
        *self.todos_key.borrow_mut() = key;
        let open: Vec<usize> = (0..todos.len()).filter(|&i| !todos[i].ticked).collect();
        let count = |group: i32| open.iter().filter(|&&i| todos[i].group == group).count() as i32;
        let (late, today) = (count(0), count(1));
        self.with_ui(|ui| {
            let app = ui.global::<App>();
            // The short list points into the long one.
            app.set_todos_next(view::model(Vec::new()));
            app.set_todos_open(open.len() as i32);
            app.set_todos_late(late);
            app.set_todos_today(today);
            app.set_todos(view::model(todos));
            app.set_todos_next(view::model(open.iter().take(NEXT).map(|i| *i as i32).collect()));
        });
    }

    pub(super) fn send_todo_reminder(&self, todo: &Todo) {
        let Some(ui) = self.ui.upgrade() else { return };
        let fmt = self.format();
        let now = self.moment_now();
        let (deadline, key, r) = {
            let st = self.state.borrow();
            let schedule = st.schedule();
            (todo.deadline(schedule, now), todo.key(schedule, now), st.settings.reminders.clone())
        };
        let (Some((date, time)), Some(key)) = (deadline, key) else { return };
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
                label: messages.invoke_snooze_label(fmt.number(r.snooze.into()).into()).into(),
                argument: Some(format!("snooze-todo|{key}")),
            },
        ];
        if alarm {
            actions.push(Action { label: String::new(), argument: None });
        }
        let toast = Toast {
            tag: key.chars().take(60).collect(),
            title: messages.invoke_todo_title(todo.text.as_str().into(), days, variant).into(),
            body: body.join("  ·  "),
            launch: "open-checklist".into(),
            alarm,
            sound: self.ring(&r),
            actions,
        };
        self.report(dili_platform::show_toast(&toast, Arc::new(on_notification_click)).err());
    }
}

/// Fits a line's text into a message.
fn shorten(text: &str) -> String {
    if text.chars().count() <= 40 { text.to_owned() } else { text.chars().take(38).chain(['…']).collect() }
}
