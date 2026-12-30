//! Where Dili Schedule keeps its files, and how it reads and writes them.
//!
//! * Installed: `%APPDATA%\Dili Schedule\` (or the OS equivalent).
//! * Portable: a file named `portable` (or `portable.txt`) next to the exe
//!   makes the app keep everything in a `data` folder beside it.
//!
//! `schedule.toml` can also be edited by hand while the app runs: [`Store::outside_change`]
//! notices, [`Store::reload_semesters`] reads it, and a save keeps the other version as
//! `schedule.edited-N.toml` first. Once a day a copy goes to `schedule.backup.toml`.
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
//! * 4 (v0.8.0): attendance records and per-course limits.

#![forbid(unsafe_code)]

mod mistake;
mod settings;
mod themes;

use std::{
    cell::RefCell,
    collections::HashSet,
    fs,
    hash::{DefaultHasher, Hash, Hasher},
    io::{self, Write},
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

use dili_core::{Schedule, ScheduleError, Semesters};
use serde::{Deserialize, Serialize, de::DeserializeOwned};

pub use mistake::Mistake;
pub use settings::{
    AttendanceSettings, ReminderSettings, ReminderSound, ReminderStyle, Settings, ThemeMode, ThemeStyle, TimeFormat,
};
pub use themes::{CustomTheme, LoadedTheme, ThemeBase, ThemeTokens, slugify};

/// Format version of `schedule.toml` written by this build.
pub const SCHEDULE_VERSION: u32 = 4;
/// Format version of `settings.toml` written by this build.
pub const SETTINGS_VERSION: u32 = 1;

const APP_DIR_NAME: &str = "Dili Schedule";
const SCHEDULE_FILE: &str = "schedule.toml";
const SETTINGS_FILE: &str = "settings.toml";
const BACKUP_FILE: &str = "schedule.backup.toml";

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

/// Something the student should know about a file. The app puts it into words, in its language.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Notice {
    /// It couldn't be read (locked, or not UTF-8).
    Unreadable { path: PathBuf, error: String },
    /// Saved by a newer version of the app.
    Newer { file: String },
    /// It has a mistake in it, so the app started without it.
    StartedFresh {
        file: String,
        mistake: Mistake,
        /// What the old file is called now, if it could be renamed.
        kept: Option<String>,
        /// The daily copy, if there is one.
        backup: Option<String>,
    },
    /// Classes that can't be right; they're loaded anyway. With the semester's name when there
    /// are several.
    Problems { file: String, list: Vec<(Option<String>, ScheduleError)> },
}

/// Why a file wasn't loaded again. It's still where it was, untouched.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReloadError {
    Mistake(Mistake),
    Unreadable { path: PathBuf, error: String },
}

/// A loaded value, plus what the student should know about the file.
#[derive(Debug)]
pub struct Loaded<T> {
    pub value: T,
    pub notices: Vec<Notice>,
    /// There was a file, but it couldn't be used: `value` is only the default.
    pub unusable: bool,
}

/// Tells one state of a file from another without reading it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stamp {
    modified: Option<SystemTime>,
    len: u64,
}

impl Stamp {
    fn of(path: &Path) -> io::Result<Stamp> {
        fs::metadata(path).map(|m| Stamp { modified: m.modified().ok(), len: m.len() })
    }
}

/// The schedule file as the app last read or wrote it.
#[derive(Debug, Clone, Copy)]
struct Seen {
    stamp: Stamp,
    content: u64,
}

fn hash(bytes: &[u8]) -> u64 {
    let mut hasher = DefaultHasher::new();
    bytes.hash(&mut hasher);
    hasher.finish()
}

/// Why a file couldn't be loaded.
enum Trouble {
    Missing,
    Unreadable(io::Error),
    Mistake(Mistake),
}

/// The folder holding the app's files.
#[derive(Debug, Clone)]
pub struct Store {
    dir: PathBuf,
    portable: bool,
    /// Files that exist but couldn't be read or put aside. They hold something the app doesn't
    /// know about, so [`Store::save`] copies them first.
    unread: RefCell<HashSet<PathBuf>>,
    seen: RefCell<Option<Seen>>,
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
        Store { dir, portable, unread: RefCell::default(), seen: RefCell::default() }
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

    pub fn themes_dir(&self) -> PathBuf {
        self.dir.join("themes")
    }

