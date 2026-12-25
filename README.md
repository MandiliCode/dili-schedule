<p align="center">
  <img src="assets/icon.png" width="104" alt="Dili Schedule icon">
</p>

<h1 align="center">Dili Schedule</h1>

<p align="center">
  <b>Your university week at a glance.</b><br>
  A fast, good-looking class schedule for Windows 11, in English, العربية and Bahasa Indonesia.
</p>

<p align="center">
  <a href="https://github.com/MandiliCode/dili-schedule/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/MandiliCode/dili-schedule?label=download&color=4a3aa7"></a>
  <a href="https://github.com/MandiliCode/dili-schedule/actions/workflows/ci.yml"><img alt="CI" src="https://github.com/MandiliCode/dili-schedule/actions/workflows/ci.yml/badge.svg"></a>
  <img alt="Windows 10 and 11" src="https://img.shields.io/badge/Windows-10%20%7C%2011-0078d4">
  <a href="LICENSE"><img alt="MIT license" src="https://img.shields.io/github/license/MandiliCode/dili-schedule?color=2c6612"></a>
  <img alt="Made with Rust" src="https://img.shields.io/badge/made%20with-Rust-b7410e">
</p>

<p align="center">
  <img src="docs/screenshots/main-light.png" width="49%" alt="Weekly schedule in light mode">
  <img src="docs/screenshots/main-dark.png" width="49%" alt="Weekly schedule in dark mode">
</p>

## Features

