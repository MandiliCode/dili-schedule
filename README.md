<p align="center">
  <img src="assets/icon.png" width="96" alt="Dili Schedule icon">
</p>

<h1 align="center">Dili Schedule</h1>

<p align="center">
  A sleek weekly class schedule for Windows 11, written in Rust.<br>
  English · العربية · Bahasa Indonesia
</p>

<p align="center">
  <img src="docs/screenshots/main-light.png" width="49%" alt="Light mode">
  <img src="docs/screenshots/main-dark.png" width="49%" alt="Dark mode">
</p>

## Features (v0.1)

- **Week at a glance**: class blocks sized to their real times, with a live red "now" line in today's column.
- **Now / Next card**: the class in progress with minutes left, or the next class and when it starts.
- **Focus a course**: tap a class or a course in the list to highlight it and see its details.
- **Clash detection**: overlapping classes get a red marker and a warning in the header.
- **Three languages**: English, Arabic (full right-to-left layout) and Indonesian, switchable live.
- **Light, dark or follow Windows**, with smooth animated transitions.
- **12- or 24-hour clock**, and optional Arabic-Indic digits (٠١٢٣).
- **Welcome tour** on first launch: language, look, study week, and a sample schedule to try things out.
- **Portable or installed**: your data stays in `%APPDATA%\Dili Schedule`, or next to the exe in portable mode.

<p align="center">
  <img src="docs/screenshots/main-arabic.png" width="49%" alt="Arabic, right-to-left">
  <img src="docs/screenshots/welcome.png" width="49%" alt="Welcome tour">
</p>

See [docs/ROADMAP.md](docs/ROADMAP.md) for what comes next: reminders, an exam calendar, attendance with "Can I skip?", themes and more.

## Download

Every push to `main` builds Windows downloads. Open the latest run under **Actions → CI**, and get **dili-schedule-windows-x64** from its *Artifacts*. It contains:

- `Dili Schedule.exe`: run it directly. Data goes to `%APPDATA%\Dili Schedule`.
- `dili-schedule-portable-windows-x64.zip`: unzip anywhere (a USB stick works). The `portable.txt` file inside makes the app keep its data in a `data` folder next to it.

Tagged releases with an installer come with v1.0. Until the app is code-signed, Windows SmartScreen may say "Windows protected your PC". Choose **More info → Run anyway**.

## Your schedule file

Until the in-app editor arrives (v0.3), courses live in `schedule.toml`. Open it from **Settings → Schedule file → Open**, edit, save, then press **Reload**.

```toml
version = 1
week = ["Sun", "Mon", "Tue", "Wed", "Thu"]

[[courses]]
code = "CS 201"
name = { en = "Data Structures", ar = "هياكل البيانات", id = "Struktur Data" }  # or just name = "Data Structures"
color = "violet"      # gray, violet, aqua, orange, magenta, blue, yellow, green, red
crn = "40112"         # optional
section = "A1"        # optional
units = 3             # optional
instructor = "Dr. Sara Ahmed"  # optional

[[courses.meetings]]
days = ["Sun", "Tue", "Thu"]
start = "08:00"       # 24-hour time
end = "08:50"
room = "B11-204"      # optional

[[courses.meetings]]
days = ["Mon"]
start = "10:00"
end = "11:40"
room = "Lab 3"
```

If the file has a mistake, the app shows what's wrong. If it can't be read at all, the app keeps the old file as `schedule.broken-1.toml` and starts fresh, so nothing is lost.

## Building from source

Requires [Rust](https://rustup.rs) (stable).

```sh
cargo run -p dili-schedule            # run the app
cargo test --workspace                # run the tests
python3 scripts/check_translations.py # every UI string translated?
```

Linux also needs `libfontconfig1-dev libxkbcommon-dev`. `scripts/screenshots.sh` renders every screen to PNG (needs `xvfb-run`).

Useful options for development: `--data-dir <folder>` (use a separate data folder) and `--now "Tue 10:15"` (pretend it's that time).

## How the code is organised

| Part | What it does |
|---|---|
| `crates/core` | Courses, meetings, times, and the rules: what's on now, what's next, which classes clash. No UI, no files, no Windows code, so all of it is unit-tested. |
| `crates/storage` | Reads and writes `schedule.toml` and `settings.toml`. Versioned files, safe saving (never half-written), portable mode. |
| `crates/i18n` | Languages, 12/24-hour times, AM/PM, Arabic-Indic digits. |
| `app/src` | The glue: `controller.rs` handles every button and setting, `view.rs` prepares data for the screen, `system.rs` has the OS-specific bits. |
| `app/ui` | The interface in Slint markup: one file per part (`timetable`, `parts`, `settings`, `welcome`, `widgets`, `theme`). |
| `app/translations` | Arabic and Indonesian text (`.po` files). |

Each version adds new crates instead of growing old ones: `platform` (tray, notifications, autostart) in v0.2, `import` (calendar files) in v0.4.

To **add a language**: add it to `LANGUAGES` in `crates/i18n`, create `app/translations/<code>/LC_MESSAGES/dili-schedule.po`, and run `scripts/check_translations.py --list` to see every string to translate.

## Credits

- Built with [Slint](https://slint.dev).<br>
  <a href="https://slint.dev"><img src="https://raw.githubusercontent.com/slint-ui/slint/master/logo/MadeWithSlint-logo-whitebg.png" alt="Made with Slint" height="48"></a>
- Arabic font: [IBM Plex Sans Arabic](https://github.com/IBM/plex) (SIL Open Font License).

## License

MIT. See [LICENSE](LICENSE).
