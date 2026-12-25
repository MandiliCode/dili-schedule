# Findings: full test of v0.7.1

Tested on 23 December 2026 at commit `0ee2c78`. The most serious ones were fixed before v0.7.1 was published, those about files and reminders in v0.7.2, and those about clicks, keys and Undo in v0.7.3; they say so and keep their numbers. The rest has no version yet: we spread it over the roadmap later.

**16 High, 43 Medium, 45 Low, 9 about the code, 7 ideas.** All 154 existing tests pass.

## How to read this

| Word | Meaning |
|---|---|
| **High** | Loses data, crashes, shows wrong information, misses a reminder, or hides an action |
| **Medium** | Clearly broken or visibly wrong |
| **Low** | Polish |
| **Small / Medium / Large** | Under an hour / half a day / more |
| **Seen** | I made it happen in the running app |
| **Tested** | A small test of the rule showed it |
| **Read** | Follows from the code; I didn't make it happen. Reproduce it before fixing |
| **Check on Windows** | Can't be tested outside Windows |

The app ran on Linux with the GPU renderer that Slint also uses on Windows, in English, Arabic and Indonesian, light and dark. Line numbers belong to commit `0ee2c78`.

## Overview

| # | Finding | Area | Severity | Size | How I know |
|---|---|---|---|---|---|
| 1 | A schedule file the app can't read is overwritten with an empty one **(fixed)** | Files | High | Medium | Seen |
| 2 | Undo while editing a checklist line: Save crashes the app or overwrites another line **(fixed)** | Checklist | High | Small | Seen (crash), Read (overwrite) |
| 3 | Tab leaves an open window, and keys then act on the timetable behind it **(fixed)** | Editors | High | Small | Seen |
| 4 | Ticks on the checklist get lost **(fixed)** | Checklist | High | Medium | Seen |
| 5 | Save is cut off in the event and plan windows on laptop screens **(fixed)** | Editors | High | Medium | Seen |
| 6 | A fast double-click on Delete deletes the next thing too **(fixed)** | Editors | High | Small | Seen (menu), Read (windows) |
| 7 | Deleting one of two courses with the same code deletes the other one's exams **(fixed)** | Courses | High | Small | Seen |
| 8 | A weekly checklist item on two days in a row reminds at midnight **(fixed)** | Reminders | High | Medium | Tested |
| 9 | Snooze never comes back for a weekly item that was ticked before **(fixed)** | Reminders | High | Small | Read |
| 10 | Two assignments of one course due at the same time count as one **(fixed)** | Reminders | High | Small | Tested (same identity), Read (rest) |
| 11 | Making a class online every week puts this week's class back in its room **(fixed)** | Online | High | Small | Seen |
| 12 | A cancelled class comes back when its time or the study week changes **(fixed)** | Courses | High | Small | Tested (week), Read (time) |
| 13 | "Pause for today" never shows that reminders are paused **(fixed)** | Settings | High | Small | Seen |
| 14 | After a headset or speaker disconnects, alarms can be silent until a restart **(fixed)** | Sounds | High | Small | Read; disconnecting seemed fine on Windows |
| 15 | With Arabic digits on, + turns 3 credit hours into 1 **(fixed)** | Settings | High | Small | Seen |
| 16 | Opening another semester silently stops this semester's exam reminders **(fixed)** | Reminders | High | Large | Read |
| 17 | A typo in schedule.toml plus Reload empties the app **(fixed)** | Files | Medium | Small | Seen |
| 18 | Changes made to the file by hand are overwritten **(fixed)** | Files | Medium | Medium | Seen |
| 19 | No backup, and a power cut can leave an empty file **(fixed)** | Files | Medium | Small | Read |
| 20 | Going back to v0.7.0 erases plans and the checklist without a warning **(fixed)** | Files | Medium | Small | Read |
| 21 | A crash leaves no trace **(fixed)** | App | Medium | Small | Read |
| 22 | The message's Undo can undo something else **(fixed)** | Undo | Medium | Small | Seen |
| 23 | After "Keep both", one Undo takes back several edits **(fixed)** | Undo | Medium | Small | Read |
| 24 | Undo after switching semester also switches the semester back **(fixed)** | Undo | Medium | Small | Read |
| 25 | Dropping a class on the same course's class at the same time deletes one | Timetable | Medium | Small | Tested |
| 26 | Pressing another mouse button while dragging leaves the class stuck in the air | Timetable | Medium | Small | Seen |
| 27 | A drag can't be cancelled with Esc | Timetable | Medium | Small | Seen |
| 28 | A class can't be dragged to an hour that's off screen | Timetable | Medium | Medium | Seen |
| 29 | Week, Day and month changes jump | Timetable | Medium | Medium | Seen |
| 30 | The classes' entrance when the app opens never plays | Timetable | Medium | Small | Seen |
| 31 | Changing the study week hides classes without a word | Timetable | Medium | Medium | Tested |
| 32 | A holiday isn't named on days that have a plan | Timetable | Medium | Small | Seen |
| 33 | Most ways out of an editor throw your work away without asking **(fixed)** | Editors | Medium | Medium | Seen (Esc), Read (rest) |
| 34 | Ctrl+S says yes to "Delete CS 201?" **(fixed)** | Editors | Medium | Small | Seen |
| 35 | A typed reminder time is ignored **(fixed)** | Editors | Medium | Small | Seen |
| 36 | Many custom reminders push half of the course editor out of the window **(fixed)** | Editors | Medium | Small | Seen |
| 37 | The keyboard stops working in two places **(fixed)** | Keyboard | Medium | Small | Seen (Hide), Read (calendar) |
| 38 | After double-clicking a course and cancelling, the next click on it is ignored **(fixed)** | Side panel | Medium | Small | Seen |
| 39 | Clicks are swallowed just after something closes **(fixed)** | Motion | Medium | Small | Read |
| 40 | With Windows' animations off, windows snap instead of fading | Motion | Medium | Medium | Read, check on Windows |
| 41 | The side panel overshoots and shows a gap at the window's edge | Motion | Medium | Small | Seen |
| 42 | A class card in another week says "this week" | Calendar | Medium | Small | Seen |
| 43 | A to-do for today never reminds, though its reminders look on **(fixed)** | Checklist | Medium | Medium | Read |
| 44 | "Before next class" can jump a week too far | Checklist | Medium | Small | Tested |
| 45 | Things finished on time move to "Overdue" | Checklist | Medium | Small | Tested |
| 46 | Paused reminders all arrive at midnight **(fixed)** | Reminders | Medium | Small | Read |
| 47 | An old snooze fires hours later **(fixed)** | Reminders | Medium | Small | Read |
| 48 | With notifications blocked, an alarm rings with nothing to stop it **(fixed)** | Reminders | Medium | Medium | Read, check on Windows |
| 49 | "Start with Windows" shows On although the app won't start **(fixed)** | Settings | Medium | Small | Seen on Windows, Read (moved folder) |
| 50 | "Try the sample" also deletes holidays, quizzes and own events **(fixed)** | Settings | Medium | Small | Read |
| 51 | In Indonesian the message's draining border and the hold ring don't draw | Languages | Medium | Small | Seen (border), Read (ring) |
| 52 | In Arabic, days and chips run backwards in four places | Languages | Medium | Small | Seen (card), Read (rest) |
| 53 | Arabic number words and digits | Languages | Medium | Medium | Read, partly seen |
| 54 | Indonesian texts that don't fit or say the wrong day | Languages | Medium | Small | Seen (title), Read (rest) |
| 55 | During a class, "Add course" slides off the bottom of the side panel | Layout | Medium | Small | Seen |
| 56 | Long names push things away or can't be read | Layout | Medium | Medium | Seen, Read (message) |
| 57 | Text and switches that are too faint | Layout | Medium | Small | Computed |
| 58 | The tour's last page gives a wrong tip **(fixed)** | Welcome | Medium | Small | Read |
| 59 | The app can't be used without a mouse or with a screen reader | Accessibility | Medium | Large | Read |

