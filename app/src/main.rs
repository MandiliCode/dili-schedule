// No console window behind the app in release builds on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod colors;
mod controller;
mod crash;
mod devtools;
mod editor;
mod emoji_list;
mod events;
mod phrases;
mod plans;
mod reminders;
mod sound;
mod system;
mod themes;
mod todos;
mod undo;
mod view;

use std::{error::Error, path::PathBuf, time::Duration};

use controller::{Clock, Controller, State, Warning};
use dili_storage::Store;
use slint::Model;

slint::include_modules!();

/// Command-line options (mostly for development and testing).
#[derive(Default)]
struct Options {
    /// Keep data in this folder instead of the usual place.
    data_dir: Option<PathBuf>,
    /// Pretend it is this moment, e.g. `--now "Tue 10:15"`.
    now: Option<Clock>,
    /// Save a PNG of the window and quit (needs the `dev-screenshot` feature).
    screenshot: Option<PathBuf>,
    open_settings: bool,
    /// Start hidden in the tray (used when starting with Windows).
    background: bool,
    /// Open the popup for this course (by position in the schedule).
    open_course: Option<i32>,
    /// Open the editor: `Some(None)` for a new course, `Some(Some(i))` to edit course i.
    editor: Option<Option<usize>>,
    /// Show the hold ring and tooltip on this class block (screenshots).
    demo_block: Option<i32>,
    /// Delete this course right away (to check the undo message).
    delete_course: Option<usize>,
    welcome_step: Option<i32>,
    /// Open in the Day view.
    day_view: bool,
    /// Hide this course right away, as if its classes had finished (screenshots).
    hide_course: Option<usize>,
    /// Open the "hide this course" dialog for this course (screenshots).
    hide_dialog: Option<i32>,
    /// Window size, e.g. `--size 900x700`.
    size: Option<(f32, f32)>,
    /// Behave as if Windows' "Animation effects" were off.
    reduce_motion: bool,
    /// Show an "are you sure?" dialog: semester, sample, clear, zero or unsaved (screenshots).
    confirm: Option<String>,
    /// Open the calendar.
    calendar: bool,
    /// Open the event editor: `Some(None)` for a new one, `Some(Some(i))` for event i.
    event: Option<Option<usize>>,
    /// Add online classes, plans and a checklist, as the dev options' test schedule does.
    extras: bool,
    /// Open the checklist.
    checklist: bool,
    /// Open the attendance page.
    attendance: bool,
    /// Open the plan window: `Some(None)` for a new one, `Some(Some(i))` for plan i.
    plan: Option<Option<usize>>,
    /// Put another week on the timetable, e.g. `--week 1` for the next one.
    week: Option<i64>,
    /// Open the semester window.
    semester: bool,
    /// Play a class moment for course 0 after a moment: start, end or last (screenshots).
    moment: Option<String>,
    /// Override theme style/mode for screenshots (e.g. `mica-dark`, `oled`, `hc-light`, `retro-dark`).
    theme: Option<String>,
    /// Open the live Theme Editor drawer (screenshots).
    theme_editor: bool,
}

