# Contributing to Dili Schedule

Thanks for helping! Bug reports, ideas, translations and code are all welcome.

## Reporting a bug or suggesting a feature

Open an [issue](https://github.com/MandiliCode/dili-schedule/issues/new/choose) and pick the matching form. For bugs, the app version (Settings → About) and your Windows version help a lot.

## Translations

UI text lives in `app/ui/*.slint` inside `@tr("…")`. Translations are gettext files in `app/translations/<language>/LC_MESSAGES/dili-schedule.po`.

- To fix a translation, edit the `.po` file.
- To add a language, add it to `LANGUAGES` in `crates/i18n/src/lib.rs` (name, direction, AM/PM, month names) and create its `.po` file. `python3 scripts/check_translations.py --list` prints every string to translate.
- `python3 scripts/check_translations.py` must report every language as complete; CI checks this.

The Arabic translation uses a friendly, everyday Saudi tone ("يا هلا", "بكرة", "الحين") rather than formal Arabic. Please keep it that way.

## Working on the code

You need [Rust](https://rustup.rs) (stable). On Linux, also `libfontconfig1-dev libxkbcommon-dev libasound2-dev`.

```sh
cargo run -p dili-schedule -- --data-dir ./dev-data   # run with a throwaway data folder
cargo run -p dili-schedule -- --now "Tue 10:15"       # pretend it's a given moment
cargo test --workspace
```

Before opening a pull request, run what CI runs:

```sh
cargo fmt --all
cargo clippy --workspace --all-targets --features dili-schedule/dev-screenshot -- -D warnings
cargo test --workspace
python3 scripts/check_translations.py
```

`scripts/screenshots.sh` renders every screen to PNG (Linux, needs `xvfb-run`). CI uploads these screenshots for each pull request, so UI changes can be reviewed without building.

### Where things go

- Rules about the schedule (times, clashes, what's next): `crates/core`, with unit tests.
- Reading and writing files: `crates/storage`.
- Formatting times, dates and numbers per language: `crates/i18n`.
- Anything that talks to Windows (notifications, registry, tray behaviour): `crates/platform`. Keep `unsafe` there, small and commented; the Windows CI job is the only place it's compiled.
- Screens and visuals: `app/ui`. Colors and sizes come from `theme.slint`; don't hard-code them elsewhere.
- Glue between the UI and the rest: `app/src/controller.rs` and `app/src/view.rs`.

Keep `core`, `storage` and `i18n` free of `unsafe` code (they `#![forbid(unsafe_code)]`).

When the Windows CI job fails, its compiler errors are copied into the run's annotations (readable on the run's summary page).

### Pull requests

- Keep each pull request to one change, and describe what it does and why.
- Add or update tests for changes in the library crates.
- Add a line under **Unreleased** in `CHANGELOG.md` for anything a user would notice.

## Releasing (maintainers)

1. Move the **Unreleased** notes in `CHANGELOG.md` under a new version heading. Every release needs a new version: the release button refuses to overwrite a published one.
2. Set the same version in `Cargo.toml` (`[workspace.package] version`).
3. Commit and push to `main`.
4. On GitHub: **Actions → CI → Run workflow**, tick **Draft a release**, and run it.
5. CI checks everything, builds the installer and portable zip, and drafts a GitHub Release. Review it on the Releases page and press **Publish release**; that creates the `v0.2.0` tag.

## Code of conduct

Everyone taking part is expected to follow the [Code of Conduct](CODE_OF_CONDUCT.md).
