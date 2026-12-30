//! Controller unit and integration tests driving the real `AppWindow` through Slint's
//! headless testing backend.

use std::{
    path::PathBuf,
    sync::{
        OnceLock,
        atomic::{AtomicUsize, Ordering},
        mpsc,
    },
};

use dili_core::{
    Course, CourseColor, Due, Event, EventKind, LocalizedText, Meeting, Plan, Schedule, Semester, Semesters, TimeOfDay,
    Todo, Weekday,
};
use dili_storage::{Settings, Store};
use jiff::civil::{Date, DateTime};

use super::*;
use crate::{ThemeEditor, ThemeState};

type Job = Box<dyn FnOnce() + Send>;

static NEXT_DIR: AtomicUsize = AtomicUsize::new(0);

/// Runs a test body on the single thread that owns Slint's headless testing backend.
/// Slint requires `AppWindow` to be created on the thread that initialized the platform, so a
/// dedicated worker thread lets `cargo test` run normally without `--test-threads=1`.
fn on_slint_thread<F: FnOnce() + Send + 'static>(f: F) {
    static WORKER: OnceLock<mpsc::Sender<Job>> = OnceLock::new();
    let tx = WORKER.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<Job>();
        std::thread::Builder::new()
            .name("slint-test".into())
            .spawn(move || {
                i_slint_backend_testing::init_no_event_loop();
                while let Ok(job) = rx.recv() {
                    job();
                }
            })
            .expect("spawn slint test thread");
        tx
    });
    let (done_tx, done_rx) = mpsc::channel();
    tx.send(Box::new(move || {
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f));
        let _ = done_tx.send(result);
    }))
    .expect("send test to slint thread");
    if let Err(payload) = done_rx.recv().expect("slint test thread exited") {
        std::panic::resume_unwind(payload);
    }
}

struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        let n = NEXT_DIR.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("dili-schedule-test-{}-{tag}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temp test dir");
        Self(dir)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A real `AppWindow` wired to a real `Controller`, backed by a temporary `Store` and a frozen
/// clock so tests are deterministic, never touch user files, and never make sound.
struct Harness {
    ui: AppWindow,
    controller: Rc<Controller>,
    store: Store,
    _dir: TempDir,
}

impl Harness {
    fn new_with_reminders(tag: &str, now: DateTime, semesters: Semesters, reminders: bool) -> Self {
        let dir = TempDir::new(tag);
        let store = Store::at(&dir.0);
        let mut settings = Settings {
            language: Some("en".into()),
            onboarded: true,
            dates_tip_done: true,
            sound_effects: false,
            class_moments: false,
            ..Settings::default()
        };
        settings.reminders.enabled = reminders;
        store.save_settings(&settings).expect("save initial settings");
        store.save_semesters(&semesters).expect("save initial schedule");

        let ui = AppWindow::new().expect("create AppWindow");
        let controller = Controller::new(
            &ui,
            State {
                store: store.clone(),
                settings,
                semesters,
                warnings: Vec::new(),
                clock: Clock::Test(now, None),
                real: None,
            },
        );
        controller.motion.set(Some(true));
        Harness { ui, controller, store, _dir: dir }
    }

    fn new(tag: &str, now: DateTime, semesters: Semesters) -> Self {
        Self::new_with_reminders(tag, now, semesters, false)
    }

    fn set_now(&self, now: DateTime) {
        self.controller.state.borrow_mut().clock = Clock::Test(now, None);
    }

    fn saved_semesters(&self) -> Semesters {
        self.store.load_semesters().value
    }

    fn saved_settings(&self) -> Settings {
        self.store.load_settings().value
    }
}

fn at(h: u16, m: u16) -> TimeOfDay {
    TimeOfDay::new(h, m).unwrap()
}

fn sample_course(code: &str, name: &str, day: Weekday, start: TimeOfDay, end: TimeOfDay) -> Course {
    Course {
        code: code.into(),
        name: LocalizedText::from(name),
        color: CourseColor::Violet,
        crn: None,
        section: None,
        units: Some(3),
        instructor: Some("Dr. Test".into()),
        reminders: None,
        meetings: vec![Meeting { days: vec![day], start, end, room: Some("B101".into()), link: None, online: false }],
        hidden: None,
        hue: None,
        emoji: None,
        link: None,
        online: false,
        attendance_limit: None,
        already_missed: 0,
    }
}

