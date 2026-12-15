// No console window behind the app in release builds on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod controller;
mod system;
mod view;

use std::{error::Error, path::PathBuf, time::Duration};

use controller::{Clock, Controller, State};
use dili_storage::Store;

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
    /// Open the popup for this course (by position in the schedule).
    open_course: Option<i32>,
    welcome_step: Option<i32>,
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
            "--open-course" => o.open_course = Some(value()?.parse().map_err(|_| "bad --open-course")?),
            "--welcome-step" => o.welcome_step = Some(value()?.parse().map_err(|_| "bad --welcome-step")?),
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
    let store = match options.data_dir.clone() {
        Some(dir) => Store::at(dir),
        None => Store::locate()?,
    };

    let settings = store.load_settings();
    let schedule = store.load_schedule();
    let warning = [settings.warning, schedule.warning].into_iter().flatten().collect::<Vec<_>>().join("\n");

    let ui = AppWindow::new()?;
    let controller = Controller::new(
        &ui,
        State {
            store,
            settings: settings.value,
            schedule: schedule.value,
            warning,
            clock: options.now.unwrap_or(Clock::System),
        },
    );

    let app = ui.global::<App>();
    if options.open_settings {
        app.set_settings_open(true);
    }
    if let Some(course) = options.open_course {
        // Point the popup at the middle of the timetable.
        app.invoke_show_course(course, 560.0, 330.0, 200.0, 60.0, false);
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

    // Keep the "now" line, countdown and next class up to date.
    let clock_timer = slint::Timer::default();
    clock_timer.start(slint::TimerMode::Repeated, Duration::from_secs(20), {
        let c = controller.clone();
        move || c.tick()
    });

    #[cfg(feature = "dev-screenshot")]
    let _shot = options.screenshot.map(|path| screenshot::after_delay(&ui, path));
    #[cfg(not(feature = "dev-screenshot"))]
    if options.screenshot.is_some() {
        return Err("--screenshot needs the dev-screenshot feature".into());
    }

    ui.window().set_size(slint::LogicalSize::new(1180.0, 820.0));
    ui.show()?;
    controller.after_show();
    slint::run_event_loop()?;
    ui.hide()?;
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
