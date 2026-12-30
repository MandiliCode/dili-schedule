//! The schedule file while the app runs: reading it again (by itself when it was edited in
//! Notepad), the daily backup, and putting what's wrong with a file into words.

use dili_core::ScheduleError;
use dili_storage::{Mistake, Notice, ReloadError, StorageError};

use super::*;

/// What the yellow banner says. Kept as what happened rather than as text, so it follows the language.
#[derive(Debug, Clone)]
pub enum Warning {
    File(Notice),
    /// Reload found a mistake; the schedule stayed as it was.
    Mistake(Mistake),
    /// The file was changed outside the app too: that version has this name now.
    Edited(String),
    NotSaved {
        settings: bool,
        error: String,
    },
    /// The file couldn't be copied, so it wasn't replaced.
    Protected(String),
    /// A folder (without a name), a file or a link that didn't open.
    NotOpened {
        what: Option<String>,
        error: String,
    },
    /// A second copy of the app was launched from a different `.exe` while this one was running.
    OtherCopy,
    /// Something Windows says.
    Other(String),
}

impl Controller {
    /// Shows a warning in the banner, in place of what was there.
    pub(super) fn warn(&self, warning: Option<Warning>) {
        if let Some(warning) = warning {
            self.state.borrow_mut().warnings = vec![warning];
            self.refresh_warning();
        }
    }

    /// After saving the schedule: says what went wrong, or that another version was kept.
    pub(super) fn saved(&self, result: Result<Option<String>, StorageError>) {
        self.warn(match result {
            Ok(kept) => kept.map(Warning::Edited),
            Err(e) => Some(not_saved(false, &e)),
        });
    }

    /// The same for the settings.
    pub(super) fn saved_settings(&self, result: Result<(), StorageError>) {
        self.warn(result.err().map(|e| not_saved(true, &e)));
    }

    pub(super) fn not_opened(&self, what: Option<String>, result: Result<(), impl std::fmt::Display>) {
        self.warn(result.err().map(|e| Warning::NotOpened { what, error: e.to_string() }));
    }

    pub(super) fn refresh_warning(&self) {
        let warnings = self.state.borrow().warnings.clone();
        let text: Vec<String> = warnings.iter().map(|w| self.warning_text(w)).collect();
        self.with_ui(|ui| ui.global::<App>().set_warning(text.join("\n").into()));
    }

    fn warning_text(&self, warning: &Warning) -> String {
        let Some(ui) = self.ui.upgrade() else { return String::new() };
        let m = ui.global::<Messages>();
        let fmt = self.format();
        // The line itself under it, and what the parser makes of it.
        let with_line = |text: SharedString, mistake: &Mistake| {
            let written = mistake.line.iter().map(|(_, written)| written.chars().take(120).collect::<String>());
            let detail = mistake.detail.lines().next().unwrap_or_default().to_owned();
            // Both are left to right in Arabic, too: the marks keep the quotes in place.
            let under = written.chain([detail]).map(|line| format!("\u{200e}{line}\u{200e}"));
            std::iter::once(text.into()).chain(under).collect::<Vec<String>>().join("\n")
        };
        match warning {
            Warning::File(Notice::Unreadable { path, error }) => {
                m.invoke_file_unreadable(path.display().to_string().into(), error.into()).into()
            }
            Warning::File(Notice::Newer { file }) => m.invoke_file_newer(file.into()).into(),
            Warning::File(Notice::StartedFresh { file, mistake, kept, backup }) => {
                let kept = kept.as_deref().unwrap_or_default();
                let text = with_line(m.invoke_file_fresh(file.into(), kept.into()), mistake);
                match backup {
                    Some(backup) => format!("{text}\n{}", m.invoke_file_backup(backup.into())),
                    None => text,
                }
            }
            Warning::File(Notice::Problems { file, list }) => {
                let mut lines = vec![m.invoke_file_problems(file.into()).to_string()];
                // A Latin name in front would turn an Arabic line around.
                let mark = if fmt.language.right_to_left { "\u{200f}" } else { "" };
                lines.extend(list.iter().map(|(semester, problem)| {
                    let text = match problem {
                        ScheduleError::EndBeforeStart { course, start, .. } => {
                            m.invoke_problem_times(course.into(), fmt.time(start.minutes().into()).into())
                        }
                        ScheduleError::DayNotInWeek { course, day } => {
                            m.invoke_problem_day(course.into(), day.index() as i32)
                        }
                        ScheduleError::NoDays { course } => m.invoke_problem_no_days(course.into()),
                    };
                    match semester {
                        Some(semester) => format!("{mark}• {semester}: {mark}{text}"),
                        None => format!("{mark}• {text}"),
                    }
                }));
                lines.join("\n")
            }
            Warning::Mistake(mistake) => {
                let line = mistake.line.as_ref().map(|(n, _)| fmt.number(*n as i64)).unwrap_or_default();
                with_line(m.invoke_reload_mistake(line.into()), mistake)
            }
            Warning::Edited(kept) => m.invoke_file_edited(kept.into()).into(),
            Warning::NotSaved { settings, error } => m.invoke_not_saved(*settings, error.into()).into(),
            Warning::Protected(file) => m.invoke_not_replaced(file.into()).into(),
            Warning::NotOpened { what, error } => {
                m.invoke_not_opened(what.as_deref().unwrap_or_default().into(), error.into()).into()
            }
            Warning::OtherCopy => m.invoke_other_copy().into(),
            Warning::Other(text) => text.clone(),
        }
    }