fn base_semesters(today: Date) -> Semesters {
    let starts = days_after(today, -30);
    let ends = days_after(today, 60);
    let schedule = Schedule {
        week: vec![Weekday::Sun, Weekday::Mon, Weekday::Tue, Weekday::Wed, Weekday::Thu],
        starts: Some(starts),
        ends: Some(ends),
        courses: vec![
            sample_course("CS 201", "Data Structures", Weekday::Tue, at(8, 0), at(8, 50)),
            sample_course("MATH 202", "Linear Algebra", Weekday::Wed, at(10, 0), at(10, 50)),
        ],
        cancelled: Vec::new(),
        switched: Vec::new(),
        events: vec![Event {
            kind: EventKind::Quiz,
            course: Some("CS 201".into()),
            title: Some("Quiz 1".into()),
            date: days_after(today, 1),
            until: None,
            time: Some(at(11, 0)),
            room: Some("B101".into()),
            color: None,
            hue: None,
            emoji: None,
            reminders: None,
            done: None,
        }],
        attendance_since: Some(today),
        attendance: Vec::new(),
    };
    Semesters {
        active: 0,
        semesters: vec![Semester { name: "Fall 2026".into(), schedule }],
        plans: vec![Plan {
            name: "Gym".into(),
            emoji: Some("🏋️".into()),
            color: CourseColor::Red,
            hue: None,
            days: vec![Weekday::Tue],
            dates: Vec::new(),
            start: at(17, 0),
            end: at(18, 0),
            place: Some("Campus Gym".into()),
            reminders: None,
            skipped: Vec::new(),
        }],
        todos: vec![
            Todo {
                text: "First task".into(),
                course: Some("CS 201".into()),
                due: Due::Date { date: today, time: Some(at(22, 0)) },
                reminders: None,
                ticked: None,
                ticked_for: None,
            },
            Todo {
                text: "Second task".into(),
                course: None,
                due: Due::Date { date: today, time: Some(at(23, 0)) },
                reminders: None,
                ticked: None,
                ticked_for: None,
            },
        ],
    }
}

fn chip(minutes: i32, on: bool) -> LeadView {
    LeadView { minutes, label: minutes.to_string().into(), on }
}

#[test]
fn snooze_arguments_round_trip() {
    let date = jiff::civil::date(2026, 12, 23);
    let argument = format!("{date}|10|A|B 1");
    let expected = Subject::Class { code: "A|B 1".into(), date, start: TimeOfDay::from_minutes(10).unwrap() };
    assert_eq!(snoozed_class(&argument), Some(expected));
    assert_eq!(snoozed_class("10|CS 201"), None);
}

#[test]
fn chips_update_in_place() {
    let model = VecModel::from(vec![chip(5, false), chip(10, true), chip(15, false)]);
    sync_chips(&model, &[chip(5, false), chip(10, true), chip(15, false), chip(30, true)]);
    assert_eq!(model.iter().map(|c| c.minutes).collect::<Vec<_>>(), [5, 10, 15, 30]);
    sync_chips(&model, &[chip(5, true), chip(10, true), chip(15, false)]);
    assert_eq!(model.iter().map(|c| (c.minutes, c.on)).collect::<Vec<_>>(), [(5, true), (10, true), (15, false)]);
    // Reversed for right-to-left, with a chip in the middle added.
    sync_chips(&model, &[chip(15, false), chip(10, true), chip(5, true)]);
    assert_eq!(model.iter().map(|c| c.minutes).collect::<Vec<_>>(), [15, 10, 5]);
}

#[test]
fn pause_stops_reminders_and_holds_next_morning() {
    on_slint_thread(|| {
        let tue = jiff::civil::date(2026, 12, 22);
        let wed = jiff::civil::date(2026, 12, 23);
        let mut sem = base_semesters(tue);
        // Keep only future reminders (Wed 11:00 quiz whose 1d lead fires Tue 20:00, and Tue 08:00 class).
        sem.todos.clear();
        sem.semesters[0].schedule.events[0].reminders = Some(vec![EventLead::Days(1), EventLead::Minutes(60)]);
        // Start at 07:45 (before the 10-min class lead at 07:50 and before Tue 20:00 quiz lead).
        let h = Harness::new_with_reminders("pause", tue.at(7, 45, 0, 0), sem, true);
        let rem = h.ui.global::<ReminderState>();

        assert!(!rem.get_paused());
        assert!(h.saved_settings().event_reminders_sent.is_empty());

        rem.invoke_toggle_pause();
        assert!(rem.get_paused());
        assert_eq!(h.saved_settings().reminders.paused_on.as_deref(), Some("2026-12-22"));

        // While paused, ticking right before class (07:55) and after the evening quiz reminder (20:05) sends nothing.
        h.set_now(tue.at(7, 55, 0, 0));
        h.controller.tick();
        h.set_now(tue.at(20, 5, 0, 0));
        h.controller.tick();
        assert!(h.saved_settings().event_reminders_sent.is_empty());

        // Early the next morning (before 08:00), pause is over for today, yet yesterday's held
        // evening reminder waits until morning instead of waking the student at 06:30.
        h.set_now(wed.at(6, 30, 0, 0));
        h.controller.tick();
        assert!(!rem.get_paused());
        assert!(h.saved_settings().event_reminders_sent.is_empty());

        // Toggling pause on and off on the same day persists both transitions cleanly.
        rem.invoke_toggle_pause();
        assert!(rem.get_paused());
        assert_eq!(h.saved_settings().reminders.paused_on.as_deref(), Some("2026-12-23"));
        rem.invoke_toggle_pause();
        assert!(!rem.get_paused());
        assert_eq!(h.saved_settings().reminders.paused_on, None);
    });
}

