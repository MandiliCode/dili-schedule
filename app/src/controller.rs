//! Connects the UI's actions to the app's state, and pushes state back to the UI.

use std::{cell::RefCell, rc::Rc};

use dili_core::{Schedule, TimeOfDay, Weekday, hour_range};
use dili_i18n::Format;
use dili_storage::{Settings, Store, ThemeMode, TimeFormat};
use slint::{ComponentHandle, SharedString};

use crate::{App, AppWindow, LanguageView, Theme, ThemeChoice, system, view};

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
    pub schedule: Schedule,
    pub warning: String,
    pub clock: Clock,
}

pub struct Controller {
    ui: slint::Weak<AppWindow>,
    state: RefCell<State>,
}

impl Controller {
    pub fn new(ui: &AppWindow, state: State) -> Rc<Controller> {
        let show_welcome = !state.settings.onboarded;
        let c = Rc::new(Controller { ui: ui.as_weak(), state: RefCell::new(state) });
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
        c.refresh_all();
        c
    }

    /// Wires every UI action to a method.
    fn connect(self: &Rc<Self>, ui: &AppWindow) {
        let app = ui.global::<App>();
        macro_rules! on {
            ($setter:ident, |$c:ident $(, $arg:ident)*| $body:expr) => {{
                let $c = Rc::clone(self);
                app.$setter(move |$($arg),*| $body);
            }};
        }
        on!(on_set_language, |c, code| c.update_settings(|s| s.language = Some(code.to_string())));
        on!(on_set_theme, |c, choice| c.update_settings(|s| s.theme = theme_mode(choice)));
        on!(on_set_time_format, |c, i| c.update_settings(|s| {
            s.time_format = match i {
                1 => TimeFormat::H12,
                2 => TimeFormat::H24,
                _ => TimeFormat::Auto,
            }
        }));
        on!(on_set_arabic_digits, |c, on| c.update_settings(|s| s.arabic_digits = on));
        on!(on_set_week_preset, |c, i| {
            if let Some(week) = view::WEEK_PRESETS.get(i as usize) {
                c.update_schedule(|s| s.week = week.to_vec());
            }
        });
        on!(on_finish_welcome, |c, start| c.finish_welcome(start));
        on!(on_load_sample, |c| c.load_sample());
        on!(on_open_schedule_file, |c| c.open_schedule_file());
        on!(on_open_data_folder, |c| {
            let dir = c.state.borrow().store.dir().to_owned();
            let _ = std::fs::create_dir_all(&dir);
            c.report(system::open_folder(&dir).err().map(|e| format!("Could not open the folder: {e}")));
        });
        on!(on_reload_schedule, |c| c.reload_schedule());
        on!(on_open_url, |c, url| {
            c.report(opener::open_browser(url.as_str()).err().map(|e| format!("Could not open {url}: {e}")));
        });
        on!(on_dismiss_warning, |c| {
            c.state.borrow_mut().warning.clear();
            c.refresh_warning();
        });
    }

    // ----- Actions -----

    fn update_settings(&self, change: impl FnOnce(&mut Settings)) {
        let error = {
            let mut st = self.state.borrow_mut();
            change(&mut st.settings);
            st.store.save_settings(&st.settings).err()
        };
        self.report(error.map(|e| format!("Settings could not be saved: {e}")));
        self.refresh_all();
    }

    fn update_schedule(&self, change: impl FnOnce(&mut Schedule)) {
        let error = {
            let mut st = self.state.borrow_mut();
            change(&mut st.schedule);
            st.store.save_schedule(&st.schedule).err()
        };
        self.report(error.map(|e| format!("The schedule could not be saved: {e}")));
        self.with_ui(|ui| ui.global::<App>().set_picked(-1));
        self.refresh_schedule();
    }

    fn load_sample(&self) {
        self.update_schedule(|s| *s = view::sample_for_week(&s.week));
    }

    /// `start`: 0 = keep the current schedule, 1 = sample, 2 = empty.
    fn finish_welcome(&self, start: i32) {
        match start {
            1 => self.load_sample(),
            2 => self.update_schedule(|s| s.courses.clear()),
            _ => {}
        }
        self.update_settings(|s| s.onboarded = true);
        self.with_ui(|ui| ui.global::<App>().set_show_welcome(false));
    }

