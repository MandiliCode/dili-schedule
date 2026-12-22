//! Where Dili Schedule keeps its files, and how it reads and writes them.
//!
//! * Installed: `%APPDATA%\Dili Schedule\` (or the OS equivalent).
//! * Portable: a file named `portable` (or `portable.txt`) next to the exe
//!   makes the app keep everything in a `data` folder beside it.
//!
//! Every file carries a `version` number so later releases can upgrade old files.
//! A file that can't be read is never overwritten: it is renamed to
//! `*.broken-N.toml` and the app starts with defaults, showing a warning.
//!
//! Schedule file versions:
//! * 1 (v0.1): one schedule — `week` and `[[courses]]` at the top level.
//! * 2 (v0.2): several semesters — `active` and `[[semesters]]`, each with a
//!   `name`, `week` and `[[semesters.courses]]`. Version 1 files are upgraded
//!   when loaded, and the original is kept as `schedule.v1-backup.toml`.

#![forbid(unsafe_code)]

mod settings;

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use dili_core::{Schedule, Semesters};
use serde::{Deserialize, Serialize, de::DeserializeOwned};

pub use settings::{ReminderSettings, ReminderSound, ReminderStyle, Settings, ThemeMode, TimeFormat};

/// Format version of `schedule.toml` written by this build.
pub const SCHEDULE_VERSION: u32 = 2;
/// Format version of `settings.toml` written by this build.
pub const SETTINGS_VERSION: u32 = 1;

const APP_DIR_NAME: &str = "Dili Schedule";
const SCHEDULE_FILE: &str = "schedule.toml";
const SETTINGS_FILE: &str = "settings.toml";

#[derive(Debug, thiserror::Error)]
pub enum StorageError {
    #[error("could not find a folder to store data in")]
    NoDataDir,
    #[error("{path}: {source}")]
    Io { path: PathBuf, source: io::Error },
    #[error("{0}")]
    Encode(#[from] toml::ser::Error),
}

/// A loaded value, plus a message for the user if something was wrong with the file.
#[derive(Debug)]
pub struct Loaded<T> {
    pub value: T,
    pub warning: Option<String>,
}

/// The folder holding the app's files.
#[derive(Debug, Clone)]
pub struct Store {
    dir: PathBuf,
    portable: bool,
}

impl Store {
    /// Portable folder if the marker file exists next to the exe, else the user's app-data folder.
    pub fn locate() -> Result<Store, StorageError> {
        if let Some(exe_dir) = std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_owned))
            && ["portable", "portable.txt"].iter().any(|m| exe_dir.join(m).is_file())
        {
            return Ok(Store { dir: exe_dir.join("data"), portable: true });
        }
        let base = directories::BaseDirs::new().ok_or(StorageError::NoDataDir)?;
        Ok(Store { dir: base.config_dir().join(APP_DIR_NAME), portable: false })
    }

    /// A store in a specific folder (tests, or a `--data-dir` option).
    pub fn at(dir: impl Into<PathBuf>) -> Store {
        Store { dir: dir.into(), portable: false }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn is_portable(&self) -> bool {
        self.portable
    }

    pub fn schedule_path(&self) -> PathBuf {
        self.dir.join(SCHEDULE_FILE)
    }

    pub fn settings_path(&self) -> PathBuf {
        self.dir.join(SETTINGS_FILE)
    }

    pub fn load_settings(&self) -> Loaded<Settings> {
        self.load(&self.settings_path(), SETTINGS_VERSION, parse::<Settings>)
    }

    pub fn save_settings(&self, settings: &Settings) -> Result<(), StorageError> {
        self.save(&self.settings_path(), SETTINGS_VERSION, settings)
    }

    /// Loads every semester, upgrading an old single-schedule file if needed.
    /// Problems inside (like a class ending before it starts) are reported in
    /// `warning`; such classes are still loaded so nothing is lost.
    pub fn load_semesters(&self) -> Loaded<Semesters> {
        let path = self.schedule_path();
        let mut upgraded = false;
        let mut loaded = self.load(&path, SCHEDULE_VERSION, |text| {
            let (semesters, version) = parse_semesters(text)?;
            upgraded = version < 2;
            Ok((semesters, version))
        });
        if upgraded {
            // Keep the original next to the upgraded file, in case anything looks wrong.
            let backup = path.with_file_name("schedule.v1-backup.toml");
            if !backup.exists() {
                let _ = fs::copy(&path, backup);
            }
        }
        loaded.value.repair();
        // Written by hand, events can be in any order.
        for semester in &mut loaded.value.semesters {
            semester.schedule.sort_events();
        }

        let several = loaded.value.semesters.len() > 1;
        let problems: Vec<String> = loaded
            .value
            .semesters
            .iter()
            .flat_map(|sem| {
                sem.schedule
                    .validate()
                    .into_iter()
                    .map(move |p| if several { format!("{}: {p}", sem.name) } else { p.to_string() })
            })
            .collect();
        if !problems.is_empty() {
            let text = format!("Problems in {SCHEDULE_FILE}:\n• {}", problems.join("\n• "));
            loaded.warning = Some(match loaded.warning.take() {
                Some(w) => format!("{w}\n{text}"),
                None => text,
            });
        }
        loaded
    }

    pub fn save_semesters(&self, semesters: &Semesters) -> Result<(), StorageError> {
        self.save(&self.schedule_path(), SCHEDULE_VERSION, semesters)
    }

    /// Whether a schedule file has ever been saved.
    pub fn has_schedule(&self) -> bool {
        self.schedule_path().is_file()
    }

    fn load<T: Default>(
        &self,
        path: &Path,
        current_version: u32,
        parse: impl FnOnce(&str) -> Result<(T, u32), toml::de::Error>,
    ) -> Loaded<T> {
        let text = match fs::read_to_string(path) {
            Ok(text) => text,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                return Loaded { value: T::default(), warning: None };
            }
            Err(e) => {
                return Loaded {
                    value: T::default(),
                    warning: Some(format!("Could not read {}: {e}", path.display())),
                };
            }
        };
        match parse(&text) {
            Ok((value, version)) => Loaded {
                value,
                warning: (version > current_version).then(|| {
                    format!("{} was saved by a newer Dili Schedule; some details may be missing.", path.display())
                }),
            },
            Err(e) => {
                let kept = keep_broken_file(path);
                Loaded {
                    value: T::default(),
                    warning: Some(format!(
                        "{} could not be read, so Dili Schedule started fresh.\n{e}\nThe old file was kept as {}.",
                        file_name(path),
                        kept.as_deref().map_or("(could not rename)".into(), file_name),
                    )),
                }
            }
        }
    }

    fn save<T: Serialize>(&self, path: &Path, version: u32, value: &T) -> Result<(), StorageError> {
        let text = toml::to_string(&Versioned { version, inner: value })?;
        let io_err = |source| StorageError::Io { path: path.to_owned(), source };
        fs::create_dir_all(&self.dir).map_err(io_err)?;
        // Write a temporary file, then swap it in, so a crash never leaves half a file.
        let tmp = path.with_extension("toml.tmp");
        fs::write(&tmp, text).map_err(io_err)?;
        fs::rename(&tmp, path).map_err(io_err)
    }
}