#[test]
fn undo_with_checklist_line_open_refits_and_clears_draft() {
    on_slint_thread(|| {
        let tue = jiff::civil::date(2026, 12, 22);
        let h = Harness::new("undo-checklist", tue.at(10, 0, 0, 0), base_semesters(tue));
        let app = h.ui.global::<App>();
        let todo = h.ui.global::<TodoEditor>();

        app.invoke_open_checklist(false);
        // Open "First task" (row 0) for editing, delete "Second task" (row 1), then Undo.
        app.invoke_edit_todo(0);
        assert!(todo.get_editing());
        assert_eq!(todo.get_text(), "First task");

        app.invoke_delete_todo(1);
        assert_eq!(h.saved_semesters().todos.len(), 1);
        assert!(todo.get_editing());

        app.invoke_undo();
        assert_eq!(h.saved_semesters().todos.len(), 2);
        // The edited line still exists, so the open panel keeps it and saving updates it in place.
        assert!(todo.get_editing());
        todo.set_text("First task updated".into());
        todo.invoke_save();
        assert_eq!(h.saved_semesters().todos[0].text, "First task updated");

        // Now add a brand-new line, open it in the editor, and Undo its creation: the panel must
        // clear cleanly rather than holding a stale draft.
        todo.set_text("Temporary item".into());
        todo.invoke_save();
        let count = app.get_todos().row_count();
        let idx = (0..count)
            .find(|&i| app.get_todos().row_data(i).is_some_and(|r| r.text == "Temporary item"))
            .expect("new todo row");
        app.invoke_edit_todo(idx as i32);
        assert!(todo.get_editing());
        assert_eq!(todo.get_text(), "Temporary item");

        app.invoke_undo();
        assert!(!todo.get_editing());
        assert_eq!(todo.get_text(), "");
        assert!(h.saved_semesters().todos.iter().all(|t| t.text != "Temporary item"));
    });
}

#[test]
fn two_quick_ticks_save_both_and_update_short_list_after_cross_out() {
    on_slint_thread(|| {
        let tue = jiff::civil::date(2026, 12, 22);
        let mut sem = base_semesters(tue);
        sem.todos.push(Todo {
            text: "Third task".into(),
            course: None,
            due: Due::Date { date: tue, time: Some(at(23, 30)) },
            reminders: None,
            ticked: None,
            ticked_for: None,
        });
        let h = Harness::new("quick-ticks", tue.at(10, 0, 0, 0), sem);
        let app = h.ui.global::<App>();

        assert_eq!(app.get_todos_open(), 3);
        assert_eq!(app.get_todos_next().row_count(), 3);

        // Tick row 0, then 100 ms later (mid-cross-out) tick row 1.
        app.invoke_tick_todo(0);
        i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(100));
        app.invoke_tick_todo(1);

        // Both ticks are saved immediately, while the short list waits for the cross-out animation.
        let on_disk = h.saved_semesters();
        assert_eq!(on_disk.todos[0].ticked, Some(tue));
        assert_eq!(on_disk.todos[1].ticked, Some(tue));
        assert_eq!(on_disk.todos[2].ticked, None);
        assert_eq!(app.get_todos_open(), 1);
        assert_eq!(app.get_todos_today(), 1);
        assert_eq!(app.get_todos_next().row_count(), 3);

        // Once CROSS_OUT (480 ms) finishes, `after_tick` drops the two ticked rows from the short list.
        i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(600));
        assert_eq!(app.get_todos_next().row_count(), 1);
        let remaining_row = app.get_todos_next().row_data(0).expect("one remaining item") as usize;
        assert_eq!(app.get_todos().row_data(remaining_row).unwrap().text, "Third task");

        // Undoing twice unticks both items on disk.
        app.invoke_undo();
        app.invoke_undo();
        let restored = h.saved_semesters();
        assert_eq!(restored.todos[0].ticked, None);
        assert_eq!(restored.todos[1].ticked, None);
        assert_eq!(app.get_todos_open(), 3);
    });
}