    fn open_schedule_file(&self) {
        let (path, error) = {
            let st = self.state.borrow();
            // Create the file first so there's something to open.
            let error = (!st.store.has_schedule()).then(|| st.store.save_schedule(&st.schedule).err()).flatten();
            (st.store.schedule_path(), error)
        };
        self.report(error.map(|e| e.to_string()));
        self.report(system::open_in_editor(&path).err().map(|e| format!("Could not open {}: {e}", path.display())));
    }

    fn reload_schedule(&self) {
        let loaded = self.state.borrow().store.load_schedule();
        {
            let mut st = self.state.borrow_mut();
            st.schedule = loaded.value;
            st.warning = loaded.warning.unwrap_or_default();
        }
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
            let example = |h24| SharedString::from(Format { h24, ..fmt }.time(13 * 60 + 30));
            app.set_example_12h(example(false));
            app.set_example_24h(example(true));
        });
        self.refresh_schedule();
        self.refresh_warning();
    }

    fn refresh_schedule(&self) {
        let lang = self.language();
        let fmt = self.format();
        let st = self.state.borrow();
        let (first, last) = hour_range(&st.schedule);
        let clash_count = dili_core::clashes(&st.schedule).len();
        self.with_ui(|ui| {
            let app = ui.global::<App>();
            let rtl = fmt.language.right_to_left;
            app.set_courses(view::model(view::courses(&st.schedule, lang, &fmt, rtl)));
            let mut order: Vec<i32> = (0..st.schedule.courses.len() as i32).collect();
            if rtl {
                order.reverse();
            }
            app.set_chip_order(view::model(order));
            app.set_blocks(view::model(view::blocks(&st.schedule, &fmt)));
            app.set_week(view::model(st.schedule.week.iter().map(|d| d.index() as i32).collect()));
            app.set_week_preset(view::week_preset(&st.schedule.week));
            app.set_first_hour(first.into());
            app.set_last_hour(last.into());
            app.set_hour_labels(view::model(view::hour_labels(first, last, &fmt)));
            app.set_clash_count(clash_count as i32);
            app.set_data_dir(st.store.dir().display().to_string().into());
            app.set_portable(st.store.is_portable());
        });
        drop(st);
        self.tick();
    }

    fn refresh_warning(&self) {
        let warning = self.state.borrow().warning.clone();
        self.with_ui(|ui| ui.global::<App>().set_warning(warning.into()));
    }

    /// Updates everything that depends on the current time. Runs every 20 seconds.
    pub fn tick(&self) {
        let fmt = self.format();
        let st = self.state.borrow();
        let now = st.clock.now();
        let column = st.schedule.week.iter().position(|d| *d == now.day).map_or(-1, |c| c as i32);
        let status = view::status(&st.schedule, now.day, now.time, &fmt);
        let today = view::today(&st.schedule, now.day, now.time);
        let date = fmt.date(now.date.year().into(), now.date.month() as u8, now.date.day() as u8);
        self.with_ui(|ui| {
            let app = ui.global::<App>();
            app.set_today_weekday(now.day.index() as i32);
            app.set_today_date(date.into());
            app.set_today_total(today.total as i32);
            app.set_today_left(today.left as i32);
            app.set_today_free(today.last_end.map(|t| fmt.time(t.minutes().into())).unwrap_or_default().into());
            app.set_today_column(column);
            app.set_now_minutes(now.time.minutes().into());
            app.set_status(status);
        });
    }

    /// Re-applies things that need the real window to exist (Windows title bar color).
    pub fn after_show(&self) {
        let mode = self.state.borrow().settings.theme;
        self.with_ui(|ui| system::set_title_bar_theme(ui.window(), mode));
    }
}

fn theme_mode(choice: ThemeChoice) -> ThemeMode {
    match choice {
        ThemeChoice::Light => ThemeMode::Light,
        ThemeChoice::Dark => ThemeMode::Dark,
        _ => ThemeMode::System,
    }
}
