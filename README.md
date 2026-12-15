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

- 🗓️ **The whole week on one screen.** Class blocks are sized to their real times, and a live red line marks the current time.
- ⏱️ **Now and next.** See the class you're in and the minutes left, or what's coming up and when.
- ☀️ **Today in one line.** "2 classes left today · free after 1:50 PM".
- 🔎 **Course details on tap.** Tap a class or a course chip to see its CRN, section, instructor, rooms and times in a popup.
- ⚠️ **Clash detection.** Overlapping classes are marked in red.
- 🌍 **Three languages.** English, Arabic (full right-to-left layout) and Indonesian, switchable instantly.
- 🌗 **Light, dark, or follow Windows,** with smooth animations throughout.
- 👋 **Friendly first launch.** A short welcome tour sets up your language, look and study week.
- 🔒 **Private by design.** Works offline. No accounts, no tracking, no ads.

<p align="center">
  <img src="docs/screenshots/popup.png" width="49%" alt="Course details popup">
  <img src="docs/screenshots/main-arabic.png" width="49%" alt="Arabic, right-to-left, dark mode">
</p>

Coming next: reminders before class, an exam calendar, attendance tracking with "Can I skip?", themes and more. See the [roadmap](docs/ROADMAP.md).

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

**Adding your courses:** until the in-app editor arrives (v0.3), your courses live in a simple text file. Open it from **Settings → Schedule file → Open**, edit, save, then press **Reload**:

```toml
version = 1
week = ["Sun", "Mon", "Tue", "Wed", "Thu"]

[[courses]]
code = "CS 201"
name = { en = "Data Structures", ar = "هياكل البيانات" }   # or simply: name = "Data Structures"
color = "violet"        # gray, violet, aqua, orange, magenta, blue, yellow, green, red
crn = "40112"           # optional
section = "A1"          # optional
units = 3               # optional
instructor = "Dr. Sara Ahmed"   # optional

[[courses.meetings]]
days = ["Sun", "Tue", "Thu"]
start = "08:00"         # 24-hour time
end = "08:50"
room = "B11-204"        # optional
```

If the file has a mistake, the app tells you what's wrong. If it can't be read at all, the app keeps the old file as `schedule.broken-1.toml` and starts fresh, so nothing is ever lost.

**Where your data lives:** `%APPDATA%\Dili Schedule`, or the `data` folder next to the app in the portable version. Uninstalling keeps your data.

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
| [`app/src`](app/src) | Connects the UI to the rest. |
| [`app/ui`](app/ui) | The interface, one Slint file per part. |
| [`app/translations`](app/translations) | Arabic and Indonesian text. |
| [`installer`](installer) | Windows installer (Inno Setup). |

See [CONTRIBUTING.md](CONTRIBUTING.md) for setup, checks, translations and how releases are made. Bug reports and ideas are welcome in [Issues](https://github.com/MandiliCode/dili-schedule/issues).

## Credits

- UI built with [Slint](https://slint.dev).<br>
  <a href="https://slint.dev"><img src="https://raw.githubusercontent.com/slint-ui/slint/master/logo/MadeWithSlint-logo-whitebg.png" alt="Made with Slint" height="44"></a>
- Arabic font: [IBM Plex Sans Arabic](https://github.com/IBM/plex), SIL Open Font License.

## License

[MIT](LICENSE) © 2026 MandiliCode
