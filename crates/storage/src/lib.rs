//! Where Dili Schedule keeps its files, and how it reads and writes them.
//!
//! * Installed: `%APPDATA%\Dili Schedule\` (or the OS equivalent).
//! * Portable: a file named `portable` (or `portable.txt`) next to the exe
//!   makes the app keep everything in a `data` folder beside it.
//!
//! Every file carries a `version` number so later releases can upgrade old files.
//! A file that can't be used is never overwritten: the app starts with defaults, showing a
//! warning, and the file is kept as `*.broken-N.toml`. One with a mistake in it is renamed right
//! away. One that couldn't even be read (locked, or not UTF-8) stays where it is, and is copied
//! before the first save; when that fails too, nothing is saved.
//!
//! Schedule file versions:
//! * 1 (v0.1): one schedule — `week` and `[[courses]]` at the top level.
//! * 2 (v0.2): several semesters — `active` and `[[semesters]]`, each with a
//!   `name`, `week` and `[[semesters.courses]]`. Version 1 files are upgraded
//!   when loaded, and the original is kept as `schedule.v1-backup.toml`.
//! * 3 (v0.7.1): the same, plus `[[plans]]`, `[[todos]]` and links. Older versions would drop
//!   those, so the number makes them say that the file is from a newer one.

#![forbid(unsafe_code)]

mod settings;

use std::{
    cell::RefCell,
    collections::HashSet,
    fs, io,
    path::{Path, PathBuf},
    time::Duration,
};

use dili_core::{Schedule, Semesters};
use serde::{Deserialize, Serialize, de::DeserializeOwned};

pub use settings::{ReminderSettings, ReminderSound, ReminderStyle, Settings, ThemeMode, TimeFormat};

/// Format version of `schedule.toml` written by this build.
pub const SCHEDULE_VERSION: u32 = 3;
/// Format version of `settings.toml` written by this build.
pub const SETTINGS_VERSION: u32 = 1;

const APP_DIR_NAME: &str = "Dili Schedule";
const SCHEDULE_FILE: &str = "schedule.toml";
const SETTINGS_FILE: &str = "settings.toml";

/// A file another program holds (a sync or a virus scan) is usually free again within a second.
const READ_TRIES: u32 = 6;
const READ_PAUSE: Duration = Duration::from_millis(200);

