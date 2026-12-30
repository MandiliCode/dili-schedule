use dili_core::{AttendanceConfig, AttendanceLimit};
use serde::{Deserialize, Serialize};

/// User preferences, saved in `settings.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// "en", "ar" or "id". `None` until chosen: the app then follows the system language.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    pub theme: ThemeMode,
    /// Built-in or custom visual theme (Paper & Ink, Mica, OLED Black, High Contrast, Retro Pixel, or Custom).
    pub theme_style: ThemeStyle,
    /// File stem inside `<data-dir>/themes/` when `theme_style == ThemeStyle::Custom`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub custom_theme: Option<String>,
    /// Use Windows' accent colour for interactive controls (keeps the vermilion "Now" line).
    pub use_windows_accent: bool,
    /// Mica / frosted glass transparency strength, 0–100 (default 60).
    pub mica_transparency: u8,
    /// Retro Pixel theme was permanently unlocked via the Konami code.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub retro_unlocked: bool,
    pub time_format: TimeFormat,
    /// Show ٠١٢٣ instead of 0123 when the language is Arabic.
    pub arabic_digits: bool,
    /// False until the welcome screens have been completed.
    pub onboarded: bool,
    pub reminders: ReminderSettings,
    /// Closing the window keeps the app running in the tray (so reminders still arrive).
    pub close_to_tray: bool,
    /// Whether the "still running in the tray" tip has been shown.
    pub tray_tip_shown: bool,
    /// Squeeze all hours into the window instead of scrolling (the pre-0.4 behaviour).
    pub fit_to_window: bool,
    /// Width of the side panel in pixels (260–420).
    pub sidebar_width: u16,
    /// Show hidden courses faded on the timetable (false: leave them out completely).
    pub hidden_faded: bool,
    /// Little sounds in the app itself: soft interaction sounds (pick up, put down, switches,
    /// toggles, save, delete, undo…) and the clash sound.
    pub sound_effects: bool,
    /// Their volume, 0–100 (separate from the reminders' volume).
    pub effects_volume: u8,
    /// A short note when a class starts or ends, and a burst after the last class of the day.
    pub class_moments: bool,
    /// The dev options were unlocked (tap the version number seven times).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub dev_unlocked: bool,
    /// The groups of the Settings left open ("look", "timetable"…). All folded at first.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub settings_open: Vec<String>,
    /// The tip about adding semester dates was shown and answered.
    pub dates_tip_done: bool,
    /// Reminders already sent for quizzes and exams still ahead, so restarting the app
    /// doesn't repeat them (see `dili_core::due_events`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub event_reminders_sent: Vec<String>,
    /// Attendance tracking preferences (default limit, lates ratio, post-class prompt).
    pub attendance: AttendanceSettings,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            language: None,
            theme: ThemeMode::System,
            theme_style: ThemeStyle::Default,
            custom_theme: None,
            use_windows_accent: false,
            mica_transparency: 60,
            retro_unlocked: false,
            time_format: TimeFormat::Auto,
            arabic_digits: false,
            onboarded: false,
            reminders: ReminderSettings::default(),
            close_to_tray: true,
            tray_tip_shown: false,
            fit_to_window: false,
            sidebar_width: 312,
            hidden_faded: true,
            sound_effects: true,
            effects_volume: 70,
            class_moments: true,
            dev_unlocked: false,
            settings_open: Vec::new(),
            dates_tip_done: false,
            event_reminders_sent: Vec::new(),
            attendance: AttendanceSettings::default(),
        }
    }
}

/// Attendance defaults and post-class prompt settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AttendanceSettings {
    /// Default limit for courses without their own override (25% by default).
    pub default_limit: AttendanceLimit,
    /// How many lates equal 1 absence (`0` = lates are only noted).
    pub lates_per_absence: u8,
    /// Send a quiet "Were you there?" Windows notification when a class ends.
    pub ask_after_class: bool,
}

impl Default for AttendanceSettings {
    fn default() -> Self {
        AttendanceSettings { default_limit: AttendanceLimit::default(), lates_per_absence: 3, ask_after_class: true }
    }
}

impl AttendanceSettings {
    pub fn config(&self) -> AttendanceConfig {
        AttendanceConfig { default_limit: self.default_limit, lates_per_absence: self.lates_per_absence }
    }
}

/// How and when to remind the student before class.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ReminderSettings {
    pub enabled: bool,
    /// Minutes before class, e.g. `[30, 10]` for two reminders. Courses can override this.
    pub before: Vec<u16>,
    pub style: ReminderStyle,
    /// The sound of a notification, and of an alarm (each style keeps its own choice).
    pub notification_sound: ReminderSound,
    pub alarm_sound: ReminderSound,
    /// The student's own MP3 or WAV files, for `ReminderSound::File`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notification_file: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub alarm_file: Option<String>,
    /// 0–100.
    pub volume: u8,
    /// Minutes the Snooze button waits.
    pub snooze: u16,
    /// Reminders are paused for this date ("2026-12-15"), set from the tray.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub paused_on: Option<String>,
}

impl Default for ReminderSettings {
    fn default() -> Self {
        ReminderSettings {
            enabled: true,
            before: vec![10],
            style: ReminderStyle::Notification,
            notification_sound: ReminderSound::Chime,
            alarm_sound: ReminderSound::Classic,
            notification_file: None,
            alarm_file: None,
            volume: 80,
            snooze: 5,
            paused_on: None,
        }
    }
}

impl ReminderSettings {
    /// The sound for the chosen style, and the file it uses (for `File`).
    pub fn sound(&self) -> (ReminderSound, Option<&str>) {
        match self.style {
            ReminderStyle::Notification => (self.notification_sound, self.notification_file.as_deref()),
            ReminderStyle::Alarm => (self.alarm_sound, self.alarm_file.as_deref()),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ReminderStyle {
    /// A normal Windows notification with a short sound.
    #[default]
    Notification,
    /// Stays on screen and rings until dismissed or snoozed.
    Alarm,
}

/// The sounds the app plays itself (made by the app, nothing to download), or the
/// student's own file. The first set suits notifications, the second loops as alarms.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ReminderSound {
    #[default]
    Chime,
    Pop,
    Bell,
    Marimba,
    Silent,
    Classic,
    Rising,
    Pulse,
    Bells,
    /// The student's own MP3 or WAV file.
    File,
}

impl ReminderSound {
    pub const NOTIFICATION: [ReminderSound; 6] = [
        ReminderSound::Chime,
        ReminderSound::Pop,
        ReminderSound::Bell,
        ReminderSound::Marimba,
        ReminderSound::Silent,
        ReminderSound::File,
    ];
    pub const ALARM: [ReminderSound; 5] = [
        ReminderSound::Classic,
        ReminderSound::Rising,
        ReminderSound::Pulse,
        ReminderSound::Bells,
        ReminderSound::File,
    ];

    /// Whether this sound belongs to the alarm set.
    pub fn is_alarm(self) -> bool {
        matches!(self, ReminderSound::Classic | ReminderSound::Rising | ReminderSound::Pulse | ReminderSound::Bells)
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeMode {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ThemeStyle {
    #[default]
    Default,
    Mica,
    Oled,
    HighContrast,
    Retro,
    Custom,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TimeFormat {
    /// The language's usual format (12-hour for English and Arabic, 24-hour for Indonesian).
    #[default]
    Auto,
    H12,
    H24,
}
