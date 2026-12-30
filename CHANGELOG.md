# Changelog

All notable changes to Dili Schedule are listed here.
The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow [Semantic Versioning](https://semver.org/).

## [Unreleased]

## [0.9.0] - 2026-12-30

Built-in and custom themes, Windows accent colour, a clean blended Windows 11 title bar with a floating sidebar card, and contrast & layout polish throughout.

### Added
- **Built-in themes** in **Settings → Language and look**, orthogonal to Light / Dark / System mode:
  - **Default** (Paper & Ink), **Mica** (real Windows 11 DWM Mica translucent shell with crisp opaque cards), **OLED Black** (true `#000000` dark-only), **High Contrast** (≥ 7:1 contrast, 2 px card & block borders, auto-enabled when Windows High Contrast is active on System mode), and **Retro Pixel** (sharp 0 px corners, 2 px borders, handheld Light & arcade CRT Dark palettes, bundled **Pixelify Sans** for Latin/numbers while keeping **IBM Plex Sans Arabic** joined in Arabic).
- **Konami code Easter egg** (`↑ ↑ ↓ ↓ ← → ← → B A`): permanently unlocks **Retro Pixel** in Settings with a celebration toast.
- **Windows accent colour (opt-in).** Tints buttons, active tabs, toggles, and Today badges to match Windows while keeping the vermilion **Now** line intact (automatically bypassed in High Contrast).
- **Custom `.toml` themes & live Theme Editor drawer.** Opens on the right with no dark scrim over the timetable so edits preview live across the whole app. Edit 6 core colours (`bg`, `sidebar`, `surface`, `text`, `accent`, `now`) with HSL sliders, 12 curated swatches, optional hex input, a non-blocking contrast readout with 1-click **"Fix contrast"**, Reset / Duplicate / Delete, a **"Themes folder"** button, and automatic reload on hand edits (including optional dual `[light]` / `[dark]` tables).
- **Custom Windows 11 title bar & Floating Sidebar Card.** Thin 34 px clean blended top strip (no icon or title text; `— □ ×` stay top-right in every language) with native drag, edge resize, double-click maximize, and Windows 11 Snap Layouts on Maximize hover. The sidebar now sits in a clean floating card beside the timetable sheet.
- **Dev options → Themes:** Lock/Unlock Retro Pixel, Simulate High Contrast, and Preview accent.

### Changed
- **Minimum sidebar width** raised from 260 px to 290 px so controls stay comfortable and uncluttered.
- **Dialog padding & spelling consistency:** standardized modal dialogs to 24 px padding and unified UK English `"Colour"` across all editors.
- **UI architecture cleanup:** split `CalendarState`, `ToastState`, `ReminderState`, `ThemeState`, and `WindowState` globals out of `App`, extracted `toast.slint` and `dialogs.slint`, shared timetable hour-grid lines, and consolidated keyboard focus restoration.

### Fixed
- **Short windows (640 px tall):** pinned **Add course** and **+ Plan** at the bottom of the sidebar while scrolling the content above so they stay reachable during live classes.
- **Long text & worst-case wrapping:** capped the countdown chip width (260 px), constrained toast width with elision so **Undo** and **Keep both** always remain visible, and wrapped long titles/details in class cards, calendar event cards, and checklist rows.
- **Light-mode contrast (≥ 4.5:1):** darkened muted placeholders, vermilion text (`#C23720`), class-block instructor text (92 % ink), and off-switch tracks.
- **Layout stability:** reserved the Week/Day `Tab` hint slot and EventEditor notice height so toggling options never shifts buttons underneath.

## [0.8.1] - 2026-12-30

Smoother timetable dragging, a floating "Now" pill, sidebar quick-add for the checklist, keyboard Redo, and everyday polish across Calendar, Checklist, Arabic and Indonesian.

### Added
- **Floating "Now" pill** (with ↑ / ↓ arrow) at the top or bottom edge of the Week and Day timetables whenever the red now-line scrolls out of view. Tap it to jump smoothly back to Now.
- **Sidebar quick-add checklist.** Tapping `+` on the sidebar Checklist header opens a compact inline input (`Enter` adds an item due Today; `Esc` closes it) instead of leaving the timetable.
- **Keyboard Redo (`Ctrl+Y` / `Ctrl+Shift+Z`).** Mirrors Undo per semester (including restoring a reverted clash run in one press) with a confirmation toast.
- **Two-copy awareness.** Launching a second copy of Dili Schedule from a different `.exe` wakes the running copy and shows a dismissible warning banner. In **Settings → App and files**, a one-line hint notes when another copy owns **"Start with Windows"** (turning it on switches to this copy).
- **Dev options:** **"Another copy banner"** replay and updated **"Next message"** toast cycle.

### Changed
- **Study-week change notice.** Switching the study week now warns with Undo when classes fall outside the new week, ignores off-week days in clash checks, and keeps a course's existing off-week days visible in the course editor so you can adjust or remove them.
- **Holiday chip on plan days.** Holidays that share a day with a plan now show a holiday chip under the date (and above the Day view) so the day off is still named.
- **Checklist cleanup.** Clearing the schedule ("Empty schedule"), loading the sample, or deleting a semester now cleans up course-linked checklist items (Undo brings them all back). Deleting a checklist item has its own checklist-specific toast phrasing.
- **Faster settings & edits.** Changing unrelated settings no longer rebuilds every class block on the timetable.

### Fixed
- **Timetable & drag:**
  - Dropping a class onto another class of the same course at the same time keeps both instead of deleting one.
  - Pressing another mouse button while dragging (or losing grab on a class, slider, or sidebar handle) no longer leaves it stuck; `Esc` cancels an active drag cleanly.
  - Dragging a class near the top or bottom edge of the timetable now auto-scrolls, and the mouse wheel scrolls while dragging.
  - Narrow class blocks show `OFF` when `CANCELLED` doesn't fit and shorten Indonesian `55 mnt lagi` to `55 mnt`; narrow side-by-side codes wrap cleanly and crowded Day-view lanes no longer clip.
  - The "now" line no longer lags behind on resize, the hold ring stays filled while fading out, and clicking `+2` under a date opens that day in Day view so every event is reachable.
- **Calendar & checklist:**
  - Class cards opened in other weeks no longer show "This week" cancel chips.
  - Double-clicking an outside-month (grey) day in the calendar now opens the right date.
  - `"Before next class"` items stay in the current week when that class moves earlier; items ticked before their deadline stay under **Today** instead of moving to **Overdue**; half-written new checklist text is kept when switching pages and coming back.
- **Arabic & Indonesian:**
  - Built the hold ring and toast draining border paths in Rust so Indonesian comma-decimals never prevent them from drawing.
  - Fixed reversed Arabic day and chip order in the class card, Settings reminder chips, and Day-view events, and restored Arabic AM/PM (`ص` / `م`) on Day-view event chips.
  - Wrapped long dialog titles and headings, shortened Indonesian reminder and "Before next class" labels, and fixed empty-day Indonesian copy that said "today" on other days.

## [0.8.0] - 2026-12-25

Know how many classes you can safely skip, with a quiet check-in after class and cleaner Arabic wording throughout.

### Added
- **Attendance ("Can I skip?").** New **Attendance** tab in the navigation bar with an **Unconfirmed** catch-up queue (plus **"Mark all attended"**), semester totals, and per-course budget cards showing how many absences you have left across the semester.
- **Inline budget pills in the course list.** Each tracked course in the sidebar shows how many skips you have left (`15 left`, `1 left`, `0 left`, `+1 over`), with calm, amber and red states.
- **Quiet "Were you there?" notification after class.** Sent right when a tracked class ends (never an alarm) with **Attended**, **Absent**, and **Cancelled** buttons. Ignored prompts wait in **Unconfirmed** and are never silently counted as absent. Can be turned off in **Settings → Attendance**.
- **Per-course rules and mid-semester support.** Default 25 % whole-semester absence limit (excluding holidays and cancelled classes) with a configurable lates ratio (default 3 lates = 1 absence, or Off / noted only). Override any course in the course editor with **Percent**, **Count**, or **Off**, plus an **Already missed** counter for classes missed before tracking started. Excused absences are logged separately and never eat into the limit.
- **In-app editing and Undo.** Expand any course on the Attendance page to log or change past sessions (**Attended**, **Late**, **Absent**, **Excused**, **Cancelled**), or mark a finished class right from its floating class card. Every attendance change supports **Undo**.
- **Schedule file format v4** (automatic upgrade from v1–v3), plus **"Were you there?"** test notification and sample attendance data in Dev options.
- **Friendly duplicate-code note** in the course editor when another course already uses the same code (non-blocking, so labs and lectures can still share a code).

### Fixed
- **Arabic plurals and Arabic-Indic digits.** Natural six-form Arabic plurals across reminders, titles, checklists, counts and settings, with numbers formatted cleanly in Arabic-Indic digits when enabled.
- **Singular "1 credit hour"** instead of "1 credit hours", and consistent right-to-left time ranges in Arabic.
- **Clicking a hidden course** in the sidebar now opens its details card instead of doing nothing.

## [0.7.4] - 2026-12-25

Semesters know which term is running, dropped courses stay quiet about exams, and scrolling windows give a clear hint.

### Added
- **Semester dates and current-semester tracking.** Start and end dates are now required and semesters can't overlap. The app automatically opens on the current semester (running until its last exam or until the next semester starts), keeps the Now card, countdown, class moments and reminders tied to it even when you peek at another semester, and shows a small bar with **"Back to current"** while viewing another term.
- **Semester break card.** Between semesters, the Now card shows a friendly break message with a countdown to the next semester's start; class reminders pause while plans and the checklist keep working.
- **Startup dates prompt & welcome tour dates.** Existing semesters saved without dates ask for them at launch (dismissing lets you keep working as before and asks again next time). The welcome tour's study-week step now pre-fills dates (this week through 16 weeks later).
- **Subtle scroll hints** (a gentle bottom fade and small chevron pill) in scrolling dialogs, the class card, the sidebar course list and the checklist when more content sits below.
- Dev options: **"Semester break"** time jump and **"Semester dates prompt"** replay.

### Changed
- **Finished classes fade to 60 % opacity** (up from 45 % / 42 %) so rooms and times stay easy to read while still looking done.
- **Course codes allow up to 4 digits** (e.g. `CS 1101`) instead of 3.
- **"Dropped" courses** now stop exam and assignment reminders and leave the countdown; **"Classes finished"** courses keep reminding about exams.
- **Quit from the tray** (and closing the window when close-to-tray is off) now asks **"Save your changes?"** if a course, event or plan editor has unsaved edits.

## [0.7.3] - 2026-12-25

Clicks, keys and Undo do what you expect, and nothing you typed gets lost.

### Added
- **"Save your changes?" before anything is lost.** It asks when you press Esc or click outside, in the windows for courses, events and plans. Only when you changed something, and Cancel still closes right away.
- **Undo says what it did**, like "Brought back CS 201". Reload says how many courses it found.

### Changed
- **Undo belongs to the semester you're looking at.** In another semester it's grey, and it works again when you go back.
- Reminder times in the course window wrap to a second line instead of pushing half of the window out of sight.
- Windows and cards close faster, and you can click what's behind them right away.
- A message waits while a window covers it.

### Fixed
- Undo in a message only takes back what that message is about. An older message goes away when you change something else.
- After "Keep both", Undo goes back one edit at a time again.
- Saving without changing anything doesn't add an empty Undo step.
- Ctrl+S no longer answers "Delete CS 201?" with yes.
- A reminder time you type is the one that's added, with the button or with Enter.
- A class time you remove is gone right away, even if you press Ctrl+S at once.
- Holding + or − doesn't add one more step when you let go.
- The second click of a double-click can't press something in the window that just opened.
- Pressing Enter twice on the checklist doesn't complain about an empty line.
- The keyboard works again on the calendar and in Settings after typing on the checklist.
- After double-clicking a course in the side panel, the next click on it counts.
- An event's time picker says "Time" instead of "Starts".
- Ctrl+N and Ctrl+Z do nothing behind the welcome tour.

## [0.7.2] - 2026-12-24

Your files are safer, and reminders behave better when they're paused, snoozed or late.

### Added
- **Edits to `schedule.toml` show up by themselves.** Save the file in Notepad, and the app loads it a few seconds later, with Undo. If you changed something in the app at the same time, the other version is kept as `schedule.edited-1.toml`, and the app says so.
- **A daily backup** of your schedule, `schedule.backup.toml`, next to the file.
- **Stop the alarm** in the tray menu while an alarm rings. It ends the sound and closes the notification, and so does **Pause reminders for today**.
- If the app ever crashes, it writes what happened to `crash.log` in its folder. Attach it to a bug report.

### Changed
- On the checklist, reminders whose time has passed are greyed out. When all of them have passed, you get one an hour before; if it's too late for that as well, the panel says so.
- Evening reminders held back by "Pause for today" come at 8 in the morning. What starts before that still reminds at midnight.
- A snoozed class reminder is dropped 15 minutes after the class started, instead of ringing hours later when you open your laptop.

### Fixed
- **A typo in `schedule.toml` no longer empties the app.** Reload keeps the schedule you have and shows the line with the mistake. You can undo a Reload.
- A power cut right after a change can't leave an empty file any more.
- While Windows blocks the app's notifications, alarms stay silent instead of ringing with nothing to stop them.
- Turning on an earlier reminder doesn't announce things right away when its time has already passed.
- A snoozed quiz, exam or checklist reminder isn't lost when the app is closed in the meantime.
- Done, Snooze and Join on a notification open the app when the item was changed since, instead of doing nothing.
- Text pasted with an invisible line break no longer stops its reminder from showing.
- Reminder times you wrote into the file by hand stay when you edit the event.
- Messages about files are in your language.
- Test mode in the dev options can't change the real "Start with Windows".

## [0.7.1] - 2026-12-24

Plans for everything that isn't a class, a checklist, and links to online classes.

### Added
- **Plans**: gym, work, studying, an outing. They're hollow blocks with a dashed line, every week or just on the days you pick, with their own colour, emoji, place and reminders. Four templates fill in the usual things. Press **Plan** in the side panel, or double-click an empty spot in the timetable. Drag them like classes, and call a weekly one off for this week only.
- **The weekend shows up when you have a plan there**, behind a dashed line, and disappears again when you don't.
- Plans count like classes: on the Now card, in "2 classes and 1 plan left today", in the calendar (weekly ones as small hollow squares, one-time ones by name) and in clash warnings.
- **Checklist** (a new button in the bar on the right, and the next three things in the side panel): write what you need to do, pick a course if it's about one, and when it's due. "Before next class" finds the class by itself and moves on when that class is cancelled; "Every week" comes back after you tick it. Late things come first, with a red dot on the button. Ticking the last thing for today gets confetti.
- Assignments from the calendar are on the checklist too, and a checklist item with a course and a date can be made an assignment, so it shows in the calendar.
- Checklist reminders have **Done** and Snooze.
- **Online classes**: mark a course as online and paste its link once (Teams, Zoom, Google Meet, Blackboard, Moodle, Canvas or any other). Its classes say "Online" and get a **Join** button on their card, on the Now card from 10 minutes before, and on the reminder.
- An in-person course can go online too: one class this week from its card, or a class time every week in the editor. If there's no link yet, the app asks for it once. Class times can have links of their own.
- Ten more emoji, and tests for all of this in the dev options.

### Changed
- Classes and plans at the same time stand side by side instead of on top of each other.
- Double-clicking an empty spot adds a plan. Courses have the Add course button (or Ctrl+N).
- Deleting a course takes its checklist items with it (Undo brings everything back).
- Calendar dots are a little smaller, so five fit beside the "+".

### Fixed
- **Your schedule file is safer.** When it can't be read (another program holds it, or it was saved in another encoding), the app tries again, and keeps a copy before it saves anything. If it can't make that copy, it doesn't save.
- **Save is always in reach.** In low windows (a small laptop, or 150 % scaling) the windows for events and courses and the class card scroll in the middle, and their buttons stay in sight.
- Tab stays inside the open window. It used to reach the timetable behind it, where Ctrl+Z could undo something while you were editing.
- A fast double-click on Delete or Create does it once, not twice.
- A double-click on Add course, Plan, or Edit and Delete in the right-click menu no longer opens the window and closes it at once.
- Switching to the sample or to an empty schedule keeps your holidays, and your own events without a course.
- Two courses with the same code (a lecture and its lab) no longer lose each other's quizzes and exams when you delete or rename one of them.
- A cancelled class stays cancelled when you change its time or your study week.
- Snooze on one of two assignments due at the same time brings back the right one.
- "Pause for today" shows that reminders are paused, and the button resumes them.
- With Arabic digits on, + and − count the credit hours correctly.
- "Start with Windows" shows Off when you switched it off in Task Manager, and keeps working after you move the portable folder and open the app once.
- Without speakers at first, the app finds them as soon as you plug them in; before, it stayed silent until a restart.
- The text on a class keeps still when you point at it, also with an emoji and on finished classes.
- The hint beside a class is no longer cut off at the timetable's edge.

## [0.7.0] - 2026-12-22

A calendar with your quizzes, exams and holidays, and classes that can run past midnight.

### Added
- **Calendar** (a new button in the bar on the right): a month with a dot for every class, your quizzes and exams, and holidays as one bar across their days. Click a date to see its classes and events, click an event to change it, and point at a day for a "+" that adds one there; double-click a date (or press Enter) to open that week or day in the timetable. The arrow keys, A and D move through the dates.
- **Quizzes, midterms, finals and assignments**: pick the course and the date, and the time fills itself in from your class that day. They show under the date in the timetable and as a small tag on the class they're in. Give one a name if you like. By default you're reminded a week, 3 days and the evening before (at 8 PM), and an hour before; 10 minutes before is there too. Reminders missed while the app was closed come when it opens, in a single notification when there are many. An assignment is due at 11:59 PM unless you say otherwise.
- **Your own events**, with a name, colour and emoji. A course is optional.
- **Countdown** above the week: your next quiz, exam, assignment or event, from a week before ("CS 230 quiz tomorrow").
- **Holidays**: classes on those days leave the timetable and their reminders stay quiet.
- **Semester dates**: the first and last day of classes, in the semester's window. They're optional, but recommended, so you aren't woken up for class in the summer break.
- **Other weeks**: open any week from the calendar to look at it. Classes there can't be dragged, because they repeat every week.
- **Classes past midnight**: an end earlier than the start is on the next day (23:30 to 01:00, marked +1). The class stays in one piece, with a dashed line and a small moon at midnight, and the "now" line stays with it until it ends. You can drag a class past midnight too.
- **Right-click menus** on classes, courses and events: edit, add a quiz to this very class (added right away, with Edit and Undo on the message), cancel the class, hide or delete the course. The arrow keys and Enter work too.
- **Dev options**, hidden in Settings (hint: the version number is ticklish). Test mode works on a copy of your schedule: pretend it's another date and time, send any notification, load a schedule with a bit of everything and replay messages. Turn it off and your real schedule is back, untouched.
- A course with 6 credit hours or more gets a properly shocked comment in the editor.

### Changed
- **Settings** are in a few foldable groups that show their current choice and remember which ones you left open.
- A class's card has two buttons, "Cancel this class" and "More options", which opens the same menu as a right-click.
- Messages at the bottom show how long they'll stay: their border drains away. Point at one and it waits.
- When several of the editor's friendly comments come up at once, the most important one shows. The one about another course's colour is back under the colours, on its own line.
- Deleting a course asks first, and takes its quizzes and exams with it (Undo brings everything back).
- Events can't be planned in the past.
- Hours in the week are taller, so a 50-minute class has room for its name.
- "Rename semester" is now "Edit semester".

### Fixed
- The course editor's buttons are no longer cut off in small windows when a comment or warning shows.
- A reminder for a class just after midnight now comes the evening before.
- Two classes at the same time no longer show through each other once they've passed.
- In narrow windows, a long summary line no longer pushes the bar on the right out of view.

## [0.6.2] - 2026-12-19

Class blocks that use their space better, and soft interaction sounds.

### Added
- Soft little interaction sounds: a tiny cork "thup" when you pick up a class and a round one when you put it down, a breath of air when you switch between Week and Day, a page flick when you change day, a faint slide when you flip a toggle, chip or day, a low bloop when a course's details open, two felt notes when you save, a relaxed whoosh when you delete and a faint "fwip" for undo. They're quiet on purpose, made by the app itself (no sound files), and follow Settings → Little extras → Sound effects, which now has its own volume slider (the clash sound uses it too).

### Changed
- Class blocks in the week: the emoji, code and name share the top line; when the name doesn't fit there and the block is tall enough, it moves to its own line (two on long classes). The teacher gets their own line on blocks from about 75 minutes, and the time and room share the bottom line ("8:00–8:50 · B11-204"). When a column is too narrow for any of the name, it's left out instead of showing a lone "…".

## [0.6.1] - 2026-12-19

Polish after trying v0.6.0.

### Added
- A late-night comment in the course editor when a class starts between 8 PM and 4 AM ("Class at 11:00 PM? Who planned this, a vampire?").

### Changed
- Undo skips a run of clashing changes: if you keep moving or editing a class and it keeps overlapping another, one Undo (Ctrl+Z, the Undo button or the message's Undo) takes you back to before the clash. "Keep both" says the overlap is on purpose, so Undo goes back one step at a time again.
- The editor's friendly comments (same colour, over 21 hours, 4+ hours, late night) share one line and show only the newest. Clash warnings and problems still get their own lines.
- Friendly messages pick a fresh phrasing every time they come up, never the same one twice in a row: notes, toasts, questions, class moments, the language card, the free-day line, the emoji's replies and the welcome tour's comments.
- Springy motion follows your screen's refresh rate instead of being capped at about 60 frames a second.

### Fixed
- Text no longer jumps when you point at a class: the small lift is smooth, with no bounce, and moves by whole pixels.
- Day view: the time column has a fixed width, so the dashed line and the times line up on every class.
- Moving a class onto another class of the same course now counts as a clash too: the message (with Keep both) and the sound come up, and Undo skips the run like any other clash.

## [0.6.0] - 2026-12-18

Sounds and fun, with fluid motion everywhere.

### Added
- Reminder sounds played by the app itself: Chime, Pop, Bell, Marimba or Silent for notifications, and Classic, Rising, Pulse or Bells for alarms, or your own MP3/WAV file. Each style keeps its own choice; tapping a sound plays it. A volume slider and a play/stop button sit right under them. Alarms ring until you snooze, dismiss or click the notification (at most 10 minutes). Without speakers (or with a file that won't play), Windows' own sound is used.
- A little "bonk" when a move or a save makes two classes clash (once per change). Settings → Little extras → Sound effects turns it off.
- Class moments: a short note drops in at the top when a class starts or ends ("CS 201 just started. You've got this!"), and confetti after the day's last class. Never in the way of clicks, only while the window is open, and off with Windows' animation effects or Settings → Little extras.
- Emoji come alive: they wiggle when you point at a class, hop when it starts, and in a course's details a few quick taps make it spin and say something.
- The course editor closes when you click outside it. If you changed something, it asks first: Save, Don't save, or Keep editing (with a few silly phrasings).
- A friendly comment in the editor when one course has more than 3 credit hours ("4 hours?! My egg sandwich is cheaper than that."). It doesn't stop you from saving.

### Changed
- Springy motion everywhere: things follow the hand with a little weight and settle with a soft bounce. A picked-up class tilts with how fast you move it and wobbles into place when you drop it; buttons, chips and day toggles press in; switches, the Week/Day thumb and the day strip's highlight spring across; popups, dialogs, the toast and Settings pop in and settle.
- The side panel folds away (and back) smoothly when the window gets narrow, and the course list rolls up when you fold it.
- Class blocks were redesigned to use their space better: what they show depends on their size (one line for short classes; the name; a dashed tear line with the time and room; a bigger emoji, a two-line name and the teacher on long ones). Week blocks leave out AM/PM. A corner shows the class's state: time left, CANCELLED, ✓ when done, a crossed eye when hidden, a red dot for a clash. In the Day view, courses without an emoji get a tile with their code's first letters.
- Cancelling a class names the day when the course still has other classes that week ("CS 201's Tuesday class is off. Enjoy!").
- The old Windows sound choices (Default, Reminder, Chime, Silent, Alarm, Beacon, Pulse, Ring) are replaced by the new ones; your previous choice goes back to the default.

## [0.5.1] - 2026-12-18

Look and feel, and week tweaks.

### Added
- Any colour for a course: a "+" after the nine colours opens a ring of hues with a preview of the course's block. The app makes a readable light and dark version of whatever you pick. Older versions show the closest of the nine instead.
- An optional emoji per course (100 to choose from, Fluent Emoji by Microsoft), shown on the class blocks, in the course list and in the details.
- Cancel a class for this week only: tap a class and choose "Cancel this class", or tap one of the course's classes under "This week" in its details. It's marked "Cancelled", the Now card, today's summary and reminders skip it, and it comes back by itself next week. Undo works as usual.
- Clash warning: dragging a class onto another one shows a red outline, and when a move or save makes two classes overlap, a message says so with "Keep both" and Undo.
- The course editor comments (in a friendly way) when another course already has the same or a very similar colour, and when the semester goes over 21 credit hours. Neither stops you from saving.
- Picking up a class tilts it a little, and it leans towards where you move it (Windows only; follows the animation setting).

### Changed
- Brighter course colours, in light and dark mode (text stays just as readable).
- Credit hours start at 0 for new courses, and an empty box counts as 0 (so saving asks the 0-hours question).
- Welcome tour: ♂ and ♀ symbols instead of faces (the alien stays), and each choice moves on to its next line every time you tap it.
- The course editor always opens scrolled to the top.


## [0.5.0] - 2026-12-18

Polish, from notes on 0.4.2.

### Added
- "Are you sure?" before deleting a semester, and before the welcome tour replaces your courses with the sample or clears them. Each with a few friendly phrasings.
- Saving a course with 0 credit hours asks first, with a silly line ("Free knowledge!").
- A new course's class times drop onto their slots, one after another, right after you save it.
- The welcome tour asks who's using the app (Male, Female, or "Something else", which only earns some teasing from an alien) so its jokes sound right. It's never saved.
- The time picker's numbers follow the mouse wheel: up goes up, down goes down.
- A and D change the day in the Day view, like the arrow keys (also on an Arabic keyboard).

### Changed
- Tab switches between the Week and Day views (instead of W and D), at most twice a second. The hint on the switch shows where Tab goes.
- The course code is two boxes: up to 4 letters (any language, always capitals) and up to 3 digits. Codes from earlier versions that don't fit still load and stay as they are.
- The course popup opens sooner after a tap (170 ms instead of 260 ms); a slower double-click still closes it and opens the editor.
- In the Day view's strip, a day that isn't normally there (e.g. Saturday) fades in when you go to it, and the selection crossfades instead of vanishing.
- About credits the Fluent Emoji images (MIT License).

## [0.4.2] - 2026-12-18

Polish and smooth motion, from feedback on 0.4.1.

### Added
- Changing the language shows a short loading card (about 2 seconds) with the app icon bouncing and a silly line in the new language. It can't be skipped. Works in Settings and in the welcome tour.
- Smooth animations: the selected day slides along the Day view's day strip; changing day slides the classes in from the side you're heading to (mirrored in Arabic); switching between Week and Day crossfades with a slight zoom; class times and reminder chips slide in and out in the editor.
- Follows Windows' "Animation effects" setting: when it's off, nothing slides, zooms or bounces (only quick fades), and the language card is shorter.

### Changed
- A single tap on a class waits a moment before opening its details, so a double-click opens only the editor (also in the course list and the Day view's list).
- Double-clicking a class opens the editor with that class time beating twice (a small zoom with an ink ring) instead of a static highlight.
- "Name in other languages" stays folded, unless the course has no name in the app's language yet but has one in another.
- The total credit hours sit right under the course list, and each course's hours use the same bold style.
- The Week and Day tables are equally wide (same margins and hour column).
- In the Day view the day name sits in a fixed-width box, so the ‹ › buttons never move when you click quickly.

### Fixed
- "Show again" in a hidden course's details opened the Hide dialog instead of showing the course.
- The Hide / Show link in the course details wasn't lined up with Edit and Delete.

## [0.4.1] - 2026-12-18

Easier editing and polish, from feedback on 0.4.0.

### Added
- Time picker in the course editor: tap a time to get number blocks with + above and − below (minutes in steps of 5, hold to repeat), an AM/PM switch for 12-hour time, and tap a number to type it.
- Credit hours have − / + buttons (and can still be typed).
- Custom reminders are chips: 5, 10, 15 minutes, plus "Other time" with the same picker.
- Double-click a class (or a row in the Day view's list) to open the editor with that class time highlighted for a moment. Double-click a course in the course list to edit it.
- Names in other languages: an optional, folded section in the editor. Empty ones use the main name.
- The sidebar can be resized by dragging its edge (260–420 px); the width is remembered, and double-clicking the edge resets it.
- Hidden courses stay on the timetable, faded and tap-only (no reminders, Now card or clashes). Settings → Appearance can remove them completely, as before.

### Changed
- Arabic says "الساعات" and "مجموع الساعات" instead of "الوحدات" and "مجموع الفصل"; English says "Credit hours".
- The Day view covers seven days, from the day after the last study day to the last one (Sun–Thu: Friday to Thursday), so weekends are reachable and today is never skipped. The arrows stop at both ends. The day strip shows the study days plus today.
- Time boxes in the editor are wider and centered; the room has its own line.
- The sidebar is a little wider by default (312 px).

### Fixed
- Arabic messages that start with a course code (e.g. the undo toast) put the code in the wrong place.
- In the Day view on a day without classes (e.g. Friday), going to another day meant you couldn't get back.

## [0.4.0] - 2026-12-17

A new look ("paper & ink") and a new layout.

### Added
- Side panel (left of the timetable; right of it in Arabic) with a Week/Day switch, the Now card, your courses with their units and the semester's total, and Add course.
- Day view: one day with wide blocks (instructor, section, units, room), ‹ › to move between days, and its own side panel with a strip of the week's days and that day's classes ("Done", "55 min left", "in 1 h 40 min"). Switch with W and D; the arrow keys step through the days.
- Hide a course for a while, with a reason (classes finished, dropped, on a break, or your own words). It stays greyed out in the course list with a Show button, and leaves the timetable, reminders and the Now card.
- Narrow navigation bar on the right edge: Schedule, Undo (dimmed when there's nothing to undo) and Settings.
- The current time as a small pill on the hour axis; the class happening now gets a ring and a progress bar; this week's finished classes fade.
- Settings → Appearance → "Fit all hours in the window" (the old behaviour).

### Changed
- The timetable now scrolls and opens at the current time, instead of squeezing all hours into the window.
- The header shows just the day, the date and today's summary; course chips moved to the side panel's course list, the status card became the Now card.
- Narrow windows fold the side panel away (a button in the nav bar brings it back); very narrow ones show the Day view.
- Once the week's study days are over (e.g. on Friday), the timetable shows the next week.
- Settings slides out next to the nav bar, which stays usable.
- Course editor in the new blocky style: square color swatches, day blocks, each class time in its own box, Save with Ctrl+S, and Esc to close.
- Course popup without the colored stripe: a details grid (instructor, units, CRN, section), one row per class time, Edit, Delete and "Hide for now".
- Settings sections are cards; reminder times are ink chips.
- The welcome tour's tips mention the side panel and the W / D keys.
- New colors: creamy paper and near-black ink in light mode, a true near-black dark mode. Buttons, switches and selections use ink instead of purple; purple is now only a course color.
- New fonts, bundled with the app: Schibsted Grotesk for text and IBM Plex Mono for times and course codes. Arabic keeps IBM Plex Sans Arabic.
- New app icon: a class block.
- Toasts and tooltips use ink (light mode) or a light gray (dark mode); Undo is a small filled button.

## [0.3.0] - 2026-12-15

Reminders before class, and a home in the tray.

### Added
- Reminders before each class, as a Windows notification or as an alarm that stays on screen and rings until you snooze or dismiss it.
- Choose how early (one or more of 5, 10, 15, 30, 60 minutes), the sound (eight Windows sounds), and the snooze length.
- Per-course reminders in the course editor: the default, custom times (e.g. `30, 10`), or off.
- Pause reminders for today, from Settings or the tray.
- "Send a test" button, and a warning with a shortcut when Windows is blocking the app's notifications.
- Tray icon: shows the current or next class when you hover it; left-click opens the app; right-click to pause reminders or quit.
- Closing the window keeps Dili Schedule running in the tray (can be turned off). A one-time tip explains this.
- Start with Windows (starts quietly in the tray).
- Starting the app a second time brings the running copy forward instead of opening another.
- The status card tells the whole story of the day: what's after the current class, a countdown to the next one, and a friendly "that's it for today" or "day off" with the next class's time.
- Messages come in several phrasings, so the app doesn't repeat itself (in all three languages).
- Toasts when a course is added or saved.
- Tooltip on class blocks: "Tap for details · hold to move".
- Escape shows or hides the settings panel.

### Changed
- Moving a class is now deliberate: hold it for a second (a ring appears and fills) before it can be dragged. A quick tap still opens its details.
- Toasts and tooltips share one look: rounded like the class blocks, purple in light mode and bright gray in dark mode.
- The header no longer says "done for today"; the status card does, more visibly.
- The installer asks to quit a running Dili Schedule before updating, and removes the app's registry entries when uninstalled.

## [0.2.0] - 2026-12-15

Edit your schedule right in the app.

### Added
- Course editor: add, edit and delete courses, with code, name, color, class times, rooms, CRN, section, units and instructor.
- Times can be typed the way you like: `8:30`, `830`, `1:30 PM`, `13:30`, or in Arabic (`١:٣٠ م`).
- Live warning in the editor when a course would overlap another one.
- Drag a class to another day or time, or drag its bottom edge to change when it ends (snaps to 5 minutes).
- Double-click an empty spot in the timetable to add a course at that day and time.
- Undo for every change (Undo button and Ctrl+Z); Ctrl+N adds a course.
- Semesters: keep several, switch between them, create (empty or copied), rename and delete them in Settings.
- "Add course" button in the header.

### Changed
- The schedule file now holds several semesters (format version 2). Older files are upgraded automatically, and the original is kept as `schedule.v1-backup.toml`.
- Course chips and day toggles follow the reading direction in Arabic.

## [0.1.0] - 2026-12-15

The first release: your week at a glance.

### Added
- Weekly timetable with class blocks sized to their real times and a live "now" line in today's column.
- Now / Next card: the class in progress with minutes left, or the next class and when it starts.
- Header with today's date and a summary ("2 classes left today · free after 1:50 PM").
- Course chips in the header; tap a chip or a class to see its details in a popup.
- Clash detection: overlapping classes are marked in red.
- Welcome tour for first-time users: language, look, study week and a sample schedule.
- English, Arabic (full right-to-left layout, friendly tone) and Indonesian.
- Light and dark mode, or follow Windows; the title bar follows too.
- 12- or 24-hour clock, and optional Arabic-Indic digits.
- Settings panel; Escape closes popups and panels.
- Schedule kept in a readable `schedule.toml`; broken files are kept aside, never overwritten.
- Installer (per-user, no admin needed) and a portable version.

[Unreleased]: https://github.com/MandiliCode/dili-schedule/compare/v0.8.1...HEAD
[0.8.1]: https://github.com/MandiliCode/dili-schedule/compare/v0.8.0...v0.8.1
[0.8.0]: https://github.com/MandiliCode/dili-schedule/compare/v0.7.4...v0.8.0
[0.7.4]: https://github.com/MandiliCode/dili-schedule/compare/v0.7.3...v0.7.4
[0.7.3]: https://github.com/MandiliCode/dili-schedule/compare/v0.7.2...v0.7.3
[0.7.2]: https://github.com/MandiliCode/dili-schedule/compare/v0.7.1...v0.7.2
[0.7.1]: https://github.com/MandiliCode/dili-schedule/compare/v0.7.0...v0.7.1
[0.7.0]: https://github.com/MandiliCode/dili-schedule/compare/v0.6.2...v0.7.0
[0.6.2]: https://github.com/MandiliCode/dili-schedule/compare/v0.6.1...v0.6.2
[0.6.1]: https://github.com/MandiliCode/dili-schedule/compare/v0.6.0...v0.6.1
[0.6.0]: https://github.com/MandiliCode/dili-schedule/compare/v0.5.1...v0.6.0
[0.5.1]: https://github.com/MandiliCode/dili-schedule/compare/v0.5.0...v0.5.1
[0.5.0]: https://github.com/MandiliCode/dili-schedule/compare/v0.4.2...v0.5.0
[0.4.2]: https://github.com/MandiliCode/dili-schedule/compare/v0.4.1...v0.4.2
[0.4.1]: https://github.com/MandiliCode/dili-schedule/compare/v0.4.0...v0.4.1
[0.4.0]: https://github.com/MandiliCode/dili-schedule/compare/v0.3.0...v0.4.0
[0.3.0]: https://github.com/MandiliCode/dili-schedule/compare/v0.2.0...v0.3.0
[0.2.0]: https://github.com/MandiliCode/dili-schedule/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/MandiliCode/dili-schedule/releases/tag/v0.1.0