    pub(super) fn open_schedule_file(&self) {
        let (path, result) = {
            let st = self.state.borrow();
            // Create the file first so there's something to open.
            let result = if st.store.has_schedule() { Ok(None) } else { st.save_semesters() };
            (st.store.schedule_path(), result)
        };
        self.saved(result);
        self.not_opened(Some(path.display().to_string()), system::open_in_editor(&path));
    }

    /// "Reload" in Settings.
    pub(super) fn reload_schedule(&self) {
        self.week_shift.set(0);
        self.load_file(false);
    }

    /// Loads the schedule file (and custom `.toml` themes) when edited outside the app.
    /// Runs every few seconds, but not while something is open that points into the schedule.
    pub fn check_file(&self) {
        self.reload_themes_if_changed();
        let busy = self.ui.upgrade().is_none_or(|ui| {
            let app = ui.global::<App>();
            app.get_covered() || app.get_picked() >= 0 || app.get_show_welcome() || app.get_language_moment()
        });
        if busy || self.state.borrow().real.is_some() {
            return;
        }
        let change = self.state.borrow().store.outside_change();
        // The same twice: whoever writes it is done. A mistake is only mentioned once.
        let is_done = self.file_change.replace(change) == change;
        if change.is_some() && is_done && self.file_refused.get() != change {
            self.load_file(true);
        }
    }

    /// Reads the file again. With a mistake in it, or when it can't be read, everything stays as
    /// it is. Undo goes back to what was there. `by_itself`: nobody pressed Reload.
    fn load_file(&self, by_itself: bool) {
        let loaded = self.state.borrow().store.reload_semesters();
        let loaded = match loaded {
            Ok(loaded) => loaded,
            Err(e) => {
                self.file_refused.set(self.state.borrow().store.outside_change());
                return self.warn(Some(match e {
                    ReloadError::Mistake(mistake) => Warning::Mistake(mistake),
                    ReloadError::Unreadable { path, error } => Warning::File(Notice::Unreadable { path, error }),
                }));
            }
        };
        self.file_refused.set(None);
        // Perhaps it couldn't be backed up before.
        self.backed_up.set(None);
        let before = {
            let mut st = self.state.borrow_mut();
            st.warnings = loaded.notices.into_iter().map(Warning::File).collect();
            std::mem::replace(&mut st.semesters, loaded.value)
        };
        let changed = before != self.state.borrow().semesters;
        // The file may not have been readable at start.
        self.upgrade_sent_reminders();
        if changed {
            if !before.is_blank() {
                self.settle_reminders(&before);
            }
            self.refit_todo_draft(&before.current().schedule);
            self.undo.borrow_mut().record(before, &self.state.borrow().semesters);
        }
        self.with_ui(|ui| ui.global::<App>().set_picked(-1));
        self.refresh_schedule();
        self.refresh_warning();
        if !by_itself {
            self.show_toast(ToastKind::Reloaded, "", changed);
        } else if changed {
            self.show_toast(ToastKind::FileLoaded, "", true);
        }
    }

    /// One copy of the schedule file a day, next to it.
    pub(super) fn back_up(&self, today: jiff::civil::Date) {
        let st = self.state.borrow();
        if st.real.is_some() || self.backed_up.replace(Some(today)) == Some(today) {
            return;
        }
        if let Err(e) = st.store.back_up(&st.semesters) {
            eprintln!("no backup today: {e}");
        }
    }
}

fn not_saved(settings: bool, error: &StorageError) -> Warning {
    match error {
        StorageError::Protected { path, .. } => {
            Warning::Protected(path.file_name().unwrap_or(path.as_os_str()).to_string_lossy().into_owned())
        }
        error => Warning::NotSaved { settings, error: error.to_string() },
    }
}