    /// Loads every valid `.toml` theme from `<data-dir>/themes/`, sorted by display name.
    /// Broken or unreadable theme files are skipped without touching them.
    pub fn load_themes(&self) -> Vec<LoadedTheme> {
        let dir = self.themes_dir();
        let Ok(entries) = fs::read_dir(&dir) else { return Vec::new() };
        let mut out = Vec::new();
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()).is_none_or(|e| !e.eq_ignore_ascii_case("toml")) {
                continue;
            }
            let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else { continue };
            let Ok(text) = fs::read_to_string(&path) else { continue };
            let Ok(mut theme) = toml::from_str::<CustomTheme>(&text) else { continue };
            if theme.name.trim().is_empty() {
                theme.name = stem.to_owned();
            }
            out.push(LoadedTheme { slug: stem.to_owned(), theme });
        }
        out.sort_by(|a, b| a.theme.name.to_lowercase().cmp(&b.theme.name.to_lowercase()).then(a.slug.cmp(&b.slug)));
        out
    }

    /// Saves a custom theme atomically into `<data-dir>/themes/<slug>.toml`.
    pub fn save_theme(&self, slug: &str, theme: &CustomTheme) -> Result<String, StorageError> {
        let slug = slugify(slug);
        let dir = self.themes_dir();
        fs::create_dir_all(&dir).map_err(|source| StorageError::Io { path: dir.clone(), source })?;
        let path = dir.join(format!("{slug}.toml"));
        let body = toml::to_string_pretty(theme)?;
        write_safely(&path, body.as_bytes()).map_err(|source| StorageError::Io { path, source })?;
        Ok(slug)
    }

    /// Removes `<data-dir>/themes/<slug>.toml` if it exists.
    pub fn delete_theme(&self, slug: &str) -> Result<(), StorageError> {
        let slug = slugify(slug);
        let path = self.themes_dir().join(format!("{slug}.toml"));
        match fs::remove_file(&path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(source) => Err(StorageError::Io { path, source }),
        }
    }

    /// Lightweight fingerprint of `<data-dir>/themes/` so the app auto-reloads hand-edited themes.
    pub fn themes_stamp(&self) -> u64 {
        let dir = self.themes_dir();
        let Ok(entries) = fs::read_dir(&dir) else { return 0 };
        let mut items: Vec<(String, u64, Option<SystemTime>)> = entries
            .flatten()
            .filter_map(|e| {
                let path = e.path();
                if path.extension().and_then(|x| x.to_str()).is_none_or(|x| !x.eq_ignore_ascii_case("toml")) {
                    return None;
                }
                let name = path.file_name()?.to_string_lossy().into_owned();
                let meta = fs::metadata(&path).ok()?;
                Some((name, meta.len(), meta.modified().ok()))
            })
            .collect();
        items.sort_by(|a, b| a.0.cmp(&b.0));
        let mut hasher = DefaultHasher::new();
        items.hash(&mut hasher);
        hasher.finish()
    }

    pub fn load_settings(&self) -> Loaded<Settings> {
        self.load(&self.settings_path(), SETTINGS_VERSION, |text| {
            parse::<Settings>(text).map_err(|e| Mistake::new(text, &e))
        })
    }

    pub fn save_settings(&self, settings: &Settings) -> Result<(), StorageError> {
        self.save(&self.settings_path(), SETTINGS_VERSION, settings).map(|_| ())
    }

    /// Loads every semester, upgrading an old single-schedule file if needed.
    /// Problems inside (like a class ending before it starts) are reported in
    /// `notices`; such classes are still loaded so nothing is lost.
    pub fn load_semesters(&self) -> Loaded<Semesters> {
        self.checked(self.load(&self.schedule_path(), SCHEDULE_VERSION, |text| self.parse_and_keep(text)))
    }

    /// Reads the schedule again while the app runs. When that doesn't work, the file stays as it
    /// is, and so should what the app has.
    pub fn reload_semesters(&self) -> Result<Loaded<Semesters>, ReloadError> {
        let path = self.schedule_path();
        match self.read(&path, SCHEDULE_VERSION, |text| self.parse_and_keep(text)) {
            Ok(loaded) => Ok(self.checked(loaded)),
            Err(Trouble::Mistake(mistake)) => Err(ReloadError::Mistake(mistake)),
            Err(Trouble::Missing) => {
                let error = io::Error::from(io::ErrorKind::NotFound).to_string();
                Err(ReloadError::Unreadable { path, error })
            }
            Err(Trouble::Unreadable(e)) => Err(ReloadError::Unreadable { path, error: e.to_string() }),
        }
    }

    /// Someone else changed the schedule file since the app last read or wrote it. `None` too
    /// when it's gone, or can't be read just now.
    pub fn outside_change(&self) -> Option<Stamp> {
        self.changed_outside(&self.schedule_path()).ok().flatten()
    }

    fn changed_outside(&self, path: &Path) -> io::Result<Option<Stamp>> {
        let stamp = match Stamp::of(path) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            stamp => stamp?,
        };
        let seen = *self.seen.borrow();
        if seen.is_some_and(|s| s.stamp == stamp) {
            return Ok(None);
        }
        let content = hash(&fs::read(path)?);
        if seen.is_some_and(|s| s.content == content) {
            // Only touched, by a sync for example.
            *self.seen.borrow_mut() = Some(Seen { stamp, content });
            return Ok(None);
        }
        Ok(Some(stamp))
    }

    /// Copies the schedule file to `schedule.backup.toml`, once a day. An empty schedule never
    /// takes the place of a full one, and neither does a file someone else just changed.
    pub fn back_up(&self, semesters: &Semesters) -> io::Result<()> {
        let (path, backup) = (self.schedule_path(), self.dir.join(BACKUP_FILE));
        let written = fs::metadata(&backup).and_then(|m| m.modified()).ok();
        let written = written.and_then(|t| jiff::ZonedDateTime::try_from(t).ok()).map(|t| t.date());
        let done = written == Some(jiff::ZonedDateTime::now().date());
        if done || semesters.is_blank() || !path.is_file() || self.changed_outside(&path)?.is_some() {
            return Ok(());
        }
        write_safely(&backup, &fs::read(&path)?).map(|_| ())
    }

    fn parse_and_keep(&self, text: &str) -> Result<(Semesters, u32), Mistake> {
        let (semesters, version) = parse_semesters_versioned(text)?;
        if version < 2 {
            // Keep the original next to the upgraded file, in case anything looks wrong.
            let backup = self.dir.join("schedule.v1-backup.toml");
            if !backup.exists() {
                let _ = fs::copy(self.schedule_path(), backup);
            }
        }
        Ok((semesters, version))
    }

    fn checked(&self, mut loaded: Loaded<Semesters>) -> Loaded<Semesters> {
        loaded.value.repair();
        // Written by hand, events can be in any order.
        for semester in &mut loaded.value.semesters {
            semester.schedule.sort_events();
        }

        let several = loaded.value.semesters.len() > 1;
        let semesters = loaded.value.semesters.iter();
        let list: Vec<_> = semesters
            .flat_map(|s| s.schedule.validate().into_iter().map(move |p| (several.then(|| s.name.clone()), p)))
            .collect();
        if !list.is_empty() {
            loaded.notices.push(Notice::Problems { file: SCHEDULE_FILE.into(), list });
        }
        loaded
    }

    /// Saves the schedule. When someone else changed the file in the meantime, that version is
    /// kept first, and its new name returned; if it can't be kept, nothing is saved.
    pub fn save_semesters(&self, semesters: &Semesters) -> Result<Option<String>, StorageError> {
        let path = self.schedule_path();
        let protected = |source| StorageError::Protected { path: path.clone(), source };
        let kept = if !self.unread.borrow().contains(&path) && self.changed_outside(&path).map_err(protected)?.is_some()
        {
            keep_copy(&path, "edited").map_err(protected)?
        } else {
            None
        };
        let seen = self.save(&path, SCHEDULE_VERSION, semesters)?;
        *self.seen.borrow_mut() = Some(seen);
        Ok(kept.as_deref().map(file_name))
    }

    /// Whether a schedule file has ever been saved.
    pub fn has_schedule(&self) -> bool {
        self.schedule_path().is_file()
    }

    /// Reads a file at start: when it can't be used, the defaults, and the file is kept.
    fn load<T: Default>(
        &self,
        path: &Path,
        current_version: u32,
        parse: impl FnOnce(&str) -> Result<(T, u32), Mistake>,
    ) -> Loaded<T> {
        let notice = match self.read(path, current_version, parse) {
            Ok(loaded) => return loaded,
            Err(Trouble::Missing) => return Loaded { value: T::default(), notices: Vec::new(), unusable: false },
            Err(Trouble::Unreadable(e)) => {
                self.unread.borrow_mut().insert(path.to_owned());
                Notice::Unreadable { path: path.to_owned(), error: e.to_string() }
            }
            Err(Trouble::Mistake(mistake)) => {
                let kept = keep_broken_file(path);
                if kept.is_none() {
                    self.unread.borrow_mut().insert(path.to_owned());
                }
                let has_backup = path == self.schedule_path() && self.dir.join(BACKUP_FILE).is_file();
                Notice::StartedFresh {
                    file: file_name(path),
                    mistake,
                    kept: kept.as_deref().map(file_name),
                    backup: has_backup.then(|| BACKUP_FILE.to_owned()),
                }
            }
        };
        Loaded { value: T::default(), notices: vec![notice], unusable: true }
    }

    /// Reads a file and leaves it alone, whatever's in it.
    fn read<T>(
        &self,
        path: &Path,
        current_version: u32,
        parse: impl FnOnce(&str) -> Result<(T, u32), Mistake>,
    ) -> Result<Loaded<T>, Trouble> {
        // Before reading: a change in between is noticed the next time.
        let stamp = Stamp::of(path);
        let text = read_patiently(path)
            .map_err(|e| if e.kind() == io::ErrorKind::NotFound { Trouble::Missing } else { Trouble::Unreadable(e) })?;
        let (value, version) = parse(&text).map_err(Trouble::Mistake)?;
        self.unread.borrow_mut().remove(path);
        if path == self.schedule_path() {
            *self.seen.borrow_mut() = stamp.ok().map(|stamp| Seen { stamp, content: hash(text.as_bytes()) });
        }
        let newer = (version > current_version).then(|| Notice::Newer { file: file_name(path) });
        Ok(Loaded { value, notices: newer.into_iter().collect(), unusable: false })
    }

    fn save<T: Serialize>(&self, path: &Path, version: u32, value: &T) -> Result<Seen, StorageError> {
        let text = toml::to_string(&Versioned { version, inner: value })?;
        let io_err = |source| StorageError::Io { path: path.to_owned(), source };
        fs::create_dir_all(&self.dir).map_err(io_err)?;
        if self.unread.borrow().contains(path) {
            keep_copy(path, "broken").map_err(|source| StorageError::Protected { path: path.to_owned(), source })?;
            self.unread.borrow_mut().remove(path);
        }
        write_safely(path, text.as_bytes()).map_err(io_err)
    }
}

