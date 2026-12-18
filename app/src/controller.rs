//! Connects the UI's actions to the app's state, and pushes state back to the UI.
//!
//! Every change to the schedule goes through [`Controller::commit`], which keeps
//! an undo snapshot, saves the file and refreshes the screen.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::Arc,
    time::Duration,
};

use dili_core::{Schedule, Semester, Semesters, TimeOfDay, Weekday, hour_range, hour_range_of};
use dili_i18n::Format;
use dili_platform::{Action, Toast};
use dili_storage::{ReminderSound, ReminderStyle, Settings, Store, ThemeMode, TimeFormat};
use slint::{CloseRequestResponse, ComponentHandle, Model, SharedString, VecModel};

use crate::editor::{Draft, DraftFields, DraftMeeting, Fun, FunSlot, unused_color};
use crate::phrases::Phrases;
use crate::reminders::{Engine, Fire};
use crate::sound::{Effect, Play, Speaker};
use crate::undo::UndoStack;
use crate::{
    App, AppTray, AppWindow, Confirm, ConfirmKind, Editor, EditorProblem, LanguageView, LeadView, Messages, NameDialog,
    SemesterView, SoundEffect, StatusKind, StatusView, Theme, ThemeChoice, TimePicker, ToastKind, system, view,
};

/// The editor's reminder chips, labelled in the current language's digits.
/// The editor's reminder chips in reading order (reversed for right-to-left).
fn reminder_chips_view(custom: &str, fmt: &Format) -> Vec<LeadView> {
    let mut chips: Vec<LeadView> = crate::editor::reminder_chips(custom)
        .into_iter()
        .map(|(minutes, on)| LeadView { minutes: minutes.into(), label: fmt.number(minutes.into()).into(), on })
        .collect();
    if fmt.language.right_to_left {
        chips.reverse();
    }
    chips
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
    pub warning: String,
    pub clock: Clock,
}

impl State {
    fn schedule(&self) -> &Schedule {
        &self.semesters.current().schedule
    }
}

pub struct Controller {
    ui: slint::Weak<AppWindow>,
    state: RefCell<State>,
    undo: RefCell<UndoStack<Semesters>>,
    /// Picks fresh phrasings for friendly messages (see [`crate::phrases`]).
    phrases: RefCell<Phrases>,
    /// The editor's slot for friendly comments (twin colour, heavy hours, late night…).
    fun_slot: RefCell<FunSlot>,
    draft: RefCell<Option<Draft>>,
    draft_rows: Rc<VecModel<crate::MeetingDraft>>,
    reminder_chips: Rc<VecModel<LeadView>>,
    toast_timer: slint::Timer,
    reminders: RefCell<Engine>,
    tray: RefCell<Option<slint::Weak<AppTray>>>,
    /// What `App.days` was last set to, so it's only replaced when something changed.
    days_key: RefCell<String>,
    /// Forces animations on or off (`--reduce-motion`); otherwise Windows' setting decides.
    pub motion: Cell<Option<bool>>,
    /// The custom colour being tried in the editor (Theme slot 9).
    draft_hue: Cell<Option<u16>>,
    /// The editor's contents when it opened (see [`crate::editor::fingerprint`]).
    editor_baseline: RefCell<String>,
    /// Plays reminders, alarms, previews and the clash sound.
    speaker: RefCell<Speaker>,
    /// While a preview plays: notices when it ends (and stops an alarm's after a few rounds).
    preview_timer: slint::Timer,
    preview_started: Cell<Option<std::time::Instant>>,
    /// A reminder's sound is playing (an alarm loops until the notification is dismissed,
    /// snoozed or clicked, or this timer runs out).
    reminder_sounding: Cell<bool>,
    alarm_timer: slint::Timer,
    /// The classes running at the last clock tick (code, start), for the start/end moments.
    live_classes: RefCell<Option<(jiff::civil::Date, LiveClasses)>>,
    /// The next tick only records the classes (it follows an edit, not the clock).
    quiet_tick: Cell<bool>,
    moment_count: Cell<i32>,
}