fn parse_options() -> Result<Options, String> {
    let mut o = Options::default();
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        let mut value = || args.next().ok_or(format!("{arg} needs a value"));
        match arg.as_str() {
            "--data-dir" => o.data_dir = Some(value()?.into()),
            "--screenshot" => o.screenshot = Some(value()?.into()),
            "--settings" => o.open_settings = true,
            "--background" => o.background = true,
            "--open-course" => o.open_course = Some(value()?.parse().map_err(|_| "bad --open-course")?),
            "--edit-course" => o.editor = Some(Some(value()?.parse().map_err(|_| "bad --edit-course")?)),
            "--new-course" => o.editor = Some(None),
            "--demo-hold" => o.demo_block = Some(value()?.parse().map_err(|_| "bad --demo-hold")?),
            "--delete-course" => o.delete_course = Some(value()?.parse().map_err(|_| "bad --delete-course")?),
            "--welcome-step" => o.welcome_step = Some(value()?.parse().map_err(|_| "bad --welcome-step")?),
            "--day-view" => o.day_view = true,
            "--calendar" => o.calendar = true,
            "--new-event" => o.event = Some(None),
            "--edit-event" => o.event = Some(Some(value()?.parse().map_err(|_| "bad --edit-event")?)),
            "--extras" => o.extras = true,
            "--checklist" => o.checklist = true,
            "--attendance" => o.attendance = true,
            "--new-plan" => o.plan = Some(None),
            "--edit-plan" => o.plan = Some(Some(value()?.parse().map_err(|_| "bad --edit-plan")?)),
            "--week" => o.week = Some(value()?.parse().map_err(|_| "bad --week")?),
            "--semester" => o.semester = true,
            "--reduce-motion" => o.reduce_motion = true,
            "--confirm" => o.confirm = Some(value()?),
            "--moment" => o.moment = Some(value()?),
            "--theme" => o.theme = Some(value()?),
            "--theme-editor" => o.theme_editor = true,
            "--hide-course" => o.hide_course = Some(value()?.parse().map_err(|_| "bad --hide-course")?),
            "--hide-dialog" => o.hide_dialog = Some(value()?.parse().map_err(|_| "bad --hide-dialog")?),
            "--size" => {
                let v = value()?;
                let (w, h) = v.split_once('x').ok_or("--size expects 900x700")?;
                o.size = Some((w.parse().map_err(|_| "bad --size")?, h.parse().map_err(|_| "bad --size")?));
            }
            "--now" => {
                let v = value()?;
                let (day, time) = v.split_once(' ').ok_or("--now expects \"Tue 10:15\"")?;
                let day = dili_core::Weekday::ALL
                    .into_iter()
                    .find(|d| d.to_string().eq_ignore_ascii_case(day))
                    .ok_or("unknown day in --now")?;
                o.now = Some(Clock::Fixed(day, time.parse()?));
            }
            other => return Err(format!("unknown option {other}")),
        }
    }
    Ok(o)
}