## High

### 1. A schedule file the app can't read is overwritten with an empty one

**Files** · Size: Medium · Seen

**Fixed in v0.7.1.** A file that another program holds is tried for a second; one that can't be read is copied to `schedule.broken-N.toml` before the first save.

- **What happens:** If `schedule.toml` can't be read at start, the app opens empty with a yellow warning. The first change after that saves the empty schedule **over the real file**, with no copy kept. I saved the sample as UTF-16 (what Notepad calls "UTF-16 LE"), added one checklist line, and all 7 courses were gone from the file. A file that's locked by another program, or an online-only OneDrive file, takes the same path.
- **Cause:** `crates/storage/src/lib.rs:171-176`: only a *parse* error puts the old file aside; a *read* error just returns the default. The comment at line 8 promises the opposite.
- **Fix:** Retry a failed read for about a second. Then remember in `Store` that a file existed but wasn't read; before the next save, copy it to `schedule.broken-N.toml`, and refuse to save if that copy fails. If the window is hidden in the tray, show it. Test with a file that isn't UTF-8.

### 2. Undo while editing a checklist line: Save crashes the app or overwrites another line

**Checklist** · Size: Small · Seen (crash), Read (overwrite)

**Fixed in v0.7.1.** The panel keeps a copy of its line and finds it again. Undo, another semester and Reload leave it open only when the line is still there.

- **What happens:** The "Change it" panel isn't a window, so Undo stays clickable. *Crash:* add a line, click it, press Undo in the nav bar, press Save or Delete: the app closes, and reminders stop with it. *Overwrite:* delete line A, click line B, press Undo, press Save: B is written over A. Switching semester or pressing Reload with an assignment open can overwrite an exam in the other semester.
- **Cause:** `app/src/controller/checklist.rs:157-169, 205, 227` use the remembered position (`s.todos[i]`), and nothing resets `todo_draft` in `undo()`, the semester switch, `reload_schedule`, `set_testing` or the midnight clean-up. Release builds use `panic = "abort"`.
- **Fix:** Keep a copy of the original `Todo`/`Event` in `TodoDraft` and find it again by equality on Save and Delete; if it's gone, add a new line. Call `clear_todo_draft()` in the five places above when a line is being edited. Never index with `[i]` here. Add tests for both cases.

### 3. Tab leaves an open window, and keys then act on the timetable behind it

**Editors** · Size: Small · Seen

**Fixed in v0.7.1.** The Hide window takes the keyboard too now (first half of 37).

- **What happens:** Press Tab about 10 times in the course editor: the keyboard is now on the timetable behind it. Esc opens Settings behind the editor, Tab flips Week/Day, and **Ctrl+Z undoes while the editor is open**. I deleted CS 201, opened STAT 210, tabbed out, pressed Ctrl+Z and then Save: STAT 210 was written over ENG 101, which was lost.
- **Cause:** `app/ui/app.slint:142-217`: the main `keys` FocusScope is always enabled and its guards only check the tour and Settings. `save_draft` (`controller.rs:1468`) saves by position.
- **Fix:** `enabled: false` on `keys` while any window, picker or confirmation is open, so Tab stays inside the window. The same for the checklist panel's FocusScope (`checklist.slint:325`). As a second lock, find the course being edited again on save instead of trusting its position.

![Tab leaves an open window, and keys then act on the timetable behind it](findings/tab-overwrite.png)

### 4. Ticks on the checklist get lost

**Checklist** · Size: Medium · Seen

**Fixed in v0.7.1.** Saved on the click. The rows stay in place, so 75 is gone too. Changing a ticked line's text keeps its tick, unless its date changes.

- **What happens:** A tick is only saved about half a second after the click. Tick a line and press Tab, or click Schedule, right away: it's not ticked. Tick two lines quickly: only the first is saved, the second springs back.
- **Cause:** `app/ui/checklist.slint:51-65` saves from a 480 ms Timer inside the row. Leaving the page destroys the row, and so does the first tick, because `refresh_todos` (`controller/checklist.rs:372`) replaces the whole list.
- **Fix:** Save on the click and let the animation only show it. Keep one lasting `VecModel` and update changed rows with `set_row_data`, as `sync_chips` does. A line then also keeps its place and can fold away smoothly.

### 5. Save is cut off in the event and plan windows on laptop screens

**Editors** · Size: Medium · Seen

**Fixed in v0.7.1.** The class card scrolls the same way.

- **What happens:** These windows don't scroll. At 640 px of height (a 1080p laptop at 150 %) the event window has no Cancel or Save at all, and the plan window loses them too. At 688 px (a 768p laptop) Save is cut in half. A custom event with 9 or more courses doesn't even fit the default window size (computed).
- **Cause:** `app/ui/dialog.slint:60, 72` cap and clip the box. Only the course editor scrolls its middle (`editor.slint:706`).
- **Fix:** Build a scrolling middle and a fixed footer into `Dialog` once and use it in `event.slint`, `plan.slint` and `editor.slint`. The class card needs the same cap (`popup.slint:317`): with 8 class times it only just fits 820 px.

![Save is cut off in the event and plan windows on laptop screens](findings/save-cut-off.png)

### 6. A fast double-click on Delete deletes the next thing too

**Editors** · Size: Small · Seen (menu), Read (windows)

**Fixed in v0.7.1.** Also Create, Hide and Link, and nothing in a closing window or card can be clicked any more.

- **What happens:** Right-click a checklist line and double-click Delete: two lines are deleted. It happened with 60 and 90 ms between the clicks, not with 120 ms. By the code the same goes for plans, events, "Delete CS 201?", semesters, and Create (makes two semesters). The message only mentions the last one.
- **Cause:** A closing window or menu stays clickable for about 0.13 s, and its actions don't check whether it's still open: `menu.slint:120-164`, `editor.slint:161-171` (`Confirm.yes`), `controller.rs:1156` (`confirm_name_dialog`).
- **Fix:** First line of `Confirm.yes()`, `Confirm.discard()`, the menu's `run()` and `HideDialog.confirm()`: return if it isn't open. Better: a click blocker inside every closing box (see "Clicks are swallowed").

### 7. Deleting one of two courses with the same code deletes the other one's exams

**Courses** · Size: Small · Seen

**Fixed in v0.7.1.** Without the note about a taken code: that's a new text, still open.

- **What happens:** A lecture and its lab can both be "CS 201". I gave the lecture a midterm and deleted the lab: the midterm was gone. Renaming the lab moves the lecture's quizzes, exams, checklist lines and cancellations along.
- **Cause:** `controller.rs:921-928` removes events by code without checking for another course (the checklist right below does check). The rename at `:1475-1487` has no check.
- **Fix:** Only delete or rename what belongs to a code when no other course in that semester has it. Add a friendly note in the editor when a code is already taken; don't block it.

### 8. A weekly checklist item on two days in a row reminds at midnight

