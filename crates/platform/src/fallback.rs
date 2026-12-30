//! Stand-ins for systems other than Windows, so the app builds and runs there for development.

use std::path::Path;

use crate::{OnActivated, Toast};

pub fn register_identity(_icon_png: &Path) -> Result<(), String> {
    Ok(())
}

/// Writes it to the terminal. `DILI_ANSWER=snooze` presses the first button whose argument starts
/// with that, a second later (or closes it, with `dismissed`), to try what the buttons do.
pub fn show_toast(toast: &Toast, on_activated: OnActivated) -> Result<(), String> {
    let sound = toast.sound.as_deref().unwrap_or("the app's own, or none");
    eprintln!("[notification] {}: {} (sound: {sound})", toast.title, toast.body);
    if let Ok(answer) = std::env::var("DILI_ANSWER") {
        let mut buttons = toast.actions.iter().filter_map(|a| a.argument.clone());
        let argument = buttons.find(|a| a.starts_with(&answer)).unwrap_or(answer);
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_secs(1));
            on_activated(argument);
        });
    }
    Ok(())
}

pub fn pick_sound_file(_title: &str) -> Option<std::path::PathBuf> {
    None
}

pub fn close_toast(tag: &str) {
    eprintln!("[notification closed] {tag}");
}

/// `DILI_BLOCK_NOTIFICATIONS=1` pretends, to try what the app does then.
pub fn notifications_blocked() -> bool {
    std::env::var_os("DILI_BLOCK_NOTIFICATIONS").is_some()
}

pub fn animations_enabled() -> bool {
    true
}

pub fn windows_accent_color() -> Option<(u8, u8, u8)> {
    None
}

pub fn high_contrast_enabled() -> bool {
    std::env::var_os("DILI_HIGH_CONTRAST").is_some()
}

pub fn transparency_enabled() -> bool {
    std::env::var_os("DILI_NO_TRANSPARENCY").is_none()
}

pub fn install_custom_titlebar(_hwnd: isize, _caption_height_logical: i32, _button_width_logical: i32) {}

pub fn apply_window_chrome(_hwnd: isize, _chrome: crate::WindowChrome) {}

pub fn is_window_maximized(_hwnd: isize) -> bool {
    false
}

pub fn toggle_window_maximized(_hwnd: isize) {}

pub fn minimize_window(_hwnd: isize) {}

pub fn maximize_button_hovered() -> bool {
    false
}

pub fn set_start_with_windows(_enabled: bool) -> Result<(), String> {
    Err("Starting with the system is only available on Windows".into())
}

pub fn repair_start_with_windows() -> Result<(), String> {
    Ok(())
}

pub fn starts_with_windows() -> bool {
    false
}

pub fn other_starts_with_windows() -> bool {
    false
}

pub struct Instance;

impl Instance {
    pub fn acquire() -> Option<Instance> {
        Some(Instance)
    }

    pub fn on_show_requested(&self, _show: impl Fn(bool) + Send + 'static) {}
}
