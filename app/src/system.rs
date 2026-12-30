//! Small OS-specific helpers. Tray, notifications, DWM chrome and autostart live in
//! `dili-platform`.

use std::{io, path::Path};

use dili_platform::WindowChrome;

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

/// Font for each language, all bundled: Schibsted Grotesk for Latin text (or Pixelify Sans in
/// Retro Pixel mode), and IBM Plex Sans Arabic for Arabic (always kept so Arabic letters join).
pub fn font_family_for(lang: &str, retro: bool) -> &'static str {
    match lang {
        "ar" => "IBM Plex Sans Arabic",
        _ if retro => "Pixelify Sans",
        _ => "Schibsted Grotesk",
    }
}

/// Monospace / numeric font (`Pixelify Sans` in Retro Pixel mode for crisp pixel numerals).
pub fn mono_font(retro: bool) -> &'static str {
    if retro { "Pixelify Sans" } else { "IBM Plex Mono" }
}

/// Returns the native Win32 `HWND` for a Slint window, if backed by winit on Windows.
#[cfg_attr(not(windows), allow(unused_variables))]
pub fn window_hwnd(window: &slint::Window) -> Option<isize> {
    #[cfg(windows)]
    {
        use slint::winit_030::{
            WinitWindowAccessor,
            winit::raw_window_handle::{HasWindowHandle, RawWindowHandle},
        };
        let mut hwnd = None;
        let _ = window.with_winit_window(|w| {
            if let Ok(handle) = w.window_handle()
                && let RawWindowHandle::Win32(h) = handle.as_raw()
            {
                hwnd = Some(h.hwnd.get());
            }
        });
        hwnd
    }
    #[cfg(not(windows))]
    {
        None
    }
}

/// Installs the Win32 custom title bar subclass (blended 34 px caption, 46 px caption buttons).
#[cfg_attr(not(windows), allow(unused_variables))]
pub fn install_custom_titlebar(window: &slint::Window) {
    #[cfg(windows)]
    if let Some(hwnd) = window_hwnd(window) {
        dili_platform::install_custom_titlebar(hwnd, 34, 46);
    }
}

/// Applies Windows 11 DWM chrome (dark mode, Mica backdrop, rounded vs sharp corners).
#[cfg_attr(not(windows), allow(unused_variables))]
pub fn apply_window_chrome(window: &slint::Window, chrome: WindowChrome) {
    #[cfg(windows)]
    {
        use slint::winit_030::{WinitWindowAccessor, winit::window::Theme};
        let theme = if chrome.dark { Some(Theme::Dark) } else { Some(Theme::Light) };
        let _ = window.with_winit_window(|w| w.set_theme(theme));
        if let Some(hwnd) = window_hwnd(window) {
            dili_platform::apply_window_chrome(hwnd, chrome);
        }
    }
}

#[cfg_attr(not(windows), allow(unused_variables))]
pub fn is_maximized(window: &slint::Window) -> bool {
    #[cfg(windows)]
    {
        window_hwnd(window).is_some_and(dili_platform::is_window_maximized)
    }
    #[cfg(not(windows))]
    {
        window.is_maximized()
    }
}

#[cfg_attr(not(windows), allow(unused_variables))]
pub fn toggle_maximized(window: &slint::Window) {
    #[cfg(windows)]
    if let Some(hwnd) = window_hwnd(window) {
        dili_platform::toggle_window_maximized(hwnd);
        return;
    }
    window.set_maximized(!window.is_maximized());
}

#[cfg_attr(not(windows), allow(unused_variables))]
pub fn minimize(window: &slint::Window) {
    #[cfg(windows)]
    if let Some(hwnd) = window_hwnd(window) {
        dili_platform::minimize_window(hwnd);
        return;
    }
    window.set_minimized(true);
}

/// Windows' own sound for a reminder, used when the app can't play its own
/// (no speakers, or the chosen file won't play).
pub fn sound_uri(alarm: bool) -> Option<String> {
    let name = if alarm { "Notification.Looping.Alarm" } else { "Notification.Reminder" };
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
