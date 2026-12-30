//! Custom theme files stored in `<data-dir>/themes/*.toml`.
//!
//! A theme created by the in-app editor stores a `name`, a `base` (`"light"` or `"dark"`),
//! and core colour overrides at the top level. Hand-edited `.toml` files can additionally
//! provide `[light]` and `[dark]` sub-tables for dual-mode themes and override any extra
//! surface, line, or text token.

use serde::{Deserialize, Serialize};

/// Whether a single-mode custom theme is designed around a light or dark base.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeBase {
    #[default]
    Light,
    Dark,
}

/// Optional hex colour overrides (`#RRGGBB` or `#RRGGBBAA`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ThemeTokens {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bg: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sidebar: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub surface: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub surface_2: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub divider: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub card_edge: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub track: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thumb: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub field: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text_2: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub muted: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub faint: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line_strong: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub col_line: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub today_col: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub accent: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub on_accent: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub now: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub now_text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub on_now: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub danger: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub toast_bg: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub toast_fg: Option<String>,
}

impl ThemeTokens {
    /// Returns a merged token set where non-`None` values in `other` override `self`.
    pub fn merged_with(&self, other: &ThemeTokens) -> ThemeTokens {
        macro_rules! pick {
            ($field:ident) => {
                other.$field.clone().or_else(|| self.$field.clone())
            };
        }
        ThemeTokens {
            bg: pick!(bg),
            sidebar: pick!(sidebar),
            surface: pick!(surface),
            surface_2: pick!(surface_2),
            divider: pick!(divider),
            card_edge: pick!(card_edge),
            track: pick!(track),
            thumb: pick!(thumb),
            field: pick!(field),
            text: pick!(text),
            text_2: pick!(text_2),
            muted: pick!(muted),
            faint: pick!(faint),
            line: pick!(line),
            line_strong: pick!(line_strong),
            col_line: pick!(col_line),
            today_col: pick!(today_col),
            accent: pick!(accent),
            on_accent: pick!(on_accent),
            now: pick!(now),
            now_text: pick!(now_text),
            on_now: pick!(on_now),
            danger: pick!(danger),
            toast_bg: pick!(toast_bg),
            toast_fg: pick!(toast_fg),
        }
    }
}

/// A custom `.toml` theme file in `<data-dir>/themes/`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct CustomTheme {
    pub name: String,
    pub base: ThemeBase,
    #[serde(flatten)]
    pub colors: ThemeTokens,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub light: Option<ThemeTokens>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dark: Option<ThemeTokens>,
}

impl CustomTheme {
    /// True when the theme defines explicit `[light]` and `[dark]` tables.
    pub fn is_dual_mode(&self) -> bool {
        self.light.is_some() && self.dark.is_some()
    }

    /// Whether this theme resolves as dark given the app's requested light/dark mode.
    pub fn resolves_dark(&self, system_or_mode_dark: bool) -> bool {
        if self.is_dual_mode() {
            system_or_mode_dark
        } else if self.dark.is_some() && self.light.is_none() {
            true
        } else if self.light.is_some() && self.dark.is_none() {
            false
        } else {
            self.base == ThemeBase::Dark
        }
    }

    /// Effective token overrides for the resolved light/dark side.
    pub fn tokens_for(&self, dark: bool) -> ThemeTokens {
        let side = if dark { self.dark.as_ref() } else { self.light.as_ref() };
        match side {
            Some(overrides) => self.colors.merged_with(overrides),
            None => self.colors.clone(),
        }
    }
}

/// A custom theme paired with its safe filename stem (`slug`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadedTheme {
    pub slug: String,
    pub theme: CustomTheme,
}

/// Turns any display name into a safe lowercase filename stem (Windows-safe).
pub fn slugify(name: &str) -> String {
    let mut out = String::new();
    let mut last_dash = false;
    for ch in name.trim().chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            last_dash = false;
        } else if !last_dash && !out.is_empty() && (ch.is_whitespace() || ch == '-' || ch == '_') {
            out.push('-');
            last_dash = true;
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    if out.is_empty() {
        return "custom-theme".into();
    }
    // Avoid Windows reserved device filenames.
    let upper = out.to_ascii_uppercase();
    if matches!(
        upper.as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    ) {
        out.push_str("-theme");
    }
    out
}