fn main() -> Result<(), Box<dyn Error>> {
    let options = parse_options()?;

    // One copy at a time: starting the app again brings the running copy forward.
    // (Screenshots and tests with their own data folder run alongside freely.)
    let instance = if options.data_dir.is_none() && options.screenshot.is_none() {
        match dili_platform::SingleInstance::acquire() {
            Some(instance) => Some(instance),
            None => return Ok(()),
        }
    } else {
        None
    };
    let store = match options.data_dir.clone() {
        Some(dir) => Store::at(dir),
        None => Store::locate()?,
    };

    crash::write_crashes_to(store.dir());

    // Give Windows the app's name and icon for its notifications.
    let icon_path = store.dir().join("icon.png");
    if std::fs::create_dir_all(store.dir()).is_ok()
        && std::fs::write(&icon_path, include_bytes!("../../assets/icon.png")).is_ok()
        && let Err(e) = dili_platform::register_identity(&icon_path)
    {
        eprintln!("could not register the app with Windows: {e}");
    }

    if instance.is_some()
        && let Err(e) = dili_platform::repair_start_with_windows()
    {
        eprintln!("could not correct the startup entry: {e}");
    }

    let settings = store.load_settings();
    let semesters = store.load_semesters();
    // Defaults instead of what the student had: say so, also when starting quietly in the tray.
    let unusable = settings.unusable || semesters.unusable;
    let warnings = settings.notices.into_iter().chain(semesters.notices).map(Warning::File).collect();

    #[cfg(windows)]
    let _ =
        slint::BackendSelector::new().with_winit_window_attributes_hook(|attrs| attrs.with_transparent(true)).select();

    let ui = AppWindow::new()?;
    let controller = Controller::new(
        &ui,
        State {
            store,
            settings: settings.value,
            semesters: semesters.value,
            warnings,
            clock: options.now.unwrap_or(Clock::System),
            real: None,
        },
    );

    if options.reduce_motion {
        controller.motion.set(Some(false));
        controller.tick();
    }
    let app = ui.global::<App>();
    if options.extras {
        controller.add_extras();
    }
    if options.open_settings {
        app.set_settings_open(true);
    }
    if let Some(theme) = &options.theme {
        controller.set_cli_theme(theme)?;
    }
    if options.theme_editor {
        controller.open_theme_editor(None);
    }
    if let Some(course) = options.open_course {
        // Point the popup at the middle of the timetable (as if opened from the course list).
        app.invoke_show_course(course, -1, 560.0, 330.0, 200.0, 60.0, false);
    }
    if options.welcome_step.is_some() {
        app.set_show_welcome(true);
    }
    // Set after the welcome tour has reset itself to its first page.
    let _step_timer = options.welcome_step.map(|step| {
        let ui = ui.as_weak();
        let t = slint::Timer::default();
        t.start(slint::TimerMode::SingleShot, Duration::from_millis(100), move || {
            if let Some(ui) = ui.upgrade() {
                ui.global::<App>().set_welcome_step(step);
            }
        });
        t
    });

    if let Some(course) = options.editor {
        controller.open_editor_for(course);
    }
    if let Some(block) = options.demo_block {
        app.set_demo_block(block);
    }
    if let Some(course) = options.delete_course {
        controller.delete_course_now(course);
    }
    if let Some(course) = options.hide_course {
        controller.hide_course_now(course);
    }
    if let Some(course) = options.hide_dialog {
        let code = app.get_courses().row_data(course as usize).map(|c| c.code).unwrap_or_default();
        ui.global::<HideDialog>().invoke_show(course, code);
    }
    if options.day_view {
        app.invoke_open_day_view();
    }
    if let Some(shift) = options.week {
        controller.show_week_now(shift);
    }
    if options.calendar {
        app.invoke_open_calendar();
    }
    if options.checklist {
        app.invoke_open_checklist(false);
    }
    if options.attendance {
        app.invoke_open_attendance();
    }
    if let Some(plan) = options.plan {
        controller.open_plan_for(plan);
    }
    if let Some(event) = options.event {
        controller.open_event_for(event);
    }
    if options.semester {
        let name = app.get_semesters().row_data(app.get_active_semester() as usize).map(|s| s.name).unwrap_or_default();
        ui.global::<NameDialog>().invoke_show(true, name);
    }
    let _moment_timer = match options.moment.as_deref() {
        None => None,
        Some(kind) => {
            let kind = match kind {
                "start" => 1,
                "end" => 2,
                "last" => 3,
                _ => return Err("--moment expects start, end or last".into()),
            };
            let code = app.get_courses().row_data(0).map(|c| c.code.to_string()).unwrap_or_default();
            let c = controller.clone();
            let t = slint::Timer::default();
            t.start(slint::TimerMode::SingleShot, Duration::from_millis(1700), move || c.show_moment(kind, &code));
            Some(t)
        }
    };
    if let Some(kind) = &options.confirm {
        let kind = match kind.as_str() {
            "semester" => ConfirmKind::DeleteSemester,
            "sample" => ConfirmKind::LoadSample,
            "clear" => ConfirmKind::Clear,
            "zero" => ConfirmKind::ZeroHours,
            "unsaved" => ConfirmKind::Unsaved,
            _ => return Err("--confirm expects semester, sample, clear, zero or unsaved".into()),
        };
        let subject = match kind {
            ConfirmKind::DeleteSemester => app.get_semesters().row_data(0).map(|s| s.name).unwrap_or_default(),
            ConfirmKind::ZeroHours => app.get_courses().row_data(0).map(|c| c.code).unwrap_or_default(),
            _ => Default::default(),
        };
        ui.global::<Confirm>().invoke_ask(kind, subject, 0);
    }

    // Blocks pop in one by one when the app opens; after that, changes just fade in.
    let intro_timer = slint::Timer::default();
    intro_timer.start(slint::TimerMode::SingleShot, Duration::from_millis(1500), {
        let ui = ui.as_weak();
        move || {
            if let Some(ui) = ui.upgrade() {
                ui.global::<App>().set_intro(false);
            }
        }
    });

    // An edit to the schedule file shows up by itself: soon while the window is on screen, with the
    // clock's next ticks otherwise.
    let file_timer = slint::Timer::default();
    file_timer.start(slint::TimerMode::Repeated, Duration::from_secs(2), {
        let (c, ui) = (controller.clone(), ui.as_weak());
        move || {
            if ui.upgrade().is_some_and(|ui| ui.window().is_visible()) {
                c.check_file();
            }
        }
    });

    // Keep the "now" line, countdown and next class up to date.
    let clock_timer = slint::Timer::default();
    clock_timer.start(slint::TimerMode::Repeated, Duration::from_secs(20), {
        let c = controller.clone();
        move || {
            c.check_file();
            c.tick();
        }
    });

    // Keep the custom Windows 11 title bar's maximize/restore icon and Snap Layout hover synced.
    let window_timer = slint::Timer::default();
    window_timer.start(slint::TimerMode::Repeated, Duration::from_millis(120), {
        let (c, ui) = (controller.clone(), ui.as_weak());
        move || {
            if ui.upgrade().is_some_and(|ui| ui.window().is_visible()) {
                c.sync_window_state();
            }
        }
    });

    #[cfg(feature = "dev-screenshot")]
    let _shot = options.screenshot.clone().map(|path| screenshot::after_delay(&ui, path));
    #[cfg(not(feature = "dev-screenshot"))]
    if options.screenshot.is_some() {
        return Err("--screenshot needs the dev-screenshot feature".into());
    }

    // The tray icon keeps the app reachable (and reminders coming) while the window is closed.
    let tray = if options.screenshot.is_none() {
        match AppTray::new() {
            Ok(tray) => {
                controller.attach_tray(&tray);
                Some(tray)
            }
            Err(e) => {
                eprintln!("no tray icon: {e}");
                None
            }
        }
    } else {
        None
    };
    ui.window().on_close_requested({
        let c = controller.clone();
        move || c.close_requested()
    });
    if let Some(instance) = &instance {
        instance.on_show_requested(|other_copy| {
            let _ = slint::invoke_from_event_loop(move || controller::show_current_window(other_copy));
        });
    }

    let (width, height) = options.size.unwrap_or((1280.0, 820.0));
    ui.window().set_size(slint::LogicalSize::new(width, height));
    if !options.background || tray.is_none() || unusable {
        ui.show()?;
        controller.after_show();
        // On Windows, winit creates the native HWND once the event loop starts.
        // Await it here (and drop the Arc immediately so hiding to tray still works)
        // so the custom title bar subclass and DWM Mica apply on the very first frame.
        #[cfg(windows)]
        {
            use slint::winit_030::WinitWindowAccessor;
            let ui_weak = ui.as_weak();
            let c = controller.clone();
            let _ = slint::spawn_local(async move {
                if let Some(ui) = ui_weak.upgrade() {
                    let _ = ui.window().winit_window().await;
                    c.ensure_window_chrome();
                }
            });
        }
    }
    slint::run_event_loop_until_quit()?;
    drop(tray);
    Ok(())
}

