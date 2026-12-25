//! Connects the UI's actions to the app's state, and pushes state back to the UI.
//!
//! Every change to the schedule goes through [`Controller::commit`], which keeps
//! an undo snapshot, saves the file and refreshes the screen.

mod checklist;
mod files;
mod online;
mod plans;

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::Arc,
    time::Duration,
};

use dili_core::{
    Agenda, DAY, EventKind, EventLead, Schedule, Semester, Semesters, TimeOfDay, Weekday, days_after, days_between,
};
use dili_i18n::Format;
use dili_platform::{Action, Toast};
use dili_storage::{ReminderSound, ReminderStyle, Settings, Store, ThemeMode, TimeFormat};
use slint::{CloseRequestResponse, ComponentHandle, Model, SharedString, VecModel};

use crate::editor::{Draft, DraftFields, DraftMeeting, Fun, FunSlot, unused_color};
use crate::events::{EventDraft, month_page, step_month};
use crate::phrases::Phrases;
use crate::plans::PlanDraft;
use crate::reminders::{About, Engine, Fire, Subject, moment};
use crate::sound::{Effect, Play, Speaker};
use crate::todos::{Built, TodoDraft, When};
use crate::undo::{Thing, UndoStack, Undone};
use crate::{
    App, AppTray, AppWindow, BlockView, Confirm, ConfirmKind, DateCell, DatePicker, Dev, Editor, EditorProblem,
    EventEditor, EventProblem, LanguageView, LeadView, LinkDialog, Messages, NameDialog, NameProblem, PlanDate,
    PlanEditor, PlanProblem, SemesterView, SoundEffect, StatusKind, StatusView, Theme, ThemeChoice, TimePicker,
    ToastKind, TodoEditor, TodoProblem, TodoView, Words, system, view,
};
pub use files::Warning;

/// The editor's reminder chips, labelled in the current language's digits.
fn reminder_chips_view(custom: &str, fmt: &Format) -> Vec<LeadView> {
    crate::editor::reminder_chips(custom)
        .into_iter()
        .map(|(minutes, on)| LeadView { minutes: minutes.into(), label: fmt.number(minutes.into()).into(), on })
        .collect()
}

/// Updates the chips in place: only chips that really come or go are added or removed,
/// so only they animate.
fn sync_chips(model: &VecModel<LeadView>, new: &[LeadView]) {
    for i in (0..model.row_count()).rev() {
        if model.row_data(i).is_some_and(|old| !new.iter().any(|n| n.minutes == old.minutes)) {
            model.remove(i);
        }
    }
    for (i, chip) in new.iter().enumerate() {
        match model.row_data(i) {
            Some(old) if old.minutes == chip.minutes => {
                if old != *chip {
                    model.set_row_data(i, chip.clone());
                }
            }
            _ => model.insert(i, chip.clone()),
        }
    }
    // Anything left over (only if the order changed) goes.
    while model.row_count() > new.len() {
        model.remove(model.row_count() - 1);
    }
}

/// The classes running at a moment: (course code, start in minutes).
type LiveClasses = Vec<(String, u16)>;

/// The "how early" choices offered in Settings (minutes before class).
const LEAD_PRESETS: [u16; 5] = [5, 10, 15, 30, 60];

thread_local! {
    /// The controller, for notification clicks that arrive from Windows on another thread.
    static CURRENT: RefCell<std::rc::Weak<Controller>> = const { RefCell::new(std::rc::Weak::new()) };
}

/// Where "now" comes from: the real clock, or a fixed moment (screenshots, demos).
#[derive(Debug, Clone, Copy)]
pub enum Clock {
    System,
    Fixed(Weekday, TimeOfDay),
    /// The dev options' pretended moment, and since when it has been moving on (`None`: it stands still).
    Test(jiff::civil::DateTime, Option<std::time::Instant>),
}

/// The current moment as the app sees it.
pub struct Now {
    pub date: jiff::civil::Date,
    pub day: Weekday,
    pub time: TimeOfDay,
}

impl Clock {
    fn now(self) -> Now {
        let real = jiff::ZonedDateTime::now();
        let real_day = Weekday::from_index(real.weekday().to_sunday_zero_offset() as usize);
        match self {
            Clock::System => Now {
                date: real.date(),
                day: real_day,
                time: TimeOfDay::new(real.hour() as u16, real.minute() as u16).unwrap_or(TimeOfDay::MIDNIGHT),
            },
            Clock::Test(start, since) => {
                let passed = since.map_or(0, |s| s.elapsed().as_secs() as i64);
                let at = start.checked_add(jiff::Span::new().seconds(passed)).unwrap_or(start);
                Now {
                    date: at.date(),
                    day: dili_core::weekday_of(at.date()),
                    time: TimeOfDay::new(at.hour() as u16, at.minute() as u16).unwrap_or(TimeOfDay::MIDNIGHT),
                }
            }
            // Pretend: the date is moved to the nearest matching weekday of this week.
            Clock::Fixed(day, time) => {
                let shift = day.index() as i64 - real_day.index() as i64;
                let date = real.date().checked_add(jiff::Span::new().days(shift)).unwrap_or(real.date());
                Now { date, day, time }
            }
        }
    }
}

pub struct State {
    pub store: Store,
    pub settings: Settings,
    pub semesters: Semesters,
    pub warnings: Vec<Warning>,
    pub clock: Clock,
    /// Test mode (dev options): the real things, put aside while everything happens on a copy.
    pub real: Option<Box<Real>>,
}

/// What test mode puts aside.
pub struct Real {
    settings: Settings,
    semesters: Semesters,
    clock: Clock,
    undo: UndoStack,
}

impl State {
    fn schedule(&self) -> &Schedule {
        &self.semesters.current().schedule
    }

    /// Saves the schedule, unless it's test mode's copy (see [`Controller::saved`]).
    fn save_semesters(&self) -> Result<Option<String>, dili_storage::StorageError> {
        if self.real.is_some() { Ok(None) } else { self.store.save_semesters(&self.semesters) }
    }

    fn save_settings(&self) -> Result<(), dili_storage::StorageError> {
        if self.real.is_some() { Ok(()) } else { self.store.save_settings(&self.settings) }
    }

    /// The viewed semester's classes and the plans, seen as one.
    fn agenda(&self) -> Agenda<'_> {
        Agenda { schedule: self.schedule(), plans: &self.semesters.plans }
    }

    /// Which semester is really running right now by date (`None` = semester break).
    fn running_semester_index(&self) -> Option<usize> {
        let now = self.clock.now();
        self.semesters.running_index(moment(now.date, now.time))
    }

    /// The running semester's schedule (`None` during a semester break).
    fn running_schedule(&self) -> Option<&Schedule> {
        self.running_semester_index().map(|i| &self.semesters.semesters[i].schedule)
    }

    /// An empty schedule with the active study week (used for plans/checklist during a break).
    fn empty_schedule(&self) -> Schedule {
        Schedule { week: self.schedule().week.clone(), ..Default::default() }
    }

    /// The dates on the timetable, `shift` weeks from the current week.
    fn shown(&self, shift: i64) -> view::Shown {
        let now = self.clock.now();
        view::shown(self.agenda(), now.date, now.time, shift)
    }
}

/// `TimePicker.row` when it's choosing a quiz's or an exam's time (class times count from 0).
const EVENT_ROW: i32 = -2;
/// … a plan's start or end, or the time on the checklist's panel.
const PLAN_ROW: i32 = -3;
const TODO_ROW: i32 = -4;

/// The groups of the Settings, in order, as saved in `settings_open`.
const SETTINGS_GROUPS: [&str; 7] = ["look", "timetable", "reminders", "semesters", "app", "about", "dev"];

/// How far ahead the countdown chip looks.
const COUNTDOWN_DAYS: i64 = 7;

pub struct Controller {
    ui: slint::Weak<AppWindow>,
    state: RefCell<State>,
    undo: RefCell<UndoStack>,
    /// Picks fresh phrasings for friendly messages (see [`crate::phrases`]).
    phrases: RefCell<Phrases>,
    /// The editor's slot for friendly comments (twin colour, heavy hours, late night…).
    fun_slot: RefCell<FunSlot>,
    /// The same for the comment about another course's colour, which has its own line.
    twin_slot: RefCell<FunSlot>,
    draft: RefCell<Option<Draft>>,
    draft_rows: Rc<VecModel<crate::MeetingDraft>>,
    reminder_chips: Rc<VecModel<LeadView>>,
    toast_count: Cell<i32>,
    /// Which week is on the timetable: 0 = the current one, 1 = the next one, …
    week_shift: Cell<i64>,
    /// The calendar: the month on screen (its first day) and the chosen date.
    month: Cell<jiff::civil::Date>,
    picked_date: Cell<jiff::civil::Date>,
    month_turns: Cell<i32>,
    /// What the month page was last made from, so choosing a date doesn't rebuild it (a
    /// double-click needs both clicks to land on the same day). Emptied by every edit.
    month_key: RefCell<String>,
    event_draft: RefCell<Option<EventDraft>>,
    plan_draft: RefCell<Option<PlanDraft>>,
    todo_draft: RefCell<Option<TodoDraft>>,
    /// When a line of the checklist was last saved.
    todo_saved: Cell<Option<std::time::Instant>>,
    /// The checklist on screen, what its lines show, and the side panel's short list.
    todo_rows: Rc<VecModel<TodoView>>,
    todos_shown: RefCell<Vec<checklist::Shown>>,
    todos_next: Rc<VecModel<i32>>,
    /// Runs while a line is being crossed out; whether it may have been the last one for today.
    tick_timer: slint::Timer,
    last_tick: Cell<bool>,
    /// The course whose link is being asked for.
    link_course: Cell<usize>,
    /// The date picker: what it's for (see `DatePicker.target`) and the month it shows.
    picker_target: Cell<i32>,
    picker_month: Cell<jiff::civil::Date>,
    /// The semester window's first and last day.
    semester_dates: Cell<(Option<jiff::civil::Date>, Option<jiff::civil::Date>)>,
    /// The welcome tour's pre-filled semester dates (this week until 16 weeks later).
    welcome_dates: Cell<(jiff::civil::Date, jiff::civil::Date)>,
    /// Quit was requested (from the tray or window close) while an editor had unsaved changes.
    pending_quit: Cell<bool>,
    reminders: RefCell<Engine>,
    tray: RefCell<Option<slint::Weak<AppTray>>>,
    /// What `App.days` was last set to, so it's only replaced when something changed.
    days_key: RefCell<String>,
    /// The class blocks last given to the UI.
    shown_blocks: RefCell<Vec<BlockView>>,
    /// Forces animations on or off (`--reduce-motion`); otherwise Windows' setting decides.
    pub motion: Cell<Option<bool>>,
    /// The custom colour being tried in the editor (Theme slot 9).
    draft_hue: Cell<Option<u16>>,
    /// The editor's contents when it opened (see [`crate::editor::fingerprint`]).
    editor_baseline: RefCell<String>,
    /// The same for the event window and the plan window (one of them at most is open).
    window_baseline: RefCell<String>,
    /// Plays reminders, alarms, previews and the clash sound.
    speaker: RefCell<Speaker>,
    /// While a preview plays: notices when it ends (and stops an alarm's after a few rounds).
    preview_timer: slint::Timer,
    preview_started: Cell<Option<std::time::Instant>>,
    /// A reminder's sound is playing (an alarm loops until the notification is dismissed,
    /// snoozed or clicked, or this timer runs out).
    reminder_sounding: Cell<bool>,
    /// The notifications of the alarm that rings right now (their tags). Empty: none rings.
    alarms: RefCell<Vec<String>>,
    alarm_timer: slint::Timer,
    /// The classes running at the last clock tick (code, start), for the start/end moments.
    live_classes: RefCell<Option<(jiff::civil::Date, LiveClasses)>>,
    /// The next tick only records the classes (it follows an edit, not the clock).
    quiet_tick: Cell<bool>,
    moment_count: Cell<i32>,
    /// The quiz just added from the right-click menu, for Edit on its message.
    added_event: RefCell<Option<dili_core::Event>>,
    /// The schedule file changed outside the app: how it looked at the last check, and the version
    /// that couldn't be loaded.
    file_change: Cell<Option<dili_storage::Stamp>>,
    file_refused: Cell<Option<dili_storage::Stamp>>,
    /// The day of the last backup.
    backed_up: Cell<Option<jiff::civil::Date>>,
    /// Dev options: which message "Next message" shows next.
    next_toast: Cell<usize>,
}

impl Controller {
    pub fn new(ui: &AppWindow, mut state: State) -> Rc<Controller> {
        let show_welcome = !state.settings.onboarded;
        let now = state.clock.now();
        let today = now.date;
        // Always start on the current semester by date when one is running.
        if !show_welcome && let Some(current) = state.semesters.running_index(moment(now.date, now.time)) {
            state.semesters.active = current;
        }
        let ask_dates = !show_welcome && !state.semesters.current().has_dates();
        let ask_name = state.semesters.current().name.clone();
        let week_start = state.schedule().week_start(today);
        let default_end = days_after(week_start, 16 * 7);
        let c = Rc::new(Controller {
            ui: ui.as_weak(),
            state: RefCell::new(state),
            undo: RefCell::default(),
            phrases: RefCell::new(Phrases::from_clock()),
            fun_slot: RefCell::default(),
            twin_slot: RefCell::default(),
            draft: RefCell::default(),
            draft_rows: Rc::new(VecModel::default()),
            reminder_chips: Rc::new(VecModel::default()),
            toast_count: Cell::new(0),
            week_shift: Cell::new(0),
            month: Cell::new(today.first_of_month()),
            picked_date: Cell::new(today),
            month_turns: Cell::new(0),
            month_key: RefCell::default(),
            event_draft: RefCell::default(),
            plan_draft: RefCell::default(),
            todo_draft: RefCell::default(),
            todo_saved: Cell::new(None),
            todo_rows: Rc::new(VecModel::default()),
            todos_shown: RefCell::default(),
            todos_next: Rc::new(VecModel::default()),
            tick_timer: slint::Timer::default(),
            last_tick: Cell::new(false),
            link_course: Cell::new(0),
            picker_target: Cell::new(0),
            picker_month: Cell::new(today.first_of_month()),
            semester_dates: Cell::new((None, None)),
            welcome_dates: Cell::new((week_start, default_end)),
            pending_quit: Cell::new(false),
            reminders: RefCell::default(),
            tray: RefCell::new(None),
            days_key: RefCell::default(),
            shown_blocks: RefCell::default(),
            motion: Cell::new(None),
            draft_hue: Cell::new(None),
            editor_baseline: RefCell::default(),
            window_baseline: RefCell::default(),
            speaker: RefCell::default(),
            preview_timer: slint::Timer::default(),
            preview_started: Cell::new(None),
            reminder_sounding: Cell::new(false),
            alarms: RefCell::default(),
            alarm_timer: slint::Timer::default(),
            live_classes: RefCell::default(),
            quiet_tick: Cell::new(false),
            moment_count: Cell::new(0),
            added_event: RefCell::new(None),
            file_change: Cell::new(None),
            file_refused: Cell::new(None),
            backed_up: Cell::new(None),
            next_toast: Cell::new(0),
        });
        c.back_up(today);
        // Already mentioned at start: trying again waits for another version, or for Reload.
        c.file_refused.set(c.state.borrow().store.outside_change());
        CURRENT.with(|current| *current.borrow_mut() = Rc::downgrade(&c));
        c.connect(ui);

        let app = ui.global::<App>();
        app.set_version(env!("CARGO_PKG_VERSION").into());
        app.set_languages(view::model(
            dili_i18n::LANGUAGES
                .iter()
                .map(|l| LanguageView { code: l.code.into(), name: l.native_name.into() })
                .collect(),
        ));
        app.set_show_welcome(show_welcome);
        app.set_todos(slint::ModelRc::from(c.todo_rows.clone()));
        app.set_todos_next(slint::ModelRc::from(c.todos_next.clone()));
        ui.global::<Editor>().set_meetings(slint::ModelRc::from(c.draft_rows.clone()));
        ui.global::<Editor>().set_reminder_chips(slint::ModelRc::from(c.reminder_chips.clone()));
        c.upgrade_sent_reminders();
        c.refresh_all();
        c.show_welcome_dates();
        if ask_dates {
            ui.global::<NameDialog>().invoke_show_missing_dates(ask_name.into());
        }
        c
    }