/// Writes a temporary file, then swaps it in, so a crash never leaves half a file. It's really
/// on the disk before the swap: otherwise a power cut could leave an empty one.
fn write_safely(path: &Path, bytes: &[u8]) -> io::Result<Seen> {
    let tmp = path.with_extension("toml.tmp");
    let mut file = fs::File::create(&tmp)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    drop(file);
    // The swap keeps the time it was written.
    let stamp = Stamp::of(&tmp)?;
    fs::rename(&tmp, path)?;
    Ok(Seen { stamp, content: hash(bytes) })
}

/// Parses a schedule from TOML text (for example the bundled sample).
pub fn parse_schedule(text: &str) -> Result<Schedule, toml::de::Error> {
    parse(text).map(|(s, _)| s)
}

/// Parses semesters (with plans and checklist) from TOML text, e.g. bundled test data.
pub fn parse_semesters(text: &str) -> Result<Semesters, Mistake> {
    let (mut semesters, _) = parse_semesters_versioned(text)?;
    semesters.repair();
    for semester in &mut semesters.semesters {
        semester.schedule.sort_events();
    }
    Ok(semesters)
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
fn parse_semesters_versioned(text: &str) -> Result<(Semesters, u32), Mistake> {
    #[derive(Deserialize)]
    struct VersionOnly {
        #[serde(default = "first_version")]
        version: u32,
    }
    let version = toml::from_str::<VersionOnly>(text).map_err(|e| Mistake::new(text, &e))?.version;
    let semesters =
        if version < 2 { parse(text).map(|(s, _)| Semesters::single(s)) } else { parse(text).map(|(s, _)| s) };
    match semesters {
        Ok(semesters) => Ok((semesters, version)),
        Err(e) => Err(Mistake::in_schedule(text, version, &e)),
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

/// The first `*.<what>-N.toml` that's free.
fn free_name(path: &Path, what: &str) -> Option<PathBuf> {
    let stem = path.file_stem()?.to_string_lossy().into_owned();
    (1..1000).map(|n| path.with_file_name(format!("{stem}.{what}-{n}.toml"))).find(|p| !p.exists())
}

fn keep_broken_file(path: &Path) -> Option<PathBuf> {
    free_name(path, "broken").and_then(|target| fs::rename(path, &target).ok().map(|_| target))
}

/// Copies a file with something in it the app doesn't know about, every byte of it, before it's
/// replaced.
fn keep_copy(path: &Path, what: &str) -> io::Result<Option<PathBuf>> {
    // Moved or deleted in the meantime: nothing to lose.
    if matches!(path.try_exists(), Ok(false)) {
        return Ok(None);
    }
    let target = free_name(path, what).ok_or_else(|| io::Error::other("no free name for a copy"))?;
    match fs::copy(path, &target) {
        Ok(_) => Ok(Some(target)),
        Err(e) => {
            // Not half a copy.
            let _ = fs::remove_file(&target);
            Err(e)
        }
    }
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
        assert!(s.notices.is_empty());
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
        assert!(text.starts_with(&format!("version = {SCHEDULE_VERSION}")), "{text}");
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
        assert!(loaded.notices.is_empty(), "{:?}", loaded.notices);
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
        assert!(loaded.notices.is_empty(), "{:?}", loaded.notices);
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
        let [Notice::StartedFresh { kept, backup, mistake, .. }] = &loaded.notices[..] else {
            panic!("{:?}", loaded.notices)
        };
        assert_eq!((kept.as_deref(), backup.as_deref()), (Some("schedule.broken-1.toml"), None));
        assert_eq!(mistake.line, Some((1, "week = [oops".into())));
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
        assert!(loaded.unusable && matches!(loaded.notices[..], [Notice::Unreadable { .. }]));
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
        for (version, warns) in [(2, false), (3, false), (SCHEDULE_VERSION, false), (SCHEDULE_VERSION + 1, true)] {
            fs::write(store.schedule_path(), file(version)).unwrap();
            let loaded = store.load_semesters();
            assert_eq!(!loaded.notices.is_empty(), warns, "version {version}: {:?}", loaded.notices);
            assert_eq!(loaded.value.current().name, "Fall");
            assert!(!loaded.unusable);
        }
        fs::remove_dir_all(store.dir()).unwrap();
    }

    #[test]
    fn attendance_round_trips_in_schedule_and_settings() {
        let store = temp_store("attendance-rt");
        let mut settings = Settings::default();
        settings.attendance.default_limit = dili_core::AttendanceLimit::Count { value: 5 };
        settings.attendance.lates_per_absence = 2;
        settings.attendance.ask_after_class = false;
        store.save_settings(&settings).unwrap();
        assert_eq!(store.load_settings().value.attendance, settings.attendance);

        let mut semesters = Semesters::default();
        let sched = &mut semesters.current_mut().schedule;
        sched.attendance_since = Some(jiff::civil::date(2026, 9, 1));
        sched.set_attendance(
            "CS 201",
            jiff::civil::date(2026, 9, 6),
            dili_core::TimeOfDay::new(8, 0).unwrap(),
            dili_core::AttendanceStatus::Late,
        );
        store.save_semesters(&semesters).unwrap();
        let loaded = store.load_semesters();
        assert!(loaded.notices.is_empty(), "{:?}", loaded.notices);
        assert_eq!(loaded.value, semesters);
        fs::remove_dir_all(store.dir()).unwrap();
    }

    /// Two semesters with a bit of everything in them; `end` is the end of the second one's class.
    fn full_file(end: &str) -> String {
        format!(
            r#"version = 3
active = 1

[[semesters]]
name = "Fall"
week = ["Sun"]

[[semesters]]
name = "Spring"
week = ["Sun", "Mon"]

[[semesters.courses]]
code = "A 1"
name = "Alpha"

[[semesters.courses.meetings]]
days = ["Sun"]
start = "08:00"
end = "{end}"

[[semesters.events]]
kind = "quiz"
course = "A 1"
date = "2027-01-03"

[[todos]]
text = "Coat"
due = "someday"
"#
        )
    }

    fn store_with(name: &str, text: &str) -> Store {
        let store = temp_store(name);
        fs::create_dir_all(store.dir()).unwrap();
        fs::write(store.schedule_path(), text).unwrap();
        store
    }

    #[test]
    fn a_mistake_is_found_on_its_line_and_changes_nothing() {
        let store = store_with("mistake", &full_file("09:00"));
        let good = store.load_semesters();
        assert!(good.notices.is_empty(), "{:?}", good.notices);
        let line = |text: &str| {
            fs::write(store.schedule_path(), text).unwrap();
            let Err(ReloadError::Mistake(mistake)) = store.reload_semesters() else { panic!("no mistake in {text}") };
            assert_eq!(fs::read_to_string(store.schedule_path()).unwrap(), text, "left alone");
            mistake.line.expect("a line")
        };
        assert_eq!(line(&full_file("25:50")), (19, "end = \"25:50\"".into()));
        assert_eq!(line(&full_file("09:00").replace("\"quiz\"", "\"quizz\"")), (22, "kind = \"quizz\"".into()));
        assert_eq!(line(&full_file("09:00").replace("2027-01-03", "2027-13-03")), (24, "date = \"2027-13-03\"".into()));
        assert_eq!(line(&full_file("09:00").replace("[\"Sun\", \"Mon\"]", "[\"Sun\", Mon]")).0, 10);
        assert_eq!(line(&full_file("09:00").replace("code = \"A 1\"\n", "")).0, 12);
        // An old file is read another way.
        let old = "version = 1\nweek = [\"Sun\"]\n\n[[courses]]\ncode = \"A\"\nname = \"A\"\n\n[[courses.meetings]]\ndays = [\"Sun\"]\nstart = \"25:00\"\nend = \"09:00\"\n";
        assert_eq!(line(old), (10, "start = \"25:00\"".into()));
        // What a power cut leaves: nothing at all.
        fs::write(store.schedule_path(), "").unwrap();
        assert!(matches!(store.reload_semesters(), Err(ReloadError::Mistake(Mistake { line: None, .. }))));
        fs::remove_file(store.schedule_path()).unwrap();
        assert!(matches!(store.reload_semesters(), Err(ReloadError::Unreadable { .. })));
        assert!(!store.dir().join("schedule.broken-1.toml").exists());
        // Notepad can write a mark in front.
        fs::write(store.schedule_path(), format!("\u{feff}{}", full_file("09:00"))).unwrap();
        assert_eq!(store.reload_semesters().unwrap().value, good.value);
        fs::remove_dir_all(store.dir()).unwrap();
    }

    #[test]
    fn changes_made_outside_are_noticed_and_kept() {
        let store = store_with("outside", &full_file("09:00"));
        let mut semesters = store.load_semesters().value;
        assert_eq!(store.outside_change(), None);
        assert_eq!(store.save_semesters(&semesters).unwrap(), None);
        assert_eq!(store.outside_change(), None, "its own save");

        // Edited by hand, then something changes in the app.
        let edited = full_file("09:30");
        fs::write(store.schedule_path(), &edited).unwrap();
        assert!(store.outside_change().is_some());
        semesters.todos.clear();
        assert_eq!(store.save_semesters(&semesters).unwrap().as_deref(), Some("schedule.edited-1.toml"));
        assert_eq!(fs::read_to_string(store.dir().join("schedule.edited-1.toml")).unwrap(), edited);
        assert_eq!(store.save_semesters(&semesters).unwrap(), None, "once");
        assert_eq!(store.reload_semesters().unwrap().value, semesters);

        // One with a mistake in it is kept as well.
        fs::write(store.schedule_path(), "week = [oops").unwrap();
        assert!(store.reload_semesters().is_err());
        assert!(store.outside_change().is_some());
        assert_eq!(store.save_semesters(&semesters).unwrap().as_deref(), Some("schedule.edited-2.toml"));

        // Written again with the same in it (a sync), or loaded: nothing to keep.
        let same = fs::read(store.schedule_path()).unwrap();
        std::thread::sleep(Duration::from_millis(20));
        fs::write(store.schedule_path(), same).unwrap();
        assert_eq!(store.outside_change(), None);
        fs::write(store.schedule_path(), &edited).unwrap();
        semesters = store.reload_semesters().unwrap().value;
        assert_eq!(store.outside_change(), None);
        assert_eq!(store.save_semesters(&semesters).unwrap(), None);

        // When it can't be kept, it isn't replaced.
        fs::write(store.schedule_path(), &edited).unwrap();
        for n in 1..1000 {
            fs::write(store.dir().join(format!("schedule.edited-{n}.toml")), "").unwrap();
        }
        assert!(matches!(store.save_semesters(&semesters), Err(StorageError::Protected { .. })));
        assert_eq!(fs::read_to_string(store.schedule_path()).unwrap(), edited);
        // Deleted: there's nothing to keep.
        fs::remove_file(store.schedule_path()).unwrap();
        assert_eq!(store.outside_change(), None);
        assert_eq!(store.save_semesters(&semesters).unwrap(), None);
        fs::remove_dir_all(store.dir()).unwrap();
    }

    #[test]
    fn a_backup_a_day() {
        let store = store_with("backup", &full_file("09:00"));
        let backup = store.dir().join("schedule.backup.toml");
        let mut semesters = store.load_semesters().value;
        store.back_up(&Semesters::default()).unwrap();
        assert!(!backup.exists(), "an empty schedule isn't worth a copy");
        store.back_up(&semesters).unwrap();
        assert_eq!(fs::read_to_string(&backup).unwrap(), full_file("09:00"));
        // Not again today.
        semesters.todos.clear();
        store.save_semesters(&semesters).unwrap();
        store.back_up(&semesters).unwrap();
        assert_eq!(fs::read_to_string(&backup).unwrap(), full_file("09:00"));
        // The next day.
        let yesterday = SystemTime::now() - Duration::from_secs(24 * 60 * 60);
        let age = || fs::File::options().write(true).open(&backup).unwrap().set_modified(yesterday).unwrap();
        age();
        store.back_up(&semesters).unwrap();
        assert_eq!(fs::read(&backup).unwrap(), fs::read(store.schedule_path()).unwrap());
        // A file that broke never gets there, and the message says where the copy is.
        age();
        fs::write(store.schedule_path(), "").unwrap();
        store.back_up(&semesters).unwrap();
        assert!(!fs::read(&backup).unwrap().is_empty());
        let loaded = store.load_semesters();
        let [Notice::StartedFresh { backup: Some(name), .. }] = &loaded.notices[..] else {
            panic!("{:?}", loaded.notices)
        };
        assert_eq!(name, "schedule.backup.toml");
        fs::remove_dir_all(store.dir()).unwrap();
    }

    #[test]
    fn custom_themes_save_load_dual_mode_and_delete() {
        let store = temp_store("custom-themes");
        assert!(store.load_themes().is_empty());
        let initial_stamp = store.themes_stamp();

        let matcha = CustomTheme {
            name: "Matcha Study!".into(),
            base: ThemeBase::Light,
            colors: ThemeTokens {
                bg: Some("#E8F0E5".into()),
                surface: Some("#F6FAF4".into()),
                text: Some("#173021".into()),
                accent: Some("#1B5E3A".into()),
                ..Default::default()
            },
            light: None,
            dark: None,
        };
        let slug = store.save_theme(&matcha.name, &matcha).unwrap();
        assert_eq!(slug, "matcha-study");
        assert_ne!(store.themes_stamp(), initial_stamp);

        // Dual-mode hand-edited theme in the themes folder.
        let dual_toml = r##"
name = "Paper Dual"
base = "light"

[light]
bg = "#FAFAFA"

[dark]
bg = "#101018"
"##;
        fs::write(store.themes_dir().join("paper-dual.toml"), dual_toml).unwrap();

        let loaded = store.load_themes();
        assert_eq!(loaded.len(), 2);
        let dual = loaded.iter().find(|t| t.slug == "paper-dual").expect("dual theme");
        assert!(!dual.theme.resolves_dark(false));
        assert!(dual.theme.resolves_dark(true));
        assert_eq!(dual.theme.tokens_for(false).bg.as_deref(), Some("#FAFAFA"));
        assert_eq!(dual.theme.tokens_for(true).bg.as_deref(), Some("#101018"));

        // Invalid TOML is skipped without breaking valid themes.
        fs::write(store.themes_dir().join("broken.toml"), "not = [valid").unwrap();
        assert_eq!(store.load_themes().len(), 2);

        store.delete_theme(&slug).unwrap();
        assert_eq!(store.load_themes().len(), 1);
        fs::remove_dir_all(store.dir()).unwrap();
    }
}