**Reminders** · Size: Medium · Tested

**Fixed in v0.7.1.** Of a weekly line's days, each gets its own reminders. Done on a notification ticks the day it was about.

- **What happens:** "Every week" on Sunday and Monday, with no time: Saturday 8 PM is right for Sunday, but Monday's reminder came at **11:59 PM on Sunday** instead of 8 PM. An "every day" item does it every night, and with the Alarm style it rings.
- **Cause:** `crates/core/src/todo.rs:212-226` only looks at the nearest deadline, so Monday isn't considered until Sunday is over.
- **Fix:** For weekly items, go through each of the next 8 days that's in `days` and not ticked, and check that date's reminders. "Ticked today" should only silence the date it was ticked for. Test Sun+Mon and every day.

### 9. Snooze never comes back for a weekly item that was ticked before

**Reminders** · Size: Small · Read

**Fixed in v0.7.1.**

- **What happens:** Tick "Lab coat" one week. The next week its reminder comes; press Snooze: nothing comes back.
- **Cause:** `controller.rs:2025` asks for `t.ticked.is_none()`, but a weekly item keeps the date of its last tick for good.
- **Fix:** `!t.is_ticked(now.date) && (t.is_weekly() || t.ticked.is_none())`, as `due_todos` does.

### 10. Two assignments of one course due at the same time count as one

**Reminders** · Size: Small · Tested (same identity), Read (rest)

**Fixed in v0.7.1.** Reminders already sent are converted once, so nothing comes twice after the update. Snooze skips what's done (half of 79).

- **What happens:** "Assignment 3" and "Lab report" for CS 230, both due 11:59 PM (the default). Done on one notification ticks the first one, whichever it names. Both notifications do appear: the owner tried it on Windows on 23 December 2026 with two identical assignments. So the problem is only which one Done and Snooze act on.
- **Cause:** `crates/core/src/event.rs:98-102`: the event's own name is left out of its key when it has a course.
- **Fix:** Put course and title in the key. Convert the keys already stored in `event_reminders_sent`, or every coming event announces itself again after the update. `quick_quiz` (`controller.rs:2633`) compares keys too.

### 11. Making a class online every week puts this week's class back in its room

**Online** · Size: Small · Seen

**Fixed in v0.7.1.**

- **What happens:** Tuesday's class is "Online this week". Turn on "Online every week" in the editor and save: this week's class now shows **B11-204** and has no Join. Next week is right.
- **Cause:** `crates/core/src/model.rs:391-395`: the week's entry means "the opposite of usual", so changing the usual flips it. `save_draft` keeps the entry.
- **Fix:** In `save_draft`, drop this course's `switched` entries for class times whose `online` changed. Sturdier: store the wanted state (`online: bool`) in the entry.

### 12. A cancelled class comes back when its time or the study week changes

**Courses** · Size: Small · Tested (week), Read (time)

**Fixed in v0.7.1.** Dragging a cancelled class keeps it cancelled, too.

- **What happens:** Cancel Wednesday's 9:00, then change it to 9:30 in the editor: it's on again this week, with reminders. Changing the study week from Sun–Thu to Mon–Fri brings back every class cancelled this week, and the entries are deleted for good.
- **Cause:** Entries are found by exact code, day, start and `week_of` (`model.rs:418`). `save_draft` only carries the code along; the week setting (`controller.rs:349`) doesn't rewrite `week_of`.
- **Fix:** When a class time keeps its day but changes its start, move its `cancelled` and `switched` entries. When the study week changes, rewrite `week_of` before saving.

### 13. "Pause for today" never shows that reminders are paused

**Settings** · Size: Small · Seen

**Fixed in v0.7.1.**

- **What happens:** Press it: reminders really pause, but the button still says "Pause for today". Press again, because nothing seemed to happen, and reminders quietly come back on. Pausing from the tray doesn't show in Settings either.
- **Cause:** Nothing in Rust ever sets `App.reminders-paused` (`state.slint:411`); `tick()` only tells the tray (`controller.rs:1899-1903`).
- **Fix:** `app.set_reminders_paused(paused)` in `tick()`. A small script in `scripts/` can check that every `in property` of a global is set somewhere; it would have caught this.

### 14. After a headset or speaker disconnects, alarms can be silent until a restart

**Sounds** · Size: Small · Read, check on Windows

**Fixed in v0.7.1.** Only the case that was left: no device at the first sound.

- **What happens:** The app opens the sound device once and keeps it. If a Bluetooth headset goes away later, the app thinks it's still playing and tells Windows to keep the notification silent, so an alarm may make no sound. If there was no device at the first sound, it never tries again.
- **Cause:** `app/src/sound.rs:452-460` (`tried`), `ring()` at `controller.rs:2229-2239`.
- **Fix:** Open the device with an error callback that sets a "broken" flag; reopen when it's broken or missing, at most once per sound. If that fails, return an error so Windows' own sound is used.
- **Tried on Windows:** the owner disconnected a headset before an alarm on 23 December 2026, and it seemed fine. What's left is the smaller case: if there was no sound device at the first sound, the app never tries again until a restart.

### 15. With Arabic digits on, + turns 3 credit hours into 1

**Settings** · Size: Small · Seen

**Fixed in v0.7.1.**

- **What happens:** Arabic, Arabic-Indic digits on, edit a 3-hour course, press +: it becomes 1, and that's what gets saved. Pressing − gives 0.
- **Cause:** `editor.slint:550-570` reads the number back with `is-float()`, which doesn't know ٣.
- **Fix:** Do the step in Rust: `Editor.step-units(int)` using `editor::course_hours()`, which already understands Arabic digits.

### 16. Opening another semester silently stops this semester's exam reminders

**Reminders** · Size: Large · Read

**Fixed in v0.7.4.** Semester dates are required, semesters can't overlap, and only the current semester (by date, lasting until its last exam or the next semester's start) feeds the Now card, countdown, class moments and reminders. Viewing another semester shows a compact bar with "Back to current", between semesters shows the break card, and existing dateless semesters prompt at startup.

- **What happens:** In finals week, add next term's semester: the app switches to it, and from then on nothing reminds about this term's finals. Nothing says so.
- **Cause:** `controller.rs:2013` only looks at the semester on screen; `Semesters::add` makes the new one active. Semester dates are optional, so the app can't know which semester is the current one.
- **Fix:** **Decided (23 Dec 2026).** Semester dates become required, and only the current semester works and reminds. The rules are under "Decisions".

## Medium

### 17. A typo in schedule.toml plus Reload empties the app

**Files** · Size: Small · Seen

**Fixed in v0.7.2.** Reload is undoable, and what you had stays when the file has a mistake.

- **What happens:** Settings invites you to edit the file and press Reload. With one wrong time (`25:50`) the whole schedule disappears and Undo is cleared. The old file is kept as `schedule.broken-1.toml`.
- **Cause:** `controller.rs:1537-1549` takes whatever `load` returns, even the empty default.
- **Fix:** On an error, keep the schedule that's in memory, leave the file and Undo alone, and show the line that's wrong. On success, make Reload undoable.

### 18. Changes made to the file by hand are overwritten

**Files** · Size: Medium · Seen

**Fixed in v0.7.2.** The app loads the edit by itself. When something changed in the app too, the other version is kept as `schedule.edited-N.toml`.