#[derive(Debug, thiserror::Error)]
pub enum StorageError {
    #[error("could not find a folder to store data in")]
    NoDataDir,
    #[error("{path}: {source}")]
    Io { path: PathBuf, source: io::Error },
    #[error("{path} is there but couldn't be read or copied, so it was left as it is: {source}")]
    Protected { path: PathBuf, source: io::Error },
    #[error("{0}")]
    Encode(#[from] toml::ser::Error),
}

/// A loaded value, plus a message for the user if something was wrong with the file.
#[derive(Debug)]
pub struct Loaded<T> {
    pub value: T,
    pub warning: Option<String>,
    /// There was a file, but it couldn't be used: `value` is only the default.
    pub unusable: bool,
}

/// The folder holding the app's files.
#[derive(Debug, Clone)]
pub struct Store {
    dir: PathBuf,
    portable: bool,
    /// Files that exist but couldn't be read or put aside. They hold something the app doesn't
    /// know about, so [`Store::save`] copies them first.
    unread: RefCell<HashSet<PathBuf>>,
}

impl Store {
    /// Portable folder if the marker file exists next to the exe, else the user's app-data folder.
    pub fn locate() -> Result<Store, StorageError> {
        if let Some(exe_dir) = std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_owned))
            && ["portable", "portable.txt"].iter().any(|m| exe_dir.join(m).is_file())
        {
            return Ok(Store::new(exe_dir.join("data"), true));
        }
        let base = directories::BaseDirs::new().ok_or(StorageError::NoDataDir)?;
        Ok(Store::new(base.config_dir().join(APP_DIR_NAME), false))
    }

    /// A store in a specific folder (tests, or a `--data-dir` option).
    pub fn at(dir: impl Into<PathBuf>) -> Store {
        Store::new(dir.into(), false)
    }

    fn new(dir: PathBuf, portable: bool) -> Store {
        Store { dir, portable, unread: RefCell::default() }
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
        self.unread.borrow_mut().remove(path);
        let text = match read_patiently(path) {
            Ok(text) => text,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                return Loaded { value: T::default(), warning: None, unusable: false };
            }
            Err(e) => {
                self.unread.borrow_mut().insert(path.to_owned());
                return Loaded {
                    value: T::default(),
                    warning: Some(format!("Could not read {}: {e}", path.display())),
                    unusable: true,
                };
            }
        };
        match parse(&text) {
            Ok((value, version)) => Loaded {
                value,
                warning: (version > current_version).then(|| {
                    format!("{} was saved by a newer Dili Schedule; some details may be missing.", path.display())
                }),
                unusable: false,
            },
            Err(e) => {
                let kept = keep_broken_file(path);
                if kept.is_none() {
                    self.unread.borrow_mut().insert(path.to_owned());
                }
                Loaded {
                    value: T::default(),
                    warning: Some(format!(
                        "{} could not be read, so Dili Schedule started fresh.\n{e}\nThe old file was kept as {}.",
                        file_name(path),
                        kept.as_deref().map_or("(could not rename)".into(), file_name),
                    )),
                    unusable: true,
                }
            }
        }
    }

    fn save<T: Serialize>(&self, path: &Path, version: u32, value: &T) -> Result<(), StorageError> {
        let text = toml::to_string(&Versioned { version, inner: value })?;
        let io_err = |source| StorageError::Io { path: path.to_owned(), source };
        fs::create_dir_all(&self.dir).map_err(io_err)?;
        if self.unread.borrow().contains(path) {
            copy_unread_file(path).map_err(|source| StorageError::Protected { path: path.to_owned(), source })?;
            self.unread.borrow_mut().remove(path);
        }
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

/// Reads a file, trying again for about a second while something else holds it.
fn read_patiently(path: &Path) -> io::Result<String> {
    let mut tries = 1;
    loop {
        match fs::read_to_string(path) {
            // It isn't there, or it isn't UTF-8: waiting doesn't change that.
            Err(e)
                if tries < READ_TRIES && !matches!(e.kind(), io::ErrorKind::NotFound | io::ErrorKind::InvalidData) =>
            {
                tries += 1;
                std::thread::sleep(READ_PAUSE);
            }
            result => return result,
        }
    }
}

/// The first `*.broken-N.toml` that's free.
fn broken_name(path: &Path) -> Option<PathBuf> {
    let stem = path.file_stem()?.to_string_lossy().into_owned();
    (1..1000).map(|n| path.with_file_name(format!("{stem}.broken-{n}.toml"))).find(|p| !p.exists())
}

fn keep_broken_file(path: &Path) -> Option<PathBuf> {
    broken_name(path).and_then(|target| fs::rename(path, &target).ok().map(|_| target))
}

/// Copies a file the app couldn't read, every byte of it, before it's replaced.
fn copy_unread_file(path: &Path) -> io::Result<()> {
    // Moved or deleted in the meantime: nothing to lose.
    if matches!(path.try_exists(), Ok(false)) {
        return Ok(());
    }
    let target = broken_name(path).ok_or_else(|| io::Error::other("no free name for a copy"))?;
    fs::copy(path, &target).map(|_| ()).inspect_err(|_| {
        // Not half a copy.
        let _ = fs::remove_file(&target);
    })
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
        assert!(text.starts_with("version = 3"), "{text}");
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

    /// The sample as Notepad's "UTF-16 LE" writes it.
    fn utf_16(text: &str) -> Vec<u8> {
        [0xFF, 0xFE].into_iter().chain(text.encode_utf16().flat_map(u16::to_le_bytes)).collect()
    }

    #[test]
    fn a_file_that_cant_be_read_is_copied_before_the_first_save() {
        let store = temp_store("unread");
        fs::create_dir_all(store.dir()).unwrap();
        let schedule = utf_16("version = 2\nactive = 0\n");
        let settings = b"language = \"\xff\xfe\"".to_vec();
        fs::write(store.schedule_path(), &schedule).unwrap();
        fs::write(store.settings_path(), &settings).unwrap();
        let loaded = store.load_semesters();
        assert!(loaded.unusable && loaded.warning.is_some());
        assert!(store.load_settings().unusable);
        // Nothing has touched it yet: it can still be repaired by hand, and reloaded.
        assert_eq!(fs::read(store.schedule_path()).unwrap(), schedule);

        store.save_semesters(&loaded.value).unwrap();
        store.save_settings(&Settings::default()).unwrap();
        assert_eq!(fs::read(store.dir().join("schedule.broken-1.toml")).unwrap(), schedule);
        assert_eq!(fs::read(store.dir().join("settings.broken-1.toml")).unwrap(), settings);
        // Once is enough.
        store.save_semesters(&loaded.value).unwrap();
        assert!(!store.dir().join("schedule.broken-2.toml").exists());
        assert!(!store.load_semesters().unusable);
        fs::remove_dir_all(store.dir()).unwrap();
    }

    #[test]
    fn nothing_is_saved_when_the_copy_fails() {
        let store = temp_store("no-copy");
        fs::create_dir_all(store.dir()).unwrap();
        let bytes = utf_16("version = 2\n");
        fs::write(store.schedule_path(), &bytes).unwrap();
        // Every name for a copy is taken.
        for n in 1..1000 {
            fs::write(store.dir().join(format!("schedule.broken-{n}.toml")), "").unwrap();
        }
        let loaded = store.load_semesters();
        for _ in 0..2 {
            assert!(matches!(store.save_semesters(&loaded.value), Err(StorageError::Protected { .. })));
            assert_eq!(fs::read(store.schedule_path()).unwrap(), bytes);
        }
        // The same when a broken file can't be renamed.
        fs::write(store.schedule_path(), "week = [oops").unwrap();
        let loaded = store.load_semesters();
        assert!(loaded.unusable && store.save_semesters(&loaded.value).is_err());
        assert_eq!(fs::read_to_string(store.schedule_path()).unwrap(), "week = [oops");
        // Repaired by hand and reloaded, it saves again.
        let repaired = "version = 2\nactive = 0\n\n[[semesters]]\nname = \"Fall\"\nweek = [\"Sun\"]\n";
        fs::write(store.schedule_path(), repaired).unwrap();
        let loaded = store.load_semesters();
        assert!(!loaded.unusable);
        store.save_semesters(&loaded.value).unwrap();
        fs::remove_dir_all(store.dir()).unwrap();
    }

    #[test]
    fn a_newer_file_says_so_and_version_2_does_not() {
        let store = temp_store("versions");
        fs::create_dir_all(store.dir()).unwrap();
        let file = |version: u32| {
            format!("version = {version}\nactive = 0\n\n[[semesters]]\nname = \"Fall\"\nweek = [\"Sun\"]\n")
        };
        for (version, warns) in [(2, false), (SCHEDULE_VERSION, false), (SCHEDULE_VERSION + 1, true)] {
            fs::write(store.schedule_path(), file(version)).unwrap();
            let loaded = store.load_semesters();
            assert_eq!(loaded.warning.is_some(), warns, "version {version}: {:?}", loaded.warning);
            assert_eq!(loaded.value.current().name, "Fall");
            assert!(!loaded.unusable);
        }
        fs::remove_dir_all(store.dir()).unwrap();
    }
}
