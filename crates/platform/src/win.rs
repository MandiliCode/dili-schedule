//! The Windows-only half. Built and checked by the Windows CI job.
//!
//! Notifications use the WinRT toast API; the app's identity and "start with
//! Windows" live in the current user's registry (no admin rights needed).

use std::{cell::RefCell, io, path::Path};

use windows::{
    Data::Xml::Dom::XmlDocument,
    Foundation::TypedEventHandler,
    UI::Notifications::{
        NotificationSetting, ToastActivatedEventArgs, ToastDismissedEventArgs, ToastNotification,
        ToastNotificationManager,
    },
    Win32::{
        Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, WAIT_OBJECT_0},
        System::Threading::{CreateEventW, CreateMutexW, INFINITE, SetEvent, WaitForSingleObject},
        UI::Shell::SetCurrentProcessExplicitAppUserModelID,
        UI::WindowsAndMessaging::{
            SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
        },
    },
    core::{BOOL, HSTRING, IInspectable, Interface, PCWSTR, Ref},
};
use winreg::{
    RegKey,
    enums::{HKEY_CURRENT_USER, KEY_READ, KEY_WRITE},
};

use crate::{APP_ID, OnActivated, Toast, autostart, toast_xml, toast_xml::decode_argument};

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_VALUE: &str = "Dili Schedule";
/// Task Manager's own switch for the entry, under the same name (see [`autostart::switched_off`]).
const APPROVED_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
/// All our notifications are in one group.
const GROUP: &str = "dili";
/// Signalled by a second copy of the app to bring this one forward.
const SHOW_EVENT: &str = r"Local\MandiliCode.DiliSchedule.Show";
/// Signalled right before `SHOW_EVENT` when the second copy was launched from a different `.exe`.
const SHOW_OTHER_EVENT: &str = r"Local\MandiliCode.DiliSchedule.ShowOther";
/// Holds the running copy's `.exe` path so a second launch can tell whether it's a different copy.
const INSTANCE_KEY: &str = r"Software\MandiliCode\DiliSchedule";
const RUNNING_EXE_VALUE: &str = "RunningExe";
/// Held while the app runs, so the installer can ask to close it first (Inno Setup's AppMutex).
const RUNNING_MUTEX: &str = "MandiliCode.DiliSchedule.Running";

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

thread_local! {
    // Windows only reports clicks on notifications whose objects are still alive.
    static RECENT: RefCell<Vec<ToastNotification>> = const { RefCell::new(Vec::new()) };
}

pub fn register_identity(icon_png: &Path) -> Result<(), String> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let (key, _) = hkcu.create_subkey(format!(r"Software\Classes\AppUserModelId\{APP_ID}")).map_err(err)?;
    key.set_value("DisplayName", &"Dili Schedule").map_err(err)?;
    key.set_value("IconUri", &icon_png.to_string_lossy().into_owned()).map_err(err)?;

    let id = HSTRING::from(APP_ID);
    // SAFETY: `id` is a valid NUL-terminated wide string that outlives the call.
    #[allow(unsafe_code)]
    unsafe {
        SetCurrentProcessExplicitAppUserModelID(PCWSTR(id.as_ptr())).map_err(err)?;
    }
    Ok(())
}

pub fn show_toast(toast: &Toast, on_activated: OnActivated) -> Result<(), String> {
    let xml = XmlDocument::new().map_err(err)?;
    xml.LoadXml(&HSTRING::from(toast_xml(toast))).map_err(err)?;
    let notification = ToastNotification::CreateToastNotification(&xml).map_err(err)?;
    if !toast.tag.is_empty() {
        notification.SetTag(&HSTRING::from(toast.tag.as_str())).map_err(err)?;
        notification.SetGroup(&HSTRING::from(GROUP)).map_err(err)?;
    }

    let on_dismissed = on_activated.clone();
    let handler = TypedEventHandler::new(move |_sender: Ref<ToastNotification>, args: Ref<IInspectable>| {
        if let Some(args) = args.as_ref()
            && let Ok(args) = args.cast::<ToastActivatedEventArgs>()
            && let Ok(argument) = args.Arguments()
        {
            on_activated(decode_argument(&argument.to_string_lossy()));
        }
        Ok(())
    });
    notification.Activated(&handler).map_err(err)?;
    // Closed without a click (Dismiss, swiped away, timed out): reported as "dismissed|<tag>",
    // so the app can stop an alarm sound it plays itself.
    let tag = toast.tag.clone();
    let dismissed =
        TypedEventHandler::new(move |_sender: Ref<ToastNotification>, _args: Ref<ToastDismissedEventArgs>| {
            on_dismissed(format!("{}{tag}", crate::DISMISSED));
            Ok(())
        });
    notification.Dismissed(&dismissed).map_err(err)?;

    ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(APP_ID))
        .map_err(err)?
        .Show(&notification)
        .map_err(err)?;

    RECENT.with(|recent| {
        let mut recent = recent.borrow_mut();
        recent.push(notification);
        if recent.len() > 16 {
            recent.remove(0);
        }
    });
    Ok(())
}