#[test]
fn undo_after_each_kind_of_change_restores_the_file() {
    on_slint_thread(|| {
        let tue = jiff::civil::date(2026, 12, 22);
        let h = Harness::new("undo-all", tue.at(10, 0, 0, 0), base_semesters(tue));
        let app = h.ui.global::<App>();

        let check = |label: &str, change: &dyn Fn(&Harness)| {
            let before = h.saved_semesters();
            change(&h);
            let after = h.saved_semesters();
            assert_ne!(after, before, "{label}: expected schedule.toml to change");
            assert!(app.get_undo_available(), "{label}: expected Undo to be available");
            app.invoke_undo();
            let restored = h.saved_semesters();
            assert_eq!(restored, before, "{label}: Undo did not restore schedule.toml");
        };

        // 1. Add a course
        check("add course", &|h| {
            h.ui.global::<App>().invoke_new_course();
            let e = h.ui.global::<Editor>();
            e.set_code_letters("ENG".into());
            e.set_code_digits("101".into());
            e.set_name("English".into());
            e.set_units("3".into());
            e.invoke_set_day(0, 0, true); // Sun
            e.invoke_set_start(0, "09:00".into());
            e.invoke_set_end(0, "09:50".into());
            e.invoke_save();
        });

        // 2. Edit a course
        check("edit course", &|h| {
            h.ui.global::<App>().invoke_edit_course(0);
            let e = h.ui.global::<Editor>();
            e.set_name("Algorithms".into());
            e.invoke_save();
        });

        // 3. Hide a course
        check("hide course", &|h| {
            h.ui.global::<App>().invoke_hide_course(0, "finished".into());
        });

        // 4. Delete a course
        check("delete course", &|h| {
            h.ui.global::<App>().invoke_delete_course(1);
        });

        // 5. Cancel a class for this week (Tue = offset 0, 08:00 = 480 min)
        check("cancel class", &|h| {
            h.ui.global::<App>().invoke_toggle_cancel(0, 0, 8 * 60);
        });

        // 6. Switch a class online for this week
        check("switch online", &|h| {
            h.ui.global::<App>().invoke_toggle_online(0, 0, 8 * 60);
        });

        // 7. Add an event
        check("add event", &|h| {
            h.ui.global::<App>().invoke_new_event();
            let e = h.ui.global::<EventEditor>();
            e.set_title("Pop quiz".into());
            e.invoke_save();
        });

        // 8. Delete an event
        check("delete event", &|h| {
            h.ui.global::<App>().invoke_delete_event(0);
        });

        // 9. Add a plan
        check("add plan", &|h| {
            h.ui.global::<App>().invoke_new_plan();
            let p = h.ui.global::<PlanEditor>();
            p.set_name("Study".into());
            p.invoke_set_weekly(true);
            p.invoke_set_day(0, true); // Sun
            p.invoke_save();
        });

        // 10. Delete a plan (plans sit after courses in App.courses)
        check("delete plan", &|h| {
            let course_count = h.ui.global::<App>().get_course_count();
            h.ui.global::<App>().invoke_delete_plan(course_count);
        });

        // 11. Add a checklist item
        check("add todo", &|h| {
            h.ui.global::<App>().invoke_open_checklist(false);
            let t = h.ui.global::<TodoEditor>();
            t.set_text("Buy notebooks".into());
            t.invoke_save();
        });

        // 12. Tick a checklist item
        check("tick todo", &|h| {
            h.ui.global::<App>().invoke_tick_todo(0);
        });

        // 13. Delete a checklist item
        check("delete todo", &|h| {
            h.ui.global::<App>().invoke_delete_todo(0);
        });

        // 14. Add a semester (with non-overlapping dates)
        check("add semester", &|h| {
            let names = h.ui.global::<NameDialog>();
            names.invoke_show(false, "".into());
            names.set_name("Spring 2027".into());
            h.controller.semester_dates.set((Some(jiff::civil::date(2027, 4, 1)), Some(jiff::civil::date(2027, 7, 1))));
            names.invoke_confirm();
        });

        // 15. Delete a semester (add one first, then verify deleting it undoes cleanly)
        {
            let names = h.ui.global::<NameDialog>();
            names.invoke_show(false, "".into());
            names.set_name("Summer 2027".into());
            h.controller
                .semester_dates
                .set((Some(jiff::civil::date(2027, 8, 1)), Some(jiff::civil::date(2027, 9, 15))));
            names.invoke_confirm();
        }
        check("delete semester", &|h| {
            h.ui.global::<App>().invoke_delete_semester(1);
        });
    });
}

