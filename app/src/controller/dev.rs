//! Dev options: test mode (working on a copy), test clock, jumping in time, sending sample
//! notifications, replaying UI moments, and loading test / worst-case schedules.

use super::*;

impl Controller {
    pub(super) fn set_dev_unlocked(&self, on: bool) {
        // They open right away once unlocked.
        self.update_settings(|s| {
            s.dev_unlocked = on;
            s.settings_open.retain(|g| g != "dev");
            if on {
                s.settings_open.push("dev".into());
            }
        });
        if !on {
            self.with_ui(|ui| ui.global::<Dev>().set_taps(0));
        }
    }

    pub(super) fn set_testing(&self, on: bool) {
        let before = self.state.borrow().schedule().clone();
        {
            let mut st = self.state.borrow_mut();
            if on == st.real.is_some() {
                return;
            }
            if let Some(real) = st.real.take() {
                let real = *real;
                (st.settings, st.semesters, st.clock) = (real.settings, real.semesters, real.clock);
                *self.undo.borrow_mut() = real.undo;
            } else {
                let now = st.clock.now();
                let real = Real {
                    settings: st.settings.clone(),
                    semesters: st.semesters.clone(),
                    clock: st.clock,
                    undo: self.undo.take(),
                };
                st.real = Some(Box::new(real));
                st.clock = Clock::Test(moment(now.date, now.time), Some(std::time::Instant::now()));
            }
        }
        self.forget_sent_reminders();
        self.week_shift.set(0);
        self.with_ui(|ui| {
            ui.global::<App>().set_picked(-1);
            ui.global::<Dev>().set_nothing(false);
        });
        self.refit_todo_draft(&before);
        self.refresh_all();
    }

    pub(super) fn load_test_schedule(&self) {
        let now = self.test_now();
        self.commit(|s| {
            let semester = s.current_mut();
            let week = semester.schedule.week.clone();
            semester.schedule = crate::devtools::test_schedule(&week, now.date());
            // Add an upcoming semester so "Semester break" can show a countdown to it.
            if s.semesters.len() == 1 {
                let starts = days_after(now.date(), 55);
                let ends = days_after(starts, 16 * 7);
                s.semesters.push(Semester {
                    name: "Next term".into(),
                    schedule: Schedule { week, starts: Some(starts), ends: Some(ends), ..Default::default() },
                });
            }
            true
        });
        self.add_extras();
    }

    pub(super) fn load_worst_schedule(&self) {
        let today = self.test_now().date();
        self.week_shift.set(0);
        self.commit(|s| {
            *s = crate::devtools::worst_schedule(today);
            true
        });
        self.with_ui(|ui| {
            ui.global::<App>().set_picked(-1);
            ui.global::<Dev>().set_nothing(false);
        });
    }

    /// Online classes, plans and a checklist on top of what's there (`--extras`, and part of
    /// the test schedule).
    pub fn add_extras(&self) {
        let (now, arabic) = (self.test_now(), self.format().language.right_to_left);
        self.commit(|s| {
            crate::devtools::add_extras(s, now, arabic);
            true
        });
    }

    /// So a reminder comes again when the pretended time goes back.
    pub(super) fn forget_sent_reminders(&self) {
        self.stop_reminder_sound();
        *self.reminders.borrow_mut() = Engine::default();
        *self.live_classes.borrow_mut() = None;
    }

    pub(super) fn test_now(&self) -> jiff::civil::DateTime {
        self.moment_now()
    }

    pub(super) fn test_running(&self) -> bool {
        !matches!(self.state.borrow().clock, Clock::Test(_, None))
    }

    pub(super) fn set_test_time(&self, to: jiff::civil::DateTime, running: bool) {
        {
            let mut st = self.state.borrow_mut();
            if st.real.is_none() {
                return;
            }
            if to < moment(st.clock.now().date, st.clock.now().time) {
                st.settings.event_reminders_sent.clear();
            }
            st.clock = Clock::Test(to, running.then(std::time::Instant::now));
        }
        self.forget_sent_reminders();
        self.with_ui(|ui| ui.global::<Dev>().set_nothing(false));
        self.tick();
    }