    /// The reminders an older version sent were named otherwise.
    fn upgrade_sent_reminders(&self) {
        let mut st = self.state.borrow_mut();
        let State { settings, semesters, .. } = &mut *st;
        let events = semesters.semesters.iter().flat_map(|s| &s.schedule.events);
        if dili_core::upgrade_sent(&mut settings.event_reminders_sent, events) {
            let _ = st.save_settings();
        }
    }

    /// Wires every UI action to a method.
    fn connect(self: &Rc<Self>, ui: &AppWindow) {
        let app = ui.global::<App>();
        let editor = ui.global::<Editor>();
        let names = ui.global::<NameDialog>();
        let picker = ui.global::<TimePicker>();
        let events = ui.global::<EventEditor>();
        let dates = ui.global::<DatePicker>();
        let plan = ui.global::<PlanEditor>();
        let todo = ui.global::<TodoEditor>();
        let link = ui.global::<LinkDialog>();
        let confirm = ui.global::<Confirm>();
        macro_rules! on {
            ($global:ident . $setter:ident, |$c:ident $(, $arg:ident)*| $body:expr) => {{
                let $c = Rc::clone(self);
                $global.$setter(move |$($arg),*| $body);
            }};
        }

        // Settings
        on!(app.on_set_language, |c, code| c.update_settings(|s| s.language = Some(code.to_string())));
        on!(app.on_set_theme, |c, choice| c.update_settings(|s| s.theme = theme_mode(choice)));
        on!(app.on_set_time_format, |c, i| c.update_settings(|s| {
            s.time_format = match i {
                1 => TimeFormat::H12,
                2 => TimeFormat::H24,
                _ => TimeFormat::Auto,
            }
        }));
        on!(app.on_set_arabic_digits, |c, on| c.update_settings(|s| s.arabic_digits = on));
        on!(app.on_set_week_preset, |c, i| {
            if let Some(week) = view::WEEK_PRESETS.get(i as usize) {
                c.commit(|s| {
                    s.current_mut().schedule.change_week(week.to_vec());
                    true
                });
                if c.ui.upgrade().is_some_and(|ui| ui.global::<App>().get_show_welcome()) {
                    let st = c.state.borrow();
                    let ws = st.schedule().week_start(st.clock.now().date);
                    drop(st);
                    c.welcome_dates.set((ws, days_after(ws, 16 * 7)));
                    c.show_welcome_dates();
                }
            }
        });
        on!(app.on_set_fit_to_window, |c, on| c.update_settings(|s| s.fit_to_window = on));
        on!(app.on_set_hidden_faded, |c, on| c.update_settings(|s| s.hidden_faded = on));
        on!(app.on_set_sidebar_width, |c, width| {
            let width = width.round().clamp(260.0, 420.0) as u16;
            if c.state.borrow().settings.sidebar_width != width {
                c.update_settings(|s| s.sidebar_width = width);
            }
        });
        on!(app.on_finish_welcome, |c, start| c.finish_welcome(start));
        on!(app.on_load_sample, |c| c.load_sample());
        on!(app.on_open_schedule_file, |c| c.open_schedule_file());
        on!(app.on_open_data_folder, |c| {
            let dir = c.state.borrow().store.dir().to_owned();
            let _ = std::fs::create_dir_all(&dir);
            c.not_opened(None, system::open_folder(&dir));
        });
        on!(app.on_reload_schedule, |c| c.reload_schedule());
        on!(app.on_open_url, |c, url| {
            c.not_opened(Some(url.to_string()), opener::open_browser(url.as_str()));
        });
        {
            let weak = Rc::downgrade(self);
            app.on_format_clock(move |minutes| {
                weak.upgrade().map(|c| c.format().clock(minutes.clamp(0, 48 * 60) as u32).into()).unwrap_or_default()
            });
        }
        on!(app.on_toggle_cancel, |c, course, day, start| c.toggle_cancel(course, day, start));
        {
            let weak = Rc::downgrade(self);
            app.on_overlaps(move |course, meeting, from, to, start, end| {
                weak.upgrade().is_some_and(|c| c.overlaps(course, meeting, from, to, start, end))
            });
            app.on_dashes(|w, h, radius| view::dashed_outline(w, h, radius).into());
        }
        on!(app.on_dismiss_toast, |c| c.hide_toast());
        on!(app.on_keep_both, |c| {
            c.undo.borrow_mut().keep_clash();
            c.hide_toast();
        });
        on!(app.on_phrase, |c, key| c.phrases.borrow_mut().next(key.as_str()));
        on!(app.on_dismiss_warning, |c| {
            c.state.borrow_mut().warnings.clear();
            c.refresh_warning();
        });

        // Reminders and Windows
        on!(app.on_set_reminders_enabled, |c, on| c.update_settings(|s| s.reminders.enabled = on));
        on!(app.on_toggle_reminder_lead, |c, minutes| c.update_settings(|s| {
            let minutes = minutes.clamp(1, 1440) as u16;
            let before = &mut s.reminders.before;
            if let Some(i) = before.iter().position(|m| *m == minutes) {
                if before.len() > 1 {
                    before.remove(i); // keep at least one
                }
            } else {
                before.push(minutes);
                before.sort_unstable_by(|a, b| b.cmp(a));
            }
        }));
        on!(app.on_set_reminder_style, |c, i| {
            c.stop_preview();
            c.update_settings(|s| {
                s.reminders.style = if i == 1 { ReminderStyle::Alarm } else { ReminderStyle::Notification };
            });
        });
        on!(app.on_set_reminder_sound, |c, i| c.pick_sound(i.max(0) as usize));
        on!(app.on_choose_sound_file, |c| c.choose_sound_file());
        on!(app.on_preview_sound, |c| {
            if c.preview_started.get().is_some() {
                c.stop_preview();
            } else {
                c.start_preview();
            }
        });
        on!(app.on_set_volume, |c, v| {
            c.update_settings(|s| s.reminders.volume = v.clamp(0, 100) as u8);
            c.start_preview();
        });
        on!(app.on_set_sound_effects, |c, on| c.update_settings(|s| s.sound_effects = on));
        on!(app.on_set_effects_volume, |c, v| {
            c.update_settings(|s| s.effects_volume = v.clamp(0, 100) as u8);
            c.play_effect(Effect::Save);
        });
        on!(app.on_play_effect, |c, which| c.play_effect(match which {
            SoundEffect::PickUp => Effect::PickUp,
            SoundEffect::PutDown => Effect::PutDown,
            SoundEffect::ViewDay => Effect::ViewDay,
            SoundEffect::ViewWeek => Effect::ViewWeek,
            SoundEffect::DayChange => Effect::DayChange,
            SoundEffect::ToggleOn => Effect::ToggleOn,
            SoundEffect::ToggleOff => Effect::ToggleOff,
            SoundEffect::Popup => Effect::Popup,
        }));
        on!(app.on_toggle_settings_group, |c, i| {
            let Some(name) = SETTINGS_GROUPS.get(i as usize) else { return };
            c.update_settings(|s| match s.settings_open.iter().position(|g| g == name) {
                Some(at) => {
                    s.settings_open.remove(at);
                }
                None => s.settings_open.push((*name).to_owned()),
            });
        });
        on!(app.on_set_class_moments, |c, on| c.update_settings(|s| s.class_moments = on));
        on!(app.on_set_snooze, |c, minutes| c.update_settings(|s| s.reminders.snooze = minutes.clamp(1, 60) as u16));
        on!(app.on_toggle_pause, |c| c.toggle_pause());
        on!(app.on_send_test_reminder, |c| c.send_test_reminder());
        on!(app.on_open_notification_settings, |c| {
            c.not_opened(Some("ms-settings:notifications".into()), opener::open("ms-settings:notifications"));
        });
        on!(app.on_set_close_to_tray, |c, on| c.update_settings(|s| s.close_to_tray = on));
        on!(app.on_set_start_with_windows, |c, on| {
            // It's the real one, whatever else is only pretended.
            if c.state.borrow().real.is_some() {
                return;
            }
            c.warn(dili_platform::set_start_with_windows(on).err().map(Warning::Other));
            c.refresh_all();
        });
        // It can be changed in Task Manager while the app is open.
        on!(app.on_settings_opened, |c| c.refresh_start_with_windows());

        // Editing the schedule
        on!(app.on_new_course, |c| c.open_editor(None));
        on!(app.on_edit_course, |c, i| c.open_editor(Some(i as usize)));
        on!(app.on_edit_class, |c, course, meeting| {
            c.open_editor(Some(course as usize));
            c.with_ui(|ui| ui.global::<Editor>().set_flash_row(meeting));
        });
        on!(app.on_delete_course, |c, i| c.delete_course(i as usize));
        on!(app.on_hide_course, |c, i, reason| c.set_hidden(i as usize, Some(reason.trim().to_owned())));
        on!(app.on_unhide_course, |c, i| c.set_hidden(i as usize, None));
        on!(app.on_move_class, |c, course, meeting, from, to, start, end| {
            c.move_block(course, meeting as usize, from, to, start, end)
        });

        // Plans
        on!(app.on_new_plan, |c| c.new_plan(None));
        on!(app.on_new_plan_at, |c, day, minutes| c.new_plan(Some((day, minutes))));
        on!(app.on_edit_plan, |c, i| if let Some(plan) = c.plan_at(i) {
            c.edit_plan(plan)
        });
        on!(app.on_delete_plan, |c, i| if let Some(plan) = c.plan_at(i) {
            c.delete_plan(plan)
        });
        on!(plan.on_pick_kind, |c, kind, name| c.pick_plan_kind(kind, &name));
        on!(plan.on_set_weekly, |c, weekly| c.edit_plan_draft(|d| d.set_weekly(weekly)));
        on!(plan.on_set_day, |c, day, on| c.edit_plan_draft(|d| d.days[(day.max(0) as usize).min(6)] = on));
        on!(plan.on_remove_date, |c, i| c.edit_plan_draft(|d| {
            if (i as usize) < d.dates.len() {
                d.dates.remove(i as usize);
            }
        }));
        on!(plan.on_toggle_lead, |c, minutes| c.edit_plan_draft(|d| d.toggle_lead(minutes.clamp(1, 1440) as u16)));
        on!(plan.on_pick_color, |c, i| {
            c.draft_hue.set(None);
            c.edit_plan_draft(|d| {
                d.hue = None;
                d.color = dili_core::CourseColor::ALL.get(i as usize).copied().unwrap_or_default();
            });
        });
        on!(plan.on_pick_hue, |c, hue| {
            let hue = hue.rem_euclid(360) as u16;
            c.draft_hue.set(Some(hue));
            c.set_custom_colors();
            c.edit_plan_draft(|d| d.hue = Some(hue));
        });
        on!(plan.on_save, |c| c.save_plan());
        on!(plan.on_delete, |c| {
            let index = c.plan_draft.borrow().as_ref().and_then(|d| d.index);
            c.close_plan_editor();
            if let Some(i) = index {
                c.delete_plan(i);
            }
        });
        on!(plan.on_cancel, |c| {
            c.close_plan_editor();
            c.finish_pending_quit();
        });
        on!(plan.on_leave, |c| c.leave_plan());
        on!(confirm.on_cancelled, |c| c.pending_quit.set(false));

        // The checklist
        on!(app.on_open_checklist, |c, write| c.open_checklist(write));
        on!(app.on_tick_todo, |c, i| c.tick_todo(i));
        on!(app.on_edit_todo, |c, i| c.edit_todo(i));
        on!(app.on_delete_todo, |c, i| if let Some(entry) = c.entry(i) {
            c.delete_todo(entry.source)
        });
        on!(app.on_todo_for_course, |c, course| c.todo_for_course(course));
        on!(todo.on_pick_course, |c, i| c.edit_todo_draft(|d| d.pick_course(usize::try_from(i).ok())));
        on!(todo.on_pick_when, |c, i| {
            c.edit_todo_draft(|d| d.pick_when(When::ALL[(i.max(0) as usize).min(5)]));
        });
        on!(todo.on_set_day, |c, day, on| c.edit_todo_draft(|d| d.days[(day.max(0) as usize).min(6)] = on));
        on!(todo.on_set_time_known, |c, known| c.edit_todo_draft(|d| {
            d.time = if known { TimeOfDay::new(23, 59) } else { None };
        }));
        on!(todo.on_toggle_lead, |c, i| {
            if let Some(lead) = EventLead::CHOICES.get(i as usize) {
                let schedule = c.state.borrow().schedule().clone();
                c.edit_todo_draft(|d| d.toggle_lead(*lead, &schedule));
            }
        });
        on!(todo.on_set_assignment, |c, on| c.edit_todo_draft(|d| d.assignment = on));
        on!(todo.on_save, |c| c.save_todo());
        on!(todo.on_cancel, |c| c.clear_todo_draft());
        on!(todo.on_delete, |c| c.delete_edited_todo());

        // Online classes
        on!(app.on_toggle_online, |c, course, day, start| c.toggle_online(course.max(0) as usize, day, start));
        on!(app.on_join, |c, course, meeting| c.join(course.max(0) as usize, usize::try_from(meeting).ok()));
        on!(app.on_join_live, |c, course, meeting| c.join_live(course.max(0) as usize, usize::try_from(meeting).ok()));
        on!(link.on_save, |c| c.save_link());
        on!(app.on_undo, |c| c.undo());
        on!(app.on_format_time, |c, minutes| c.format().time(minutes.clamp(0, 48 * 60) as u32).into());
        on!(app.on_format_number, |c, n| c.format().number(n.into()).into());

        // Semesters
        on!(app.on_switch_semester, |c, i| c.switch_semester(i as usize));
        on!(app.on_back_to_current, |c| c.switch_to_current());
        on!(app.on_open_countdown, |c| c.open_countdown());
        on!(app.on_delete_semester, |c, i| {
            let name = c.state.borrow().semesters.semesters.get(i as usize).map(|s| s.name.clone()).unwrap_or_default();
            if c.commit_with_toast(|s| s.remove(i as usize), ToastKind::SemesterDeleted, &name) {
                c.play_effect(Effect::Delete);
            }
        });
        on!(names.on_confirm, |c| c.confirm_name_dialog());
        on!(names.on_opened, |c| {
            // Renaming edits the current semester; a new one starts without dates.
            let renaming = c.ui.upgrade().is_some_and(|ui| ui.global::<NameDialog>().get_renaming());
            let st = c.state.borrow();
            c.semester_dates.set(if renaming { (st.schedule().starts, st.schedule().ends) } else { (None, None) });
            drop(st);
            c.with_ui(|ui| {
                let d = ui.global::<NameDialog>();
                d.set_problem(NameProblem::None);
                d.set_overlap_name("".into());
            });
            c.show_semester_dates();
        });

        // Dev options
        let dev = ui.global::<Dev>();
        on!(dev.on_unlock, |c| c.set_dev_unlocked(true));
        on!(dev.on_lock, |c| {
            c.set_testing(false);
            c.set_dev_unlocked(false);
        });
        on!(dev.on_set_testing, |c, on| c.set_testing(on));
        on!(dev.on_set_running, |c, on| {
            let now = c.test_now();
            c.set_test_time(now, on);
        });
        on!(dev.on_shift, |c, minutes| {
            let to = c.test_now().checked_add(jiff::Span::new().minutes(i64::from(minutes)));
            c.set_test_time(to.unwrap_or(c.test_now()), c.test_running());
        });
        on!(dev.on_jump, |c, to| c.test_jump(to));
        on!(dev.on_send, |c, what| c.test_send(what));
        on!(dev.on_replay, |c, what| c.test_replay(what));
        on!(dev.on_load_schedule, |c| {
            c.load_test_schedule();
        });
        on!(dev.on_crash, |_c| panic!("a test crash from the dev options"));

        // The calendar
        on!(app.on_open_calendar, |c| {
            let today = c.state.borrow().clock.now().date;
            c.picked_date.set(today);
            c.month.set(today.first_of_month());
            c.with_ui(|ui| {
                let app = ui.global::<App>();
                app.set_picked(-1);
                app.set_checklist_open(false);
                app.set_calendar_open(true);
            });
            c.refresh_calendar();
        });
        on!(app.on_step_month, |c, delta| c.show_month(step_month(c.month.get(), delta)));
        on!(app.on_pick_date, |c, cell| {
            if let Some(date) = c.month_page().get(cell as usize).copied() {
                c.pick_date(date);
            }
        });
        on!(app.on_move_date, |c, days| c.pick_date(days_after(c.picked_date.get(), days.into())));
        on!(app.on_calendar_today, |c| c.pick_date(c.state.borrow().clock.now().date));
        on!(app.on_open_picked_date, |c| c.open_date(c.picked_date.get()));
        on!(app.on_current_week, |c| c.show_week(0));
        on!(app.on_finish_dates_tip, |c, add| {
            c.update_settings(|s| s.dates_tip_done = true);
            if add {
                let name = c.state.borrow().semesters.current().name.clone();
                c.with_ui(|ui| ui.global::<NameDialog>().invoke_show(true, name.into()));
            }
        });

        // Quizzes, exams and holidays
        on!(app.on_new_event, |c| {
            let draft = c.new_event_draft(c.picked_date.get());
            c.open_event_editor(draft, "", "", -1);
        });
        on!(app.on_edit_event, |c, i| c.edit_event(i as usize));
        on!(app.on_delete_event, |c, i| c.delete_event(i as usize));
        on!(app.on_quick_quiz, |c, course, day, start| c.quick_quiz(course as usize, day, start));
        on!(app.on_edit_added_event, |c| {
            c.hide_toast();
            let index = {
                let added = c.added_event.borrow();
                let st = c.state.borrow();
                st.schedule().events.iter().position(|e| Some(e) == added.as_ref())
            };
            if let Some(i) = index {
                c.edit_event(i);
            }
        });
        on!(events.on_set_kind, |c, kind| {
            c.edit_event_draft(|d, schedule| {
                d.kind = EventKind::ALL[(kind.max(0) as usize).min(5)];
                d.follow_class(schedule);
            });
        });
        on!(events.on_pick_course, |c, i| c.edit_event_draft(|d, schedule| {
            d.course = usize::try_from(i).ok();
            d.follow_class(schedule);
        }));
        on!(events.on_set_time_known, |c, known| c.edit_event_draft(|d, schedule| {
            d.time_chosen = false;
            d.time = None;
            if known {
                d.follow_class(schedule);
            }
            d.time_chosen = !known;
        }));
        on!(events.on_pick_color, |c, i| {
            c.draft_hue.set(None);
            c.edit_event_draft(|d, _| {
                d.hue = None;
                d.color = dili_core::CourseColor::ALL.get(i as usize).copied();
            });
        });
        on!(events.on_pick_hue, |c, hue| {
            let hue = hue.rem_euclid(360) as u16;
            c.draft_hue.set(Some(hue));
            c.set_custom_colors();
            c.edit_event_draft(|d, _| d.hue = Some(hue));
        });
        on!(events.on_toggle_lead, |c, i| {
            if let Some(lead) = EventLead::CHOICES.get(i as usize) {
                c.edit_event_draft(|d, _| d.toggle_lead(*lead));
            }
        });
        on!(events.on_save, |c| c.save_event());
        on!(events.on_delete, |c| {
            let index = c.event_draft.borrow().as_ref().and_then(|d| d.index);
            c.close_event_editor();
            if let Some(i) = index {
                c.delete_event(i);
            }
        });
        on!(events.on_cancel, |c| {
            c.close_event_editor();
            c.finish_pending_quit();
        });
        on!(events.on_leave, |c| {
            let changed = c.event_contents() != *c.window_baseline.borrow();
            c.leave(changed, Self::close_event_editor);
        });

        // The date picker
        on!(dates.on_begin, |c, target| {
            let today = c.state.borrow().clock.now().date;
            c.picker_target.set(target);
            c.picker_month.set(c.picker_date().unwrap_or(today).first_of_month());
            c.refresh_date_picker();
        });
        on!(dates.on_step, |c, delta| {
            c.picker_month.set(step_month(c.picker_month.get(), delta));
            c.refresh_date_picker();
        });
        on!(dates.on_pick, |c, cell| {
            let date = c.page_of(c.picker_month.get()).get(cell as usize).copied();
            // Events can't be planned in the past; a semester may have started long ago.
            if let Some(date) = date.filter(|d| c.can_pick(*d)) {
                c.set_picker_date(date);
            }
        });

        // The course editor
        on!(editor.on_field_changed, |c| c.check_draft());
        on!(editor.on_set_day, |c, row, day, on| c.edit_row(row, |m| m.days[(day as usize).min(6)] = on));
        on!(editor.on_set_start, |c, row, text| c.edit_row(row, |m| m.start = text.to_string()));
        on!(editor.on_set_end, |c, row, text| c.edit_row(row, |m| m.end = text.to_string()));
        on!(editor.on_set_room, |c, row, text| c.edit_row(row, |m| m.room = text.to_string()));
        on!(editor.on_set_row_link, |c, row, text| c.edit_row(row, |m| m.link = text.to_string()));
        on!(editor.on_set_row_online, |c, row, on| c.edit_row(row, |m| m.online = on));
        on!(editor.on_add_meeting, |c| {
            // Start the new row with the same days and times as the last one; usually only the day changes.
            let copy = c.draft.borrow().as_ref().and_then(|d| d.kept().last().cloned());
            let row = DraftMeeting {
                days: [false; 7],
                room: String::new(),
                link: String::new(),
                was: None,
                ..copy.unwrap_or_default()
            };
            if let Some(d) = c.draft.borrow_mut().as_mut() {
                d.meetings.push(row.clone());
            }
            c.draft_rows.push(row.view());
            c.check_draft();
        });
        on!(editor.on_drop_meeting, |c, row| {
            let row = row as usize;
            let dropped = {
                let mut draft = c.draft.borrow_mut();
                draft.as_mut().and_then(|d| d.drop_meeting(row).then(|| d.meetings[row].view()))
            };
            if let Some(view) = dropped {
                c.draft_rows.set_row_data(row, view);
                c.play_effect(Effect::Delete);
                c.check_draft();
            }
        });
        on!(editor.on_remove_meeting, |c, row| {
            let row = row as usize;
            let folded = match c.draft.borrow_mut().as_mut() {
                Some(d) if d.meetings.get(row).is_some_and(|m| m.gone) => {
                    d.meetings.remove(row);
                    true
                }
                _ => false,
            };
            if folded {
                c.draft_rows.remove(row);
            }
        });
        on!(editor.on_save, |c| c.save_draft());
        on!(editor.on_pick_hue, |c, hue| {
            let hue = hue.rem_euclid(360) as u16;
            c.draft_hue.set(Some(hue));
            c.with_ui(|ui| {
                let e = ui.global::<Editor>();
                e.set_hue(hue.into());
                e.set_color(9);
            });
            c.set_custom_colors();
            c.check_draft();
        });
        on!(editor.on_code_typed, |c| {
            c.with_ui(|ui| {
                let e = ui.global::<Editor>();
                // Letters only, in capitals, at most 4; digits only, at most 3.
                let letters = dili_core::CodeParts::clean_letters(&e.get_code_letters());
                let digits = dili_core::CodeParts::clean_digits(&e.get_code_digits());
                if e.get_code_letters() != letters.as_str() {
                    e.set_code_letters(letters.into());
                }
                if e.get_code_digits() != digits.as_str() {
                    e.set_code_digits(digits.into());
                }
            });
            c.check_draft();
        });
        on!(editor.on_step_units, |c, by| {
            let fmt = c.format();
            c.with_ui(|ui| {
                let e = ui.global::<Editor>();
                let hours = i64::from(crate::editor::course_hours(&e.get_units()));
                e.set_units(fmt.number((hours + i64::from(by)).clamp(0, 30)).into());
            });
            c.check_draft();
        });
        on!(editor.on_toggle_reminder, |c, minutes| c.set_reminder_chip(minutes.clamp(1, 1440) as u16, None));
        on!(picker.on_add_reminder, |c, minutes| c.set_reminder_chip(minutes.clamp(1, 1440) as u16, Some(true)));
        on!(picker.on_changed_time, |c, row, which, minutes| {
            let minutes = minutes.clamp(0, 24 * 60 - 1);
            if row == EVENT_ROW {
                c.edit_event_draft(|d, _| {
                    d.time = TimeOfDay::from_minutes(minutes as u16);
                    d.time_chosen = true;
                });
                return;
            }
            if row == PLAN_ROW {
                return c.edit_plan_draft(|d| d.set_time(which == 1, minutes as u16));
            }
            if row == TODO_ROW {
                return c.edit_todo_draft(|d| d.time = TimeOfDay::from_minutes(minutes as u16));
            }
            let text = c.format().time(minutes as u32);
            c.edit_row(row, |m| if which == 0 { m.start = text } else { m.end = text });
        });
        on!(editor.on_cancel, |c| {
            c.close_editor();
            c.finish_pending_quit();
        });
        on!(editor.on_leave, |c| {
            let changed = c.editor_contents() != *c.editor_baseline.borrow();
            c.leave(changed, Self::close_editor);
        });
        on!(editor.on_delete, |c| {
            let index = c.draft.borrow().as_ref().and_then(|d| d.place(c.state.borrow().schedule()));
            c.close_editor();
            if let Some(i) = index {
                c.delete_course(i);
            }
        });
    }