- **What happens:** Edit `schedule.toml` in Notepad, save, then tick something in the app before pressing Reload: the app writes its own version over your edit without a word.
- **Cause:** `crates/storage/src/lib.rs:199-207` never looks at the file it replaces.
- **Fix:** Remember the file's modified time. If it changed, keep the other version as `schedule.edited-N.toml` and say so, or reload by itself when nothing else changed.

### 19. No backup, and a power cut can leave an empty file

**Files** · Size: Small · Read

**Fixed in v0.7.2.** The new file is on the disk before it takes the old one's place, and `schedule.backup.toml` is written once a day (never with an empty schedule).

- **What happens:** If Windows crashes right after a change, the new file may be empty, and there is no older copy.
- **Cause:** `crates/storage/src/lib.rs:203-206` writes and renames without flushing to disk.
- **Fix:** `sync_all()` before the rename, and one `schedule.backup.toml` a day after a good load. It also softens the other file findings.

### 20. Going back to v0.7.0 erases plans and the checklist without a warning

**Files** · Size: Small · Read

**Fixed in v0.7.1.** The file says version 3 now. v0.7.0 still drops plans when it saves, but it warns first.

- **What happens:** Opening the data once with the older version and changing anything drops plans, checklist and links.
- **Cause:** v0.7.1 still writes `SCHEDULE_VERSION = 2` (`crates/storage/src/lib.rs:32`), so the "saved by a newer version" warning never shows.
- **Fix:** Raise the number with every version that adds data. This matters more once attendance exists.

### 21. A crash leaves no trace

**App** · Size: Small · Read

**Fixed in v0.7.2.** `crash.log` in the data folder, and a line about it in the bug report form.

- **What happens:** The window and tray icon just vanish, so a report can only say "it closed".
- **Cause:** No console, `panic = "abort"` and no panic hook.
- **Fix:** A panic hook in `main` that writes time, version, message and place to `crash.log` in the data folder, and a line about it in the bug report form.

### 22. The message's Undo can undo something else

**Undo** · Size: Small · Seen

**Fixed in v0.7.3.** A change hides an older message, and so does unticking. What Undo says has no Undo button, so a double-click undoes once.

- **What happens:** Delete a checklist line, then add a new one while the message is still there. Pressing Undo on "Return the library book is gone" removed the **new** line; the book stayed gone.
- **Cause:** `commit()` (`controller.rs:836`) leaves an older message up, and Undo always takes the latest step.
- **Fix:** Hide the message in `commit()`; `commit_with_toast` shows its own right after.
- **Also:** "Ticked!" stays when you untick the line, and a double-click on the message's Undo undoes two things.

### 23. After "Keep both", one Undo takes back several edits

**Undo** · Size: Small · Read

**Fixed in v0.7.3.** Only a change that causes a clash starts a run; later ones join it while it goes on.

- **What happens:** Keep a clash on purpose, later edit that course's teacher, then its CRN. One Undo removes both edits.
- **Cause:** `controller.rs:985-989` marks every save of a course that clashes *at all*, not only new clashes.
- **Fix:** Mark only when this change caused the clash, or when the previous step is already marked for the same course.

### 24. Undo after switching semester also switches the semester back

**Undo** · Size: Small · Read

**Fixed in v0.7.3.** The owner's choice: Undo belongs to the semester it was made in, is grey in another one, and works again back there. A step only restores what it changed.

- **What happens:** Tick something, switch to Semester 2, press Undo: you're back in Semester 1 without being told.
- **Cause:** An undo step is the whole `Semesters`, including which one is active (`controller.rs:837, 892`).
- **Fix:** Keep the current semester when only plans or the checklist changed; otherwise say "Back in Semester 1" in the message.

### 25. Dropping a class on the same course's class at the same time deletes one

**Timetable** · Size: Small · Tested

- **What happens:** CS 1 meets Sun, Tue and Thu at 8:00. Drag Sunday's class onto Tuesday 8:00: the course now meets twice a week, and the message only says it moved. Plans do the same.
- **Cause:** `crates/core/src/edit.rs:87-91` and `plan.rs:156-166` merge equal times and drop the repeated day.
- **Fix:** Refuse the drop when that day already has the same class time, so the block slides back.

### 26. Pressing another mouse button while dragging leaves the class stuck in the air

**Timetable** · Size: Small · Seen

- **What happens:** Drag a class, right-click while still holding, let go: it stays lifted and tilted there. By the code, a later click on its old place moves the class.
- **Cause:** Slint ends the grab on any button's release; `timetable.slint:714-740` only resets on cancel or the left button.
- **Fix:** Reset the drag when another button goes down, and when `ta.pressed` turns false during a drag. The same for sliders and the side panel's edge.

![Pressing another mouse button while dragging leaves the class stuck in the air](findings/stuck-drag.png)

### 27. A drag can't be cancelled with Esc

**Timetable** · Size: Small · Seen

- **What happens:** Esc during a drag opens Settings, and letting go still moves the class. By the code, Ctrl+Z, Tab, A and D destroy the drag halfway.
- **Cause:** `app.slint:142-217` never checks `App.block-pressed`.
- **Fix:** While a class is in the hand, Esc cancels it (the springs already glide it home) and other shortcuts are ignored.

### 28. A class can't be dragged to an hour that's off screen

**Timetable** · Size: Medium · Seen

- **What happens:** At the edge the timetable doesn't scroll, and the mouse wheel does nothing while dragging. Moving a class from 8:00 to 17:00 takes two drags.
- **Cause:** No edge scrolling in `timetable.slint:748-768`; the grabbed block swallows the wheel.
- **Fix:** Scroll while the pointer is within about 40 px of the top or bottom, faster near the edge, and pass the wheel on.

### 29. Week, Day and month changes jump

**Timetable** · Size: Medium · Seen

- **What happens:** Three effects, filmed at 60 fps: (1) switching Week to Day makes the old week jump to its top hour before it fades; (2) clicking back quickly makes the half-faded view flash to full, then start over; (3) stepping through days blanks the classes for a moment each time. The scroll to "now" also comes about 30 ms after the fade starts.
- **Cause:** `app.slint:255-290` rebuilds the leaving view, `Tween.start()` always begins at 0 (`widgets.slint:823`), and the scroll is set by a 30 ms Timer (`timetable.slint:951, 1229`).
- **Fix:** Keep the leaving view alive instead of rebuilding it. Start the fade after the scroll is set. Replace these three Tweens with a Spring that turns around from where it is, also for the calendar (`calendar.slint:300`).

### 30. The classes' entrance when the app opens never plays

**Timetable** · Size: Small · Seen

- **What happens:** They should pop in one by one. Filmed from launch, everything is simply there in the first frame.
- **Cause:** `timetable.slint:179-201` sets the value in `init`, and Slint never animates a first value.
- **Fix:** Use a `Tween` started from a Timer, as the new-course drop-in does, only during the intro. Keep edits instant: every save rebuilds all blocks, so a working fade there would blink the whole week.

### 31. Changing the study week hides classes without a word

**Timetable** · Size: Medium · Tested

- **What happens:** With Sunday classes, choose Mon–Fri: they leave the timetable and stop reminding, with no message. The editor can't show or remove the Sunday, but still counts it as a clash.
- **Cause:** `controller.rs:349-356` only replaces the week; `clashes()` doesn't filter by it, and `editor.slint:414` draws only the week's days.
- **Fix:** Say how many classes are affected, with Undo. In the editor, also show days the course already uses. Leave off-week days out of `clashes()`.