    /// 0 ten minutes before the next class, 1 a class starts (a minute before, then on), 2 just
    /// past midnight, 3 the evening before the next event, 4 a holiday, 5 after the semester,
    /// 6 and 7 ten minutes before an online class and before a plan.
    pub(super) fn test_jump(&self, to: i32) {
        let now = self.test_now();
        let target = {
            let st = self.state.borrow();
            let schedule = st.schedule();
            let time = TimeOfDay::new(now.hour() as u16, now.minute() as u16).unwrap_or(TimeOfDay::MIDNIGHT);
            let class = match dili_core::status(schedule, now.date(), time) {
                dili_core::Status::Next { block, days_ahead } => {
                    Some(moment(days_after(now.date(), days_ahead.into()), block.start))
                }
                // In a class: the one after it.
                _ => (0..200).find_map(|n| {
                    let date = days_after(now.date(), n);
                    schedule.classes_on(date).iter().map(|b| moment(date, b.start)).find(|m| *m > now)
                }),
            };
            let before =
                |m: jiff::civil::DateTime, minutes: i64| m.checked_sub(jiff::Span::new().minutes(minutes)).ok();
            match to {
                0 => class.and_then(|m| before(m, 10)),
                1 => class.and_then(|m| before(m, 1)),
                2 => Some(days_after(now.date(), 1).at(0, 20, 0, 0)),
                3 => schedule
                    .events
                    .iter()
                    .filter(|e| e.kind.is_timed() && e.date > now.date())
                    .map(|e| days_after(e.date, -1).at(19, 59, 0, 0))
                    .find(|m| *m > now),
                4 => schedule
                    .events
                    .iter()
                    .find(|e| !e.kind.is_timed() && e.date > now.date())
                    .map(|e| e.date.at(9, 0, 0, 0)),
                5 => {
                    // Past the semester's last day AND its last timed exam, into semester break.
                    let last_exam = schedule.events.iter().filter(|e| e.kind.is_timed()).map(|e| e.date).max();
                    schedule.ends.into_iter().chain(last_exam).max().map(|d| days_after(d, 1).at(9, 0, 0, 0))
                }
                _ => (0..60).find_map(|n| {
                    let date = days_after(now.date(), n);
                    let week_of = schedule.week_start(date).to_string();
                    let on = st.agenda().on(date).into_iter().filter(|h| match h.what {
                        dili_core::What::Class(b) => to == 6 && schedule.is_online(&b, &week_of),
                        dili_core::What::Plan(_) => to == 7,
                    });
                    on.filter_map(|h| before(moment(date, h.start), 10)).find(|m| *m > now)
                }),
            }
        };
        match target {
            Some(target) => {
                self.set_test_time(target, true);
                // A class about to start: a moment later it does.
                if to == 1
                    && let Ok(start) = target.checked_add(jiff::Span::new().minutes(1))
                {
                    slint::Timer::single_shot(Duration::from_millis(1500), move || {
                        if let Some(c) = current() {
                            let mut st = c.state.borrow_mut();
                            if st.real.is_some() {
                                st.clock = Clock::Test(start, Some(std::time::Instant::now()));
                            }
                            drop(st);
                            c.tick();
                        }
                    });
                }
            }
            None => self.with_ui(|ui| ui.global::<Dev>().set_nothing(true)),
        }
    }

    /// 0 a class, 1 an alarm, 2 a quiz tomorrow, 3 a quiz in an hour, 4 several events at once,
    /// 5 a class again after Snooze, 6 a plan, 7 an online class, 8 something on the checklist,
    /// 9 post-class "Were you there?" attendance prompt.
    pub(super) fn test_send(&self, what: i32) {
        let now = self.state.borrow().clock.now();
        let at = self.test_now();
        if what == 9 {
            let (session, schedule) = {
                let st = self.state.borrow();
                let sched = st.schedule();
                let session = sched.blocks().first().map(|b| dili_core::ClassSession {
                    course: b.course,
                    code: sched.courses[b.course].code.clone(),
                    date: now.date,
                    start: b.start,
                    end: b.end,
                    status: None,
                });
                (session, sched.clone())
            };
            match session {
                Some(session) => self.send_attendance_prompt(&session, &schedule),
                None => self.with_ui(|ui| ui.global::<Dev>().set_nothing(true)),
            }
            return;
        }
        if what >= 6 {
            return self.test_send_new(what);
        }
        let class = self.state.borrow().schedule().blocks().first().copied();
        let Some(class) = class else {
            self.with_ui(|ui| ui.global::<Dev>().set_nothing(true));
            return;
        };
        if what <= 1 || what == 5 {
            let snooze = if what == 5 { self.state.borrow().settings.reminders.snooze.into() } else { 0 };
            let fire = Fire {
                about: About::Class { course: class.course, meeting: class.meeting },
                date: now.date,
                start: class.start,
                minutes_to_start: (10 - snooze).max(1),
            };
            let style = match what {
                0 => Some(ReminderStyle::Notification),
                1 => Some(ReminderStyle::Alarm),
                _ => None,
            };
            self.send_reminder(&fire, style);
            return;
        }
        let codes: Vec<String> = self.state.borrow().schedule().courses.iter().map(|c| c.code.clone()).collect();
        let event = |i: usize, kind, when: jiff::civil::DateTime| dili_core::Event {
            kind,
            course: codes.get(i % codes.len()).cloned(),
            title: None,
            date: when.date(),
            until: None,
            done: None,
            time: TimeOfDay::new(when.hour() as u16, when.minute() as u16),
            room: None,
            color: None,
            hue: None,
            emoji: None,
            reminders: None,
        };
        let hour = at.checked_add(jiff::Span::new().minutes(60)).unwrap_or(at);
        let day = |n| days_after(now.date, n).at(10, 0, 0, 0);
        let events = match what {
            2 => vec![event(0, EventKind::Quiz, day(1))],
            3 => vec![event(0, EventKind::Quiz, hour)],
            _ => vec![
                event(0, EventKind::Quiz, day(1)),
                event(1, EventKind::Midterm, day(3)),
                event(2, EventKind::Assignment, day(7)),
            ],
        };
        self.announce(&events, &[], &now);
    }