    // ----- Changing the schedule -----

    /// Applies a change to the semesters with an undo snapshot, then saves and refreshes.
    /// `change` returns false when it didn't change anything. A change that leaves everything as
    /// it was doesn't count either: there would be nothing to undo.
    fn commit(&self, change: impl FnOnce(&mut Semesters) -> bool) -> bool {
        let snapshot = self.state.borrow().semesters.clone();
        let result = {
            let mut st = self.state.borrow_mut();
            if !change(&mut st.semesters) {
                return false;
            }
            st.semesters.repair();
            if st.semesters == snapshot {
                return false;
            }
            st.save_semesters()
        };
        self.settle_reminders(&snapshot);
        self.refit_todo_draft(&snapshot.current().schedule);
        self.undo.borrow_mut().record(snapshot, &self.state.borrow().semesters);
        self.saved(result);
        // An older message's Undo would take back this change instead.
        self.hide_toast();
        self.with_ui(|ui| ui.global::<App>().set_picked(-1));
        self.refresh_schedule();
        true
    }

    /// Events and lines of the checklist that are new or moved, and reminders that were just turned
    /// on, don't remind about moments that had already passed: a quiz added for tomorrow doesn't
    /// announce itself right away.
    fn settle_reminders(&self, before: &Semesters) {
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
    fn settle_classes(&self, st: &State, before: crate::reminders::Plan) {
        let now = st.clock.now();
        let empty = st.empty_schedule();
        let schedule = st.running_schedule().unwrap_or(&empty);
        let after = (Agenda { schedule, plans: &st.semesters.plans }, &st.settings.reminders.before[..]);
        self.reminders.borrow_mut().settle(now.date, now.time, before, after);
    }

    fn commit_with_toast(&self, change: impl FnOnce(&mut Semesters) -> bool, toast: ToastKind, subject: &str) -> bool {
        let changed = self.commit(change);
        if changed {
            self.show_toast(toast, subject, true);
        }
        changed
    }

    /// Takes back the latest change made in this semester, and says what that was. The message
    /// has no Undo button: the second click of a double-click must not undo one more.
    fn undo(&self) {
        let (before, undone, result) = {
            let mut st = self.state.borrow_mut();
            let Some(previous) = self.undo.borrow_mut().undo(&st.semesters) else { return };
            let before = std::mem::replace(&mut st.semesters, previous);
            let undone = crate::undo::what_changed(&before, &st.semesters);
            (before, undone, st.save_semesters())
        };
        self.settle_reminders(&before);
        self.saved(result);
        self.with_ui(|ui| ui.global::<App>().set_picked(-1));
        self.refit_todo_draft(&before.current().schedule);
        self.refresh_schedule();
        let name = |thing: &Thing| match thing {
            Thing::Named(name) => name.clone(),
            Thing::Event(event) => self.event_subject(event),
            Thing::Todo(text) => checklist::shorten(text),
        };
        let (kind, subject) = match &undone {
            Undone::Back(thing) => (ToastKind::UndoneBack, name(thing)),
            Undone::Gone(thing) => (ToastKind::UndoneGone, name(thing)),
            Undone::Changed(thing) => (ToastKind::UndoneChanged, name(thing)),
            Undone::Several => (ToastKind::Undone, String::new()),
        };
        self.show_toast(kind, &subject, false);
        self.play_effect(Effect::Undo);
    }

    /// A little interaction sound, when sound effects are on.
    fn play_effect(&self, which: Effect) {
        let (on, volume) = {
            let st = self.state.borrow();
            (st.settings.sound_effects, st.settings.effects_volume)
        };
        if on {
            self.speaker.borrow_mut().effect(crate::sound::effect(which), volume);
            // It may just have found the speakers.
            self.with_ui(|ui| ui.global::<App>().set_can_play(!self.speaker.borrow().unavailable()));
        }
    }

    fn delete_course(&self, index: usize) {
        let code = self.state.borrow().schedule().courses.get(index).map(|c| c.code.clone()).unwrap_or_default();
        let deleted = self.commit_with_toast(
            // Its quizzes and exams go with it, and what's about it on the checklist (Undo brings
            // everything back).
            |s| s.remove_course(index),
            ToastKind::Deleted,
            &code,
        );
        if deleted {
            self.play_effect(Effect::Delete);
        }
    }

    /// Hides a course (with a reason, possibly empty) or shows it again.
    fn set_hidden(&self, index: usize, hidden: Option<String>) {
        let code = self.state.borrow().schedule().courses.get(index).map(|c| c.code.clone()).unwrap_or_default();
        let toast = if hidden.is_some() { ToastKind::Hidden } else { ToastKind::Shown };
        self.commit_with_toast(
            |s| match s.current_mut().schedule.courses.get_mut(index) {
                Some(course) if course.hidden != hidden => {
                    course.hidden = hidden;
                    true
                }
                _ => false,
            },
            toast,
            &code,
        );
    }

    /// A block was dragged (or its end was). Days are counted from today; an index past the
    /// courses is a plan.
    fn move_block(&self, course: i32, meeting: usize, from: i32, to: i32, start: i32, end: i32) {
        // An end past midnight is a time on the next day.
        let (Some(start), Some(end)) =
            (TimeOfDay::from_minutes(start as u16), TimeOfDay::from_minutes(end as u16 % DAY))
        else {
            return;
        };
        if let Some(plan) = self.plan_at(course) {
            return self.move_plan(plan, from, to, start, end);
        }
        let course = course.max(0) as usize;
        let code = self.state.borrow().schedule().courses.get(course).map(|c| c.code.clone()).unwrap_or_default();
        let (from, to) = (dili_core::weekday_of(self.date_at(from)), dili_core::weekday_of(self.date_at(to)));
        let before = self.clash_partners(course);
        let changed = self.commit_with_toast(
            |s| s.current_mut().schedule.move_class(course, meeting, from, to, start, end),
            ToastKind::Moved,
            &code,
        );
        if changed {
            self.warn_new_clash(course, &code, &before);
        }
    }

    /// What `course` overlaps now: courses (its own code when two of its own class times
    /// overlap) and plans.
    fn clash_partners(&self, course: usize) -> Vec<String> {
        let plans = self.course_plans(course);
        let st = self.state.borrow();
        let schedule = st.schedule();
        dili_core::clashes(schedule)
            .iter()
            .filter_map(|c| match (c.a.course == course, c.b.course == course) {
                (true, false) => Some(c.b.course),
                (false, true) => Some(c.a.course),
                (true, true) => Some(course),
                (false, false) => None,
            })
            .filter_map(|i| schedule.courses.get(i).map(|c| c.code.clone()))
            .chain(plans)
            .collect()
    }

    /// After a move or save: if `course` now overlaps something it didn't before, the toast
    /// says so, with "Keep both" and Undo. True when it did.
    fn warn_new_clash(&self, course: usize, code: &str, before: &[String]) -> bool {
        self.warn_clash(code, code, before, &self.clash_partners(course))
    }

    /// `run`: what the clashing changes are tagged with, so Undo takes them back at once (see
    /// [`UndoStack`]).
    fn warn_clash(&self, code: &str, run: &str, before: &[String], after: &[String]) -> bool {
        let new = after.iter().find(|o| !before.contains(o));
        if !after.is_empty() {
            self.undo.borrow_mut().tag_clash(run, new.is_some());
        }
        if let Some(other) = new {
            self.with_ui(|ui| ui.global::<App>().set_toast_subject_2(other.as_str().into()));
            self.show_toast(ToastKind::Clash, code, true);
            // Once per move or save: a little "bonk".
            let (on, volume) = {
                let st = self.state.borrow();
                (st.settings.sound_effects, st.settings.effects_volume)
            };
            if on {
                self.speaker.borrow_mut().effect(crate::sound::clash(), volume);
            }
            return true;
        }
        false
    }

    /// While dragging: would this block, moved from day `from` to day `to` (from today) at
    /// `start`–`end` (minutes), overlap something there? Hidden courses don't count.
    fn overlaps(&self, course: i32, meeting: i32, from: i32, to: i32, start: i32, end: i32) -> bool {
        let plan = self.plan_at(course);
        let st = self.state.borrow();
        let agenda = st.agenda();
        let schedule = agenda.schedule;
        let today = st.clock.now().date;
        let (from, to) = (days_after(today, from.into()), days_after(today, to.into()));
        let (Some(start), Some(end)) =
            (TimeOfDay::from_minutes(start as u16), TimeOfDay::from_minutes(end as u16 % DAY))
        else {
            return false;
        };
        let day = dili_core::weekday_of(to);
        let moved = dili_core::Block { course: course as usize, meeting: meeting as usize, day, start, end };
        // Classes against classes: the week as such, like the clash check.
        let from_day = dili_core::weekday_of(from);
        let on_class = |b: &dili_core::Block| {
            let itself = plan.is_none() && b.course == moved.course && b.meeting == moved.meeting && b.day == from_day;
            !itself && b.overlaps(&moved)
        };
        if plan.is_none() && schedule.blocks().iter().any(on_class) {
            return true;
        }
        // Anything with a plan in it: what's really on around that day.
        let here = dili_core::Happening {
            what: plan.map_or(dili_core::What::Class(moved), dili_core::What::Plan),
            date: to,
            start,
            end_minutes: moved.end_minutes(),
        };
        (-1..=1).flat_map(|n| agenda.on(days_after(to, n))).any(|h| {
            let itself = plan.is_some_and(|p| h.what == dili_core::What::Plan(p)) && h.date == from;
            !itself && (plan.is_some() || h.is_plan()) && h.overlaps(&here)
        })
    }

    /// Calls a class (or a weekly plan) off on that day, or brings it back.
    fn toggle_cancel(&self, course: i32, offset: i32, start: i32) {
        if let Some(plan) = self.plan_at(course) {
            return self.toggle_plan(plan, offset);
        }
        let date = self.date_at(offset);
        let day = dili_core::weekday_of(date);
        let (week_of, code) = {
            let st = self.state.borrow();
            let schedule = st.schedule();
            (schedule.week_start(date).to_string(), schedule.courses.get(course as usize).map(|c| c.code.clone()))
        };
        let (Some(code), Some(start)) = (code, TimeOfDay::from_minutes(start as u16)) else { return };
        let mut now_cancelled = false;
        let changed = self.commit(|s| {
            now_cancelled = s.current_mut().schedule.toggle_cancelled(&code, day, start, &week_of);
            true
        });
        if changed {
            // When the course still has other classes this week, the message names the day.
            let others_left = now_cancelled && {
                let st = self.state.borrow();
                let schedule = st.schedule();
                schedule.blocks().iter().any(|b| {
                    let c = &schedule.courses[b.course].code;
                    *c == code && !schedule.is_cancelled(c, b.day, b.start, &week_of)
                })
            };
            let kind = match (now_cancelled, others_left) {
                (true, true) => ToastKind::CancelledDay,
                (true, false) => ToastKind::Cancelled,
                _ => ToastKind::Restored,
            };
            self.with_ui(|ui| ui.global::<App>().set_toast_day(day.index() as i32));
            self.show_toast(kind, &code, true);
        }
    }

    fn load_sample(&self) {
        self.commit_with_toast(
            |s| {
                let schedule = &mut s.current_mut().schedule;
                let sample = view::sample_for_week(&schedule.week);
                schedule.replace_courses(sample.courses);
                true
            },
            ToastKind::SampleLoaded,
            "",
        );
    }

    /// `start`: 0 = keep the current schedule, 1 = sample, 2 = empty.
    fn finish_welcome(&self, start: i32) {
        match start {
            1 => self.load_sample(),
            2 => {
                let has_courses = !self.state.borrow().schedule().courses.is_empty();
                if has_courses {
                    self.commit_with_toast(
                        |s| {
                            s.current_mut().schedule.replace_courses(Vec::new());
                            true
                        },
                        ToastKind::Cleared,
                        "",
                    );
                }
            }
            _ => {}
        }
        // Give the first semester a name in the chosen language, and save the tour's dates.
        let lang = self.language();
        let (ws, we) = self.welcome_dates.get();
        {
            let mut st = self.state.borrow_mut();
            let mut changed = false;
            if st.semesters.semesters.len() == 1 && st.semesters.semesters[0].name == Semester::default().name {
                st.semesters.semesters[0].name = dili_i18n::language(lang).semester_name(1);
                changed = true;
            }
            let active = st.semesters.active;
            if !st.semesters.current().has_dates() || st.semesters.overlapping(ws, we, Some(active)).is_none() {
                let s = &mut st.semesters.current_mut().schedule;
                if s.starts != Some(ws) || s.ends != Some(we) {
                    s.starts = Some(ws);
                    s.ends = Some(we);
                    changed = true;
                }
            }
            if changed {
                let _ = st.save_semesters();
            }
        }
        self.update_settings(|s| {
            s.onboarded = true;
            s.dates_tip_done = true;
        });
        self.with_ui(|ui| ui.global::<App>().set_show_welcome(false));
    }

    fn switch_semester(&self, index: usize) {
        let before = self.state.borrow().schedule().clone();
        let result = {
            let mut st = self.state.borrow_mut();
            st.semesters.active = index.min(st.semesters.semesters.len() - 1);
            st.save_semesters()
        };
        self.saved(result);
        // Its Undo is about the other semester.
        self.hide_toast();
        self.with_ui(|ui| ui.global::<App>().set_picked(-1));
        self.week_shift.set(0);
        self.refit_todo_draft(&before);
        self.refresh_schedule();
    }

    fn switch_to_current(&self) {
        let current = self.state.borrow().running_semester_index();
        if let Some(i) = current {
            self.switch_semester(i);
        }
    }

    fn open_countdown(&self) {
        let (running, event_index, active) = {
            let st = self.state.borrow();
            let now = st.clock.now();
            let running = st.running_semester_index();
            let event_index = running
                .and_then(|i| st.semesters.semesters[i].schedule.next_exam(moment(now.date, now.time), COUNTDOWN_DAYS));
            (running, event_index, st.semesters.active)
        };
        let (Some(r), Some(i)) = (running, event_index) else { return };
        if r != active {
            self.switch_semester(r);
        }
        self.edit_event(i);
    }

    fn confirm_name_dialog(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let dialog = ui.global::<NameDialog>();
        // Closing already: the second click of a double-click.
        if !dialog.get_open() {
            return;
        }
        let typed = dialog.get_name().trim().to_owned();
        let (starts, ends) = self.semester_dates.get();
        let (Some(starts), Some(ends)) = (starts, ends) else {
            return dialog.set_problem(NameProblem::MissingDates);
        };
        if ends < starts {
            return dialog.set_problem(NameProblem::EndBeforeStart);
        }
        {
            let st = self.state.borrow();
            let ignore = dialog.get_renaming().then_some(st.semesters.active);
            if let Some(other) = st.semesters.overlapping(starts, ends, ignore) {
                dialog.set_overlap_name(st.semesters.semesters[other].name.as_str().into());
                return dialog.set_problem(NameProblem::Overlap);
            }
        }
        dialog.set_problem(NameProblem::None);
        dialog.set_overlap_name("".into());
        self.state.borrow_mut().settings.dates_tip_done = true;
        self.update_settings(|_| {});
        if dialog.get_renaming() {
            self.commit(|s| {
                let semester = s.current_mut();
                let before = semester.clone();
                if !typed.is_empty() {
                    semester.name = typed;
                }
                (semester.schedule.starts, semester.schedule.ends) = (Some(starts), Some(ends));
                *semester != before
            });
        } else {
            let copy = dialog.get_copy_courses();
            let lang = self.language();
            self.commit(|s| {
                let name = if typed.is_empty() {
                    dili_i18n::language(lang).semester_name(s.semesters.len() + 1)
                } else {
                    typed
                };
                let current = &s.current().schedule;
                let schedule = Schedule {
                    week: current.week.clone(),
                    courses: if copy { current.courses.clone() } else { Vec::new() },
                    starts: Some(starts),
                    ends: Some(ends),
                    ..Default::default()
                };
                s.add(Semester { name, schedule });
                true
            });
            self.show_week(0);
        }
        dialog.set_open(false);
    }

    // ----- The course editor -----

    /// Opens the editor for course `index`, or for a new course.
    fn open_editor(&self, index: Option<usize>) {
        let fmt = self.format();
        let lang = self.language();
        let (draft, fields, own_name_missing) = {
            let st = self.state.borrow();
            let schedule = st.schedule();
            match index.and_then(|i| schedule.courses.get(i).map(|c| (i, c))) {
                Some((i, course)) => {
                    let (draft, mut fields) = Draft::edit_course(i, course, &fmt);
                    fields.name = course.name.get(lang).to_owned();
                    // Names written for the other languages (not the fallback).
                    fields.other_names = dili_i18n::LANGUAGES
                        .iter()
                        .filter(|l| l.code != lang)
                        .map(|l| (l.code.to_owned(), course.name.exact(l.code).unwrap_or("").to_owned()))
                        .collect();
                    (draft, fields, !course.name.has_own(lang))
                }
                None => {
                    let fields =
                        DraftFields { color: unused_color(schedule), units: fmt.number(0), ..Default::default() };
                    (Draft::new_course(), fields, false)
                }
            }
        };
        let is_new = draft.index.is_none();
        let own_links = draft.meetings.iter().any(|m| !m.link.is_empty());
        self.fun_slot.borrow_mut().clear();
        self.twin_slot.borrow_mut().clear();
        self.draft_hue.set(fields.hue);
        self.set_custom_colors();
        self.draft_rows.set_vec(draft.meetings.iter().map(DraftMeeting::view).collect::<Vec<_>>());
        *self.draft.borrow_mut() = Some(draft);
        self.with_ui(|ui| {
            ui.global::<App>().set_picked(-1);
            let e = ui.global::<Editor>();
            e.set_is_new(is_new);
            // Codes that fit go into the two boxes; older ones stay as they are.
            match dili_core::CodeParts::split(&fields.code) {
                Some(parts) => {
                    e.set_code_legacy(false);
                    e.set_code_letters(parts.letters.into());
                    e.set_code_digits(parts.digits.into());
                    e.set_code("".into());
                }
                None => {
                    e.set_code_legacy(true);
                    e.set_code_letters("".into());
                    e.set_code_digits("".into());
                    e.set_code(fields.code.as_str().into());
                }
            }
            e.set_name(fields.name.into());
            e.set_color(if fields.hue.is_some() { 9 } else { fields.color as i32 });
            e.set_hue(fields.hue.map_or(-1, i32::from));
            e.set_emoji(view::emoji_index(fields.emoji.as_deref()));
            e.set_crn(fields.crn.into());
            e.set_section(fields.section.into());
            e.set_units(fields.units.into());
            e.set_instructor(fields.instructor.into());
            e.set_online(fields.online);
            e.set_link(fields.link.into());
            e.set_own_links(own_links);
            e.set_reminder_mode(fields.reminder_mode);
            e.set_reminder_custom(fields.reminder_custom.as_str().into());
            self.reminder_chips.set_vec(reminder_chips_view(&fields.reminder_custom, &fmt));
            let other = |code: &str| {
                fields.other_names.iter().find(|(l, _)| l == code).map(|(_, n)| n.clone()).unwrap_or_default()
            };
            e.set_name_en(other("en").into());
            e.set_name_ar(other("ar").into());
            e.set_name_id(other("id").into());
            // Folded, unless the course has no name in this language yet but has one in another
            // (e.g. after switching the app's language).
            e.set_names_open(own_name_missing && fields.other_names.iter().any(|(_, n)| !n.is_empty()));
            e.set_flash_row(-1);
            e.set_zero_hours_ok(false);
            e.set_show_problem(false);
            e.set_problem(EditorProblem::None);
            e.set_dirty(false);
            e.set_open(true);
        });
        *self.editor_baseline.borrow_mut() = self.editor_contents();
        self.check_draft();
    }

    /// What's in the course editor, to notice changes (see [`crate::editor::fingerprint`]).
    fn editor_contents(&self) -> String {
        let draft = self.draft.borrow();
        draft.as_ref().map(|d| crate::editor::fingerprint(&self.fields(), d.kept())).unwrap_or_default()
    }

    /// Esc, or a click outside a window: closes it, but asks first when something changed. The
    /// answer goes to the window that's open (see `Confirm` in editor.slint).
    fn leave(&self, changed: bool, close: impl FnOnce(&Self)) {
        if !changed {
            return close(self);
        }
        self.with_ui(|ui| ui.global::<Confirm>().invoke_ask(ConfirmKind::Unsaved, "".into(), -1));
    }

    fn close_editor(&self) {
        *self.draft.borrow_mut() = None;
        self.with_ui(|ui| {
            ui.global::<TimePicker>().set_open(false);
            ui.global::<Editor>().set_open(false);
        });
    }

    /// Turns a custom reminder time on or off (`on = None` toggles) from the chips or the picker.
    fn set_reminder_chip(&self, minutes: u16, on: Option<bool>) {
        let fmt = self.format();
        self.with_ui(|ui| {
            let e = ui.global::<Editor>();
            let text = crate::editor::set_reminder(&e.get_reminder_custom(), minutes, on);
            sync_chips(&self.reminder_chips, &reminder_chips_view(&text, &fmt));
            e.set_reminder_custom(text.into());
        });
        self.check_draft();
    }

    fn fields(&self) -> DraftFields {
        let Some(ui) = self.ui.upgrade() else { return DraftFields::default() };
        let e = ui.global::<Editor>();
        let code = if e.get_code_legacy() {
            e.get_code().into()
        } else {
            dili_core::CodeParts { letters: e.get_code_letters().into(), digits: e.get_code_digits().into() }.join()
        };
        let hue = (e.get_hue() >= 0).then(|| e.get_hue().rem_euclid(360) as u16);
        let emoji =
            usize::try_from(e.get_emoji()).ok().and_then(|i| crate::emoji_list::EMOJI.get(i)).map(|e| (*e).to_owned());
        DraftFields {
            code,
            hue,
            emoji,
            name: e.get_name().into(),
            color: e.get_color().max(0) as usize,
            crn: e.get_crn().into(),
            section: e.get_section().into(),
            units: e.get_units().into(),
            instructor: e.get_instructor().into(),
            online: e.get_online(),
            link: e.get_link().into(),
            reminder_mode: e.get_reminder_mode(),
            reminder_custom: e.get_reminder_custom().into(),
            other_names: vec![
                ("en".into(), e.get_name_en().into()),
                ("ar".into(), e.get_name_ar().into()),
                ("id".into(), e.get_name_id().into()),
            ],
        }
    }

    fn edit_row(&self, row: i32, change: impl FnOnce(&mut DraftMeeting)) {
        let row = row as usize;
        let view = {
            let mut draft = self.draft.borrow_mut();
            let Some(m) = draft.as_mut().and_then(|d| d.meetings.get_mut(row)) else { return };
            change(m);
            m.view()
        };
        if row < self.draft_rows.row_count() {
            self.draft_rows.set_row_data(row, view);
        }
        self.check_draft();
    }

    /// Live checks while typing: overlaps with other courses, and (after a failed Save) what's still missing.
    fn check_draft(&self) {
        let fields = self.fields();
        let lang = self.language();
        let fmt = self.format();
        let st = self.state.borrow();
        let draft = self.draft.borrow();
        let Some(draft) = draft.as_ref() else { return };
        let schedule = st.schedule();
        let clash = draft.clashes(schedule);
        let problem = draft.build(&fields, lang, &schedule.week).err();
        let preset = dili_core::CourseColor::ALL[fields.color.min(8)];
        // Friendly comments: they share one slot, which shows the one that came up last.
        let mut fun = Vec::new();
        // The one about the colour has its own line, under the colours.
        let twin: Vec<_> = crate::editor::color_twin(schedule, draft.index, preset, fields.hue)
            .map(|twin| (Fun::Twin, twin))
            .into_iter()
            .collect();
        let total = crate::editor::total_with(schedule, draft.index, &fields.units);
        if total > crate::editor::HEAVY_HOURS {
            fun.push((Fun::Heavy, fmt.number(total.into())));
        }
        let hours = crate::editor::course_hours(&fields.units);
        if hours >= crate::editor::HUGE_COURSE_HOURS {
            fun.push((Fun::Huge, fmt.number(hours.into())));
        } else if hours > crate::editor::BIG_COURSE_HOURS {
            fun.push((Fun::Big, fmt.number(hours.into())));
        }
        if let Some(late) = crate::editor::late_start(draft.kept()) {
            fun.push((Fun::Late, fmt.time(late.minutes().into())));
        }
        let comment = |slot: &RefCell<FunSlot>, now: &[(Fun, String)]| {
            let mut slot = slot.borrow_mut();
            let mut phrases = self.phrases.borrow_mut();
            slot.update(now, |kind| phrases.next(&format!("note-{kind:?}")));
            slot.shown().cloned()
        };
        let shown = comment(&self.fun_slot, &fun);
        let twin = comment(&self.twin_slot, &twin);
        let dirty = crate::editor::fingerprint(&fields, draft.kept()) != *self.editor_baseline.borrow();
        self.with_ui(|ui| {
            let e = ui.global::<Editor>();
            let (kind, arg, phrasing) = shown.map_or((0, String::new(), 0), |(k, a, p)| (k as i32, a, p));
            e.set_fun_kind(kind);
            e.set_fun_arg(arg.into());
            e.set_fun_v(phrasing);
            let (_, twin, phrasing) = twin.unwrap_or((Fun::Twin, String::new(), 0));
            e.set_twin(twin.into());
            e.set_twin_v(phrasing);
            e.set_dirty(dirty);
            let link = crate::editor::typed_link(&fields.link);
            e.set_link_ok(link.is_ok());
            let platform = link.ok().flatten().and_then(|l| dili_core::Platform::of(&l).name());
            e.set_link_platform(platform.unwrap_or("").into());
            e.set_some_online(fields.online || draft.kept().any(|m| m.online));
            match clash {
                Some((other, day, start, count)) => {
                    e.set_clash_count(count as i32);
                    e.set_clash_code(schedule.courses[other].code.as_str().into());
                    e.set_clash_day(day.index() as i32);
                    e.set_clash_time(fmt.time(start.minutes().into()).into());
                }
                None => e.set_clash_count(0),
            }
            if e.get_show_problem() {
                e.set_problem(problem.unwrap_or(EditorProblem::None));
            }
        });
    }

    fn save_draft(&self) {
        let fields = self.fields();
        let lang = self.language();
        let result = {
            let st = self.state.borrow();
            let draft = self.draft.borrow();
            let Some(draft) = draft.as_ref() else { return };
            let built = draft.build(&fields, lang, &st.schedule().week);
            built.map(|course| (draft.place(st.schedule()), course, draft.moves()))
        };
        match result {
            Err(problem) => {
                self.pending_quit.set(false);
                self.with_ui(|ui| {
                    let e = ui.global::<Editor>();
                    e.set_problem(problem);
                    e.set_show_problem(true);
                });
            }
            Ok((index, course, moves)) => {
                // 0 credit hours is allowed, but asked about first (with a silly line).
                if course.units == Some(0) {
                    let ask = self.ui.upgrade().is_some_and(|ui| !ui.global::<Editor>().get_zero_hours_ok());
                    if ask {
                        self.with_ui(|ui| {
                            ui.global::<Confirm>().invoke_ask(ConfirmKind::ZeroHours, course.code.as_str().into(), -1)
                        });
                        return;
                    }
                }
                let code = course.code.clone();
                let kind = if index.is_some() { ToastKind::Saved } else { ToastKind::Added };
                self.close_editor();
                if index.is_none() {
                    // The new course's class times drop onto the timetable (it goes at the end).
                    let new_index = self.state.borrow().schedule().courses.len() as i32;
                    self.with_ui(|ui| ui.global::<App>().set_fresh_course(new_index));
                }
                let before = index.map(|i| self.clash_partners(i)).unwrap_or_default();
                let mut saved_at = 0;
                let changed = self.commit_with_toast(
                    |s| {
                        saved_at = index.unwrap_or(s.current().schedule.courses.len());
                        match index {
                            Some(i) => s.replace_course(i, course, &moves),
                            None => s.current_mut().schedule.courses.push(course),
                        }
                        true
                    },
                    kind,
                    &code,
                );
                // The clash "bonk" says enough on its own.
                if changed && !self.warn_new_clash(saved_at, &code, &before) {
                    self.play_effect(Effect::Save);
                }
                self.finish_pending_quit();
            }
        }
    }

    // ----- Settings and files -----

    fn update_settings(&self, change: impl FnOnce(&mut Settings)) {
        let result = {
            let mut st = self.state.borrow_mut();
            let leads = st.settings.reminders.before.clone();
            change(&mut st.settings);
            self.settle_classes(&st, (st.agenda(), &leads));
            st.save_settings()
        };
        self.saved_settings(result);
        self.refresh_all();
    }

    /// Shows a message. The window counts down its few seconds (see `Toast`), waiting while
    /// the mouse is over it, and then dismisses it.
    fn show_toast(&self, kind: ToastKind, subject: &str, can_undo: bool) {
        let variant = self.phrases.borrow_mut().next(&format!("toast-{kind:?}"));
        self.with_ui(|ui| {
            let app = ui.global::<App>();
            app.set_toast_variant(variant);
            app.set_toast_subject(subject.into());
            app.set_can_undo(can_undo);
            app.set_toast_edit(false);
            app.set_toast_count(self.toast_count.get().wrapping_add(1));
            app.set_toast(kind);
        });
        self.toast_count.set(self.toast_count.get().wrapping_add(1));
    }

    fn hide_toast(&self) {
        self.with_ui(|ui| ui.global::<App>().set_toast(ToastKind::None));
    }

    // ----- Pushing state to the UI -----

    fn with_ui(&self, f: impl FnOnce(&AppWindow)) {
        if let Some(ui) = self.ui.upgrade() {
            f(&ui);
        }
    }

    fn language(&self) -> &'static str {
        match &self.state.borrow().settings.language {
            Some(code) => dili_i18n::language(code).code,
            None => dili_i18n::system_language(),
        }
    }

