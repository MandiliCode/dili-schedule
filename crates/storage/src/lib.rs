//! Where Dili Schedule keeps its files, and how it reads and writes them.
//!
//! * Installed: `%APPDATA%\Dili Schedule\` (or the OS equivalent).
//! * Portable: a file named `portable` (or `portable.txt`) next to the exe
//!   makes the app keep everything in a `data` folder beside it.
//!
//! Every file carries a `version` number so later releases can upgrade old files.
//! A file that can't be read is never overwritten: it is renamed to
//! `*.broken-N.toml` and the app starts with defaults, showing a warning.

#![forbid(unsafe_code)]

mod settings;

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use dili_core::Schedule;
use serde::{Deserialize, Serialize, de::DeserializeOwned};

pub use settings::{Settings, ThemeMode, TimeFormat};

/// File format version written by this build.
pub const FILE_VERSION: u32 = 1;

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
        self.load(&self.settings_path())
    }

    pub fn save_settings(&self, settings: &Settings) -> Result<(), StorageError> {
        self.save(&self.settings_path(), settings)
    }

    /// Loads the schedule. Problems inside it (like a class ending before it starts)
    /// are reported in `warning`; such classes are still loaded so nothing is lost.
    pub fn load_schedule(&self) -> Loaded<Schedule> {
        let mut loaded: Loaded<Schedule> = self.load(&self.schedule_path());
        let problems = loaded.value.validate();
        if !problems.is_empty() {
            let list: Vec<String> = problems.iter().map(ToString::to_string).collect();
            let text = format!("Problems in {SCHEDULE_FILE}:\n• {}", list.join("\n• "));
            loaded.warning = Some(match loaded.warning.take() {
                Some(w) => format!("{w}\n{text}"),
                None => text,
            });
        }
        loaded
    }

    pub fn save_schedule(&self, schedule: &Schedule) -> Result<(), StorageError> {
        self.save(&self.schedule_path(), schedule)
    }

    /// Whether a schedule file has ever been saved.
    pub fn has_schedule(&self) -> bool {
        self.schedule_path().is_file()
    }

    fn load<T: DeserializeOwned + Default>(&self, path: &Path) -> Loaded<T> {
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
        match parse::<T>(&text) {
            Ok((value, version)) => Loaded {
                value,
                warning: (version > FILE_VERSION).then(|| {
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

    fn save<T: Serialize>(&self, path: &Path, value: &T) -> Result<(), StorageError> {
        let text = toml::to_string_pretty(&Versioned { version: FILE_VERSION, inner: value })?;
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
    // Upgrades of older file versions go here, before decoding into `T`.
    let v: Versioned<T> = toml::from_str(text)?;
    Ok((v.inner, v.version))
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
    fn missing_files_give_defaults_without_warnings() {
        let store = temp_store("missing");
        let s = store.load_settings();
        assert!(s.warning.is_none());
        assert!(!s.value.onboarded);
        assert!(store.load_schedule().value.courses.is_empty());
    }

    #[test]
    fn round_trips_settings_and_schedule() {
        let store = temp_store("roundtrip");
        let settings = Settings { onboarded: true, theme: ThemeMode::Dark, ..Settings::default() };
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
        store.save_schedule(&schedule).unwrap();
        let text = fs::read_to_string(store.schedule_path()).unwrap();
        assert!(text.starts_with("version = 1"), "{text}");
        assert_eq!(store.load_schedule().value, schedule);
        fs::remove_dir_all(store.dir()).unwrap();
    }

    #[test]
    fn broken_file_is_kept_and_defaults_are_used() {
        let store = temp_store("broken");
        fs::create_dir_all(store.dir()).unwrap();
        fs::write(store.schedule_path(), "week = [oops").unwrap();
        let loaded = store.load_schedule();
        assert!(loaded.value.courses.is_empty());
        assert!(loaded.warning.unwrap().contains("schedule.broken-1.toml"));
        assert!(store.dir().join("schedule.broken-1.toml").is_file());
        assert!(!store.schedule_path().exists());
        fs::remove_dir_all(store.dir()).unwrap();
    }
}