- 🗓️ **The whole week on one screen.** Class blocks are sized to their real times, a live red line and time pill mark the current time, and the week's finished classes fade.
- 📅 **Or one day at a time.** The Day view shows wide blocks with every detail; switch with Tab, step through days with A and D or the arrow keys.
- 🔔 **Reminders before class.** A notification or a ringing alarm, as early as you like, with snooze. Pick a sound (or your own MP3/WAV) and a volume. Set it per course, or pause it for a day.
- 🧭 **Lives in the tray.** Close the window and it keeps waiting there; it can start with Windows too.
- ⏱️ **Now and next.** The Now card shows the class you're in with a countdown and what comes after, the next class, or a friendly "that's it for today".
- ☀️ **Today in one line.** "2 classes left today · free after 1:50 PM".
- ✏️ **Edit right in the app.** Add and change courses with tap-friendly time pickers, hold a class to move it, double-click a class to edit it or an empty spot to add a plan, right-click for everything else (like adding a quiz to that very class), and undo anything.
- 🔎 **Course details on tap.** Tap a class or a course in the side panel to see its CRN, section, instructor, rooms and times in a popup.
- 🙈 **Hide a course for a while,** e.g. when its classes have finished. It stays in your course list, one click brings it back.
- 🚫 **Cancel a class this week** when it isn't happening: it's marked "Cancelled", reminders and the Now card skip it, and next week it's back by itself.
- 🎨 **Your colours and emoji.** Nine bright colours or any colour from the hue ring, plus an optional emoji per course.
- 🗓️ **A calendar for the big days.** Quizzes, exams, assignments, holidays and your own events on a month view, with their own reminders and a countdown to the next one. Double-click a date to open its week.
- 🏋️ **Plans, too.** Gym, work, studying or an outing, every week or just once, as dashed blocks beside your classes. The weekend shows up only when you have something on.
- ✅ **A checklist that knows your classes.** "Before next class" finds the date by itself, assignments show up on their own, and ticking the last thing for today gets confetti.
- 🎯 **Attendance ("Can I skip?").** Know how many classes you can safely miss per course (whole-semester percentage or fixed count), with a quiet *"Were you there?"* prompt after class, an **Unconfirmed** catch-up queue, lates and excused tracking, and live skip pills in the course list.
- 💻 **Online classes.** Paste the Teams, Zoom, Meet or Blackboard link once, and Join is one click away: on the class, on the Now card and on the reminder.
- 🌙 **Classes past midnight.** 23:30 to 01:00 is fine: it stays one block, with a line and a small moon at midnight.
- 🗂️ **Semesters.** Keep each semester's schedule, and switch between them. Add the first and last day, and the app leaves you alone in the break.
- ⚠️ **Clash detection.** Overlapping classes are marked in red, also while you drag one, and you're told when a change makes two classes overlap.
- 🌍 **Three languages.** English, Arabic (full right-to-left layout) and Indonesian, switchable any time (with a silly two-second loading card).
- 🌗 **Light, dark, or follow Windows,** with springy, lively animations throughout: classes tilt as you drag them and wobble into place (they calm down when Windows' "Animation effects" is off).
- 🎉 **Little moments.** A short note when a class starts or ends, confetti after the last one, emoji that wiggle and hop. All can be switched off.
- 👋 **Friendly first launch.** A short welcome tour sets up your language, look and study week.
- 🔒 **Private by design.** Works offline. No accounts, no tracking, no ads.

<p align="center">
  <img src="docs/screenshots/calendar.png" width="49%" alt="The calendar with quizzes, exams and a holiday">
  <img src="docs/screenshots/day-dark.png" width="49%" alt="Day view in dark mode">
</p>
<p align="center">
  <img src="docs/screenshots/plans.png" width="49%" alt="Classes and plans side by side, with a weekend column">
  <img src="docs/screenshots/checklist.png" width="49%" alt="The checklist">
</p>
<p align="center">
  <img src="docs/screenshots/overnight.png" width="49%" alt="A class that runs past midnight">
  <img src="docs/screenshots/hidden-course.png" width="49%" alt="A hidden course in the course list">
</p>
<p align="center">
  <img src="docs/screenshots/editor.png" width="49%" alt="Course editor">
  <img src="docs/screenshots/popup.png" width="49%" alt="Course details popup">
</p>
<p align="center">
  <img src="docs/screenshots/editor-arabic.png" width="49%" alt="Course editor in Arabic">
  <img src="docs/screenshots/main-arabic.png" width="49%" alt="Arabic, right-to-left, dark mode">
</p>

Coming next: themes, extras and more. See the [roadmap](docs/ROADMAP.md).

## Download

Get the latest version from the **[Releases page](https://github.com/MandiliCode/dili-schedule/releases/latest)**:

| File | Choose this if… |
|---|---|
| `DiliSchedule-<version>-Setup-x64.exe` | You want it installed normally. No admin rights needed; adds a Start menu shortcut and an uninstaller. |
| `DiliSchedule-<version>-Portable-x64.zip` | You'd rather not install anything. Unzip anywhere (even a USB stick) and run. Your data stays in the same folder. |

Works on Windows 10 (1809) and newer, 64-bit. Designed for Windows 11.

> [!NOTE]
> **"Windows protected your PC"?** Dili Schedule isn't code-signed yet, so Windows SmartScreen doesn't recognise it. Choose **More info → Run anyway**. Every release is built from this repository's source code by GitHub Actions, and `SHA256SUMS.txt` lets you check the files.

## Using it

On first launch, a short tour asks for your language, look and study week. You can start with a sample schedule to try things out.

**Adding your courses:** press **Add course** (or Ctrl+N). Tap a class to see it, then **Edit** or **Delete**. Hold a class for a second to pick it up and move it, or hold its bottom edge to change when it ends. Made a mistake? **Undo** or Ctrl+Z. Press Esc to show or hide Settings.

**Reminders:** on by default, 10 minutes before each class. In **Settings → Reminders** choose how early, notification or alarm, the sound and the snooze length. Each course can have its own reminder times (or none) in the course editor. Reminders arrive while Dili Schedule is running: closing the window keeps it in the tray, and **Settings → Windows → Start with Windows** starts it quietly when you sign in. Right-click the tray icon to pause reminders for today or quit.

**Plans and the checklist:** press **Plan**, or double-click an empty spot in the timetable. The checklist button in the bar on the right opens the whole list; the side panel shows the next three things. Right-click a class to add something about it.

**Online classes:** turn on **Online course** in the course editor and paste the link. For a single class, tap it and switch on **Online this week**.

**Semesters:** Settings → Semesters lets you start a new semester (empty, or copying your courses), rename one, or switch between them.

Everything saves automatically to `schedule.toml`, a plain text file you can also edit by hand (Settings → Schedule file); the app loads your changes when you save it. A copy is kept once a day as `schedule.backup.toml`.

**Where your data lives:** `%APPDATA%\Dili Schedule`, or the `data` folder next to the app in the portable version. Uninstalling keeps your data.

**Updating:** download the new installer from Releases and run it. It replaces the old version and keeps your schedule and settings. For the portable version, replace `Dili Schedule.exe` and keep the `data` folder.

## For developers

Dili Schedule is written in [Rust](https://www.rust-lang.org) with the [Slint](https://slint.dev) UI toolkit.

```sh
cargo run -p dili-schedule     # run the app
cargo test --workspace         # run the tests
```

| Part | What it does |
|---|---|
| [`crates/core`](crates/core) | Courses, times and the rules: what's on now, what's next, which classes clash. No UI or OS code, fully unit-tested. |
| [`crates/storage`](crates/storage) | Versioned settings and schedule files, safe saving, portable mode. |
| [`crates/i18n`](crates/i18n) | Languages, dates, 12/24-hour times, Arabic-Indic digits. |
| [`crates/platform`](crates/platform) | Windows integration: notifications, start with Windows, single instance. Does nothing on other systems. |
| [`app/src`](app/src) | Connects the UI to the rest. |
| [`app/ui`](app/ui) | The interface, one Slint file per part. |
| [`app/translations`](app/translations) | Arabic and Indonesian text. |
| [`installer`](installer) | Windows installer (Inno Setup). |

See [CONTRIBUTING.md](CONTRIBUTING.md) for setup, checks, translations and how releases are made. Bug reports and ideas are welcome in [Issues](https://github.com/MandiliCode/dili-schedule/issues).

## Credits

- UI built with [Slint](https://slint.dev).<br>
  <a href="https://slint.dev"><img src="https://raw.githubusercontent.com/slint-ui/slint/master/logo/MadeWithSlint-logo-whitebg.png" alt="Made with Slint" height="44"></a>
- Fonts: [Schibsted Grotesk](https://github.com/schibsted/schibsted-grotesk), [IBM Plex Mono and IBM Plex Sans Arabic](https://github.com/IBM/plex), all under the SIL Open Font License (see `app/ui/fonts`).
- Emoji: [Fluent Emoji](https://github.com/microsoft/fluentui-emoji) by Microsoft, MIT License (see `app/ui/emoji`).

## License

[MIT](LICENSE) © 2026 MandiliCode