#[cfg(feature = "dev-screenshot")]
mod screenshot {
    use std::{path::PathBuf, time::Duration};

    use slint::ComponentHandle;

    /// Waits for animations to settle, saves the window as a PNG, then quits.
    pub fn after_delay(ui: &super::AppWindow, path: PathBuf) -> slint::Timer {
        let ui = ui.as_weak();
        let timer = slint::Timer::default();
        timer.start(slint::TimerMode::SingleShot, Duration::from_millis(2500), move || {
            if let Some(ui) = ui.upgrade() {
                match ui.window().take_snapshot() {
                    Ok(buf) => {
                        if let Err(e) = save_png(&path, buf.width(), buf.height(), buf.as_bytes()) {
                            eprintln!("screenshot failed: {e}");
                        }
                    }
                    Err(e) => eprintln!("screenshot failed: {e}"),
                }
            }
            let _ = slint::quit_event_loop();
        });
        timer
    }

    fn save_png(path: &std::path::Path, w: u32, h: u32, rgba: &[u8]) -> Result<(), Box<dyn std::error::Error>> {
        let file = std::io::BufWriter::new(std::fs::File::create(path)?);
        let mut encoder = png::Encoder::new(file, w, h);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.write_header()?.write_image_data(rgba)?;
        Ok(())
    }
}