    /// What `test_send` can only take from the schedule itself.
    fn test_send_new(&self, what: i32) {
        let now = self.state.borrow().clock.now();
        let (about, start, todo) = {
            let st = self.state.borrow();
            let schedule = st.schedule();
            let online = schedule.blocks().into_iter().find(|b| schedule.courses[b.course].online);
            let plan = st.semesters.plans.iter().position(|p| p.place.is_some()).unwrap_or(0);
            let open =
                st.semesters.checklist(self.test_now()).into_iter().filter(|e| !e.ticked && e.deadline.is_some());
            let todo = open.filter(|e| e.group > dili_core::Group::Overdue).find_map(|e| match e.source {
                dili_core::Source::Todo(i) => st.semesters.todos.get(i).cloned().zip(e.deadline),
                dili_core::Source::Assignment(_) => None,
            });
            match what {
                6 => (
                    st.semesters.plans.get(plan).map(|_| About::Plan(plan)),
                    st.semesters.plans.get(plan).map(|p| p.start),
                    None,
                ),
                7 => (
                    online.map(|b| About::Class { course: b.course, meeting: b.meeting }),
                    online.map(|b| b.start),
                    None,
                ),
                _ => (None, None, todo),
            }
        };
        if let Some((todo, deadline)) = todo {
            self.send_todo_reminder(&todo, deadline);
        } else if let (Some(about), Some(start)) = (about, start) {
            self.send_reminder(&Fire { about, date: now.date, start, minutes_to_start: 10 }, None);
        } else {
            self.with_ui(|ui| ui.global::<Dev>().set_nothing(true));
        }
    }

    /// 0 the next message, 1–3 a class starts, ends, the last one ends, 4 the card about
    /// dates, 5 the language card, 6 the welcome tour, 7 the checklist's last tick, 8 the box
    /// that asks for a link, 9 the startup semester dates prompt, 10 another-copy banner.
    pub(super) fn test_replay(&self, what: i32) {
        const TOASTS: [ToastKind; 35] = [
            ToastKind::Added,
            ToastKind::Saved,
            ToastKind::Moved,
            ToastKind::Deleted,
            ToastKind::TodoDeleted,
            ToastKind::Hidden,
            ToastKind::Shown,
            ToastKind::Cancelled,
            ToastKind::CancelledDay,
            ToastKind::Restored,
            ToastKind::Clash,
            ToastKind::EventAdded,
            ToastKind::EventSaved,
            ToastKind::EventDeleted,
            ToastKind::SemesterDeleted,
            ToastKind::SampleLoaded,
            ToastKind::Cleared,
            ToastKind::Past,
            ToastKind::Ticked,
            ToastKind::Online,
            ToastKind::InPerson,
            ToastKind::FileLoaded,
            ToastKind::WeekHidden,
            ToastKind::Reloaded,
            ToastKind::RetroUnlocked,
            ToastKind::ThemeSaved,
            ToastKind::ThemeDeleted,
            ToastKind::UndoneBack,
            ToastKind::UndoneGone,
            ToastKind::UndoneChanged,
            ToastKind::Undone,
            ToastKind::RedoneBack,
            ToastKind::RedoneGone,
            ToastKind::RedoneChanged,
            ToastKind::Redone,
        ];
        let code = self.state.borrow().schedule().courses.first().map_or("CS 201".to_owned(), |c| c.code.clone());
        // Out of the way, so the message or card can be seen.
        self.with_ui(|ui| ui.global::<App>().set_settings_open(false));
        match what {
            0 => {
                let i = self.next_toast.get();
                self.next_toast.set((i + 1) % TOASTS.len());
                self.with_ui(|ui| {
                    ui.global::<ToastState>().set_subject_2("MATH 202".into());
                    ui.global::<ToastState>().set_n(2);
                    ui.global::<App>().set_settings_open(true);
                });
                // What Undo/Redo did, theme toasts, and a file that was the same have nothing to undo.
                let undo = i < TOASTS.len() - 12;
                self.show_toast(TOASTS[i], &code, undo);
                // As after "Add a quiz to this class".
                self.with_ui(|ui| ui.global::<ToastState>().set_edit(TOASTS[i] == ToastKind::EventAdded));
            }
            1..=3 => self.show_moment(what, &code),
            4 => self.with_ui(|ui| ui.global::<App>().set_dates_tip(true)),
            5 => self.with_ui(|ui| ui.global::<App>().invoke_play_language_card()),
            7 => self.show_moment(4, ""),
            8 => {
                self.link_course.set(0);
                self.with_ui(|ui| ui.global::<LinkDialog>().invoke_show(code.into()));
            }
            9 => {
                let name = self.state.borrow().semesters.current().name.clone();
                self.with_ui(|ui| ui.global::<NameDialog>().invoke_show_missing_dates(name.into()));
            }
            10 => self.warn(Some(Warning::OtherCopy)),
            _ => self.with_ui(|ui| {
                ui.global::<App>().set_welcome_step(0);
                ui.global::<App>().set_show_welcome(true);
            }),
        }
    }
}