pub fn close_toast(tag: &str) {
    let (id, tag) = (HSTRING::from(APP_ID), HSTRING::from(tag));
    // From the screen.
    if let Ok(notifier) = ToastNotificationManager::CreateToastNotifierWithId(&id) {
        let shown = RECENT.with(|recent| recent.borrow().clone());
        for toast in shown.iter().filter(|toast| toast.Tag().is_ok_and(|t| t == tag)) {
            let _ = notifier.Hide(toast);
        }
    }
    // And from the notification centre, if it went there.
    if let Ok(history) = ToastNotificationManager::History() {
        let _ = history.RemoveGroupedTagWithId(&tag, &HSTRING::from(GROUP), &id);
    }
}

pub fn pick_sound_file(title: &str) -> Option<std::path::PathBuf> {
    rfd::FileDialog::new().set_title(title).add_filter("MP3 / WAV", &["mp3", "wav"]).pick_file()
}

pub fn notifications_blocked() -> bool {
    ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(APP_ID))
        .and_then(|notifier| notifier.Setting())
        .map(|setting| setting != NotificationSetting::Enabled)
        .unwrap_or(false)
}

/// Settings → Accessibility → Visual effects → "Animation effects". If Windows can't say, animations stay on.
pub fn animations_enabled() -> bool {
    let mut on = BOOL(1);
    // SAFETY: SPI_GETCLIENTAREAANIMATION writes one BOOL to the pointer, which lives for the whole call.
    #[allow(unsafe_code)]
    let result = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some(std::ptr::from_mut(&mut on).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    result.is_err() || on.as_bool()
}

pub fn set_start_with_windows(enabled: bool) -> Result<(), String> {
    let user = RegKey::predef(HKEY_CURRENT_USER);
    let (key, _) = user.create_subkey(RUN_KEY).map_err(err)?;
    if !enabled {
        return delete_run_value(&key);
    }
    write_run_entry(&key)?;
    // On means on: Task Manager's "off" goes. Without a value there, the entry counts.
    match user.open_subkey_with_flags(APPROVED_KEY, KEY_READ | KEY_WRITE) {
        Ok(approved) => delete_run_value(&approved),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(err(e)),
    }
}

fn write_run_entry(key: &RegKey) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(err)?;
    key.set_value(RUN_VALUE, &format!("\"{}\" --background", exe.display())).map_err(err)
}

fn delete_run_value(key: &RegKey) -> Result<(), String> {
    match key.delete_value(RUN_VALUE) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        other => other.map_err(err),
    }
}

/// The program Windows starts, if there's an entry.
fn run_entry() -> Option<String> {
    let key = RegKey::predef(HKEY_CURRENT_USER).open_subkey(RUN_KEY).ok()?;
    let command = key.get_value::<String, _>(RUN_VALUE).ok()?;
    Some(autostart::program(&command).to_owned())
}

fn is_this_app(program: &str) -> bool {
    std::env::current_exe().is_ok_and(|exe| autostart::same_path(program, &exe.display().to_string()))
}

fn startup_switched_off() -> bool {
    let key = RegKey::predef(HKEY_CURRENT_USER).open_subkey(APPROVED_KEY).ok();
    key.and_then(|k| k.get_raw_value(RUN_VALUE).ok()).is_some_and(|v| autostart::switched_off(&v.bytes))
}

pub fn starts_with_windows() -> bool {
    run_entry().is_some_and(|program| is_this_app(&program)) && !startup_switched_off()
}

