//! Windows integration for Dili Schedule: notifications, app identity,
//! start with Windows, and "only one copy running".
//!
//! Every function has a do-nothing fallback on other systems, so the rest of
//! the app (and its tests) build and run anywhere.

#[cfg(any(windows, test))]
mod autostart;
mod toast_xml;
#[cfg(windows)]
mod win;

use std::{path::Path, sync::Arc};

pub use toast_xml::toast_xml;

/// The identity Windows uses to group the app's notifications, taskbar button and shortcuts.
/// The installer puts the same value on its Start menu shortcut.
pub const APP_ID: &str = "MandiliCode.DiliSchedule";

/// A button on a notification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Action {
    pub label: String,
    /// Passed back to the app when pressed. `None` makes it Windows' own Dismiss button.
    pub argument: Option<String>,
}

/// A Windows notification ("toast").
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Toast {
    /// Notifications with the same tag replace each other (e.g. two reminders for one class).
    pub tag: String,
    pub title: String,
    pub body: String,
    /// Passed back to the app when the notification itself is clicked.
    pub launch: String,
    /// Alarm: stays on screen and loops its sound until dismissed or snoozed.
    pub alarm: bool,
    /// A Windows sound like `ms-winsoundevent:Notification.Reminder`; `None` = silent.
    pub sound: Option<String>,
    pub actions: Vec<Action>,
}

/// Called with the `launch` or action argument when the user clicks a notification, and
/// with [`DISMISSED`] followed by the notification's tag when it closes without a click.
pub type OnActivated = Arc<dyn Fn(String) + Send + Sync>;

/// Start of the argument [`OnActivated`] gets when a notification is closed without a click.
pub const DISMISSED: &str = "dismissed|";

/// Asks for a sound file (MP3 or WAV) with Windows' Open dialog. `None` if cancelled
/// (always `None` on other systems).
pub fn pick_sound_file(title: &str) -> Option<std::path::PathBuf> {
    imp::pick_sound_file(title)
}

// The real thing on Windows; quiet stand-ins elsewhere (development and tests).
#[cfg(not(windows))]
mod fallback;
#[cfg(not(windows))]
use fallback as imp;
#[cfg(windows)]
use win as imp;

/// Registers the app's name and icon for notifications. Call once at startup.
pub fn register_identity(icon_png: &Path) -> Result<(), String> {
    imp::register_identity(icon_png)
}

/// Whether Windows wants animations (Settings → Accessibility → Visual effects →
/// "Animation effects"). Always true on other systems.
pub fn animations_enabled() -> bool {
    imp::animations_enabled()
}

/// Shows a notification. Clicks are reported to `on_activated` (on a background thread).
pub fn show_toast(toast: &Toast, on_activated: OnActivated) -> Result<(), String> {
    imp::show_toast(toast, on_activated)
}

/// Closes the notification with this tag, as Dismiss would.
pub fn close_toast(tag: &str) {
    imp::close_toast(tag);
}

/// True when Windows is set to block this app's notifications.
pub fn notifications_blocked() -> bool {
    imp::notifications_blocked()
}

/// Starts the app (in the tray) when the user signs in to Windows.
pub fn set_start_with_windows(enabled: bool) -> Result<(), String> {
    imp::set_start_with_windows(enabled)
}

/// After the app was moved, its startup entry still points to the old place: corrects it. It
/// never switches anything on.
pub fn repair_start_with_windows() -> Result<(), String> {
    imp::repair_start_with_windows()
}

/// Whether Windows really starts this copy of the app: the entry is there, points to it, and
/// isn't switched off in Task Manager.
pub fn starts_with_windows() -> bool {
    imp::starts_with_windows()
}

/// Whether another copy of Dili Schedule on disk currently owns the "Start with Windows" entry
/// (and isn't switched off in Task Manager).
pub fn other_starts_with_windows() -> bool {
    imp::other_starts_with_windows()
}

/// Keeps the app to one running copy. Starting it again shows the running copy instead.
pub struct SingleInstance(imp::Instance);

impl SingleInstance {
    /// `None` when another copy is already running; that copy has been asked to show its window.
    pub fn acquire() -> Option<SingleInstance> {
        imp::Instance::acquire().map(SingleInstance)
    }

    /// Calls `show(other_copy)` (on a background thread) whenever another copy asks this one to
    /// come forward; `other_copy` is true when that second launch came from a different `.exe`.
    pub fn on_show_requested(&self, show: impl Fn(bool) + Send + 'static) {
        self.0.on_show_requested(show);
    }
}