### 32. A holiday isn't named on days that have a plan

**Timetable** · Size: Small · Seen

- **What happens:** In a holiday week, days with a plan show neither the holiday's name nor why the classes are gone. If the plan is at 5 PM, off screen, the day just looks empty.
- **Cause:** `timetable.slint:1111` only shows the note when `day.blocks.length == 0`, and holidays have no chip under the date.
- **Fix:** Put a small holiday chip under the date whenever a day is off, like the quiz chips.

### 33. Most ways out of an editor throw your work away without asking

**Editors** · Size: Medium · Seen (Esc), Read (rest)

**Fixed in v0.7.3** (Esc and click outside) and **v0.7.4** (Quit from the tray and closing the window when close-to-tray is off).

- **What happens:** The course editor asks "Save your changes?" on a click outside, but not on Esc. The event and plan windows drop everything on a click outside. Quit from the tray doesn't ask either.
- **Cause:** `editor.slint:665-684`, `event.slint:167`, `plan.slint:179`, `controller.rs:3095, 3126`.
- **Fix:** One `leave()` rule for Esc, outside clicks and Quit: ask when something changed. Cancel can stay immediate. Give events and plans a `dirty` flag.

### 34. Ctrl+S says yes to "Delete CS 201?"

**Editors** · Size: Small · Seen

**Fixed in v0.7.3.** Ctrl+S only answers "Save your changes?".

- **What happens:** Hit Delete by mistake and press Ctrl+S to be safe: the course is deleted.
- **Cause:** `editor.slint:1342`: `save-key => { Confirm.yes(); }` for every question.
- **Fix:** Only answer yes to "Save your changes?".

### 35. A typed reminder time is ignored

**Editors** · Size: Small · Seen

**Fixed in v0.7.3.** Add takes what is in the box, and Enter adds it too.

- **What happens:** Course editor → Custom → Other time, type 45, press Add: a **30 minute** reminder is saved.
- **Cause:** `picker.slint:380-385` reads the number before the box has handed over what was typed. Enter closes the picker without adding (`:298`).
- **Fix:** Report the number while typing, and let Enter add it.

### 36. Many custom reminders push half of the course editor out of the window

**Editors** · Size: Small · Seen

**Fixed in v0.7.3.** They wrap to as many lines as they need.

- **What happens:** With 7 reminder times (6 in Indonesian) the right side is cut off: end times, the bin, the emoji button. The 3 standard chips count, so 4 of your own are enough.
- **Cause:** `editor.slint:898-910`: the chips are one row that can't wrap, and it stretches the whole form.
- **Fix:** Let the chips wrap to a second line, or limit how many can be added.

![Many custom reminders push half of the course editor out of the window](findings/editor-cut-off.png)

### 37. The keyboard stops working in two places

**Keyboard** · Size: Small · Seen (Hide), Read (calendar)

**Fixed in v0.7.3.** Settings takes the keyboard as well when it opens (N3).

- **What happens:** In "Hide CS 201 for now?" Esc opens Settings behind the window instead of closing it. After typing in the checklist and opening the calendar, by the code the arrow keys, Ctrl+Z and Esc do nothing.
- **Cause:** `HideDialogView` (`editor.slint:1102`) never takes the focus; `app.slint:459-464` only gives it back on the timetable.
- **Fix:** Call `focus-keys()` when the Hide window opens, and `keys.focus()` when the checklist closes.

### 38. After double-clicking a course and cancelling, the next click on it is ignored

**Side panel** · Size: Small · Seen

**Fixed in v0.7.3.**

- **What happens:** Double-click CS 201 in the side panel, press Esc, click it again: nothing. The click after that works.
- **Cause:** `sidebar.slint:341-355, 707-725`: Slint calls `clicked` before `double-clicked`, so `skip-tap` waits for the wrong click.
- **Fix:** Delete `skip-tap` in both rows; stopping the pending tap is enough.

### 39. Clicks are swallowed just after something closes

**Motion** · Size: Small · Read

**Fixed in v0.7.3.** Windows and cards also close without a bounce, in about 0.16 s.

- **What happens:** Close a window and click the timetable at once: nothing happens for 0.12 to 0.45 s, depending on the window. The closing bounce makes some of them block again for a moment.
- **Cause:** Full-window TouchAreas in `dialog.slint:55, 170`, `picker.slint:276`, `settings.slint` and `app.slint:316` stay on while fading. The right-click menu already does it correctly (`menu.slint:226`).
- **Fix:** `enabled: root.open` on every one of them, a blocker over the closing box itself, and no bounce on the way out.

### 40. With Windows' animations off, windows snap instead of fading

**Motion** · Size: Medium · Read, check on Windows

- **What happens:** The rule is "only quick fades", but windows, pickers, the card, the menu, Settings and messages appear and vanish in one frame.
- **Cause:** `widgets.slint:94-98`: springs jump when motion is off, and they also drive the opacity.
- **Fix:** A 120 ms fade with a `Tween` in the six shared pieces when `Theme.motion` is off.

### 41. The side panel overshoots and shows a gap at the window's edge

**Motion** · Size: Small · Seen

- **What happens:** In a narrow window the panel slides about 7 to 10 px too far; the dimmed timetable shows at the edge for roughly 0.17 s.
- **Cause:** `app.slint:307, 320`: the spring isn't clamped.
- **Fix:** Put a strip of the panel's colour just outside its edge, or remove the bounce here.

### 42. A class card in another week says "this week"

**Calendar** · Size: Small · Seen

- **What happens:** Open next week and tap a class: the card offers "This week · tap a class to cancel it" with next week's classes. By the code, tapping one cancels next week's class.
- **Cause:** `popup.slint:269`: the chips don't check `App.look-only`.
- **Fix:** Hide the chips in other weeks, as the right-click menu does.

### 43. A to-do for today never reminds, though its reminders look on

**Checklist** · Size: Medium · Read

**Fixed in v0.7.2.** The owner's choice: passed ones are greyed out, and an hour before steps in when nothing else is left.

- **What happens:** "Bring the lab coat", due today or added after 8 PM for tomorrow: a week, 3 days and the evening before are shown as chosen, but all of them have passed.
- **Cause:** `todo.rs:107`: the usual reminders are days before, at 8 PM; the chips only grey out the hour one.
- **Fix:** Grey out chips whose moment has passed. If none is left and there's a time, use 1 hour before; without a time, say it's too late for a reminder.

### 44. "Before next class" can jump a week too far

**Checklist** · Size: Small · Tested

- **What happens:** The item was due before Tuesday 22 Dec 9:00. Move that class to 8:00 the same day: the item now says Tuesday **29** Dec.
- **Cause:** `todo.rs:241-245` moves the starting point to one minute before the class as it was.
- **Fix:** Move it to the start of the current week instead, or to the end of the last class that already took place.

### 45. Things finished on time move to "Overdue"

**Checklist** · Size: Small · Tested

- **What happens:** Ticked at 9:30, due at 10:00: at 10:00 the crossed-out line sits under the red Overdue heading for the rest of the day.
- **Cause:** `todo.rs:185-191` groups by deadline only.
- **Fix:** A ticked line whose deadline is today or earlier belongs under Today.

### 46. Paused reminders all arrive at midnight

**Reminders** · Size: Small · Read

**Fixed in v0.7.2.** The owner's choice: 8 in the morning, or midnight when the thing starts at 8 or before.

