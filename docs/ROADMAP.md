# Dili Schedule roadmap

Rust + [Slint](https://slint.dev), for Windows 11. Each version is a milestone. (The course editor moved ahead of notifications, so it became v0.2.) Each one lists what to try on a real Windows 11 PC, because tray, notifications and Mica can't be tested in CI. Version numbers are the plan, not a promise.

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

## M4 — v0.4: Redesign and layout refresh ✅

A new "paper & ink" look and a new layout, shipped together.

- [x] New look: creamy light mode and near-black dark mode, ink buttons instead of purple, flat class blocks, Schibsted Grotesk + IBM Plex Mono (IBM Plex Sans Arabic stays for Arabic), new app icon
- [x] Sidebar (left of the timetable in English, right of it in Arabic): Week/Day switch, Now card, course list with total units, Add course
- [x] Hide a course for a while, with a reason; it stays greyed out in the list and skips the timetable, reminders and the Now card
- [x] Narrow navigation bar on the right edge: Schedule, Undo, Settings (new sections appear only when they ship)
- [x] Timetable scrolls by default and opens at the current time; "Fit to window" option in Settings
- [x] Day view: one day with wide blocks, ‹ › to move between days, W / D shortcuts, its own sidebar (day strip + today's classes); switches on by itself in narrow windows
- [x] Now pill on the hour axis, today's date in an ink block, finished classes fade
- [x] Restyled popup, editor, toasts, Settings and welcome tour

**Try on Windows:** the new fonts and icon (taskbar, tray, installer), Arabic layout order, narrow window → Day view, scrolling to now, hiding a course.

## v0.4.1: Easier editing ✅

- [x] Time picker (number blocks with + / −, AM/PM, typing), credit hours − / +, reminder chips
- [x] Double-click a class to edit it, with that class time highlighted
- [x] Names in other languages (optional)
- [x] Resizable sidebar (260–420 px, remembered)
- [x] Hidden courses shown faded (setting to remove them completely)
- [x] Day view covers seven days (weekends reachable); Arabic wording "الساعات"; Arabic messages laid out right to left

Guiding rule from here on: easy configuration over typing.

## v0.4.2: Polish and smooth motion ✅

- [x] A single tap waits a moment before opening the popup, so a double-click only opens the editor
- [x] Double-clicked class time "beats" twice in the editor instead of a static highlight
- [x] Animations: the day strip's selection slides, Day view classes slide in when changing day, Week ↔ Day crossfade, class times and reminder chips slide in and out
- [x] A short, silly loading card when changing the language (Settings and the welcome tour)
- [x] Follows Windows' "Animation effects" setting (quick fades only when it's off)
- [x] Fixes: "Show again" opened the Hide dialog; Hide link alignment; Week and Day tables equally wide; Day view arrows never move; total hours right under the course list; names in other languages folded

Guiding rule from here on: smooth animations everywhere (subtle, mirrored for Arabic, following Windows' setting).

## M5 — v0.5: Polish, look and feel, week tweaks

Split into two releases, so each part can be tried on its own.

### v0.5.0: Polish ✅
- [x] Day view strip: the chosen day fades in and out when it isn't normally in the strip (e.g. Saturday)
- [x] The course popup opens sooner after a tap (double-click still opens only the editor)
- [x] "Are you sure?" before deleting a semester or replacing / clearing the schedule from the welcome tour
- [x] A new course's class times drop onto the timetable after saving
- [x] Welcome tour: "who's using this?" (Male / Female / Something else) for the silly lines only, never saved
- [x] Course code as two boxes: letters (up to 4, capitals, any language) and digits (up to 3); older codes still load
- [x] Time picker: the mouse wheel changes the number
- [x] Keys: A / D change the day like the arrow keys; Tab switches Week / Day
- [x] Saving a course with 0 credit hours asks first, with a silly line

### v0.5.1: Look and feel, week tweaks ✅
- [x] Brighter default colours, and any colour from a hue ring (always readable)
- [x] Optional emoji per course (100 bundled Fluent Emoji images, picker in the editor)
- [x] A small tilt when picking up a class, and a lean while moving it between days
- [x] Cancel a class for the current week only (faded with a "Cancelled" badge, skipped by reminders and the Now card, undo)
- [x] Clash warning: red outline while dragging over another class, "Keep both / Undo" toast after a drop or save (the sound came in v0.6)
- [x] Friendly notes in the editor: a colour another course already wears, more than 21 credit hours
- [x] Credit hours start at 0; welcome tour's ♂ / ♀ symbols and phrases that move on with every tap

## M6 — v0.6: Sounds and fun ✅

- [x] Custom sounds for reminders and alarms (built-in or your own MP3/WAV), volume, preview; alarms loop until dismissed
- [x] Clash sound (once per drop or save, with an off switch)
- [x] Short class started / ended moments with silly phrases, confetti after the last class (off switch, follows Windows' animation setting)
- [x] Emoji animations: wiggle on hover, hop when the class starts, a reaction after a few quick taps in the details
- [x] Springy, reactive motion everywhere: dragging tilts with the hand's speed and wobbles into place, buttons and chips press in, popups and panels settle with a soft bounce
- [x] The side panel folds away smoothly on narrow windows; the course list rolls up
- [x] Class block redesign: the layout adapts to the block's size, with a status corner (time left, cancelled, done, hidden, clash)
- [x] Editor: click outside to close (asks first when something changed), a comment for courses over 3 credit hours
- [x] The cancel message names the day when the course has other classes that week

### v0.6.1: polish after trying v0.6.0

- [x] Springs follow the screen's refresh rate
- [x] Smooth, whole-pixel hover lift (no text jumping)
- [x] Day view: fixed-width time column
- [x] Fresh phrasing every time a message comes up (never the same twice in a row)
- [x] Editor: one slot for friendly comments (newest wins), new late-night comment
- [x] Undo skips a run of clashing changes (a class of the same course counts too); "Keep both" ends the run

### v0.6.2: class blocks and interaction sounds

- [x] Class blocks: code and name on one line (the name spills onto the next line on taller blocks), teacher on its own line, "time · room"
- [x] Interaction sounds (pick up, put down, switches, popups, save, delete, undo) with their own volume

## M7 — v0.7: Calendar, plans and checklist

### v0.7.0: calendar and dates
- [x] Semester start and end dates (optional), date picker
- [x] Calendar: a month view that opens any week or day in the timetable; Quiz, Midterm, Final and Holiday, with their own reminders
- [x] Quizzes and exams in the timetable, countdown to the next one, days off without classes or reminders
- [x] Classes that run past midnight
- [x] Messages whose border shows how long they stay; louder comments for very big courses
- [x] Assignments and custom events (name, colour, emoji); events can be named and aren't planned in the past
- [x] Dev options with a test mode that works on a copy (each new feature adds its own test there)
- [x] Class card with two buttons and "More options", the same menu on right-click (classes, course list, events)
- [x] Settings in foldable groups that remember what was left open

### v0.7.1: plans, checklist and online classes
- [x] Plans: hollow, dashed blocks for things other than classes (study, gym, work, outings), weekly or on chosen dates, with templates; they count like classes
- [x] Weekend columns that appear only when there's a plan, behind a dashed line
- [x] Overlapping classes and plans side by side
- [x] Checklist in the side panel and on its own page: deadlines, assignments (also on the calendar), "before next class", every week; Done and Snooze on its reminders
- [x] Online courses and classes (this week or every week) with links per course or per class time, and Join on the card, the Now card and the reminder

### v0.7.2: files and reminders
- [x] Edits to `schedule.toml` load by themselves, a mistake in it never empties the app, a daily backup, `crash.log`
- [x] Reminders that behave when paused, snoozed, blocked or late; "Stop the alarm" in the tray menu

### v0.7.3: clicks, keys and Undo
- [x] "Save your changes?" on Esc and on a click outside, for courses, events and plans
- [x] Undo per semester, with a message that says what it did
- [x] Clicks that don't get swallowed or land twice, and a keyboard that never gets stuck

### v0.7.4: semester rules and polish
- [x] Required, non-overlapping semester dates; current semester chosen by date (Now card, countdown, class moments and reminders stay on it even when peeking at another term); semester break card
- [x] "Dropped" courses stop exam and assignment reminders ("Classes finished" keeps them)
- [x] Quit from the tray asks about unsaved changes; scroll hints in low windows and lists; 60 % finished-class fade; 4-digit course codes

Later: `.ics` import and export

## M8 — v0.8: Attendance and "Can I skip?" ✅

- [x] After each class: *"Were you there?"* notification with Attended / Absent / Cancelled
- [x] Ignored questions become *Unconfirmed* (never counted as absent); catch-up list on next open
- [x] Per-course limit (count or % of classes), lates, excused absences; absences left shown in the course list

### v0.8.1: timetable, drag, checklist & everyday polish ✅
- [x] Floating "Now" pill (↑ / ↓) when scrolled away, drag auto-scroll / wheel / `Esc` cancel, narrow-block and holiday-chip fixes
- [x] Sidebar `+` quick-add checklist box, keyboard Redo (`Ctrl+Y` / `Ctrl+Shift+Z`), calendar & checklist fixes
- [x] Two-copy warning banner and "Another copy starts with Windows" hint, Indonesian SVG path fix, Arabic chip & day ordering fixes

## M9 — v0.9: Themes

### v0.9.0: Themes, custom title bar & contrast/layout polish ✅
- [x] Theme files and built-ins: Default (Paper & Ink), Mica (Windows 11 DWM backdrop), OLED Black, High Contrast (auto-follows Windows High Contrast), Retro Pixel (Konami code + Pixelify Sans)
- [x] Windows accent colour (opt-in), live right-side Theme Editor drawer (`<data-dir>/themes/*.toml` with live preview and contrast helper)
- [x] Clean blended Windows 11 custom title bar (Snap Layouts, native drag/resize) and Floating Sidebar Card layout
- [x] Layout, contrast (≥ 4.5:1 light mode) and worst-case wrapping fixes, plus UI global/component refactor

### v0.9.1: Motion & interaction polish
- [ ] Smooth transitions and hover-lift pixel rounding at 125 % DPI
- [ ] Truncated-name hover tooltips and instant typing in the time picker

## M10 — v1.0: Extras and release

- [ ] Fun pack: daily pain meter 💀, weekend confetti, early-morning teasing lines
- [ ] Gap finder (free-time boxes, time in class, longest break, "tomorrow starts at…")
- [ ] Mini window, global show/hide hotkey, keyboard navigation
- [ ] Export the week as PNG, print to PDF, Hijri date option
- [ ] Code signing (e.g. SignPath for open-source projects), so SmartScreen stops warning
- [ ] In-app updates (opt-in): check GitHub Releases, verify the checksum, install and restart
- [ ] Reminders while the app is fully closed (scheduled notifications)

## Later — Android

- [ ] Phone layout built on the Day view, Android notifications and alarms, syncing with the PC