/// Parses a schedule from TOML text (for example the bundled sample).
pub fn parse_schedule(text: &str) -> Result<Schedule, toml::de::Error> {
    parse(text).map(|(s, _)| s)
}

/// Every file is `version = N` followed by the value's own fields.
#[derive(Serialize, Deserialize)]
struct Versioned<T> {
    #[serde(default = "first_version")]
    version: u32,
    #[serde(flatten)]
    inner: T,
}

fn first_version() -> u32 {
    1
}

fn parse<T: DeserializeOwned>(text: &str) -> Result<(T, u32), toml::de::Error> {
    let v: Versioned<T> = toml::from_str(text)?;
    Ok((v.inner, v.version))
}

/// Reads a schedule file of any version into semesters.
fn parse_semesters(text: &str) -> Result<(Semesters, u32), toml::de::Error> {
    #[derive(Deserialize)]
    struct VersionOnly {
        #[serde(default = "first_version")]
        version: u32,
    }
    let version = toml::from_str::<VersionOnly>(text)?.version;
    if version < 2 {
        let (schedule, _) = parse::<Schedule>(text)?;
        Ok((Semesters::single(schedule), version))
    } else {
        parse::<Semesters>(text)
    }
}

fn keep_broken_file(path: &Path) -> Option<PathBuf> {
    let stem = path.file_stem()?.to_string_lossy().into_owned();
    (1..1000)
        .map(|n| path.with_file_name(format!("{stem}.broken-{n}.toml")))
        .find(|p| !p.exists())
        .and_then(|target| fs::rename(path, &target).ok().map(|_| target))
}

fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_store(name: &str) -> Store {
        let dir = std::env::temp_dir().join(format!("dili-storage-test-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        Store::at(dir)
    }

    #[test]
    fn old_settings_files_get_reminder_defaults() {
        let store = temp_store("oldsettings");
        fs::create_dir_all(store.dir()).unwrap();
        fs::write(store.settings_path(), "version = 1\nlanguage = \"ar\"\nonboarded = true\n").unwrap();
        let s = store.load_settings().value;
        assert_eq!(s.language.as_deref(), Some("ar"));
        assert_eq!(s.reminders, ReminderSettings::default());
        assert!(s.close_to_tray);
        fs::remove_dir_all(store.dir()).unwrap();
    }

    #[test]
    fn missing_files_give_defaults_without_warnings() {
        let store = temp_store("missing");
        let s = store.load_settings();
        assert!(s.warning.is_none());
        assert!(!s.value.onboarded);
        assert!(store.load_semesters().value.current().schedule.courses.is_empty());
    }

    #[test]
    fn round_trips_settings_and_schedule() {
        let store = temp_store("roundtrip");
        let mut settings = Settings { onboarded: true, theme: ThemeMode::Dark, ..Settings::default() };
        settings.reminders.before = vec![30, 10];
        settings.reminders.style = ReminderStyle::Alarm;
        store.save_settings(&settings).unwrap();
        assert_eq!(store.load_settings().value, settings);

        let schedule = parse_schedule(
            r#"
            week = ["Mon", "Tue"]
            [[courses]]
            code = "M 1"
            name = "Math"
            [[courses.meetings]]
            days = ["Mon"]
            start = "08:00"
            end = "09:15"
            "#,
        )
        .unwrap();
        let semesters = Semesters::single(schedule);
        store.save_semesters(&semesters).unwrap();
        let text = fs::read_to_string(store.schedule_path()).unwrap();
        assert!(text.starts_with("version = 2"), "{text}");
        assert_eq!(store.load_semesters().value, semesters);
        fs::remove_dir_all(store.dir()).unwrap();
    }

    #[test]
    fn plans_and_the_checklist_are_kept_beside_the_semesters() {
        let store = temp_store("plans");
        fs::create_dir_all(store.dir()).unwrap();
        // As v0.7.0 wrote it: no plans, no checklist, no links.
        let old = "version = 2\nactive = 0\n\n[[semesters]]\nname = \"Fall\"\nweek = [\"Sun\"]\n\n[[semesters.courses]]\ncode = \"A 1\"\nname = \"Alpha\"\n";
        fs::write(store.schedule_path(), old).unwrap();
        let mut semesters = store.load_semesters().value;
        assert!(semesters.plans.is_empty() && semesters.todos.is_empty());

        let more = r#"
            [[plans]]
            name = "Gym"
            emoji = "🏋️"
            color = "red"
            days = ["Sun", "Thu"]
            start = "17:00"
            end = "18:30"

            [[todos]]
            text = "Bring the lab coat"
            course = "A 1"
            due = "before-class"
            since = "2026-12-22T16:20:00"

            [[todos]]
            text = "Report"
            due = "date"
            date = "2027-01-03"
            reminders = ["3d", "1d"]
        "#;
        fs::write(store.schedule_path(), format!("{old}\n{more}")).unwrap();
        let loaded = store.load_semesters();
        assert!(loaded.warning.is_none(), "{:?}", loaded.warning);
        assert_eq!((loaded.value.plans.len(), loaded.value.todos.len()), (1, 2));
        semesters = loaded.value;
        semesters.current_mut().schedule.courses[0].link = Some("https://zoom.us/j/1".into());
        store.save_semesters(&semesters).unwrap();
        assert_eq!(store.load_semesters().value, semesters);
        fs::remove_dir_all(store.dir()).unwrap();
    }

    #[test]
    fn upgrades_version_1_files_and_keeps_a_backup() {
        let store = temp_store("upgrade");
        fs::create_dir_all(store.dir()).unwrap();
        let v1 = "version = 1\nweek = [\"Sun\", \"Mon\"]\n\n[[courses]]\ncode = \"A 1\"\nname = \"Alpha\"\n\n[[courses.meetings]]\ndays = [\"Sun\"]\nstart = \"08:00\"\nend = \"09:00\"\n";
        fs::write(store.schedule_path(), v1).unwrap();

        let loaded = store.load_semesters();
        assert!(loaded.warning.is_none(), "{:?}", loaded.warning);
        let sem = loaded.value.current();
        assert_eq!(sem.schedule.courses[0].code, "A 1");
        assert_eq!(sem.schedule.week.len(), 2);
        assert_eq!(fs::read_to_string(store.dir().join("schedule.v1-backup.toml")).unwrap(), v1);

        store.save_semesters(&loaded.value).unwrap();
        let text = fs::read_to_string(store.schedule_path()).unwrap();
        assert!(text.contains("[[semesters]]") && text.contains("[[semesters.courses]]"), "{text}");
        assert_eq!(store.load_semesters().value, loaded.value);
        fs::remove_dir_all(store.dir()).unwrap();
    }

    #[test]
    fn broken_file_is_kept_and_defaults_are_used() {
        let store = temp_store("broken");
        fs::create_dir_all(store.dir()).unwrap();
        fs::write(store.schedule_path(), "week = [oops").unwrap();
        let loaded = store.load_semesters();
        assert!(loaded.value.current().schedule.courses.is_empty());
        assert!(loaded.warning.unwrap().contains("schedule.broken-1.toml"));
        assert!(store.dir().join("schedule.broken-1.toml").is_file());
        assert!(!store.schedule_path().exists());
        fs::remove_dir_all(store.dir()).unwrap();
    }
}
