//! The Windows-only half. Built and checked by the Windows CI job.
//!
//! Notifications use the WinRT toast API; the app's identity and "start with
//! Windows" live in the current user's registry (no admin rights needed).

use std::{
    cell::RefCell,
    io,
    path::Path,
    sync::atomic::{AtomicBool, AtomicI32, Ordering},
};

use windows::{
    Data::Xml::Dom::XmlDocument,
    Foundation::TypedEventHandler,
    UI::{
        Notifications::{
            NotificationSetting, ToastActivatedEventArgs, ToastDismissedEventArgs, ToastNotification,
            ToastNotificationManager,
        },
        ViewManagement::{UIColorType, UISettings},
    },
    Win32::{
        Foundation::{
            CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HWND, LPARAM, LRESULT, POINT, RECT, WAIT_OBJECT_0,
            WPARAM,
        },
        Graphics::{
            Dwm::{
                DWM_SYSTEMBACKDROP_TYPE, DWM_WINDOW_CORNER_PREFERENCE, DWMSBT_MAINWINDOW, DWMSBT_NONE,
                DWMSBT_TABBEDWINDOW, DWMSBT_TRANSIENTWINDOW, DWMWA_SYSTEMBACKDROP_TYPE, DWMWA_USE_IMMERSIVE_DARK_MODE,
                DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND, DWMWCP_ROUND, DwmExtendFrameIntoClientArea,
                DwmSetWindowAttribute,
            },
            Gdi::ScreenToClient,
        },
        System::Threading::{CreateEventW, CreateMutexW, INFINITE, SetEvent, WaitForSingleObject},
        UI::{
            Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW, HIGHCONTRASTW_FLAGS},
            Controls::MARGINS,
            HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi},
            Shell::{DefSubclassProc, SetCurrentProcessExplicitAppUserModelID, SetWindowSubclass},
            WindowsAndMessaging::{
                GWL_STYLE, GetClientRect, GetWindowLongPtrW, GetWindowRect, HTBOTTOM, HTBOTTOMLEFT, HTBOTTOMRIGHT,
                HTCAPTION, HTCLIENT, HTLEFT, HTMAXBUTTON, HTRIGHT, HTTOP, HTTOPLEFT, HTTOPRIGHT, IsZoomed,
                NCCALCSIZE_PARAMS, SM_CXFRAME, SM_CXPADDEDBORDER, SM_CYFRAME, SPI_GETCLIENTAREAANIMATION,
                SPI_GETHIGHCONTRAST, SW_MAXIMIZE, SW_MINIMIZE, SW_RESTORE, SWP_FRAMECHANGED, SWP_NOACTIVATE,
                SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SetWindowLongPtrW,
                SetWindowPos, ShowWindow, SystemParametersInfoW, WM_MOUSEMOVE, WM_NCCALCSIZE, WM_NCHITTEST,
                WM_NCLBUTTONDOWN, WM_NCLBUTTONUP, WM_NCMOUSELEAVE, WM_NCMOUSEMOVE, WS_SYSMENU,
            },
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

/// Reads Windows' current accent colour via WinRT `UISettings`, falling back to the DWM registry value.
pub fn windows_accent_color() -> Option<(u8, u8, u8)> {
    if let Ok(settings) = UISettings::new()
        && let Ok(c) = settings.GetColorValue(UIColorType::Accent)
    {
        return Some((c.R, c.G, c.B));
    }
    let key = RegKey::predef(HKEY_CURRENT_USER).open_subkey(r"Software\Microsoft\Windows\DWM").ok()?;
    let abgr: u32 = key.get_value("AccentColor").ok()?;
    Some(((abgr & 0xFF) as u8, ((abgr >> 8) & 0xFF) as u8, ((abgr >> 16) & 0xFF) as u8))
}

/// True when Windows High Contrast mode is active.
pub fn high_contrast_enabled() -> bool {
    let mut hc = HIGHCONTRASTW { cbSize: std::mem::size_of::<HIGHCONTRASTW>() as u32, ..Default::default() };
    // SAFETY: `hc.cbSize` matches the struct size and `hc` lives for the duration of the call.
    #[allow(unsafe_code)]
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            hc.cbSize,
            Some(std::ptr::from_mut(&mut hc).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    ok.is_ok() && (hc.dwFlags & HCF_HIGHCONTRASTON) != HIGHCONTRASTW_FLAGS(0)
}

/// True when Windows Settings → Personalisation → Colours → "Transparency effects" is enabled.
pub fn transparency_enabled() -> bool {
    let Ok(key) =
        RegKey::predef(HKEY_CURRENT_USER).open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize")
    else {
        return true;
    };
    let val: Result<u32, _> = key.get_value("EnableTransparency");
    val.map(|v| v != 0).unwrap_or(true)
}

const TITLEBAR_SUBCLASS_ID: usize = 0xD111_0900;
static CAPTION_HEIGHT_LOGICAL: AtomicI32 = AtomicI32::new(34);
static BUTTON_WIDTH_LOGICAL: AtomicI32 = AtomicI32::new(46);
static MAX_BUTTON_HOVERED: AtomicBool = AtomicBool::new(false);

pub fn maximize_button_hovered() -> bool {
    MAX_BUTTON_HOVERED.load(Ordering::Relaxed)
}

#[allow(unsafe_code)]
unsafe extern "system" fn titlebar_subclass_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _uid: usize,
    _ref_data: usize,
) -> LRESULT {
    match msg {
        WM_NCCALCSIZE if wparam.0 != 0 => {
            // SAFETY: When `wparam != 0`, `lparam` points to a valid `NCCALCSIZE_PARAMS`.
            let params = unsafe { &mut *(lparam.0 as *mut NCCALCSIZE_PARAMS) };
            let orig_top = params.rgrc[0].top;
            let _ = unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) };
            let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96);
            if unsafe { IsZoomed(hwnd) }.as_bool() {
                let frame_y =
                    unsafe { GetSystemMetricsForDpi(SM_CYFRAME, dpi) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi) };
                params.rgrc[0].top = orig_top + frame_y;
            } else {
                params.rgrc[0].top = orig_top;
            }
            return LRESULT(0);
        }
        WM_NCHITTEST => {
            let default = unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) };
            let hit = default.0 as u32;
            if matches!(hit, HTLEFT | HTRIGHT | HTBOTTOM | HTBOTTOMLEFT | HTBOTTOMRIGHT | HTTOPLEFT | HTTOPRIGHT) {
                return default;
            }
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96);
            let zoomed = unsafe { IsZoomed(hwnd) }.as_bool();

            if !zoomed {
                let mut wr = RECT::default();
                if unsafe { GetWindowRect(hwnd, &mut wr) }.is_ok() {
                    let border_x = unsafe {
                        GetSystemMetricsForDpi(SM_CXFRAME, dpi) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi)
                    };
                    let border_y = unsafe {
                        GetSystemMetricsForDpi(SM_CYFRAME, dpi) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi)
                    };
                    if y < wr.top + border_y {
                        if x < wr.left + border_x {
                            return LRESULT(HTTOPLEFT as isize);
                        }
                        if x >= wr.right - border_x {
                            return LRESULT(HTTOPRIGHT as isize);
                        }
                        return LRESULT(HTTOP as isize);
                    }
                }
            }

            let mut pt = POINT { x, y };
            let mut cr = RECT::default();
            if unsafe { ScreenToClient(hwnd, &mut pt) }.as_bool() && unsafe { GetClientRect(hwnd, &mut cr) }.is_ok() {
                let cap_h = (CAPTION_HEIGHT_LOGICAL.load(Ordering::Relaxed) * dpi as i32 + 48) / 96;
                let btn_w = (BUTTON_WIDTH_LOGICAL.load(Ordering::Relaxed) * dpi as i32 + 48) / 96;
                if pt.y >= 0 && pt.y < cap_h {
                    let cw = cr.right - cr.left;
                    if pt.x >= cw - btn_w {
                        // Close button stays in Slint so close-to-tray & unsaved-changes prompts run cleanly.
                        return LRESULT(HTCLIENT as isize);
                    }
                    if pt.x >= cw - 2 * btn_w {
                        // Returning HTMAXBUTTON enables Windows 11 Snap Layouts on hover.
                        return LRESULT(HTMAXBUTTON as isize);
                    }
                    if pt.x >= cw - 3 * btn_w {
                        // Minimize button stays in Slint for consistent hover/press feel.
                        return LRESULT(HTCLIENT as isize);
                    }
                    return LRESULT(HTCAPTION as isize);
                }
            }
            return LRESULT(HTCLIENT as isize);
        }
        WM_NCMOUSEMOVE => {
            MAX_BUTTON_HOVERED.store(wparam.0 as u32 == HTMAXBUTTON, Ordering::Relaxed);
        }
        WM_MOUSEMOVE | WM_NCMOUSELEAVE => {
            MAX_BUTTON_HOVERED.store(false, Ordering::Relaxed);
        }
        WM_NCLBUTTONDOWN if wparam.0 as u32 == HTMAXBUTTON => {
            // Suppress DefWindowProc so Windows doesn't paint a legacy maximize glyph over Slint.
            return LRESULT(0);
        }
        WM_NCLBUTTONUP if wparam.0 as u32 == HTMAXBUTTON => {
            MAX_BUTTON_HOVERED.store(false, Ordering::Relaxed);
            toggle_window_maximized(hwnd.0 as isize);
            return LRESULT(0);
        }
        _ => {}
    }
    // SAFETY: Standard subclass forwarding to the next window procedure.
    unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
}