    fn format(&self) -> Format {
        let st = self.state.borrow();
        let h24 = match st.settings.time_format {
            TimeFormat::Auto => None,
            TimeFormat::H12 => Some(false),
            TimeFormat::H24 => Some(true),
        };
        Format::new(self.language(), h24, st.settings.arabic_digits)
    }

    pub fn refresh_all(&self) {
        let lang = self.language();
        let fmt = self.format();
        let settings = self.state.borrow().settings.clone();
        self.with_ui(|ui| {
            if let Err(e) = slint::select_bundled_translation(lang) {
                eprintln!("translation for {lang} not available: {e}");
            }
            let theme = ui.global::<Theme>();
            theme.set_rtl(fmt.language.right_to_left);
            theme.set_font_family(system::font_family(lang).into());
            theme.set_choice(match settings.theme {
                ThemeMode::System => ThemeChoice::System,
                ThemeMode::Light => ThemeChoice::Light,
                ThemeMode::Dark => ThemeChoice::Dark,
            });
            system::set_title_bar_theme(ui.window(), settings.theme);

            let app = ui.global::<App>();
            app.set_language(lang.into());
            app.set_time_format(match settings.time_format {
                TimeFormat::Auto => 0,
                TimeFormat::H12 => 1,
                TimeFormat::H24 => 2,
            });
            app.set_arabic_digits(settings.arabic_digits);
            let r = &settings.reminders;
            app.set_reminders_enabled(r.enabled);
            let mut leads: Vec<u16> = LEAD_PRESETS.iter().chain(&r.before).copied().collect();
            leads.sort_unstable();
            leads.dedup();
            app.set_reminder_leads(view::model(
                leads
                    .into_iter()
                    .map(|m| LeadView {
                        minutes: m.into(),
                        label: fmt.number(m.into()).into(),
                        on: r.before.contains(&m),
                    })
                    .collect(),
            ));
            app.set_default_reminder_text(
                r.before.iter().map(|m| fmt.number((*m).into())).collect::<Vec<_>>().join(", ").into(),
            );
            let alarm = r.style == ReminderStyle::Alarm;
            app.set_reminder_style(alarm.into());
            let set: &[ReminderSound] = if alarm { &ReminderSound::ALARM } else { &ReminderSound::NOTIFICATION };
            let (sound, file) = r.sound();
            app.set_reminder_sound(set.iter().position(|s| *s == sound).unwrap_or(0) as i32);
            app.set_sound_file(
                file.and_then(|f| std::path::Path::new(f).file_name())
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default()
                    .into(),
            );
            app.set_volume(r.volume.into());
            app.set_can_play(!self.speaker.borrow().unavailable());
            app.set_sound_effects(settings.sound_effects);
            app.set_effects_volume(settings.effects_volume.into());
            app.set_class_moments(settings.class_moments);
            app.set_settings_groups(view::model(
                SETTINGS_GROUPS.iter().map(|g| settings.settings_open.iter().any(|o| o == g)).collect(),
            ));
            ui.global::<Dev>().set_unlocked(settings.dev_unlocked);
            ui.global::<Dev>().set_testing(self.state.borrow().real.is_some());
            app.set_snooze_minutes(r.snooze.into());
            app.set_on_windows(cfg!(windows));
            app.set_close_to_tray(settings.close_to_tray);
            app.set_fit_to_window(settings.fit_to_window);
            app.set_hidden_faded(settings.hidden_faded);
            app.set_sidebar_width(f32::from(settings.sidebar_width.clamp(260, 420)));
            app.set_start_with_windows(dili_platform::starts_with_windows());
            app.set_notifications_blocked(dili_platform::notifications_blocked());

            let example = |h24| SharedString::from(Format { h24, ..fmt }.time(13 * 60 + 30));
            app.set_h24(fmt.h24);
            app.set_am_text(fmt.language.am.into());
            app.set_pm_text(fmt.language.pm.into());
            app.set_example_12h(example(false));
            app.set_example_24h(example(true));
        });
        self.refresh_schedule();
        self.refresh_warning();
        self.show_welcome_dates();
    }