impl Controller {
    pub fn new(ui: &AppWindow, state: State) -> Rc<Controller> {
        let show_welcome = !state.settings.onboarded;
        let c = Rc::new(Controller {
            ui: ui.as_weak(),
            state: RefCell::new(state),
            undo: RefCell::default(),
            phrases: RefCell::new(Phrases::from_clock()),
            fun_slot: RefCell::default(),
            draft: RefCell::default(),
            draft_rows: Rc::new(VecModel::default()),
            reminder_chips: Rc::new(VecModel::default()),
            toast_timer: slint::Timer::default(),
            reminders: RefCell::default(),
            tray: RefCell::new(None),
            days_key: RefCell::default(),
            motion: Cell::new(None),
            draft_hue: Cell::new(None),
            editor_baseline: RefCell::default(),
            speaker: RefCell::default(),
            preview_timer: slint::Timer::default(),
            preview_started: Cell::new(None),
            reminder_sounding: Cell::new(false),
            alarm_timer: slint::Timer::default(),
            live_classes: RefCell::default(),
            quiet_tick: Cell::new(false),
            moment_count: Cell::new(0),
        });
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
        ui.global::<Editor>().set_meetings(slint::ModelRc::from(c.draft_rows.clone()));
        ui.global::<Editor>().set_reminder_chips(slint::ModelRc::from(c.reminder_chips.clone()));
        c.refresh_all();
        c
    }

