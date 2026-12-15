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
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            language: None,
            theme: ThemeMode::System,
            time_format: TimeFormat::Auto,
            arabic_digits: false,
            onboarded: false,
        }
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
