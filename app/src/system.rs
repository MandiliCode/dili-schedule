//! Small OS-specific helpers. Tray, notifications and autostart will move into
//! their own `platform` crate in v0.2.

use std::{io, path::Path};

use dili_storage::{ReminderSound, ThemeMode};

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

/// Font for each language, all bundled: Schibsted Grotesk for Latin text,
/// IBM Plex Sans Arabic for Arabic. (Times and codes use IBM Plex Mono, see `Theme.mono`.)
pub fn font_family(lang: &str) -> &'static str {
    match lang {
        "ar" => "IBM Plex Sans Arabic",
        _ => "Schibsted Grotesk",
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

/// The Windows sound for a reminder; `None` = silent.
pub fn sound_uri(sound: ReminderSound) -> Option<String> {
    let name = match sound {
        ReminderSound::Default => "Notification.Default",
        ReminderSound::Reminder => "Notification.Reminder",
        ReminderSound::Chime => "Notification.IM",
        ReminderSound::Silent => return None,
        ReminderSound::Alarm => "Notification.Looping.Alarm",
        ReminderSound::Beacon => "Notification.Looping.Alarm2",
        ReminderSound::Pulse => "Notification.Looping.Alarm5",
        ReminderSound::Ring => "Notification.Looping.Call",
    };
    Some(format!("ms-winsoundevent:{name}"))
}

/// Brings the window in front of other apps (when opened from the tray or a second launch).
#[cfg_attr(not(windows), allow(unused_variables))]
pub fn bring_to_front(window: &slint::Window) {
    #[cfg(windows)]
    {
        use slint::winit_030::WinitWindowAccessor;
        window.with_winit_window(|w| w.focus_window());
    }
}