pub fn install_custom_titlebar(hwnd: isize, caption_height_logical: i32, button_width_logical: i32) {
    if hwnd == 0 {
        return;
    }
    CAPTION_HEIGHT_LOGICAL.store(caption_height_logical.max(24), Ordering::Relaxed);
    BUTTON_WIDTH_LOGICAL.store(button_width_logical.max(32), Ordering::Relaxed);
    let hwnd = HWND(hwnd as *mut _);
    // SAFETY: `hwnd` is a valid top-level window owned by this process; subclass ID is unique.
    // Removing `WS_SYSMENU` stops DWM from painting native caption glyphs behind our custom
    // title bar (especially visible when maximized or over transparent Mica/Acrylic backdrops)
    // while keeping `WS_CAPTION | WS_THICKFRAME | WS_MAXIMIZEBOX` for rounded corners, shadow,
    // edge resize, and Windows 11 Snap Layouts.
    #[allow(unsafe_code)]
    unsafe {
        let style = GetWindowLongPtrW(hwnd, GWL_STYLE);
        let new_style = style & !(WS_SYSMENU.0 as isize);
        if new_style != style {
            let _ = SetWindowLongPtrW(hwnd, GWL_STYLE, new_style);
        }
        let _ = SetWindowSubclass(hwnd, Some(titlebar_subclass_proc), TITLEBAR_SUBCLASS_ID, 0);
        let _ = SetWindowPos(
            hwnd,
            None,
            0,
            0,
            0,
            0,
            SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
}

pub fn apply_window_chrome(hwnd: isize, chrome: crate::WindowChrome) {
    if hwnd == 0 {
        return;
    }
    let hwnd = HWND(hwnd as *mut _);
    let dark = BOOL(i32::from(chrome.dark));
    let corners: DWM_WINDOW_CORNER_PREFERENCE = if chrome.sharp_corners { DWMWCP_DONOTROUND } else { DWMWCP_ROUND };
    let backdrop: DWM_SYSTEMBACKDROP_TYPE = match chrome.backdrop {
        crate::WindowBackdrop::None => DWMSBT_NONE,
        crate::WindowBackdrop::Mica => DWMSBT_MAINWINDOW,
        crate::WindowBackdrop::MicaAlt => DWMSBT_TABBEDWINDOW,
        crate::WindowBackdrop::Acrylic => DWMSBT_TRANSIENTWINDOW,
    };
    let margins = if chrome.backdrop != crate::WindowBackdrop::None {
        MARGINS { cxLeftWidth: -1, cxRightWidth: -1, cyTopHeight: -1, cyBottomHeight: -1 }
    } else {
        MARGINS { cxLeftWidth: 0, cxRightWidth: 0, cyTopHeight: 1, cyBottomHeight: 0 }
    };
    // SAFETY: All pointers reference stack values with matching sizes for their DWM attributes.
    #[allow(unsafe_code)]
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            std::ptr::from_ref(&dark).cast(),
            std::mem::size_of::<BOOL>() as u32,
        );
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            std::ptr::from_ref(&corners).cast(),
            std::mem::size_of::<DWM_WINDOW_CORNER_PREFERENCE>() as u32,
        );
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_SYSTEMBACKDROP_TYPE,
            std::ptr::from_ref(&backdrop).cast(),
            std::mem::size_of::<DWM_SYSTEMBACKDROP_TYPE>() as u32,
        );
        let _ = DwmExtendFrameIntoClientArea(hwnd, &margins);
    }
}

pub fn is_window_maximized(hwnd: isize) -> bool {
    if hwnd == 0 {
        return false;
    }
    // SAFETY: `hwnd` is a valid top-level window handle.
    #[allow(unsafe_code)]
    unsafe {
        IsZoomed(HWND(hwnd as *mut _)).as_bool()
    }
}

pub fn toggle_window_maximized(hwnd: isize) {
    if hwnd == 0 {
        return;
    }
    let cmd = if is_window_maximized(hwnd) { SW_RESTORE } else { SW_MAXIMIZE };
    // SAFETY: `hwnd` is a valid top-level window handle.
    #[allow(unsafe_code)]
    unsafe {
        let _ = ShowWindow(HWND(hwnd as *mut _), cmd);
    }
}

pub fn minimize_window(hwnd: isize) {
    if hwnd == 0 {
        return;
    }
    // SAFETY: `hwnd` is a valid top-level window handle.
    #[allow(unsafe_code)]
    unsafe {
        let _ = ShowWindow(HWND(hwnd as *mut _), SW_MINIMIZE);
    }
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
