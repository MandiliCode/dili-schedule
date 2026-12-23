//! Stand-ins for systems other than Windows, so the app builds and runs there for development.

use std::path::Path;

use crate::{OnActivated, Toast};

pub fn register_identity(_icon_png: &Path) -> Result<(), String> {
    Ok(())
}

pub fn show_toast(toast: &Toast, _on_activated: OnActivated) -> Result<(), String> {
    eprintln!("[notification] {}: {}", toast.title, toast.body);
    Ok(())
}

pub fn pick_sound_file(_title: &str) -> Option<std::path::PathBuf> {
    None
}

pub fn notifications_blocked() -> bool {
    false
}

pub fn animations_enabled() -> bool {
    true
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

pub struct Instance;

impl Instance {
    pub fn acquire() -> Option<Instance> {
        Some(Instance)
    }

    pub fn on_show_requested(&self, _show: impl Fn() + Send + 'static) {}
}
