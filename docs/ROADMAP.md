# Dili Schedule roadmap

Rust + [Slint](https://slint.dev), for Windows 11. Each version is a milestone. (The course editor moved ahead of notifications, so it became v0.2.) Each one lists what to try on a real Windows 11 PC, because tray, notifications and Mica can't be tested in CI.

## M0 — Project setup ✅

- [x] Public repo, MIT license, README, this roadmap
- [x] Cargo workspace: `core`, `storage`, `i18n`, `app`
- [x] CI on every push: formatting, lints, tests, translation check, dependency audit (cargo-deny), screenshots, Windows `.exe` + portable zip

## M1 — v0.1: The timetable ✅

- [x] `core`: courses, meetings, times; now/next; clash detection; tests
- [x] `storage`: versioned `schedule.toml` / `settings.toml`, safe saving, broken files kept, portable mode
- [x] Week grid, live now-line, Now/Next card with countdown
- [x] Header with today's date and summary; course chips; course details in a popup (no layout shift)
- [x] Animations: staggered pop-in, hover lift, focus dimming, theme crossfade, sliding pickers
- [x] English / العربية (friendly Saudi tone) / Indonesia with full right-to-left layout; IBM Plex Sans Arabic for Arabic, Segoe UI Variable for Latin text; Arabic-Indic digits option
- [x] Light / Dark / follow Windows (title bar follows too)
- [x] **Welcome tour** for first-time users: language → look → study week & starting schedule → tips
- [x] Settings panel (always on the right): language, appearance, time format, study week, schedule file, replay the tour, About
- [x] Releases: per-user installer (Inno Setup), portable zip, checksums, drafted automatically from version tags

**Try on Windows:** first launch shows the tour; switch to Arabic and check the layout flips; switch dark/light and check the title bar follows; Settings → Open opens `schedule.toml` in Notepad; edit and Reload.

## M2 — v0.2: Course editor ✅

- [x] Add / edit / delete courses in the app, color picker, room and instructor
- [x] Forgiving time input (`830`, `1:30 PM`, Arabic digits)
- [x] Drag to move or resize class blocks; double-click to add; live clash warnings while editing
- [x] Undo (button and Ctrl+Z)
- [x] Several semesters + switcher; file format v2 with automatic upgrade

## M3 — v0.3: Notifications and alarms ✅

- [x] New `platform` crate (Windows code in one place, quiet stand-ins elsewhere)
- [x] Tray icon (tooltip = current/next class), close to tray, start with Windows, single instance
- [x] Windows notifications with buttons; app identity (AUMID `MandiliCode.DiliSchedule`) registered at startup, so the portable version works too
- [x] Default lead times + per-course override, several reminders per class
- [x] Style: Notification or Alarm (looping sound until dismissed), 8 sounds, snooze 5/10/15 min, pause for today
- [x] Notification-blocked warning, test button
- [ ] Later: reminders while the app is fully closed (Windows scheduled notifications). With the tray and start-with-Windows, the app is normally running anyway.

## M4 — v0.4: Calendar and exams

- [ ] Month and week calendar views
- [ ] Events: Quiz, Midterm, Final, Assignment, Holiday, Personal, linked to courses
- [ ] Several reminders per event (1 week, 1 day, 2 hours, custom); countdown chips on the main screen
- [ ] Holidays silence class reminders
- [ ] New `import` crate: `.ics` import/export (Google Calendar, Outlook)

## M5 — v0.5: Attendance and "Can I skip?"

- [ ] After each class: *"Were you there?"* notification with Attended / Absent / Cancelled
- [ ] Ignored questions become *Unconfirmed* (never counted as absent); catch-up list on next open
- [ ] Per-course limit (count or % of classes), lates (e.g. 3 lates = 1 absence), excused absences
- [ ] "Can I skip?" panel with warnings near the limit

## M6 — v0.6: Themes

- [ ] Theme files (`.toml` in a `themes` folder) and built-ins: Default, Mica, OLED Black, Paper, High Contrast, Retro Pixel (unlocked with the Konami code)
- [ ] Mica backdrop, Windows accent color
- [ ] Title bar blended into the app (same color as the background, or a custom title bar that keeps Windows 11 snap layouts)
- [ ] In-app theme editor, import/export

## M7 — v1.0: Extras and release

- [ ] Fun: daily pain meter 💀, weekend confetti, early-morning teasing lines, Konami code
- [ ] Gap finder, compact always-on-top mini window, global show/hide hotkey, keyboard navigation
- [ ] Export the week as a PNG wallpaper, print to PDF, Hijri date option
- [ ] Code signing (e.g. SignPath's free program for open-source projects), so SmartScreen stops warning
- [ ] In-app updates: check GitHub Releases (asked once, can be turned off), download the installer, verify its checksum, install and restart
- [ ] Full check on Windows 11, then release