#[test]
fn dev_load_worst_case_stays_in_test_mode_and_restores_real_data() {
    on_slint_thread(|| {
        let tue = jiff::civil::date(2026, 12, 22);
        let h = Harness::new("dev-worst", tue.at(11, 20, 0, 0), base_semesters(tue));
        let app = h.ui.global::<App>();
        let dev = h.ui.global::<Dev>();

        let before = h.saved_semesters();
        assert_eq!(app.get_course_count(), 2);

        dev.invoke_set_testing(true);
        assert!(dev.get_testing());
        dev.invoke_load_worst();

        assert_eq!(app.get_course_count(), 13);
        assert_eq!(app.get_semesters().row_count(), 3);
        // 60 standalone todos + 3 calendar assignments shown in the checklist.
        assert_eq!(h.controller.state.borrow().semesters.todos.len(), 60);
        assert_eq!(app.get_todos().row_count(), 63);
        // Test mode never writes over the student's real schedule.toml.
        assert_eq!(h.saved_semesters(), before);

        // Leaving test mode brings back the real schedule and settings untouched.
        dev.invoke_set_testing(false);
        assert!(!dev.get_testing());
        assert_eq!(app.get_course_count(), 2);
        assert_eq!(app.get_semesters().row_count(), 1);
        assert_eq!(h.saved_semesters(), before);
    });
}

#[test]
fn attendance_unconfirmed_mark_undo_and_notification_buttons() {
    on_slint_thread(|| {
        let tue = jiff::civil::date(2026, 12, 22);
        let mut sem = base_semesters(tue);
        // CS 201 meets Sun & Tue 08:00–08:50; tracking since Sun 20 Dec leaves 2 unconfirmed at Tue 10:00.
        sem.semesters[0].schedule.courses[0].meetings[0].days = vec![Weekday::Sun, Weekday::Tue];
        sem.semesters[0].schedule.attendance_since = Some(jiff::civil::date(2026, 12, 20));
        let h = Harness::new("attendance", tue.at(10, 0, 0, 0), sem);
        let app = h.ui.global::<App>();

        app.invoke_open_attendance();
        assert!(app.get_attendance_open());
        assert_eq!(app.get_unconfirmed().row_count(), 2);

        let before = h.saved_semesters();
        let initial_left = app.get_courses().row_data(0).unwrap().attendance_left;

        // Mark Tue 22 Dec 08:00 as Absent (2).
        app.invoke_mark_attendance("CS 201".into(), "2026-12-22".into(), 8 * 60, 2);
        assert_eq!(app.get_unconfirmed().row_count(), 1);
        assert_eq!(app.get_courses().row_data(0).unwrap().attendance_left, initial_left - 1);
        assert_eq!(h.saved_semesters().current().schedule.attendance.len(), 1);

        // Undo restores Unconfirmed and schedule.toml.
        app.invoke_undo();
        assert_eq!(app.get_unconfirmed().row_count(), 2);
        assert_eq!(h.saved_semesters(), before);

        // Mark all attended clears both in one undoable step.
        app.invoke_mark_all_attended();
        assert_eq!(app.get_unconfirmed().row_count(), 0);
        assert_eq!(app.get_attendance_total_attended(), 2);
        app.invoke_undo();
        assert_eq!(app.get_unconfirmed().row_count(), 2);

        // Notification button click ("Absent") marks directly on disk.
        h.controller.notification_clicked("att|2|2026-12-22|480|CS 201");
        assert_eq!(app.get_unconfirmed().row_count(), 1);
        assert_eq!(
            h.saved_semesters().current().schedule.attendance_for("CS 201", tue, at(8, 0)),
            Some(dili_core::AttendanceStatus::Absent)
        );

        // Stepping "Already missed" persists and undoes cleanly.
        app.invoke_step_already_missed(0, 1);
        assert_eq!(h.saved_semesters().current().schedule.courses[0].already_missed, 1);
        app.invoke_undo();
        assert_eq!(h.saved_semesters().current().schedule.courses[0].already_missed, 0);
    });
}

