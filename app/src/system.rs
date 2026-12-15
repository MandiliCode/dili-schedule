//! Small OS-specific helpers. Tray, notifications and autostart will move into
//! their own `platform` crate in v0.2.

use std::{io, path::Path};

use dili_storage::ThemeMode;

/// Opens a text file for editing (Notepad on Windows, the default app elsewhere).
pub fn open_in_editor(path: &Path) -> io::Result<()> {
    #[cfg(windows)]
    {
        std::process::Command::new("notepad.exe").arg(path).spawn().map(|_| ())
    }
    #[cfg(not(windows))]
    {
        opener::open(path).map_err(io::Error::other)
    }
}

pub fn open_folder(path: &Path) -> io::Result<()> {
    opener::open(path).map_err(io::Error::other)
}

/// Font for each language: Windows 11's own font for Latin text, the bundled
/// IBM Plex Sans Arabic for Arabic.
pub fn font_family(lang: &str) -> &'static str {
    match lang {
        "ar" => "IBM Plex Sans Arabic",
        _ if cfg!(windows) => "Segoe UI Variable Text",
        _ => "",
    }
}

/// Makes the Windows title bar follow the app's light/dark choice.
#[cfg_attr(not(windows), allow(unused_variables))]
pub fn set_title_bar_theme(window: &slint::Window, mode: ThemeMode) {
    #[cfg(windows)]
    {
        use slint::winit_030::{WinitWindowAccessor, winit::window::Theme};
        let theme = match mode {
            ThemeMode::System => None,
            ThemeMode::Light => Some(Theme::Light),
            ThemeMode::Dark => Some(Theme::Dark),
        };
        window.with_winit_window(|w| w.set_theme(theme));
    }
}
