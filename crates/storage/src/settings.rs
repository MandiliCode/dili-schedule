use serde::{Deserialize, Serialize};

/// User preferences, saved in `settings.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// "en", "ar" or "id". `None` until chosen: the app then follows the system language.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    pub theme: ThemeMode,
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
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            language: None,
            theme: ThemeMode::System,
            time_format: TimeFormat::Auto,
            arabic_digits: false,
            onboarded: false,
            reminders: ReminderSettings::default(),
            close_to_tray: true,
            tray_tip_shown: false,
            fit_to_window: false,
            sidebar_width: 312,
            hidden_faded: true,
        }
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
    pub sound: ReminderSound,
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
            sound: ReminderSound::Default,
            snooze: 5,
            paused_on: None,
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

/// Windows' built-in notification sounds. The first four suit notifications, the rest loop as alarms.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ReminderSound {
    #[default]
    Default,
    Reminder,
    Chime,
    Silent,
    Alarm,
    Beacon,
    Pulse,
    Ring,
}

impl ReminderSound {
    pub const NOTIFICATION: [ReminderSound; 4] =
        [ReminderSound::Default, ReminderSound::Reminder, ReminderSound::Chime, ReminderSound::Silent];
    pub const ALARM: [ReminderSound; 4] =
        [ReminderSound::Alarm, ReminderSound::Beacon, ReminderSound::Pulse, ReminderSound::Ring];

    /// Whether this sound belongs to the alarm set.
    pub fn is_alarm(self) -> bool {
        Self::ALARM.contains(&self)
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
#[serde(rename_all = "lowercase")]
pub enum TimeFormat {
    /// The language's usual format (12-hour for English and Arabic, 24-hour for Indonesian).
    #[default]
    Auto,
    H12,
    H24,
}