- **What happens:** Pause for today, with a quiz tomorrow: its 8 PM reminder comes at 00:00, and with the Alarm style it rings.
- **Cause:** `controller.rs:1996`: when the pause ends, the unsent 8 PM reminder is still waiting.
- **Fix:** Hold evening reminders back until the morning, unless the thing itself starts before then.

### 47. An old snooze fires hours later

**Reminders** · Size: Small · Read

**Fixed in v0.7.2.** The owner's choice: 15 minutes after the class started. The same goes for plans.

- **What happens:** Snooze at 7:50, close the laptop, open it at 13:00: "CS 201 has already started", with sound.
- **Cause:** `reminders.rs:108-116` fires however long ago the class started.
- **Fix:** Skip it once the class is over, or 15 minutes after it started.

### 48. With notifications blocked, an alarm rings with nothing to stop it

**Reminders** · Size: Medium · Read, check on Windows

**Fixed in v0.7.2.** The owner saw it on Windows. Silent while notifications are blocked, and "Stop the alarm" in the tray menu while one rings; "Pause reminders for today" stops it, too.

- **What happens:** If Windows blocks the app's notifications, the alarm sound still plays, for up to 10 minutes, with no Dismiss button. Do not disturb may have the same effect in a lecture.
- **Cause:** `controller.rs:2206-2215` starts the sound without asking `notifications_blocked()`.
- **Fix:** Don't play when notifications are blocked or failed to show, and offer Stop in the tray menu while an alarm rings.

### 49. "Start with Windows" shows On although the app won't start

**Settings** · Size: Small · Seen on Windows by the owner (Task Manager), Read (moved folder)

**Fixed in v0.7.1.** If another copy of the app is still where the entry points (installed next to portable), that entry stays, and this copy shows Off. The same goes for a USB stick that isn't plugged in.

- **What happens:** After moving the portable folder, or switching the app off in Task Manager, the switch still shows On. The owner confirmed the Task Manager case with the portable app on 23 December 2026.
- **Cause:** `crates/platform/src/win.rs:145` only checks that the entry exists.
- **Fix:** Fix the path at start when it's wrong, and read Task Manager's own switch.

### 50. "Try the sample" also deletes holidays, quizzes and own events

**Settings** · Size: Small · Read

**Fixed in v0.7.1.** Quizzes, exams and events with a course still go with their course; Undo brings them back. "Start empty" now also forgets which classes were cancelled or online this week.

- **What happens:** The question only mentions courses. "Start empty" keeps holidays but deletes own events without a course.
- **Cause:** `controller.rs:1109-1118, 1131-1133`.
- **Fix:** Replace only courses, cancellations and online switches; keep events that have no course.

### 51. In Indonesian the message's draining border and the hold ring don't draw

**Languages** · Size: Small · Seen (border), Read (ring)

- **What happens:** The border around messages stays empty in Indonesian; English is fine.
- **Cause:** Slint writes decimals with a comma in Indonesian, which breaks the path text made in `editor.slint:1450-1473` and `timetable.slint:38-40`.
- **Fix:** Build both path texts in Rust, as the dashed outline already does. Add it to the gotchas: never glue decimals into a path in Slint.

![In Indonesian the message's draining border and the hold ring don't draw](findings/indonesian-border.png)

### 52. In Arabic, days and chips run backwards in four places

**Languages** · Size: Small · Seen (card), Read (rest)

- **What happens:** The class card says "الخميس الثلاثاء الأحد". Also this week's chips in the card, the 5–60 minute chips in Settings, and several events above the Day view.
- **Cause:** `view.rs:288, 319` reverse the days although Arabic text already runs right to left; `popup.slint:428`, `controller.rs:1632`, `timetable.slint:1252` don't mirror.
- **Fix:** Drop the two `reverse()` calls and give the other three lists in reading order.

### 53. Arabic number words and digits

**Languages** · Size: Medium · Read, partly seen

- **What happens:** "10 دقيقة" should be "10 دقايق" and "2 ساعة" should be "ساعتين"; this is in the everyday notification. With Arabic digits on, some numbers stay 0–9 (class counts, overdue counts, snooze choices, course count).
- **Cause:** The numbers are passed as finished text (`state.slint:743-802`) or written by Slint itself (`{n}` in `state.slint:595-601`, `checklist.slint:186`, `settings.slint:156`).
- **Fix:** Plural phrases that still use `App.format-number(n)`: `@tr("{} min" | "{} min" % n, …)`. About 20 phrases with 6 forms.

### 54. Indonesian texts that don't fit or say the wrong day

**Languages** · Size: Small · Seen (title), Read (rest)

- **What happens:** The title "Ganti mata kuliahmu dengan jadwal contoh?" runs out of its window. Six more texts are cut (class card heading, reminder chips). Two lines say "hari ini" (today) on any empty day.
- **Cause:** Titles and small headings neither wrap nor shorten (`dialog.slint:120`, `popup.slint:424`); chip rows don't wrap.
- **Fix:** Let titles wrap, and use shorter texts: "H-7", "H-3", "Kelas berikutnya", "Nggak ada kelas di hari itu".

### 55. During a class, "Add course" slides off the bottom of the side panel

**Layout** · Size: Small · Seen

- **What happens:** At 640 px of height, with three things on the checklist, the button is half gone. A long course name makes it worse.
- **Cause:** `sidebar.slint:844-871`: nothing in the panel shrinks or scrolls enough.
- **Fix:** Show fewer checklist lines in low windows, or put everything above the buttons in one scrolling area.

### 56. Long names push things away or can't be read

**Layout** · Size: Medium · Seen, Read (message)

- **What happens:** A long event name squeezes the header until the weekday reads "T…". A long name in a message can push Undo out of a narrow window. Long to-dos, event names, teachers and rooms end in "…" everywhere, with no way to read them except the editor. No text box has a limit.
- **Cause:** `parts.slint:82-96, 156`, `editor.slint:1618-1640`, `checklist.slint:85`, `calendar.slint:387`, `popup.slint:40, 415`.
- **Fix:** Limit the countdown chip to about 260 px. Shorten names in messages so the buttons always stay. Wrap in the card, the calendar's side panel and the checklist page. I'd set no hard limit on names.

### 57. Text and switches that are too faint

**Layout** · Size: Small · Computed

- **What happens:** Below the 4.5:1 the design asks for, in light mode: placeholders 3.4, "55 min left" 3.7, teacher on classes 3.8, the time pill 4.2. A switch that's off is 1.4:1 and nearly disappears.
- **Cause:** `Theme.faint` and `Theme.now` used for small text; `widgets.slint:227`.
- **Fix:** `Theme.muted` for placeholders, a darker red (`#C23720`) for red text, 90 % ink for the teacher, `Theme.faint` as the off switch's track.

### 58. The tour's last page gives a wrong tip

**Welcome** · Size: Small · Read

**Fixed in v0.7.1.**

- **What happens:** "Double-click an empty spot to add a course": since v0.7.1 that adds a plan.
- **Cause:** `welcome.slint:388`.
- **Fix:** Change the text in all three languages.

### 59. The app can't be used without a mouse or with a screen reader

**Accessibility** · Size: Large · Read

- **What happens:** Tab only reaches text boxes. For Narrator, 50 of 73 controls can't be pressed, and switches have no name.
- **Cause:** Controls are bare TouchAreas; `accessible-action-default` and labels are missing.
- **Fix:** One shared `Pressable` part with focus, a focus ring, Space/Enter, press feedback and the accessible action. Keyboard navigation is already planned for v1.0. Fix the Tab finding first.