pub fn other_starts_with_windows() -> bool {
    run_entry().is_some_and(|program| !is_this_app(&program)) && !startup_switched_off()
}

pub fn repair_start_with_windows() -> Result<(), String> {
    // Another copy that's still there (installed, beside a portable one) keeps its entry, and so
    // does one on a USB stick that isn't plugged in now.
    let is_gone = |program: &str| {
        let path = Path::new(program);
        !path.exists() && path.ancestors().last().is_some_and(Path::exists)
    };
    let moved = run_entry().is_some_and(|program| !is_this_app(&program) && is_gone(&program));
    if !moved {
        return Ok(());
    }
    let (key, _) = RegKey::predef(HKEY_CURRENT_USER).create_subkey(RUN_KEY).map_err(err)?;
    write_run_entry(&key)
}

fn write_running_exe() {
    if let Ok(exe) = std::env::current_exe()
        && let Ok((key, _)) = RegKey::predef(HKEY_CURRENT_USER).create_subkey(INSTANCE_KEY)
    {
        let _ = key.set_value(RUNNING_EXE_VALUE, &exe.display().to_string());
    }
}

fn is_different_from_running_exe() -> bool {
    let Ok(key) = RegKey::predef(HKEY_CURRENT_USER).open_subkey(INSTANCE_KEY) else { return false };
    let Ok(running) = key.get_value::<String, _>(RUNNING_EXE_VALUE) else { return false };
    !running.is_empty() && !is_this_app(&running)
}

pub struct Instance {
    /// Raw handle values (HANDLE isn't `Send`); kept open for the life of the app.
    show_event: Option<isize>,
    other_event: Option<isize>,
    _running: Option<isize>,
}

impl Instance {
    #[allow(unsafe_code)]
    pub fn acquire() -> Option<Instance> {
        let event_name = HSTRING::from(SHOW_EVENT);
        // SAFETY: the name is a valid NUL-terminated wide string that outlives the call;
        // GetLastError is read right after CreateEventW on the same thread.
        let event = unsafe { CreateEventW(None, false, false, PCWSTR(event_name.as_ptr())) };
        let existed = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
        let Ok(event) = event else {
            // Can't tell; run normally rather than refuse to start.
            return Some(Instance { show_event: None, other_event: None, _running: None });
        };
        if existed {
            if is_different_from_running_exe() {
                let other_name = HSTRING::from(SHOW_OTHER_EVENT);
                // SAFETY: valid NUL-terminated wide string; handle is closed right after signalling.
                if let Ok(other) = unsafe { CreateEventW(None, false, false, PCWSTR(other_name.as_ptr())) } {
                    unsafe {
                        let _ = SetEvent(other);
                        let _ = CloseHandle(other);
                    }
                }
            }
            // SAFETY: `event` is a handle this process just opened.
            unsafe {
                let _ = SetEvent(event);
                let _ = CloseHandle(event);
            }
            return None;
        }
        let other_name = HSTRING::from(SHOW_OTHER_EVENT);
        // SAFETY: as above.
        let other_event = unsafe { CreateEventW(None, false, false, PCWSTR(other_name.as_ptr())) }.ok();
        write_running_exe();
        let mutex_name = HSTRING::from(RUNNING_MUTEX);
        // SAFETY: as above.
        let running = unsafe { CreateMutexW(None, false, PCWSTR(mutex_name.as_ptr())) }.ok();
        Some(Instance {
            show_event: Some(event.0 as isize),
            other_event: other_event.map(|h| h.0 as isize),
            _running: running.map(|h| h.0 as isize),
        })
    }

    #[allow(unsafe_code)]
    pub fn on_show_requested(&self, show: impl Fn(bool) + Send + 'static) {
        let Some(event) = self.show_event else { return };
        let other_event = self.other_event;
        std::thread::spawn(move || {
            loop {
                // SAFETY: the event handles stay open for the whole life of the process.
                let result = unsafe { WaitForSingleObject(HANDLE(event as *mut _), INFINITE) };
                if result != WAIT_OBJECT_0 {
                    break;
                }
                let other = other_event
                    .is_some_and(|h| unsafe { WaitForSingleObject(HANDLE(h as *mut _), 0) } == WAIT_OBJECT_0);
                show(other);
            }
        });
    }
}