#[test]
fn duplicate_code_note_and_editor_attendance_override() {
    on_slint_thread(|| {
        let tue = jiff::civil::date(2026, 12, 22);
        let h = Harness::new("dup-code-att", tue.at(10, 0, 0, 0), base_semesters(tue));
        let app = h.ui.global::<App>();
        let e = h.ui.global::<Editor>();

        app.invoke_new_course();
        e.set_code_letters("CS".into());
        e.set_code_digits("201".into());
        e.invoke_code_typed();
        // Friendly non-blocking note warns about the duplicate code (#7).
        assert_eq!(e.get_duplicate_code(), "CS 201");

        e.set_name("Data Structures Lab".into());
        e.set_units("1".into());
        e.invoke_set_day(0, 4, true); // Thu
        e.invoke_set_start(0, "14:00".into());
        e.invoke_set_end(0, "15:50".into());
        e.set_attendance_mode(2); // Count
        e.set_attendance_count(5);
        e.set_already_missed(2);
        e.invoke_save();

        let saved = h.saved_semesters();
        let added = saved.current().schedule.courses.last().expect("saved lab");
        assert_eq!(added.code, "CS 201");
        assert_eq!(added.attendance_limit, Some(dili_core::AttendanceLimit::Count { value: 5 }));
        assert_eq!(added.already_missed, 2);
    });
}

#[test]
fn redo_restores_undone_change_and_sidebar_quick_add_checklist() {
    on_slint_thread(|| {
        let tue = jiff::civil::date(2026, 12, 22);
        let h = Harness::new("redo-quick-add", tue.at(10, 0, 0, 0), base_semesters(tue));
        let app = h.ui.global::<App>();

        // Sidebar quick-add creates an unticked item due Today (no time, no course).
        app.invoke_quick_add_todo("Bring lab coat".into());
        let saved = h.saved_semesters();
        let added = saved.todos.last().expect("quick-added todo");
        assert_eq!(added.text, "Bring lab coat");
        assert_eq!(added.course, None);
        assert_eq!(added.due, Due::Date { date: tue, time: None });
        assert_eq!(added.ticked, None);

        // Undo removes it, Redo brings it back with a Redo toast and persists to disk.
        app.invoke_undo();
        assert!(!h.saved_semesters().todos.iter().any(|t| t.text == "Bring lab coat"));
        app.invoke_redo();
        assert!(h.saved_semesters().todos.iter().any(|t| t.text == "Bring lab coat"));
        assert_eq!(h.ui.global::<ToastState>().get_kind(), ToastKind::RedoneBack);

        // Deleting a checklist item uses its own checklist toast (#76).
        let idx = (0..app.get_todos().row_count())
            .find(|&i| app.get_todos().row_data(i).is_some_and(|t| t.text == "Bring lab coat"))
            .expect("todo row");
        app.invoke_delete_todo(idx as i32);
        assert_eq!(h.ui.global::<ToastState>().get_kind(), ToastKind::TodoDeleted);
    });
}

#[test]
fn checklist_keeps_half_written_new_draft_when_reopened() {
    on_slint_thread(|| {
        let tue = jiff::civil::date(2026, 12, 22);
        let h = Harness::new("keep-draft", tue.at(10, 0, 0, 0), base_semesters(tue));
        let app = h.ui.global::<App>();
        let todo = h.ui.global::<TodoEditor>();

        app.invoke_open_checklist(false);
        todo.set_text("Half-written note".into());
        app.invoke_open_schedule();
        app.invoke_open_checklist(false);
        assert_eq!(todo.get_text(), "Half-written note");
    });
}

#[test]
fn changing_study_week_warns_and_editor_shows_off_week_days() {
    on_slint_thread(|| {
        let tue = jiff::civil::date(2026, 12, 22);
        let mut sem = base_semesters(tue);
        sem.semesters[0].schedule.courses[0].meetings[0].days = vec![Weekday::Sun, Weekday::Tue];
        let h = Harness::new("week-hidden", tue.at(10, 0, 0, 0), sem);
        let app = h.ui.global::<App>();

        // Switch from Sun–Thu (0) to Mon–Fri (1): Sunday's class is hidden and warned with Undo (#31).
        app.invoke_set_week_preset(1);
        let toast = h.ui.global::<ToastState>();
        assert_eq!(toast.get_kind(), ToastKind::WeekHidden);
        assert_eq!(toast.get_n(), 1);
        assert!(toast.get_can_undo());

        // Opening the course editor still includes Sunday so the student can see or remove it.
        app.invoke_edit_course(0);
        let order: Vec<i32> = h.ui.global::<Editor>().get_day_order().iter().collect();
        assert!(order.contains(&0), "Sunday (0) should appear in Editor.day_order: {order:?}");
    });
}

#[test]
fn settings_click_does_not_rebuild_timetable_blocks_and_other_copy_banner() {
    on_slint_thread(|| {
        let tue = jiff::civil::date(2026, 12, 22);
        let h = Harness::new("settings-no-rebuild", tue.at(10, 0, 0, 0), base_semesters(tue));
        let app = h.ui.global::<App>();

        let blocks_before = app.get_blocks();
        h.ui.global::<ReminderState>().invoke_set_sound_effects(true);
        app.invoke_toggle_settings_group(0);
        // Same VecModel identity: blocks were not torn down and rebuilt (#65).
        assert!(app.get_blocks() == blocks_before);

        // Dev option triggers the two-copy warning banner and dismiss clears it.
        h.ui.global::<Dev>().invoke_replay(10);
        assert!(!app.get_warning().is_empty());
        app.invoke_dismiss_warning();
        assert!(app.get_warning().is_empty());

        // Opening a day offset switches to Day view (#63).
        app.invoke_open_day_offset(1);
        assert!(app.get_view_day());
    });
}