## The known issue: text jumps when you point at a class

Low · Small · Seen

**Fixed in v0.7.1**, with the two changes below. The rounding at 125 % is still open.

I filmed the hover at 60 fps and followed every text line. There are two causes:

1. **The emoji's wiggle.** At 125 % and 150 % display scaling the lines moved out of step for a few frames on classes with an emoji. Without an emoji they never did. The class is drawn as one picture whose corner depends on the emoji, so a turning emoji shifts the text by parts of a pixel.
2. **The growing shadow on faded classes** (finished ones). Their text bounced back and forth by one pixel before settling.

**Fix**, in `ClassBlock` in `app/ui/timetable.slint`:
- As the card's first child: `Rectangle { background: root.paper; }`. It's invisible and pins the corner.
- `drop-shadow-blur`: always 12 px instead of growing from 0; only the shadow's colour fades.

With both changes no line moved out of step at 100, 125 or 150 %. One smaller thing is left: the lift is counted in logical pixels, so at 125 % classes move by 2 or 3 real pixels depending on their place. `round(lift.value * 1px / 1phx) * 1phx` should even that out (not tested). Check it on Windows.

## Low

| # | What happens | Area | Where | Fix | How I know |
|---|---|---|---|---|---|
| 60 | The "now" line trails behind by 0.8 s when the window is resized with Fit to window on | Timetable | `timetable.slint:1160, 1165, 1332, 1337` | Delete the four `animate y` lines | Read |
| 61 | The hold ring empties at the moment it completes | Timetable | `timetable.slint:271-288, 779` | Keep the last value while it fades | Read |
| 62 | Side by side, "MATH 202" is cut to "MATH 2" without "…"; in the Day view with 4 or more, texts are clipped | Timetable | `timetable.slint:516, 521, 616` | Break the code after its letters; give the name its own line | Seen |
| 63 | "+2" under a date opens the first event; the others can't be reached from there | Timetable | `timetable.slint:970, 825` | Open that day in the Day view | Read |
| 64 | In Arabic, a quiz above the Day view shows its time without ص / م | Timetable | `timetable.slint:815` | Use the same expression as line 820 | Read |
| 65 | Saving anything rebuilds every class block, even a settings click | Timetable | `controller.rs:1523, 1741` | Refresh the timetable only when something in it changed | Read |
| 66 | Pressing Ctrl+S within 0.2 s of the bin saves the class time anyway; removing one ends with an 8 px jump **(fixed)** | Editors | `editor.slint:378-396` | Tell Rust on the click; put the gap inside the row | Read |
| 67 | Holding + or − gives one step too many on release **(fixed)** | Editors | `picker.slint:122-137` | Skip the click when it was repeating | Read |
| 68 | The time picker says "Starts" for a due time **(fixed)** | Editors | `picker.slint:310` | Use the neutral "Time" for events | Read |
| 69 | Saving without a change adds an empty Undo step **(fixed)** | Editors | `controller.rs:1498` | Compare before and after in `commit()` | Read |
| 70 | The message for "online this week" sits behind the link window and runs out there **(fixed)** | Editors | `controller/online.rs` | Pause messages while a window is open | Read |
| 71 | Double-clicking a grey day opens the wrong date | Calendar | `calendar.slint:112` | Turn the page after the tap delay | Read |
| 72 | On a touch screen, the invisible "+" still takes taps | Calendar | `calendar.slint:218-236` | Ignore it when it wasn't visible | Read |
| 73 | A colour wheel dot, "Esc", bins and several chips are small targets (15 to 26 px) | Calendar | list in `editor.slint:1188`, `dialog.slint:99`, `editor.slint:330` | Bigger touch areas, as `TickBox` has | Read |
| 74 | Half-written lines are thrown away when the page is reopened | Checklist | `controller/checklist.rs`, `open_checklist` | Keep unsaved new text | Read |
| 75 | Unticking in time still draws the line, then it vanishes **(fixed)** | Checklist | `checklist.slint:55` | Use a Spring that runs back | Read |
| 76 | Deleting a line says it's "gone from your schedule" | Checklist | toast phrases in `editor.slint` | Own phrases for the checklist | Seen |
| 77 | Deleting a semester leaves its to-dos behind | Checklist | `controller.rs:584` | One clean-up helper for all four places | Read |
| 78 | Turning on an earlier reminder fires it at once **(fixed)** | Reminders | `controller.rs:856-878` | Mark passed ones as sent when the choices change | Read |
| 79 | Snooze comes back for an assignment that's done, and is lost on a restart **(fixed)** | Reminders | `controller.rs:2019` | Check `done`; keep the reminder unsent until the snooze is shown | Read |
| 80 | Notification buttons do nothing when the item was changed **(fixed)** | Reminders | `controller/online.rs:64-83`, `checklist.rs:276` | Open the app instead | Read |
| 81 | Pasted text with an invisible line break makes a notification fail **(fixed)** | Reminders | `crates/platform/src/toast_xml.rs:48` | Replace control characters with a space | Read |
| 82 | Your own sound file stops when the banner slides away (about 5 s) **(not a bug)** | Reminders | `win.rs:84-86` | None: the owner tried it on Windows on 24 December 2026, and it doesn't happen | Not a bug |
| 83 | Reminder times written by hand in the file are dropped when an event is edited **(fixed)** | Reminders | `events.rs:165` | Keep unknown times | Read |
| 84 | Save, Join, Add course and the nav bar don't react to a press; about 60 of 81 things don't | Motion | `dialog.slint:131`, `navbar.slint:9`, `sidebar.slint:794` | The shared `Pressable` | Read |
| 85 | Nav bar labels wait 0.6 s every time, and appear without a fade | Motion | `navbar.slint:48-57` | Show the next label at once when one is open; 125 ms fade | Read |
| 86 | Pages (Calendar, Checklist) and ticked rows change in one frame | Motion | `app.slint:252`, `checklist.slint:223` | A short fade for pages; rows fold away | Read |
| 87 | Pickers and the class card grow from their centre, not from what you clicked; the time picker isn't springy | Motion | `dialog.slint:176`, `picker.slint:253` | Set `transform-origin`; build the time picker on `FloatingCard` | Read |
| 88 | The bump for a second message moves a third of a pixel | Motion | `editor.slint:1516` | A kick of about 26 | Read |
| 89 | Icons change colour at once while their fill takes 150 ms | Motion | `navbar.slint:21, 30`, `widgets.slint:737` | Animate both | Read |
| 90 | A message under a resting mouse keeps the window redrawing | Motion | `editor.slint:1527` | Don't read the clock while hovered | Read |
| 91 | Changing the theme fades only the window background, so text and background don't match for 0.26 s | Motion | `app.slint:92` | Remove that fade | Read |
| 92 | Confetti is dragged down with its note | Motion | `cheer.slint:38, 115` | Start it when the note lands | Read |
| 93 | The Day strip's ink can land beside its day | Motion | `sidebar.slint:650-667` | Don't count the leaving day | Read |
| 94 | Curves and durations are typed by hand in about 20 places | Motion | `timetable.slint:184`, `editor.slint:1196` and others | Named values in `Theme` | Read |
| 95 | The side panel can be made narrower than its contents | Layout | `app.slint:73` | Smallest width about 290 px | Read |
| 96 | Nothing shows that a list goes on **(fixed)** | Layout | `sidebar.slint:496`, `checklist.slint:218` | Use the calendar's small arrow | Seen |
| 97 | The Week and Day labels slide about 17 px when switching; Save moves down when a problem shows | Layout | `sidebar.slint:25`, `event.slint:308` | Reserve the space | Read |
| 98 | The same thing looks different in different windows (12 cases: paddings, Save size, close buttons, chips, "Color"/"colour") | Layout | `dialog.slint`, `editor.slint`, `event.slint`, `checklist.slint` | Shared parts, one spelling | Read |
| 99 | Undo and Reload don't say what they did **(fixed)** | App | `controller.rs:888, 1537` | "Brought back CS 201", "Reloaded. 6 courses." | Read |
| 100 | Ctrl+N and Ctrl+Z work behind the welcome tour **(fixed)** | App | `app.slint:149-162` | Ignore them during the tour | Read |
| 101 | A hidden course has Edit and Delete only on right-click | App | `sidebar.slint:409` | Open its card on a click | Read |
| 102 | Test mode still changes the real "Start with Windows" **(fixed)** | App | `controller.rs:471` | Grey it out while testing | Read |
| 103 | File warnings are always in English **(fixed)** | App | `crates/storage/src/lib.rs:142-194` | Translate them in Slint | Seen |
| 104 | "1 credit hours"; time ranges change direction in Arabic | Languages | `state.slint:727`, `crates/i18n/src/lib.rs` | A plural phrase; one direction mark | Read |