    fn refresh_start_with_windows(&self) {
        self.with_ui(|ui| ui.global::<App>().set_start_with_windows(dili_platform::starts_with_windows()));
    }

    fn refresh_schedule(&self) {
        let lang = self.language();
        let fmt = self.format();
        let rtl = fmt.language.right_to_left;
        let st = self.state.borrow();
        let schedule = st.schedule();
        let clash_count = dili_core::clashes(schedule).len();
        let undo_available = self.undo.borrow().can_undo(&self.state.borrow().semesters);
        drop(st);
        self.set_custom_colors();
        let st = self.state.borrow();
        let schedule = st.schedule();
        self.with_ui(|ui| {
            let app = ui.global::<App>();
            let today = st.clock.now().date;
            app.set_course_count(schedule.courses.len() as i32);
            app.set_courses(view::model(view::courses(st.agenda(), lang, &fmt, rtl, today)));
            let mut display: Vec<i32> = schedule.week.iter().map(|d| d.index() as i32).collect();
            if rtl {
                display.reverse();
            }
            app.set_week_display(view::model(display));
            app.set_total_units(view::total_units(schedule).map(|u| fmt.number(u.into())).unwrap_or_default().into());
            app.set_week_preset(view::week_preset(&schedule.week));
            app.set_clash_count(clash_count as i32);
            let running = st.running_semester_index();
            app.set_semesters(view::model(
                st.semesters
                    .semesters
                    .iter()
                    .enumerate()
                    .map(|(i, s)| SemesterView {
                        name: s.name.as_str().into(),
                        courses: s.schedule.courses.len() as i32,
                        dates: semester_range(&s.schedule, &fmt).into(),
                        current: running == Some(i),
                    })
                    .collect(),
            ));
            app.set_active_semester(st.semesters.active as i32);
            app.set_current_semester(running.map_or(-1, |i| i as i32));
            app.set_on_semester_break(running.is_none());
            app.set_viewing_other(running.is_some_and(|r| r != st.semesters.active));
            app.set_current_semester_name(
                running.map(|i| st.semesters.semesters[i].name.as_str()).unwrap_or("").into(),
            );
            app.set_data_dir(st.store.dir().display().to_string().into());
            app.set_portable(st.store.is_portable());
            if !undo_available {
                app.set_can_undo(false);
            }
            app.set_undo_available(undo_available);
            // Missing dates are now asked in a window at start instead of the old banner.
            app.set_dates_tip(false);
        });
        drop(st);
        // Edits can make a class "start" (moved onto now): no moment for those.
        self.quiet_tick.set(true);
        // Something may have changed that the blocks don't show themselves: rebuild them.
        self.shown_blocks.borrow_mut().clear();
        self.days_key.borrow_mut().clear();
        self.month_key.borrow_mut().clear();
        self.tick();
    }