#[test]
fn class_cannot_be_moved_outside_semester_dates_while_plans_can() {
    on_slint_thread(|| {
        // Sun 27 Dec .. Thu 31 Dec 2026; semester ends Tue 29 Dec (column 2).
        let tue = jiff::civil::date(2026, 12, 29);
        let mut sem = base_semesters(tue);
        sem.semesters[0].schedule.starts = Some(jiff::civil::date(2026, 9, 1));
        sem.semesters[0].schedule.ends = Some(tue);
        sem.semesters[0].schedule.courses[0].meetings[0].days = vec![Weekday::Tue];
        sem.plans = vec![dili_core::Plan {
            name: "Gym".into(),
            emoji: None,
            color: dili_core::CourseColor::Green,
            hue: None,
            days: Vec::new(),
            dates: vec![tue],
            start: "14:00".parse().unwrap(),
            end: "15:00".parse().unwrap(),
            place: None,
            reminders: None,
            skipped: Vec::new(),
        }];
        let h = Harness::new("semester-drag-bounds", tue.at(10, 0, 0, 0), sem);
        let app = h.ui.global::<App>();

        // Only Sun (0), Mon (1), Tue (2) are inside the semester; Wed (3) and Thu (4) are after it.
        assert_eq!((app.get_class_col_first(), app.get_class_col_last()), (0, 2));
        assert_eq!(app.get_hour_labels().row_count(), 24);

        // Moving the class from Tue (offset 0) to Wed 30 (offset 1, after semester end) is blocked.
        app.invoke_move_class(0, 0, 0, 1, 9 * 60, 10 * 60);
        assert_eq!(h.saved_semesters().semesters[0].schedule.courses[0].meetings[0].days, vec![Weekday::Tue]);
        assert_eq!(h.ui.global::<ToastState>().get_kind(), ToastKind::None);

        // Moving the class to Mon 28 (offset -1, inside semester) works.
        app.invoke_move_class(0, 0, 0, -1, 9 * 60, 10 * 60);
        assert_eq!(h.saved_semesters().semesters[0].schedule.courses[0].meetings[0].days, vec![Weekday::Mon]);
        assert_eq!(h.ui.global::<ToastState>().get_kind(), ToastKind::Moved);

        // Plans belong to the student, so moving a plan to Wed 30 (offset 1) still works.
        let plan_idx = app.get_course_count();
        app.invoke_move_class(plan_idx, 0, 0, 1, 14 * 60, 15 * 60);
        assert_eq!(h.saved_semesters().plans[0].dates, vec![jiff::civil::date(2026, 12, 30)]);
    });
}

#[test]
fn themes_konami_unlock_retro_arabic_font_and_oled_dark_lock() {
    on_slint_thread(|| {
        let tue = jiff::civil::date(2026, 12, 22);
        let h = Harness::new("themes-konami", tue.at(10, 0, 0, 0), base_semesters(tue));
        let app = h.ui.global::<App>();
        let theme = h.ui.global::<Theme>();
        let ts = h.ui.global::<ThemeState>();
        let toast = h.ui.global::<ToastState>();

        assert!(!ts.get_retro_unlocked());
        assert_eq!(theme.get_font_family(), "Schibsted Grotesk");

        // OLED Black stays dark even if Mode is Light.
        app.invoke_set_theme(ThemeChoice::Light);
        ts.invoke_set_style(crate::ThemeStyleChoice::Oled);
        assert!(theme.get_dark());
        assert!(theme.get_oled());
        assert_eq!(h.saved_settings().theme_style, dili_storage::ThemeStyle::Oled);

        // Konami code unlocks Retro Pixel permanently and switches to it with Pixelify Sans.
        for key in ["up", "up", "down", "down", "left", "right", "left", "right", "b", "a"] {
            ts.invoke_konami_key(key.into());
        }
        assert!(ts.get_retro_unlocked());
        assert!(h.saved_settings().retro_unlocked);
        assert!(theme.get_retro());
        assert_eq!(theme.get_radius(), 0.0);
        assert_eq!(theme.get_font_family(), "Pixelify Sans");
        assert_eq!(toast.get_kind(), ToastKind::RetroUnlocked);

        // Switching to Arabic keeps IBM Plex Sans Arabic even in Retro Pixel so letters stay joined.
        app.invoke_set_language("ar".into());
        assert!(theme.get_rtl());
        assert_eq!(theme.get_font_family(), "IBM Plex Sans Arabic");

        // Minimum sidebar width is clamped at 290 px (#95).
        app.invoke_set_sidebar_width(240.0);
        assert_eq!(h.saved_settings().sidebar_width, 290);
        assert_eq!(app.get_sidebar_width(), 290.0);
    });
}