All of these are Small, except the press feedback, the row animations and the shared parts (Medium).

## About the code

The crates, dependencies and installer are in good shape. Users never see these, but they slow down future work.

| # | What | Size | Details |
|---|---|---|---|
| 105 | Split `controller.rs` (3,272 lines) before attendance | Medium | Every feature lands in it. In this order, each a plain move with tests in between: `dev.rs` (lines 2768-3086), `sounds.rs` (2218-2346), **`reminders.rs`** (1976-2216, 2348-2397), then events and calendar, then the course editor. Do the reminders part before v0.8, because attendance adds notification buttons there. Stop at about 1,500 lines. |
| 106 | Nothing tests what the controller does | Medium | 154 tests pass and cover the rules well, but 4,071 controller lines have 2 tests. Most of the High findings live there. Start with four tests that drive the window through Slint's testing backend: pause, Undo with a checklist line open, two quick ticks, and "Undo after each kind of change restores the file". |
| 107 | Five gaps in CI | Small | (1) Start the finished `.exe` before a release. (2) `--locked` everywhere. (3) A push to `main` cancels a running release. (4) The "already published" check treats a network error as "not published". (5) Pin the actions to commits. |
| 108 | One place that gives the keyboard back | Small | The same list is written five times in `app.slint:383-487`, and they already differ. One `keys-back()` function. |
| 109 | Rows written twice for Arabic | Large | 137 pairs. Slint 1.19's `FlexboxLayout` can run backwards; try it on one row first (`checklist.slint:533`), don't convert everything. |
| 110 | The `App` global has 221 names | Medium | Move settings, messages and the calendar month into their own globals (about 80 names). |
| 111 | Documents that are no longer true | Small | `SECURITY.md` says web pages only open from About, but Join opens class links; fixed in v0.7.1. `README.md:92-102` describes the old card and Settings. `CONTRIBUTING.md` undersells what a new language needs. |
| 112 | Dead code and misleading comments | Small | About 20 unused names (`Editor.set-start`, `App.clash-count`, `Course::problems`…), 12 wrong comments, two `__pycache__` folders in Git. |
| 113 | Copies worth joining when you're next in there | Medium | The hour grid in Week and Day view, "one tap waits, a double-click edits", and the toast and small windows living inside `editor.slint`. |

## Ideas

Not bugs. Best first.

1. **Add to the checklist from the side panel** (Medium). A one-line box there, instead of leaving the timetable for "bring lab coat".
2. **A "Now" button after scrolling away** (Small). Today only switching views brings you back.
3. **Redo with Ctrl+Y** (Medium). One Undo can take back a whole run of clashing changes.
4. **Type a time straight away in the time picker** (Medium). "1330" when it opens; the app already understands it elsewhere.
5. **The full name in the hover tip** when it's cut off (Small).

Two that challenge your choices:

6. **Fade finished classes less, 70 % instead of 45 %** (Small). Their text is only about 2:1 in light mode, so this morning's room can't really be read. Compare pictures first.
7. **Four digits in the course code** (Small). Type 1101 and the box silently keeps 110, which can be another course's code.

## Decisions

Decided on 23 December 2026:

**Semesters** (finding 16):

- The start and end dates are required. The end date is still the last day of classes.
- The **current semester** is found by date. It lasts until its last exam is over, or until the next semester starts.
- Only the current semester feeds the Now card, the countdown, class moments and reminders. The app always starts on it.
- Another semester can be opened and edited. A small label says it isn't the current one, and nothing else changes.
- Semesters can't overlap. The editor explains which one is in the way.
- Between semesters: a break message with the next start ("Semester break. Fall starts in 12 days"). No class reminders; plans and the checklist keep working.
- Semesters saved without dates: a window asks at start for the one in use. If it's closed, that semester keeps working as today, and the app asks again next time.
- The welcome tour fills in the dates on the study week step: this week until 16 weeks later, changed with a tap.

**Hidden courses:**

- A course hidden as "Classes finished" keeps its exam and assignment reminders. One hidden as "Dropped" doesn't, and leaves the countdown too. Today both still remind (`due_events` and `next_exam` don't look at `hidden`). Size: Small.

## Future task: a worst-case schedule in Dev options

Size: Medium. A button "Load the worst case" beside "Load the test schedule" (`app/ui/devtools.slint:141`, `app/src/devtools.rs`), so every new screen can be tried with awful data, also on Windows. It should move all its dates to the current week and hold:

- 13 courses and 43 hours: a 63-letter name in 3 languages, one-letter names, one endless word, emoji in names, Arabic mixed with Latin and digits, empty fields
- five classes at once, 8 class times in one course, 4 custom reminder times, an overnight and a 20-minute class, a hidden course with a long reason
- 14 events with five on one day, a whole week off with a long name, weekly plans during it
- 60 checklist lines in every group
- semesters with long, short and Arabic names

## Check on Windows

These can't be judged outside Windows:

- **Sound:** start the app with no sound device, let a reminder come, plug one in, then send a test alarm (14)
- **Notifications:** Done, Join and Snooze for plans and the checklist; Done on one of two assignments due at the same time (10)
- **Blocked notifications** with the Alarm style: no sound now. With Do not disturb, an alarm still rings; stop it from the tray (48)
- **Start with Windows** after moving the portable folder (49)
- **Animations off** in Windows' settings (40)
- **The hover fix**, at your own display scaling
- Teams and Zoom links, all interaction sounds, and touch screens

## Checked and fine

No need to test these again soon:

- Test mode never writes over your real schedule.
- Overnight classes, semester dates, holidays and clock changes follow the rules correctly.
- Links: only `https`, and tricks such as `javascript:` or `user@host` are refused.
- Editing a course keeps its links, colour, emoji, reminders and names in other languages.
- Translations are complete; every plural has all its forms.
- Popups, menus and pickers stay inside the window. Springs turn around properly when interrupted.
- Nothing redraws while the app is idle, except the message case in the Low list.
- With 13 courses, five classes at once and 60 to-dos, nothing crashed.