    /// Theme's custom colour slots: 9 = the editor's draft hue, then each course's own hue.
    fn set_custom_colors(&self) {
        let hues: Vec<u16> = {
            let st = self.state.borrow();
            std::iter::once(self.draft_hue.get().unwrap_or(0)).chain(view::custom_hues(st.agenda())).collect()
        };
        let colors: Vec<crate::colors::HueColors> = hues.into_iter().map(crate::colors::HueColors::for_hue).collect();
        let list = |pick: fn(&crate::colors::HueColors) -> crate::colors::Rgb| {
            view::model(colors.iter().map(|c| pick(c).to_slint()).collect())
        };
        self.with_ui(|ui| {
            let theme = ui.global::<Theme>();
            theme.set_extra_fill_light(list(|c| c.fill_light));
            theme.set_extra_fill_dark(list(|c| c.fill_dark));
            theme.set_extra_ink_light(list(|c| c.ink_light));
            theme.set_extra_ink_dark(list(|c| c.ink_dark));
            theme.set_extra_dot(list(|c| c.dot));
        });
    }

    /// Cancelled classes only count for one week, and ticked lines of the checklist for one
    /// day: drop the older ones (saved quietly, without an undo step).
    fn prune_old(&self) {
        let mut st = self.state.borrow_mut();
        let now = st.clock.now();
        // The checklist first: it looks at what's cancelled.
        let mut changed = st.semesters.tidy_checklist(moment(now.date, now.time));
        for semester in &mut st.semesters.semesters {
            // Yesterday's week: its last class may still be running after midnight.
            let week_of = semester.schedule.week_start(days_after(now.date, -1)).to_string();
            changed |= semester.schedule.prune_cancelled(&week_of);
        }
        if changed {
            let result = st.save_semesters();
            let schedule = st.schedule().clone();
            drop(st);
            self.saved(result);
            self.refit_todo_draft(&schedule);
        }
    }

    /// Updates everything that depends on the current time. Runs every 20 seconds.
    pub fn tick(&self) {
        let fmt = self.format();
        self.prune_old();
        let today = self.state.borrow().clock.now().date;
        self.back_up(today);
        let st = self.state.borrow();
        let schedule = st.schedule();
        let agenda = st.agenda();
        let now = st.clock.now();
        let shift = self.week_shift.get();
        let shown = st.shown(shift);
        let faded = st.settings.hidden_faded;
        let blocks = view::blocks(agenda, &fmt, faded, &shown, now.date);
        // Hidden courses shown faded still need their hours.
        let (first, last) = view::hours(agenda, faded, &shown);
        let days = view::days(schedule, &shown.week, &shown.week, &blocks, now.date, &fmt);
        let window = view::days(schedule, &shown.window, &shown.week, &blocks, now.date, &fmt);
        let events = view::events(schedule, self.language(), moment(now.date, now.time), &fmt);
        // Only the running semester feeds the Now card, countdown, class moments and reminders.
        let running = st.running_semester_index();
        let empty_sched = st.empty_schedule();
        let live_schedule = running.map(|i| &st.semesters.semesters[i].schedule).unwrap_or(&empty_sched);
        let live_agenda = Agenda { schedule: live_schedule, plans: &st.semesters.plans };
        let same_semester = running == Some(st.semesters.active);
        let at = moment(now.date, now.time);
        let next_exam = live_schedule.next_exam(at, COUNTDOWN_DAYS);
        let countdown_event = next_exam
            .and_then(|i| {
                if same_semester {
                    events.get(i).cloned()
                } else {
                    view::events(live_schedule, self.language(), at, &fmt).into_iter().nth(i)
                }
            })
            .unwrap_or_default();
        // Today's column, if today is a study day of the week on screen; and where the "now" line is.
        let column = |date| shown.week.iter().position(|d| *d == date).map_or(-1, |c| c as i32);
        let slot = |date| shown.window.iter().position(|d| *d == date).map(|c| c as i32);
        let (today_column, now_column) = (column(now.date), column(shown.now_day));
        let today_slot = slot(now.date).unwrap_or(-1);
        let default_slot = slot(shown.now_day).or(shown.week.first().and_then(|d| slot(*d))).unwrap_or(0);
        let key = |days: &[crate::DayInfo]| {
            days.iter()
                .map(|d| {
                    let exams = d.events.iter().map(|e| (e, events[e as usize].past)).collect::<Vec<_>>();
                    (d.offset, d.column, d.off, d.holiday.clone(), d.blocks.iter().collect::<Vec<_>>(), exams)
                })
                .collect::<Vec<_>>()
        };
        let days_key = format!(
            "{}|{}|{}|{first}-{last}|{today_column}|{}|{shift}|{:?}|{:?}",
            fmt.language.code,
            fmt.arabic_digits,
            fmt.h24,
            now.date,
            key(&days),
            key(&window)
        );
        let days_changed = *self.days_key.borrow() != days_key;
        if days_changed {
            *self.days_key.borrow_mut() = days_key;
        }
        let blocks_changed = *self.shown_blocks.borrow() != blocks || days_changed && blocks.is_empty();
        if blocks_changed {
            self.shown_blocks.borrow_mut().clone_from(&blocks);
        }
        let mut status = view::status(
            live_agenda,
            self.language(),
            same_semester,
            now.date,
            now.time,
            &fmt,
            now.date.day_of_year() as u32,
        );
        // Between semesters: show the break message (with the next semester's start) unless a plan
        // is running right now or coming up later today.
        if running.is_none() && !matches!(status.kind, StatusKind::Now | StatusKind::NextToday) {
            let next = st.semesters.next_semester(now.date);
            let (next_name, next_days) = match next {
                Some((i, d)) => (st.semesters.semesters[i].name.clone(), d as i32),
                None => (String::new(), 0),
            };
            status = StatusView {
                kind: StatusKind::OnBreak,
                course: -1,
                then_course: -1,
                meeting: -1,
                emoji: -1,
                off: 4,
                variant: status.variant,
                next_semester: next_name.into(),
                next_days,
                next_days_text: fmt.number(next_days.into()).into(),
                ..Default::default()
            };
        }
        let today = view::today(live_agenda, now.date, now.time);
        let date = fmt.date(now.date.year().into(), now.date.month() as u8, now.date.day() as u8);
        let date_text = date.clone();
        let motion = self.motion.get().unwrap_or_else(dili_platform::animations_enabled);
        self.with_ui(|ui| {
            ui.global::<Theme>().set_motion(motion);
            let app = ui.global::<App>();
            app.set_current_semester(running.map_or(-1, |i| i as i32));
            app.set_on_semester_break(running.is_none());
            app.set_viewing_other(running.is_some_and(|r| r != st.semesters.active));
            app.set_current_semester_name(
                running.map(|i| st.semesters.semesters[i].name.as_str()).unwrap_or("").into(),
            );
            app.set_today_weekday(now.day.index() as i32);
            app.set_today_date(date.into());
            app.set_today_left(today.classes_left as i32);
            app.set_today_plans(today.plans_left as i32);
            app.set_today_free(today.last_end.map(|t| fmt.time(t.into())).unwrap_or_default().into());
            app.set_today_column(today_column);
            app.set_now_column(now_column);
            app.set_now_line(view::minutes_since(shown.now_day, now.date, now.time));
            app.set_now_minutes(now.time.minutes().into());
            app.set_now_text(fmt.time(now.time.minutes().into()).into());
            let dev_time = format!("{date_text}  ·  {}", fmt.time(now.time.minutes().into()));
            ui.global::<Dev>().set_time(dev_time.into());
            ui.global::<Dev>().set_running(!matches!(st.clock, Clock::Test(_, None)));
            app.set_now_short(fmt.clock(now.time.minutes().into()).into());
            // The lists point into each other: never leave them longer than what they point to.
            if days_changed {
                app.set_days(view::model(Vec::new()));
                app.set_window(view::model(Vec::new()));
            }
            if blocks_changed {
                app.set_blocks(view::model(blocks));
            }
            app.set_next_exam(if same_semester { next_exam.map_or(-1, |i| i as i32) } else { -1 });
            app.set_has_countdown(next_exam.is_some());
            app.set_countdown_event(countdown_event);
            if days_changed {
                app.set_events(view::model(events));
                app.set_week_events(days.iter().any(|d| d.events.row_count() > 0));
                // With a plan somewhere, every column says for itself why it has no classes.
                let all_off = !days.is_empty() && days.iter().all(|d| d.off > 0 && d.blocks.row_count() == 0);
                app.set_week_off(if all_off { days[0].off } else { 0 });
                app.set_week_holiday(if all_off { days[0].holiday.clone() } else { SharedString::default() });
                app.set_week_shift(shift as i32);
                if let (Some(first), Some(last)) = (shown.week.first(), shown.week.last()) {
                    let md = |d: &jiff::civil::Date| (d.month() as u8, d.day() as u8);
                    app.set_week_range(fmt.day_range(md(first), md(last)).into());
                }
                app.set_week(view::model(days.iter().map(|d| d.weekday).collect()));
                app.set_study_columns(days.iter().filter(|d| !d.weekend).count() as i32);
                app.set_first_hour(first.into());
                app.set_last_hour(last.into());
                app.set_hour_labels(view::model(view::hour_labels(first, last, &fmt)));
                app.set_today_slot(today_slot);
                app.set_default_slot(default_slot);
                app.set_window(view::model(window));
                app.set_days(view::model(days));
            }
            app.set_status(status.clone());
        });
        // The course's code, or the plan's name (from the running semester).
        let code: String = if status.plan { status.name.to_string() } else { status.code.to_string() };
        let paused = self.paused_today(&st.settings, now.date);
        let class_moment = running.and_then(|_| self.class_moment(live_schedule, &now));
        let moments_on = st.settings.class_moments && motion;
        drop(st);
        self.with_ui(|ui| ui.global::<App>().set_reminders_paused(paused));
        if self.ui.upgrade().is_some_and(|ui| ui.global::<App>().get_settings_open()) {
            self.refresh_start_with_windows();
        }
        self.refresh_tray(&status, &code, paused);
        self.refresh_todos();
        self.check_reminders(&now);
        if days_changed {
            self.refresh_calendar();
        }
        if let Some((kind, code)) = class_moment
            && moments_on
        {
            self.show_moment(kind, &code);
        }
    }

    /// Compares the classes running now with those at the last tick: 1 = one started,
    /// 2 = one ended, 3 = the day's last one ended. Nothing on the first tick of a day,
    /// or right after an edit.
    fn class_moment(&self, schedule: &Schedule, now: &Now) -> Option<(i32, String)> {
        let today = schedule.classes_on(now.date);
        let code = |b: &dili_core::Block| (schedule.courses[b.course].code.clone(), b.start.minutes());
        let mut live: Vec<(String, u16)> =
            today.iter().filter(|b| b.start <= now.time && now.time.minutes() < b.end_minutes()).map(code).collect();
        // Yesterday's class, still running after midnight.
        if let Some((b, started)) = schedule.running(now.date, now.time)
            && started < now.date
        {
            live.push(code(&b));
        }
        let later = today.iter().any(|b| b.start > now.time);
        let before = self.live_classes.replace(Some((now.date, live.clone())));
        if self.quiet_tick.replace(false) {
            return None;
        }
        let (date, before) = before?;
        if date != now.date {
            return None;
        }
        if let Some((code, _)) = live.iter().find(|c| !before.contains(c)) {
            return Some((1, code.clone()));
        }
        before
            .iter()
            .find(|c| !live.contains(c))
            .map(|(code, _)| (if live.is_empty() && !later { 3 } else { 2 }, code.clone()))
    }

    /// Plays a class moment (only while the window is on screen).
    pub fn show_moment(&self, kind: i32, code: &str) {
        let (emoji, color) = {
            let st = self.state.borrow();
            let empty = st.empty_schedule();
            let schedule = st.running_schedule().unwrap_or(&empty);
            let same = st.running_semester_index() == Some(st.semesters.active);
            let colors = view::color_indices(schedule);
            schedule
                .courses
                .iter()
                .position(|c| c.code == code)
                .map(|i| {
                    let color = if same { colors[i] } else { schedule.courses[i].color.index() as i32 };
                    (view::emoji_index(schedule.courses[i].emoji.as_deref()), color)
                })
                .unwrap_or((-1, 0))
        };
        let count = self.moment_count.get().wrapping_add(1);
        self.moment_count.set(count);
        self.with_ui(|ui| {
            if !ui.window().is_visible() {
                return;
            }
            let app = ui.global::<App>();
            app.set_cheer_kind(kind);
            app.set_cheer_code(code.into());
            app.set_cheer_emoji(emoji);
            app.set_cheer_color(color);
            app.set_cheer_count(count);
        });
    }

    // ----- Reminders -----

    /// Whether "Pause for today" was pressed on that date.
    fn paused_today(&self, settings: &Settings, date: jiff::civil::Date) -> bool {
        settings.reminders.paused_on.as_deref() == Some(date.to_string().as_str())
    }