    /// Wires every UI action to a method.
    fn connect(self: &Rc<Self>, ui: &AppWindow) {
        let app = ui.global::<App>();
        let editor = ui.global::<Editor>();
        let names = ui.global::<NameDialog>();
        let picker = ui.global::<TimePicker>();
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
                    s.current_mut().schedule.week = week.to_vec();
                    true
                });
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
            c.report(system::open_folder(&dir).err().map(|e| format!("Could not open the folder: {e}")));
        });
        on!(app.on_reload_schedule, |c| c.reload_schedule());
        on!(app.on_open_url, |c, url| {
            c.report(opener::open_browser(url.as_str()).err().map(|e| format!("Could not open {url}: {e}")));
        });
        {
            let weak = Rc::downgrade(self);
            app.on_format_clock(move |minutes| {
                weak.upgrade().map(|c| c.format().clock(minutes.clamp(0, 24 * 60) as u32).into()).unwrap_or_default()
            });
        }
        on!(app.on_toggle_cancel, |c, course, column, start| c.toggle_cancel(course, column, start));
        {
            let weak = Rc::downgrade(self);
            app.on_overlaps(move |course, meeting, from, column, start, end| {
                weak.upgrade().is_some_and(|c| c.overlaps(course, meeting, from, column, start, end))
            });
        }
        on!(app.on_dismiss_toast, |c| c.hide_toast());
        on!(app.on_keep_both, |c| {
            c.undo.borrow_mut().keep_clash();
            c.hide_toast();
        });
        on!(app.on_phrase, |c, key| c.phrases.borrow_mut().next(key.as_str()));
        on!(app.on_dismiss_warning, |c| {
            c.state.borrow_mut().warning.clear();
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
        on!(app.on_set_class_moments, |c, on| c.update_settings(|s| s.class_moments = on));
        on!(app.on_set_snooze, |c, minutes| c.update_settings(|s| s.reminders.snooze = minutes.clamp(1, 60) as u16));
        on!(app.on_toggle_pause, |c| c.toggle_pause());
        on!(app.on_send_test_reminder, |c| c.send_test_reminder());
        on!(app.on_open_notification_settings, |c| {
            c.report(
                opener::open("ms-settings:notifications")
                    .err()
                    .map(|e| format!("Could not open Windows settings: {e}")),
            );
        });
        on!(app.on_set_close_to_tray, |c, on| c.update_settings(|s| s.close_to_tray = on));
        on!(app.on_set_start_with_windows, |c, on| {
            c.report(dili_platform::set_start_with_windows(on).err());
            c.refresh_all();
        });

        // Editing the schedule
        on!(app.on_new_course, |c| c.open_editor(None, None));
        on!(app.on_new_course_at, |c, column, minutes| {
            let day = c.state.borrow().schedule().week.get(column as usize).copied();
            c.open_editor(None, day.map(|d| (d, TimeOfDay::from_minutes(minutes as u16))));
        });
        on!(app.on_edit_course, |c, i| c.open_editor(Some(i as usize), None));
        on!(app.on_edit_class, |c, course, meeting| {
            c.open_editor(Some(course as usize), None);
            c.with_ui(|ui| ui.global::<Editor>().set_flash_row(meeting));
        });
        on!(app.on_delete_course, |c, i| c.delete_course(i as usize));
        on!(app.on_hide_course, |c, i, reason| c.set_hidden(i as usize, Some(reason.trim().to_owned())));
        on!(app.on_unhide_course, |c, i| c.set_hidden(i as usize, None));
        on!(app.on_move_class, |c, course, meeting, from, to, start, end| {
            c.move_class(course as usize, meeting as usize, from as usize, to as usize, start, end)
        });
        on!(app.on_undo, |c| c.undo());
        on!(app.on_format_time, |c, minutes| c.format().time(minutes.clamp(0, 24 * 60 - 1) as u32).into());
        on!(app.on_format_number, |c, n| c.format().number(n.into()).into());

        // Semesters
        on!(app.on_switch_semester, |c, i| {
            let error = {
                let mut st = c.state.borrow_mut();
                st.semesters.active = (i as usize).min(st.semesters.semesters.len() - 1);
                st.store.save_semesters(&st.semesters).err()
            };
            c.report(error.map(|e| format!("The schedule could not be saved: {e}")));
            c.with_ui(|ui| ui.global::<App>().set_picked(-1));
            c.refresh_schedule();
        });
        on!(app.on_delete_semester, |c, i| {
            let name = c.state.borrow().semesters.semesters.get(i as usize).map(|s| s.name.clone()).unwrap_or_default();
            if c.commit_with_toast(|s| s.remove(i as usize), ToastKind::SemesterDeleted, &name) {
                c.play_effect(Effect::Delete);
            }
        });
        on!(names.on_confirm, |c| c.confirm_name_dialog());

        // The course editor
        on!(editor.on_field_changed, |c| c.check_draft());
        on!(editor.on_set_day, |c, row, day, on| c.edit_row(row, |m| m.days[(day as usize).min(6)] = on));
        on!(editor.on_set_start, |c, row, text| c.edit_row(row, |m| m.start = text.to_string()));
        on!(editor.on_set_end, |c, row, text| c.edit_row(row, |m| m.end = text.to_string()));
        on!(editor.on_set_room, |c, row, text| c.edit_row(row, |m| m.room = text.to_string()));
        on!(editor.on_add_meeting, |c| {
            // Start the new row with the same days and times as the last one; usually only the day changes.
            let copy = c.draft.borrow().as_ref().and_then(|d| d.meetings.last().cloned());
            let row = DraftMeeting { days: [false; 7], room: String::new(), ..copy.unwrap_or_default() };
            if let Some(d) = c.draft.borrow_mut().as_mut() {
                d.meetings.push(row.clone());
            }
            c.draft_rows.push(row.view());
            c.check_draft();
        });
        on!(editor.on_remove_meeting, |c, row| {
            let row = row as usize;
            let removed = match c.draft.borrow_mut().as_mut() {
                Some(d) if d.meetings.len() > 1 && row < d.meetings.len() => {
                    d.meetings.remove(row);
                    true
                }
                _ => false,
            };
            if removed {
                c.play_effect(Effect::Delete);
                c.draft_rows.remove(row);
                c.check_draft();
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
        on!(editor.on_toggle_reminder, |c, minutes| c.set_reminder_chip(minutes.clamp(1, 1440) as u16, None));
        on!(picker.on_add_reminder, |c, minutes| c.set_reminder_chip(minutes.clamp(1, 1440) as u16, Some(true)));
        on!(picker.on_changed_time, |c, row, which, minutes| {
            let text = c.format().time(minutes.clamp(0, 24 * 60 - 1) as u32);
            c.edit_row(row, |m| if which == 0 { m.start = text } else { m.end = text });
        });
        on!(editor.on_cancel, |c| c.close_editor());
        on!(editor.on_delete, |c| {
            let index = c.draft.borrow().as_ref().and_then(|d| d.index);
            c.close_editor();
            if let Some(i) = index {
                c.delete_course(i);
            }
        });
    }

    // ----- Changing the schedule -----

    /// Applies a change to the semesters with an undo snapshot, then saves and refreshes.
    /// `change` returns false when it didn't change anything.
    fn commit(&self, change: impl FnOnce(&mut Semesters) -> bool) -> bool {
        let snapshot = self.state.borrow().semesters.clone();
        let (changed, error) = {
            let mut st = self.state.borrow_mut();
            if !change(&mut st.semesters) {
                return false;
            }
            st.semesters.repair();
            (true, st.store.save_semesters(&st.semesters).err())
        };
        self.undo.borrow_mut().push(snapshot);
        self.report(error.map(|e| format!("The schedule could not be saved: {e}")));
        self.with_ui(|ui| ui.global::<App>().set_picked(-1));
        self.refresh_schedule();
        changed
    }

    fn commit_with_toast(&self, change: impl FnOnce(&mut Semesters) -> bool, toast: ToastKind, subject: &str) -> bool {
        let changed = self.commit(change);
        if changed {
            self.show_toast(toast, subject, true);
        }
        changed
    }

    fn undo(&self) {
        let Some(previous) = self.undo.borrow_mut().pop() else { return };
        let error = {
            let mut st = self.state.borrow_mut();
            st.semesters = previous;
            st.store.save_semesters(&st.semesters).err()
        };
        self.report(error.map(|e| format!("The schedule could not be saved: {e}")));
        self.hide_toast();
        self.with_ui(|ui| ui.global::<App>().set_picked(-1));
        self.refresh_schedule();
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
        }
    }

    fn delete_course(&self, index: usize) {
        let code = self.state.borrow().schedule().courses.get(index).map(|c| c.code.clone()).unwrap_or_default();
        let deleted = self.commit_with_toast(
            |s| {
                let courses = &mut s.current_mut().schedule.courses;
                (index < courses.len()).then(|| courses.remove(index)).is_some()
            },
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

    fn move_class(&self, course: usize, meeting: usize, from: usize, to: usize, start: i32, end: i32) {
        let (week, code) = {
            let st = self.state.borrow();
            (st.schedule().week.clone(), st.schedule().courses.get(course).map(|c| c.code.clone()).unwrap_or_default())
        };
        let (Some(&from), Some(&to)) = (week.get(from), week.get(to)) else { return };
        let (Some(start), Some(end)) = (TimeOfDay::from_minutes(start as u16), TimeOfDay::from_minutes(end as u16))
        else {
            return;
        };
        let before = self.clash_partners(course);
        let changed = self.commit_with_toast(
            |s| s.current_mut().schedule.move_class(course, meeting, from, to, start, end),
            ToastKind::Moved,
            &code,
        );
        if changed {
            self.tag_clash(course, &code);
        }
        self.warn_new_clash(course, &code, &before);
    }

    /// The change just made left `course` clashing: Undo takes back the whole run of such
    /// changes at once (see [`UndoStack`]).
    fn tag_clash(&self, course: usize, code: &str) {
        if !self.clash_partners(course).is_empty() {
            self.undo.borrow_mut().tag_clash(code);
        }
    }

    /// Codes of the courses `course` overlaps now. Its own code when two of its own class
    /// times overlap.
    fn clash_partners(&self, course: usize) -> Vec<String> {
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
            .collect()
    }

    /// After a move or save: if `course` now overlaps a course it didn't before, the toast
    /// says so, with "Keep both" and Undo. True when it did.
    fn warn_new_clash(&self, course: usize, code: &str, before: &[String]) -> bool {
        let after = self.clash_partners(course);
        if let Some(other) = after.iter().find(|o| !before.contains(o)) {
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

    /// While dragging: would class `meeting` of `course`, moved from column `from` to `column`
    /// at `start`–`end` (minutes), overlap another class there? Hidden courses don't count.
    fn overlaps(&self, course: i32, meeting: i32, from: i32, column: i32, start: i32, end: i32) -> bool {
        let st = self.state.borrow();
        let schedule = st.schedule();
        let (Some(&day), Some(&from_day)) = (schedule.week.get(column as usize), schedule.week.get(from as usize))
        else {
            return false;
        };
        schedule.blocks().iter().any(|b| {
            let itself = b.course == course as usize && b.meeting == meeting as usize && b.day == from_day;
            !itself && b.day == day && i32::from(b.start.minutes()) < end && start < i32::from(b.end.minutes())
        })
    }

    /// Calls a class off for the shown week, or brings it back.
    fn toggle_cancel(&self, course: i32, column: i32, start: i32) {
        let (week_of, code, day) = {
            let st = self.state.borrow();
            let schedule = st.schedule();
            let now = st.clock.now();
            (
                view::week_of(&schedule.week, now.day, now.date),
                schedule.courses.get(course as usize).map(|c| c.code.clone()),
                schedule.week.get(column as usize).copied(),
            )
        };
        let (Some(code), Some(day), Some(start)) = (code, day, TimeOfDay::from_minutes(start as u16)) else { return };
        let mut now_cancelled = false;
        let changed = self.commit(|s| {
            now_cancelled = s.current_mut().schedule.toggle_cancelled(&code, day, start, &week_of);
            true
        });
        if changed {
            // When the course still has other classes this week, the message names the day.
            let others_left = now_cancelled && {
                let st = self.state.borrow();
                let this_week = st.schedule().this_week(&week_of);
                this_week.blocks().iter().any(|b| this_week.courses.get(b.course).is_some_and(|c| c.code == code))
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
                *schedule = view::sample_for_week(&schedule.week);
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
                            s.current_mut().schedule.courses.clear();
                            true
                        },
                        ToastKind::Cleared,
                        "",
                    );
                }
            }
            _ => {}
        }
        // Give the first semester a name in the chosen language.
        let lang = self.language();
        {
            let mut st = self.state.borrow_mut();
            if st.semesters.semesters.len() == 1 && st.semesters.semesters[0].name == Semester::default().name {
                st.semesters.semesters[0].name = dili_i18n::language(lang).semester_name(1);
                let _ = st.store.save_semesters(&st.semesters);
            }
        }
        self.update_settings(|s| s.onboarded = true);
        self.with_ui(|ui| ui.global::<App>().set_show_welcome(false));
    }

    fn confirm_name_dialog(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let dialog = ui.global::<NameDialog>();
        let typed = dialog.get_name().trim().to_owned();
        if dialog.get_renaming() {
            if !typed.is_empty() {
                self.commit(|s| {
                    s.current_mut().name = typed;
                    true
                });
            }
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
                    cancelled: Vec::new(),
                };
                s.add(Semester { name, schedule });
                true
            });
        }
        dialog.set_open(false);
    }

    // ----- The course editor -----

    /// Opens the editor for course `index`, or for a new course (optionally at a day and time).
    fn open_editor(&self, index: Option<usize>, at: Option<(Weekday, Option<TimeOfDay>)>) {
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
                    let (day, start) = at.map_or((None, None), |(d, t)| (Some(d), t));
                    let fields =
                        DraftFields { color: unused_color(schedule), units: fmt.number(0), ..Default::default() };
                    (Draft::new_course(day, start, &fmt), fields, false)
                }
            }
        };
        let is_new = draft.index.is_none();
        self.fun_slot.borrow_mut().clear();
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
        let baseline = {
            let draft = self.draft.borrow();
            draft.as_ref().map(|d| crate::editor::fingerprint(&self.fields(), &d.meetings)).unwrap_or_default()
        };
        *self.editor_baseline.borrow_mut() = baseline;
        self.check_draft();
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
        if let Some(twin) = crate::editor::color_twin(schedule, draft.index, preset, fields.hue) {
            fun.push((Fun::Twin, twin));
        }
        let total = crate::editor::total_with(schedule, draft.index, &fields.units);
        if total > crate::editor::HEAVY_HOURS {
            fun.push((Fun::Heavy, fmt.number(total.into())));
        }
        let hours = crate::editor::course_hours(&fields.units);
        if hours > crate::editor::BIG_COURSE_HOURS {
            fun.push((Fun::Big, fmt.number(hours.into())));
        }
        if let Some(late) = crate::editor::late_start(&draft.meetings) {
            fun.push((Fun::Late, fmt.time(late.minutes().into())));
        }
        let shown = {
            let mut slot = self.fun_slot.borrow_mut();
            let mut phrases = self.phrases.borrow_mut();
            slot.update(&fun, |kind| phrases.next(&format!("note-{kind:?}")));
            slot.shown().cloned()
        };
        let dirty = crate::editor::fingerprint(&fields, &draft.meetings) != *self.editor_baseline.borrow();
        self.with_ui(|ui| {
            let e = ui.global::<Editor>();
            let (kind, arg, phrasing) = shown.map_or((0, String::new(), 0), |(k, a, p)| (k as i32, a, p));
            e.set_fun_kind(kind);
            e.set_fun_arg(arg.into());
            e.set_fun_v(phrasing);
            e.set_dirty(dirty);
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
            draft.build(&fields, lang, &st.schedule().week).map(|course| (draft.index, course))
        };
        match result {
            Err(problem) => self.with_ui(|ui| {
                let e = ui.global::<Editor>();
                e.set_problem(problem);
                e.set_show_problem(true);
            }),
            Ok((index, course)) => {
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
                        let schedule = &mut s.current_mut().schedule;
                        match index {
                            // Editing keeps the course hidden if it was.
                            Some(i) if i < schedule.courses.len() => {
                                // A new code keeps this week's cancelled classes.
                                let old_code = schedule.courses[i].code.clone();
                                for c in schedule.cancelled.iter_mut().filter(|c| c.code == old_code) {
                                    c.code = course.code.clone();
                                }
                                let hidden = schedule.courses[i].hidden.take();
                                schedule.courses[i] = dili_core::Course { hidden, ..course };
                                saved_at = i;
                            }
                            _ => {
                                schedule.courses.push(course);
                                saved_at = schedule.courses.len() - 1;
                            }
                        }
                        true
                    },
                    kind,
                    &code,
                );
                if changed {
                    self.tag_clash(saved_at, &code);
                }
                // The clash "bonk" says enough on its own.
                if !self.warn_new_clash(saved_at, &code, &before) && changed {
                    self.play_effect(Effect::Save);
                }
            }
        }
    }

    // ----- Settings and files -----

    fn update_settings(&self, change: impl FnOnce(&mut Settings)) {
        let error = {
            let mut st = self.state.borrow_mut();
            change(&mut st.settings);
            st.store.save_settings(&st.settings).err()
        };
        self.report(error.map(|e| format!("Settings could not be saved: {e}")));
        self.refresh_all();
    }

    fn open_schedule_file(&self) {
        let (path, error) = {
            let st = self.state.borrow();
            // Create the file first so there's something to open.
            let error = (!st.store.has_schedule()).then(|| st.store.save_semesters(&st.semesters).err()).flatten();
            (st.store.schedule_path(), error)
        };
        self.report(error.map(|e| e.to_string()));
        self.report(system::open_in_editor(&path).err().map(|e| format!("Could not open {}: {e}", path.display())));
    }

    fn reload_schedule(&self) {
        let loaded = self.state.borrow().store.load_semesters();
        {
            let mut st = self.state.borrow_mut();
            st.semesters = loaded.value;
            st.warning = loaded.warning.unwrap_or_default();
        }
        self.undo.borrow_mut().clear();
        self.with_ui(|ui| ui.global::<App>().set_picked(-1));
        self.refresh_schedule();
        self.refresh_warning();
    }

    /// Shows an error message in the warning banner.
    fn report(&self, message: Option<String>) {
        if let Some(message) = message {
            self.state.borrow_mut().warning = message;
            self.refresh_warning();
        }
    }

    fn show_toast(&self, kind: ToastKind, subject: &str, can_undo: bool) {
        let variant = self.phrases.borrow_mut().next(&format!("toast-{kind:?}"));
        self.with_ui(|ui| {
            let app = ui.global::<App>();
            app.set_toast_variant(variant);
            app.set_toast_subject(subject.into());
            app.set_can_undo(can_undo);
            app.set_toast(kind);
        });
        let ui = self.ui.clone();
        self.toast_timer.start(slint::TimerMode::SingleShot, Duration::from_secs(6), move || {
            if let Some(ui) = ui.upgrade() {
                ui.global::<App>().set_toast(ToastKind::None);
            }
        });
    }

    fn hide_toast(&self) {
        self.toast_timer.stop();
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
    }

    fn refresh_schedule(&self) {
        let lang = self.language();
        let fmt = self.format();
        let rtl = fmt.language.right_to_left;
        let st = self.state.borrow();
        let schedule = st.schedule();
        let faded = st.settings.hidden_faded;
        // Hidden courses shown faded still need their hours.
        let (first, last) = if faded { hour_range_of(&schedule.all_blocks()) } else { hour_range(schedule) };
        let clash_count = dili_core::clashes(schedule).len();
        let undo_available = !self.undo.borrow().is_empty();
        let now = st.clock.now();
        let week_of = view::week_of(&schedule.week, now.day, now.date);
        drop(st);
        self.set_custom_colors();
        let st = self.state.borrow();
        let schedule = st.schedule();
        self.with_ui(|ui| {
            let app = ui.global::<App>();
            app.set_courses(view::model(view::courses(schedule, lang, &fmt, rtl)));
            app.set_blocks(view::model(view::blocks(schedule, &fmt, faded, &week_of)));
            let week: Vec<i32> = schedule.week.iter().map(|d| d.index() as i32).collect();
            let mut display = week.clone();
            if rtl {
                display.reverse();
            }
            app.set_week(view::model(week));
            app.set_week_display(view::model(display));
            app.set_total_units(view::total_units(schedule).map(|u| fmt.number(u.into())).unwrap_or_default().into());
            app.set_week_preset(view::week_preset(&schedule.week));
            app.set_first_hour(first.into());
            app.set_last_hour(last.into());
            app.set_hour_labels(view::model(view::hour_labels(first, last, &fmt)));
            app.set_clash_count(clash_count as i32);
            app.set_semesters(view::model(
                st.semesters
                    .semesters
                    .iter()
                    .map(|s| SemesterView { name: s.name.as_str().into(), courses: s.schedule.courses.len() as i32 })
                    .collect(),
            ));
            app.set_active_semester(st.semesters.active as i32);
            app.set_data_dir(st.store.dir().display().to_string().into());
            app.set_portable(st.store.is_portable());
            if !undo_available {
                app.set_can_undo(false);
            }
            app.set_undo_available(undo_available);
        });
        drop(st);
        // Edits can make a class "start" (moved onto now): no moment for those.
        self.quiet_tick.set(true);
        self.tick();
    }

    /// Theme's custom colour slots: 9 = the editor's draft hue, then each course's own hue.
    fn set_custom_colors(&self) {
        let hues: Vec<u16> = {
            let st = self.state.borrow();
            std::iter::once(self.draft_hue.get().unwrap_or(0)).chain(view::custom_hues(st.schedule())).collect()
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

    /// Cancelled classes only count for one week: drop those of other weeks (saved quietly,
    /// without an undo step).
    fn prune_cancelled(&self) {
        let mut st = self.state.borrow_mut();
        let now = st.clock.now();
        let mut changed = false;
        for semester in &mut st.semesters.semesters {
            let week_of = view::week_of(&semester.schedule.week, now.day, now.date);
            changed |= semester.schedule.prune_cancelled(&week_of);
        }
        if changed {
            let error = st.store.save_semesters(&st.semesters).err();
            drop(st);
            self.report(error.map(|e| format!("The schedule could not be saved: {e}")));
        }
    }

    fn refresh_warning(&self) {
        let warning = self.state.borrow().warning.clone();
        self.with_ui(|ui| ui.global::<App>().set_warning(warning.into()));
    }

    /// Updates everything that depends on the current time. Runs every 20 seconds.
    pub fn tick(&self) {
        let fmt = self.format();
        self.prune_cancelled();
        let st = self.state.borrow();
        let schedule = st.schedule();
        let now = st.clock.now();
        // Classes cancelled this week are left out of the Now card, today's summary and reminders.
        let week_of = view::week_of(&schedule.week, now.day, now.date);
        let this_week = schedule.this_week(&week_of);
        // Today's column, if today is a study day of the week on screen.
        let column = view::week_offsets(&schedule.week, now.day).iter().position(|o| *o == 0).map_or(-1, |c| c as i32);
        let blocks = view::blocks(schedule, &fmt, st.settings.hidden_faded, &week_of);
        let days = view::days(schedule, &blocks, now.day, now.date, &fmt);
        let (window, today_slot) = view::day_window(schedule, &blocks, now.day, now.date, &fmt);
        let key = |days: &[crate::DayInfo]| {
            days.iter()
                .map(|d| {
                    (d.state, d.column, d.blocks.iter().map(|b| (b, blocks[b as usize].cancelled)).collect::<Vec<_>>())
                })
                .collect::<Vec<_>>()
        };
        let days_key = format!(
            "{}|{}|{column}|{}|{:?}|{:?}",
            fmt.language.code,
            fmt.arabic_digits,
            now.date,
            key(&days),
            key(&window)
        );
        let days_changed = *self.days_key.borrow() != days_key;
        if days_changed {
            *self.days_key.borrow_mut() = days_key;
        }
        let status = view::status(&this_week, now.day, now.time, &fmt, now.date.day_of_year() as u32);
        let today = view::today(&this_week, now.day, now.time);
        let date = fmt.date(now.date.year().into(), now.date.month() as u8, now.date.day() as u8);
        let motion = self.motion.get().unwrap_or_else(dili_platform::animations_enabled);
        self.with_ui(|ui| {
            ui.global::<Theme>().set_motion(motion);
            let app = ui.global::<App>();
            app.set_today_weekday(now.day.index() as i32);
            app.set_today_date(date.into());
            app.set_today_total(today.total as i32);
            app.set_today_left(today.left as i32);
            app.set_today_free(today.last_end.map(|t| fmt.time(t.minutes().into())).unwrap_or_default().into());
            app.set_today_column(column);
            app.set_now_minutes(now.time.minutes().into());
            app.set_now_text(fmt.time(now.time.minutes().into()).into());
            app.set_now_short(fmt.clock(now.time.minutes().into()).into());
            if days_changed {
                app.set_days(view::model(days));
                app.set_window(view::model(window));
                app.set_today_slot(today_slot as i32);
            }
            app.set_status(status.clone());
        });
        let code = schedule.courses.get(status.course as usize).map(|c| c.code.clone()).unwrap_or_default();
        let paused = self.paused_today(&st.settings, now.date);
        let moment = self.class_moment(&this_week, &now);
        let moments_on = st.settings.class_moments && motion;
        drop(st);
        self.refresh_tray(&status, &code, paused);
        self.check_reminders(&now);
        if let Some((kind, code)) = moment
            && moments_on
        {
            self.show_moment(kind, &code);
        }
    }

    /// Compares the classes running now with those at the last tick: 1 = one started,
    /// 2 = one ended, 3 = the day's last one ended. Nothing on the first tick of a day,
    /// or right after an edit.
    fn class_moment(&self, this_week: &Schedule, now: &Now) -> Option<(i32, String)> {
        let today: Vec<_> =
            this_week.blocks().into_iter().filter(|b| b.day == now.day && this_week.week.contains(&b.day)).collect();
        let live: Vec<(String, u16)> = today
            .iter()
            .filter(|b| b.start <= now.time && now.time < b.end)
            .filter_map(|b| this_week.courses.get(b.course).map(|c| (c.code.clone(), b.start.minutes())))
            .collect();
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
            let schedule = st.schedule();
            let colors = view::color_indices(schedule);
            schedule
                .courses
                .iter()
                .position(|c| c.code == code)
                .map(|i| (view::emoji_index(schedule.courses[i].emoji.as_deref()), colors[i]))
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

    fn paused_today(&self, settings: &Settings, date: jiff::civil::Date) -> bool {
        settings.reminders.paused_on.as_deref() == Some(date.to_string().as_str())
    }

    fn toggle_pause(&self) {
        let today = self.state.borrow().clock.now().date.to_string();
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
            let schedule = st.schedule();
            let this_week = schedule.this_week(&view::week_of(&schedule.week, now.day, now.date));
            self.reminders.borrow_mut().check(now.date, now.day, now.time, &this_week, &r.before)
        };
        for fire in fires {
            self.send_reminder(&fire);
        }
    }

    fn send_reminder(&self, fire: &Fire) {
        let Some(ui) = self.ui.upgrade() else { return };
        let fmt = self.format();
        let lang = self.language();
        let st = self.state.borrow();
        let Some(course) = st.schedule().courses.get(fire.course) else { return };
        let room = course.meetings.get(fire.meeting).and_then(|m| m.room.clone()).unwrap_or_default();
        let messages = ui.global::<Messages>();
        let variant =
            self.phrases.borrow_mut().next(if fire.minutes_to_start == 0 { "reminder-now" } else { "reminder" });

        let title = messages.invoke_reminder_title(
            course.code.as_str().into(),
            fire.minutes_to_start,
            fmt.number(fire.minutes_to_start.into()).into(),
            variant,
        );
        let mut body = vec![course.name.get(lang).to_owned(), fmt.time(fire.start.minutes().into())];
        if !room.is_empty() {
            body.push(room);
        }
        let r = &st.settings.reminders;
        let mut actions = vec![Action {
            label: messages.invoke_snooze_label(fmt.number(r.snooze.into()).into()).into(),
            argument: Some(format!("snooze|{}|{}", fire.start.minutes(), course.code)),
        }];
        if r.style == ReminderStyle::Alarm {
            actions.push(Action { label: String::new(), argument: None });
        }
        let reminders = r.clone();
        let tag = format!("{}-{}", fire.start.minutes(), course.code).chars().take(60).collect();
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
        self.report(dili_platform::show_toast(&toast, Arc::new(on_notification_click)).err());
    }

    /// Plays the reminder's sound in the app (an alarm loops until it's dismissed, for at
    /// most 10 minutes). Returns the sound the notification itself should make: none when the
    /// app plays it, Windows' own when the app can't (no speakers, a file that won't play).
    fn ring(&self, r: &dili_storage::ReminderSettings) -> Option<String> {
        let (sound, file) = r.sound();
        if sound == ReminderSound::Silent {
            return None;
        }
        let alarm = r.style == ReminderStyle::Alarm;
        self.stop_preview();
        let played = self.speaker.borrow_mut().play(&Play { sound, file, volume: r.volume, looping: alarm });
        match played {
            Ok(()) => {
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

    fn stop_reminder_sound(&self) {
        self.alarm_timer.stop();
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
            self.report(Some(e));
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
        self.report(dili_platform::show_toast(&toast, Arc::new(on_notification_click)).err());
        ui.global::<App>().set_notifications_blocked(dili_platform::notifications_blocked());
    }

    /// A click on one of our notifications (already back on the UI thread).
    fn notification_clicked(&self, argument: &str) {
        // Any answer to a reminder (a click, Snooze, Dismiss, swiped away) stops its sound.
        self.stop_reminder_sound();
        if argument.starts_with(dili_platform::DISMISSED) {
            return;
        }
        let mut parts = argument.splitn(3, '|');
        match (parts.next(), parts.next(), parts.next()) {
            (Some("snooze"), Some(start), Some(code)) => {
                let Some(start) = start.parse().ok().and_then(TimeOfDay::from_minutes) else { return };
                let (now, minutes) = {
                    let st = self.state.borrow();
                    (st.clock.now(), st.settings.reminders.snooze)
                };
                self.reminders.borrow_mut().snooze(now.date, now.time, minutes, code, start);
            }
            _ => self.show_window(),
        }
    }

    // ----- Window and tray -----

    pub fn attach_tray(self: &Rc<Self>, tray: &AppTray) {
        let c = Rc::clone(self);
        tray.on_open_app(move || c.show_window());
        let c = Rc::clone(self);
        tray.on_toggle_pause(move || c.toggle_pause());
        tray.on_quit_app(|| {
            let _ = slint::quit_event_loop();
        });
        *self.tray.borrow_mut() = Some(tray.as_weak());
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

    /// The window's close button: hide to the tray (so reminders keep coming), or quit.
    pub fn close_requested(&self) -> CloseRequestResponse {
        let to_tray = self.state.borrow().settings.close_to_tray && self.tray.borrow().is_some();
        if !to_tray {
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

    /// For screenshots and demos: open the editor straight away.
    pub fn open_editor_for(&self, course: Option<usize>) {
        self.open_editor(course, None);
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