#[test]
fn theme_editor_live_preview_fix_contrast_save_and_delete() {
    on_slint_thread(|| {
        let tue = jiff::civil::date(2026, 12, 22);
        let h = Harness::new("theme-editor", tue.at(10, 0, 0, 0), base_semesters(tue));
        let theme = h.ui.global::<Theme>();
        let ts = h.ui.global::<ThemeState>();
        let te = h.ui.global::<ThemeEditor>();
        let toast = h.ui.global::<ToastState>();

        // Open new theme drawer and pick very low-contrast text on light cards.
        te.invoke_open_new();
        assert!(te.get_open());
        te.set_name("Matcha Study".into());
        te.invoke_set_base_dark(false);
        te.invoke_select_token(2); // Cards/Surface
        te.invoke_pick_swatch("#FFFFFF".into());
        te.invoke_select_token(3); // Text
        te.invoke_pick_swatch("#CCCCCC".into());
        assert!(te.get_low_contrast());

        // 1-click Fix contrast nudges text back to >= 4.5:1.
        te.invoke_fix_contrast();
        assert!(!te.get_low_contrast());

        // Sweeping L to 0 (#000000) or 100 (#FFFFFF) preserves remembered H and S;
        // sweeping S to 0 preserves remembered H.
        te.invoke_select_token(4); // Accent
        te.invoke_set_hsl(210, 75, 50);
        assert_eq!((te.get_hue(), te.get_sat(), te.get_lit()), (210, 75, 50));
        te.invoke_set_hsl(210, 75, 0);
        assert_eq!(te.get_hex(), "#000000");
        assert_eq!((te.get_hue(), te.get_sat(), te.get_lit()), (210, 75, 0));
        te.invoke_set_hsl(210, 0, 45);
        assert_eq!((te.get_hue(), te.get_sat(), te.get_lit()), (210, 0, 45));

        // Saving writes themes/matcha-study.toml and activates it.
        te.invoke_save();
        assert!(!te.get_open());
        assert_eq!(toast.get_kind(), ToastKind::ThemeSaved);
        assert_eq!(h.saved_settings().theme_style, dili_storage::ThemeStyle::Custom);
        assert_eq!(h.saved_settings().custom_theme.as_deref(), Some("matcha-study"));
        assert_eq!(ts.get_custom_themes().row_count(), 1);
        assert!(h.store.themes_dir().join("matcha-study.toml").exists());

        // Edit and delete removes the .toml and falls back to Default cleanly.
        te.invoke_open_edit("matcha-study".into());
        assert_eq!(te.get_editing_slug(), "matcha-study");
        te.invoke_delete_current();
        assert!(!te.get_open());
        assert_eq!(toast.get_kind(), ToastKind::ThemeDeleted);
        assert_eq!(h.saved_settings().theme_style, dili_storage::ThemeStyle::Default);
        assert_eq!(ts.get_custom_themes().row_count(), 0);
        assert!(!h.store.themes_dir().join("matcha-study.toml").exists());

        // Dev options High Contrast & Accent simulations update Theme live.
        let dev = h.ui.global::<Dev>();
        dev.invoke_toggle_sim_hc();
        assert!(theme.get_high_contrast());
        assert_eq!(theme.get_border_width(), 2.0);
        dev.invoke_toggle_sim_hc();
        assert!(!theme.get_high_contrast());

        ts.invoke_set_windows_accent(true);
        let default_accent = theme.get_accent();
        let default_toast = theme.get_toast_bg();
        dev.invoke_toggle_sim_accent();
        assert_ne!(theme.get_accent(), default_accent);
        assert_ne!(theme.get_toast_bg(), default_toast);
        assert_eq!(theme.get_toast_bg(), theme.get_accent());

        // Mica transparency slider previews live and persists on release.
        ts.invoke_set_style(crate::ThemeStyleChoice::Mica);
        ts.invoke_preview_mica_transparency(95);
        assert_eq!(ts.get_mica_transparency(), 95);
        assert_eq!(h.saved_settings().mica_transparency, 60);
        ts.invoke_set_mica_transparency(85);
        assert_eq!(h.saved_settings().mica_transparency, 85);
    });
}