    fn toggle_pause(&self) {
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

    fn check_reminders(&self, now: &Now) {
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
    fn show_notification(&self, toast: &Toast) {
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
    fn announce(&self, events: &[dili_core::Event], todos: &[(dili_core::Todo, dili_core::Deadline)], now: &Now) {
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
            title: messages.invoke_events_title(fmt.number(count as i64).into()).into(),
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
            label: messages.invoke_snooze_label(fmt.number(r.snooze.into()).into()).into(),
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
    fn send_reminder(&self, fire: &Fire, style: Option<ReminderStyle>) {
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
            label: messages.invoke_snooze_label(fmt.number(r.snooze.into()).into()).into(),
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

    /// Plays the reminder's sound in the app (an alarm loops until it's dismissed, for at
    /// most 10 minutes). Returns the sound the notification itself should make: none when the
    /// app plays it, Windows' own when the app can't (no speakers, a file that won't play).
    /// While Windows blocks the app's notifications it stays silent: there'd be nothing to stop
    /// the sound with, or to say what it's about.
    fn ring(&self, r: &dili_storage::ReminderSettings) -> Option<String> {
        let blocked = dili_platform::notifications_blocked();
        self.with_ui(|ui| ui.global::<App>().set_notifications_blocked(blocked));
        if blocked {
            return None;
        }
        let (sound, file) = r.sound();
        if sound == ReminderSound::Silent {
            return None;
        }
        let alarm = r.style == ReminderStyle::Alarm;
        self.stop_preview();
        let played = self.speaker.borrow_mut().play(&Play { sound, file, volume: r.volume, looping: alarm });
        match played {
            Ok(()) => {
                self.with_ui(|ui| ui.global::<App>().set_can_play(true));
                self.reminder_sounding.set(true);
                if alarm {
                    self.alarm_timer.start(slint::TimerMode::SingleShot, Duration::from_secs(600), || {
                        if let Some(c) = current() {
                            c.stop_reminder_sound();
                        }
                    });
                }
                None
            }
            Err(_) => {
                self.with_ui(|ui| ui.global::<App>().set_can_play(!self.speaker.borrow().unavailable()));
                system::sound_uri(alarm)
            }
        }
    }

    /// "Stop the alarm" is in the tray's menu while one rings.
    fn show_ringing(&self) {
        if let Some(tray) = self.tray.borrow().as_ref().and_then(|t| t.upgrade()) {
            tray.set_ringing(!self.alarms.borrow().is_empty());
        }
    }

    /// "Stop the alarm" and "Pause reminders for today" in the tray: the same as Dismiss, the
    /// sound ends and the notification closes.
    fn stop_alarm(&self) {
        let alarms = self.alarms.take();
        self.stop_reminder_sound();
        for tag in &alarms {
            dili_platform::close_toast(tag);
        }
    }

    fn stop_reminder_sound(&self) {
        self.alarm_timer.stop();
        self.alarms.borrow_mut().clear();
        self.show_ringing();
        if self.reminder_sounding.replace(false) {
            self.speaker.borrow_mut().stop();
        }
    }

    // ----- Sounds in Settings -----

    /// A sound chip was tapped: choose it (and play it). "Your own file" asks for a file the first time.
    fn pick_sound(&self, i: usize) {
        let (style, has_file) = {
            let st = self.state.borrow();
            let r = &st.settings.reminders;
            let file = match r.style {
                ReminderStyle::Notification => &r.notification_file,
                ReminderStyle::Alarm => &r.alarm_file,
            };
            (r.style, file.is_some())
        };
        let set: &[ReminderSound] =
            if style == ReminderStyle::Alarm { &ReminderSound::ALARM } else { &ReminderSound::NOTIFICATION };
        let sound = set[i.min(set.len() - 1)];
        if sound == ReminderSound::File && !has_file {
            self.choose_sound_file();
            return;
        }
        self.update_settings(|s| match s.reminders.style {
            ReminderStyle::Notification => s.reminders.notification_sound = sound,
            ReminderStyle::Alarm => s.reminders.alarm_sound = sound,
        });
        self.start_preview();
    }

    /// Asks for an MP3 or WAV file and uses it for the chosen style.
    fn choose_sound_file(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let title = ui.global::<Messages>().invoke_pick_sound_title();
        self.stop_preview();
        let Some(path) = dili_platform::pick_sound_file(&title) else { return };
        let path = path.to_string_lossy().into_owned();
        self.update_settings(|s| match s.reminders.style {
            ReminderStyle::Notification => {
                s.reminders.notification_file = Some(path);
                s.reminders.notification_sound = ReminderSound::File;
            }
            ReminderStyle::Alarm => {
                s.reminders.alarm_file = Some(path);
                s.reminders.alarm_sound = ReminderSound::File;
            }
        });
        self.start_preview();
    }

    /// Plays the chosen sound once (an alarm's for about four seconds).
    fn start_preview(&self) {
        self.stop_reminder_sound();
        let r = self.state.borrow().settings.reminders.clone();
        let (sound, file) = r.sound();
        let looping = r.style == ReminderStyle::Alarm;
        let result = self.speaker.borrow_mut().play(&Play { sound, file, volume: r.volume, looping });
        let playing = result.is_ok() && sound != ReminderSound::Silent;
        if let Err(e) = result
            && sound == ReminderSound::File
            && !self.speaker.borrow().unavailable()
        {
            self.warn(Some(Warning::Other(e)));
        }
        self.with_ui(|ui| {
            let app = ui.global::<App>();
            app.set_sound_playing(playing);
            app.set_can_play(!self.speaker.borrow().unavailable());
        });
        if !playing {
            self.preview_started.set(None);
            return;
        }
        self.preview_started.set(Some(std::time::Instant::now()));
        self.preview_timer.start(slint::TimerMode::Repeated, Duration::from_millis(200), move || {
            if let Some(c) = current() {
                c.check_preview(looping);
            }
        });
    }

    fn check_preview(&self, looping: bool) {
        let long_enough = self.preview_started.get().is_some_and(|t| t.elapsed() > Duration::from_secs(4));
        if !self.speaker.borrow().is_playing() || (looping && long_enough) {
            self.stop_preview();
        }
    }

    fn stop_preview(&self) {
        self.preview_timer.stop();
        if self.preview_started.take().is_some() {
            self.speaker.borrow_mut().stop();
        }
        self.with_ui(|ui| ui.global::<App>().set_sound_playing(false));
    }

    fn send_test_reminder(&self) {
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
    fn notification_clicked(&self, argument: &str) {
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
    fn is_there(&self, subject: &Subject) -> bool {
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

    // ----- Other weeks and the calendar -----

    /// Puts another week on the timetable (0 = the current one).
    fn show_week(&self, shift: i64) {
        self.week_shift.set(shift);
        self.with_ui(|ui| {
            let app = ui.global::<App>();
            app.set_picked(-1);
            app.set_day_pick(-1);
        });
        self.tick();
    }

    /// Opens the timetable on a date's week (and on the date itself in the Day view).
    fn open_date(&self, date: jiff::civil::Date) {
        let shift = {
            let st = self.state.borrow();
            let Some(first) = st.shown(0).window.first().copied() else { return };
            let shift = days_between(first, date).div_euclid(7);
            // A weekend with a plan stands after its week, not before the next one.
            if st.shown(shift - 1).week.contains(&date) { shift - 1 } else { shift }
        };
        self.show_week(shift);
        let shown = self.state.borrow().shown(self.week_shift.get());
        self.with_ui(|ui| {
            let app = ui.global::<App>();
            let slot = shown.window.iter().position(|d| *d == date).map_or(-1, |i| i as i32);
            app.set_day_pick(if slot == app.get_default_slot() { -1 } else { slot });
            app.set_calendar_open(false);
            app.set_sidebar_open(false);
        });
    }

    /// The dates of a month's page, whole weeks starting on the study week's first day.
    fn page_of(&self, month: jiff::civil::Date) -> Vec<jiff::civil::Date> {
        let first = self.state.borrow().schedule().week.first().map_or(0, |d| d.index());
        month_page(month.year(), month.month(), first)
    }

    fn month_page(&self) -> Vec<jiff::civil::Date> {
        self.page_of(self.month.get())
    }

    fn show_month(&self, month: jiff::civil::Date) {
        let before = self.month.replace(month);
        if before != month {
            self.month_turns.set(self.month_turns.get().wrapping_add(1));
            self.with_ui(|ui| {
                let app = ui.global::<App>();
                app.set_month_forward(month > before);
                app.set_month_turn(self.month_turns.get());
            });
            self.play_effect(Effect::DayChange);
        }
        self.refresh_calendar();
    }

    /// Chooses a date on the calendar, turning to its month when it's on another page.
    fn pick_date(&self, date: jiff::civil::Date) {
        self.picked_date.set(date);
        self.show_month(date.first_of_month());
    }

    fn refresh_calendar(&self) {
        if !self.ui.upgrade().is_some_and(|ui| ui.global::<App>().get_calendar_open()) {
            return;
        }
        let fmt = self.format();
        let (page, month, picked) = (self.month_page(), self.month.get(), self.picked_date.get());
        let st = self.state.borrow();
        let today = st.clock.now().date;
        let key = format!("{month}|{today}");
        let rebuild = *self.month_key.borrow() != key;
        if rebuild {
            *self.month_key.borrow_mut() = key;
        }
        self.with_ui(|ui| {
            let app = ui.global::<App>();
            app.set_month(month.month().into());
            app.set_month_name(fmt.month(month.month() as u8).into());
            app.set_month_year(fmt.number(month.year().into()).into());
            if rebuild {
                app.set_month_weekdays(view::model(
                    page.iter().take(7).map(|d| dili_core::weekday_of(*d).index() as i32).collect(),
                ));
                app.set_month_cells(view::model(view::month_cells(st.agenda(), &page, month.month(), today, &fmt)));
            }
            app.set_month_picked(page.iter().position(|d| *d == picked).map_or(-1, |i| i as i32));
            app.set_picked_day(view::calendar_day(st.agenda(), picked, today, &fmt));
        });
    }

    // ----- Quizzes, exams and holidays -----

    fn moment_now(&self) -> jiff::civil::DateTime {
        let now = self.state.borrow().clock.now();
        moment(now.date, now.time)
    }

    /// A new event on `date`, or today if that's gone.
    fn new_event_draft(&self, date: jiff::civil::Date) -> EventDraft {
        let st = self.state.borrow();
        let now = st.clock.now();
        EventDraft::new(date, st.schedule(), moment(now.date, now.time))
    }

    fn edit_event(&self, index: usize) {
        let (draft, title, room, emoji) = {
            let st = self.state.borrow();
            let Some(event) = st.schedule().events.get(index) else { return };
            let text = |t: &Option<String>| t.clone().unwrap_or_default();
            let now = st.clock.now();
            let draft = EventDraft::edit(index, event, st.schedule(), moment(now.date, now.time));
            (draft, text(&event.title), text(&event.room), view::emoji_index(event.emoji.as_deref()))
        };
        self.open_event_editor(draft, &title, &room, emoji);
    }

    fn open_event_editor(&self, draft: EventDraft, title: &str, room: &str, emoji: i32) {
        let is_new = draft.index.is_none();
        self.draft_hue.set(draft.hue);
        self.set_custom_colors();
        *self.event_draft.borrow_mut() = Some(draft);
        self.with_ui(|ui| {
            ui.global::<App>().set_picked(-1);
            let e = ui.global::<EventEditor>();
            e.set_is_new(is_new);
            e.set_title(title.into());
            e.set_room(room.into());
            e.set_emoji(emoji);
            e.set_problem(EventProblem::None);
            e.set_open(true);
        });
        self.show_event_draft();
        *self.window_baseline.borrow_mut() = self.event_contents();
    }

    /// The window's text boxes: name, room and emoji.
    fn event_texts(&self) -> (String, String, Option<&'static str>) {
        let Some(ui) = self.ui.upgrade() else { return Default::default() };
        let e = ui.global::<EventEditor>();
        let emoji = usize::try_from(e.get_emoji()).ok().and_then(|i| crate::emoji_list::EMOJI.get(i)).copied();
        (e.get_title().into(), e.get_room().into(), emoji)
    }

    /// What's in the event window, to notice changes.
    fn event_contents(&self) -> String {
        let (title, room, emoji) = self.event_texts();
        self.event_draft.borrow().as_ref().map(|d| d.fingerprint(&title, &room, emoji)).unwrap_or_default()
    }

    /// Changes the event being edited (with the schedule at hand) and shows it.
    fn edit_event_draft(&self, change: impl FnOnce(&mut EventDraft, &Schedule)) {
        {
            let st = self.state.borrow();
            let mut draft = self.event_draft.borrow_mut();
            let Some(draft) = draft.as_mut() else { return };
            change(draft, st.schedule());
        }
        self.with_ui(|ui| ui.global::<EventEditor>().set_problem(EventProblem::None));
        self.show_event_draft();
    }

    fn show_event_draft(&self) {
        let fmt = self.format();
        let st = self.state.borrow();
        let schedule = st.schedule();
        let draft = self.event_draft.borrow();
        let Some(d) = draft.as_ref() else { return };
        // The time is that of the course's class on this date.
        let in_class =
            schedule.classes_on(d.date).iter().any(|b| Some(b.course) == d.course && Some(b.start) == d.time);
        let date = |date: jiff::civil::Date| fmt.date(date.year().into(), date.month() as u8, date.day() as u8);
        self.with_ui(|ui| {
            let e = ui.global::<EventEditor>();
            e.set_kind(d.kind as i32);
            e.set_course(d.course.map_or(-1, |i| i as i32));
            e.set_date(date(d.date).into());
            e.set_weekday(dili_core::weekday_of(d.date).index() as i32);
            e.set_until(date(d.until).into());
            e.set_until_weekday(dili_core::weekday_of(d.until).index() as i32);
            e.set_time(d.time.map(|t| fmt.time(t.minutes().into())).unwrap_or_default().into());
            e.set_minutes(d.time.map_or(-1, |t| t.minutes().into()));
            e.set_in_class(in_class);
            let course = d.course.and_then(|i| schedule.courses.get(i));
            let color = d.color.or(course.map(|c| c.color)).unwrap_or_default();
            e.set_color(if d.hue.is_some() { 9 } else { color.index() as i32 });
            e.set_hue(d.hue.map_or(-1, i32::from));
            e.set_leads(view::model(EventLead::CHOICES.iter().map(|l| d.leads.contains(l)).collect()));
        });
    }

    fn save_event(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let e = ui.global::<EventEditor>();
        let built = {
            let st = self.state.borrow();
            let draft = self.event_draft.borrow();
            let Some(d) = draft.as_ref() else { return };
            let (title, room, emoji) = self.event_texts();
            d.build(&title, &room, emoji, st.schedule()).map(|event| (d.index, event))
        };
        let (index, event) = match built {
            Ok(built) => built,
            Err(problem) => {
                self.pending_quit.set(false);
                e.set_problem_v(self.phrases.borrow_mut().next("event-problem"));
                return e.set_problem(problem);
            }
        };
        self.close_event_editor();
        self.picked_date.set(event.date);
        self.month.set(event.date.first_of_month());
        let subject = self.event_subject(&event);
        let kind = if index.is_some() { ToastKind::EventSaved } else { ToastKind::EventAdded };
        let changed = self.commit_with_toast(
            |s| {
                let schedule = &mut s.current_mut().schedule;
                match index.and_then(|i| schedule.events.get_mut(i)) {
                    Some(old) if *old == event => return false,
                    Some(old) => *old = event,
                    None => schedule.events.push(event),
                }
                schedule.sort_events();
                true
            },
            kind,
            &subject,
        );
        if changed {
            self.play_effect(Effect::Save);
        }
        self.finish_pending_quit();
    }

    /// "Add a quiz to this class": the course, date and time are known, so it's added right
    /// away (with the usual reminders), and its message offers Edit and Undo.
    fn quick_quiz(&self, course: usize, offset: i32, start: i32) {
        let date = self.date_at(offset);
        let quiz = {
            let st = self.state.borrow();
            let Ok(start) = u16::try_from(start) else { return };
            let now = st.clock.now();
            let mut draft = EventDraft::new(date, st.schedule(), moment(now.date, now.time));
            draft.course = Some(course);
            draft.time = TimeOfDay::from_minutes(start);
            // The class has started: the menu greys this out, but time may have passed.
            let Ok(quiz) = draft.build("", "", None, st.schedule()) else { return };
            quiz
        };
        // It's there already: show that one instead of adding it twice.
        let is_it = |e: &dili_core::Event| {
            (e.kind, e.date, e.time) == (quiz.kind, quiz.date, quiz.time) && e.course == quiz.course
        };
        let same = self.state.borrow().schedule().events.iter().position(is_it);
        if let Some(i) = same {
            return self.edit_event(i);
        }
        let subject = self.event_subject(&quiz);
        *self.added_event.borrow_mut() = Some(quiz.clone());
        self.commit_with_toast(
            |s| {
                let schedule = &mut s.current_mut().schedule;
                schedule.events.push(quiz);
                schedule.sort_events();
                true
            },
            ToastKind::EventAdded,
            &subject,
        );
        self.with_ui(|ui| ui.global::<App>().set_toast_edit(true));
        self.play_effect(Effect::Save);
    }

    fn delete_event(&self, index: usize) {
        let Some(event) = self.state.borrow().schedule().events.get(index).cloned() else { return };
        let subject = self.event_subject(&event);
        let deleted = self.commit_with_toast(
            |s| {
                s.current_mut().schedule.events.remove(index);
                true
            },
            ToastKind::EventDeleted,
            &subject,
        );
        if deleted {
            self.play_effect(Effect::Delete);
        }
    }

    /// "CS 201 quiz", or its own name.
    fn event_subject(&self, event: &dili_core::Event) -> String {
        let Some(ui) = self.ui.upgrade() else { return String::new() };
        let text = |t: &Option<String>| SharedString::from(t.as_deref().unwrap_or(""));
        ui.global::<Words>().invoke_event_what(event.kind as i32, text(&event.course), text(&event.title)).into()
    }

    fn close_event_editor(&self) {
        *self.event_draft.borrow_mut() = None;
        self.with_ui(|ui| {
            ui.global::<TimePicker>().set_open(false);
            ui.global::<DatePicker>().set_open(false);
            ui.global::<EventEditor>().set_open(false);
        });
    }

    // ----- The date picker: 0 and 1 an event's first and last day, 2 and 3 the semester's,
    // 4 a plan's dates, 5 the checklist's, 6 and 7 the welcome tour's semester dates -----

    fn picker_date(&self) -> Option<jiff::civil::Date> {
        let (start, end) = self.semester_dates.get();
        let (w_start, w_end) = self.welcome_dates.get();
        let event = |last: bool| self.event_draft.borrow().as_ref().map(|d| if last { d.until } else { d.date });
        match self.picker_target.get() {
            0 => event(false),
            1 => event(true),
            2 => start,
            3 => end.or(start),
            4 => self.plan_draft.borrow().as_ref().and_then(|d| d.dates.last().copied()),
            5 => self.todo_draft.borrow().as_ref().map(|d| d.date),
            6 => Some(w_start),
            _ => Some(w_end),
        }
    }

    fn can_pick(&self, date: jiff::civil::Date) -> bool {
        matches!(self.picker_target.get(), 2 | 3 | 6 | 7) || date >= self.state.borrow().clock.now().date
    }

    fn set_picker_date(&self, date: jiff::civil::Date) {
        let (start, end) = self.semester_dates.get();
        let (w_start, w_end) = self.welcome_dates.get();
        match self.picker_target.get() {
            target @ (0 | 1) => self.edit_event_draft(|d, schedule| {
                d.set_date(date, target == 1);
                d.follow_class(schedule);
            }),
            // The semester never ends before it starts.
            2 => self.semester_dates.set((Some(date), end.filter(|e| *e >= date))),
            3 => self.semester_dates.set((start.filter(|s| *s <= date), Some(date))),
            4 => {
                // As many as you like: the picker stays open.
                self.edit_plan_draft(|d| d.toggle_date(date));
                return self.refresh_date_picker();
            }
            5 => self.edit_todo_draft(|d| d.date = date),
            6 => {
                let next_end = if w_end < date { days_after(date, 16 * 7) } else { w_end };
                self.welcome_dates.set((date, next_end));
                self.show_welcome_dates();
            }
            _ => {
                let next_start = if w_start > date { date } else { w_start };
                self.welcome_dates.set((next_start, date));
                self.show_welcome_dates();
            }
        }
        self.show_semester_dates();
        self.with_ui(|ui| {
            ui.global::<NameDialog>().set_problem(NameProblem::None);
            ui.global::<DatePicker>().set_open(false);
        });
    }

    fn refresh_date_picker(&self) {
        let fmt = self.format();
        let month = self.picker_month.get();
        let page = self.page_of(month);
        let picked: Vec<jiff::civil::Date> = match self.picker_target.get() {
            4 => self.plan_draft.borrow().as_ref().map(|d| d.dates.clone()).unwrap_or_default(),
            _ => self.picker_date().into_iter().collect(),
        };
        let today = self.state.borrow().clock.now().date;
        self.with_ui(|ui| {
            let p = ui.global::<DatePicker>();
            p.set_month(format!("{} {}", fmt.month(month.month() as u8), fmt.number(month.year().into())).into());
            p.set_weekdays(view::model(
                page.iter().take(7).map(|d| dili_core::weekday_of(*d).index() as i32).collect(),
            ));
            p.set_cells(view::model(
                page.iter()
                    .map(|d| DateCell {
                        number: fmt.number(d.day().into()).into(),
                        outside: d.month() != month.month(),
                        today: *d == today,
                        picked: picked.contains(d),
                        gone: !self.can_pick(*d),
                    })
                    .collect(),
            ));
        });
    }

    fn show_semester_dates(&self) {
        let fmt = self.format();
        let text = |d: Option<jiff::civil::Date>| {
            SharedString::from(d.map(|d| fmt.date(d.year().into(), d.month() as u8, d.day() as u8)).unwrap_or_default())
        };
        let (start, end) = self.semester_dates.get();
        self.with_ui(|ui| {
            let names = ui.global::<NameDialog>();
            names.set_start(text(start));
            names.set_end(text(end));
        });
    }

    fn show_welcome_dates(&self) {
        let fmt = self.format();
        let text = |d: jiff::civil::Date| SharedString::from(fmt.date(d.year().into(), d.month() as u8, d.day() as u8));
        let (start, end) = self.welcome_dates.get();
        self.with_ui(|ui| {
            let app = ui.global::<App>();
            app.set_welcome_start(text(start));
            app.set_welcome_end(text(end));
        });
    }

    // ----- Dev options: test mode works on a copy, at any moment you like -----

    fn set_dev_unlocked(&self, on: bool) {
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

    fn set_testing(&self, on: bool) {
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

    fn load_test_schedule(&self) {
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
    fn forget_sent_reminders(&self) {
        self.stop_reminder_sound();
        *self.reminders.borrow_mut() = Engine::default();
        *self.live_classes.borrow_mut() = None;
    }

    fn test_now(&self) -> jiff::civil::DateTime {
        self.moment_now()
    }

    fn test_running(&self) -> bool {
        !matches!(self.state.borrow().clock, Clock::Test(_, None))
    }

    fn set_test_time(&self, to: jiff::civil::DateTime, running: bool) {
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
    fn test_jump(&self, to: i32) {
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
    /// 5 a class again after Snooze, 6 a plan, 7 an online class, 8 something on the checklist.
    fn test_send(&self, what: i32) {
        let now = self.state.borrow().clock.now();
        let at = self.test_now();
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
    /// that asks for a link.
    fn test_replay(&self, what: i32) {
        const TOASTS: [ToastKind; 26] = [
            ToastKind::Added,
            ToastKind::Saved,
            ToastKind::Moved,
            ToastKind::Deleted,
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
            ToastKind::Reloaded,
            ToastKind::UndoneBack,
            ToastKind::UndoneGone,
            ToastKind::UndoneChanged,
            ToastKind::Undone,
        ];
        let code = self.state.borrow().schedule().courses.first().map_or("CS 201".to_owned(), |c| c.code.clone());
        // Out of the way, so the message or card can be seen.
        self.with_ui(|ui| ui.global::<App>().set_settings_open(false));
        match what {
            0 => {
                let i = self.next_toast.get();
                self.next_toast.set((i + 1) % TOASTS.len());
                self.with_ui(|ui| {
                    ui.global::<App>().set_toast_subject_2("MATH 202".into());
                    ui.global::<App>().set_settings_open(true);
                });
                // What Undo did, and a file that was the same, have nothing to undo.
                let undo = i < TOASTS.len() - 5;
                self.show_toast(TOASTS[i], &code, undo);
                // As after "Add a quiz to this class".
                self.with_ui(|ui| ui.global::<App>().set_toast_edit(TOASTS[i] == ToastKind::EventAdded));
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
            _ => self.with_ui(|ui| {
                ui.global::<App>().set_welcome_step(0);
                ui.global::<App>().set_show_welcome(true);
            }),
        }
    }

    // ----- Window and tray -----

    pub fn attach_tray(self: &Rc<Self>, tray: &AppTray) {
        let c = Rc::clone(self);
        tray.on_open_app(move || c.show_window());
        let c = Rc::clone(self);
        tray.on_toggle_pause(move || c.toggle_pause());
        let c = Rc::clone(self);
        tray.on_stop_alarm(move || c.stop_alarm());
        let c = Rc::clone(self);
        tray.on_quit_app(move || c.request_quit());
        *self.tray.borrow_mut() = Some(tray.as_weak());
        // One may have started ringing before the icon was there.
        self.show_ringing();
        self.tick();
    }

    fn refresh_tray(&self, status: &StatusView, code: &str, paused: bool) {
        let Some(tray) = self.tray.borrow().as_ref().and_then(|t| t.upgrade()) else { return };
        let Some(ui) = self.ui.upgrade() else { return };
        let line = if status.kind == StatusKind::Empty {
            SharedString::default()
        } else {
            ui.global::<Messages>().invoke_tray_status(status.clone(), code.into())
        };
        tray.set_status_line(line);
        tray.set_paused(paused);
        tray.set_reminders_on(self.state.borrow().settings.reminders.enabled);
    }

    pub fn show_window(&self) {
        self.with_ui(|ui| {
            let _ = ui.show();
            ui.window().set_minimized(false);
            system::bring_to_front(ui.window());
        });
    }

    /// Whether the course, event or plan editor is currently open with unsaved edits.
    fn has_unsaved_editor(&self) -> bool {
        let Some(ui) = self.ui.upgrade() else { return false };
        if ui.global::<Editor>().get_open() {
            return self.editor_contents() != *self.editor_baseline.borrow();
        }
        if ui.global::<EventEditor>().get_open() {
            return self.event_contents() != *self.window_baseline.borrow();
        }
        if ui.global::<PlanEditor>().get_open() {
            return self.plan_contents() != *self.window_baseline.borrow();
        }
        false
    }

    /// Quit from the tray (or window close): asks about unsaved changes first.
    fn request_quit(&self) {
        if self.has_unsaved_editor() {
            self.pending_quit.set(true);
            self.show_window();
            self.with_ui(|ui| ui.global::<Confirm>().invoke_ask(ConfirmKind::Unsaved, "".into(), -1));
            return;
        }
        let _ = slint::quit_event_loop();
    }

    fn finish_pending_quit(&self) {
        if self.pending_quit.replace(false) {
            let _ = slint::quit_event_loop();
        }
    }

    /// The window's close button: hide to the tray (so reminders keep coming), or quit.
    pub fn close_requested(&self) -> CloseRequestResponse {
        let to_tray = self.state.borrow().settings.close_to_tray && self.tray.borrow().is_some();
        if !to_tray {
            if self.has_unsaved_editor() {
                self.request_quit();
                return CloseRequestResponse::KeepWindowShown;
            }
            let _ = slint::quit_event_loop();
            return CloseRequestResponse::HideWindow;
        }
        let first_time = !self.state.borrow().settings.tray_tip_shown;
        if first_time {
            if let Some(ui) = self.ui.upgrade() {
                let m = ui.global::<Messages>();
                let toast = Toast {
                    tag: "tray-tip".into(),
                    title: m.invoke_tray_tip_title().into(),
                    body: m.invoke_tray_tip_body().into(),
                    launch: "open".into(),
                    alarm: false,
                    sound: None,
                    actions: Vec::new(),
                };
                let _ = dili_platform::show_toast(&toast, Arc::new(on_notification_click));
            }
            self.update_settings(|s| s.tray_tip_shown = true);
        }
        CloseRequestResponse::HideWindow
    }

    /// Re-applies things that need the real window to exist (Windows title bar color).
    pub fn after_show(&self) {
        let mode = self.state.borrow().settings.theme;
        self.with_ui(|ui| system::set_title_bar_theme(ui.window(), mode));
    }

    /// For screenshots and demos: delete a course straight away.
    /// Hides a course as if its classes had finished (`--hide-course`, for screenshots).
    pub fn hide_course_now(&self, index: usize) {
        self.set_hidden(index, Some("finished".into()));
    }

    pub fn delete_course_now(&self, course: usize) {
        self.delete_course(course);
    }

    /// For screenshots and demos: open the calendar's event editor, for a new event or one that's there.
    pub fn open_event_for(&self, event: Option<usize>) {
        match event {
            Some(i) => self.edit_event(i),
            None => {
                let draft = self.new_event_draft(self.picked_date.get());
                self.open_event_editor(draft, "", "", -1);
            }
        }
    }

    /// For screenshots and demos: the window for a plan, a new one or one that's there.
    pub fn open_plan_for(&self, plan: Option<usize>) {
        match plan {
            Some(i) => self.edit_plan(i),
            None => self.new_plan(None),
        }
    }

    /// For screenshots and demos: put another week on the timetable.
    pub fn show_week_now(&self, shift: i64) {
        self.show_week(shift);
    }

    /// For screenshots and demos: open the editor straight away.
    pub fn open_editor_for(&self, course: Option<usize>) {
        self.open_editor(course);
    }
}

/// "2026-12-23|10|CS 201" from a snooze button: the class's date, start and course.
fn snoozed_class(argument: &str) -> Option<Subject> {
    let mut parts = argument.splitn(3, '|');
    let date = parts.next()?.parse().ok()?;
    let start = TimeOfDay::from_minutes(parts.next()?.parse().ok()?)?;
    Some(Subject::Class { code: parts.next()?.to_owned(), date, start })
}

/// What names a notification in Windows (at most 64 characters): one about the same thing
/// replaces it, one about something else doesn't, however long their names are.
fn toast_tag(key: &str) -> String {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    key.hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}

/// "30 August – 31 December", or only the end that's set.
fn semester_range(schedule: &Schedule, fmt: &Format) -> String {
    let md = |d: jiff::civil::Date| (d.month() as u8, d.day() as u8);
    match (schedule.starts, schedule.ends) {
        (Some(a), Some(b)) => fmt.day_range(md(a), md(b)),
        (Some(a), None) => format!("{} –", fmt.day_month(a.month() as u8, a.day() as u8)),
        (None, Some(b)) => format!("– {}", fmt.day_month(b.month() as u8, b.day() as u8)),
        (None, None) => String::new(),
    }
}

/// The controller (for timers that call back into it).
fn current() -> Option<Rc<Controller>> {
    CURRENT.with(|current| current.borrow().upgrade())
}

/// Shows the window of the running app (a second copy of the app asked for it).
pub fn show_current_window() {
    if let Some(c) = CURRENT.with(|current| current.borrow().upgrade()) {
        c.show_window();
    }
}

/// Called by Windows (on a background thread) when a notification or its button is clicked.
fn on_notification_click(argument: String) {
    let _ = slint::invoke_from_event_loop(move || {
        if let Some(c) = CURRENT.with(|current| current.borrow().upgrade()) {
            c.notification_clicked(&argument);
        }
    });
}

fn theme_mode(choice: ThemeChoice) -> ThemeMode {
    match choice {
        ThemeChoice::Light => ThemeMode::Light,
        ThemeChoice::Dark => ThemeMode::Dark,
        _ => ThemeMode::System,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
