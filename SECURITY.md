# Security policy

## Supported versions

Security fixes go into the latest release. Please update before reporting.

## Reporting a vulnerability

Please **don't open a public issue** for security problems. Instead, report them privately through GitHub: go to the repository's **Security** tab and choose **Report a vulnerability**.

Include what you found, how to reproduce it, and which version you used. You'll get a reply within a week, and a fix or a plan as soon as possible after that. Once fixed, the report is credited in the release notes unless you'd rather stay anonymous.

## What Dili Schedule does and doesn't do

- It works **offline**. It sends no data anywhere and has no telemetry or accounts.
- It only reads and writes its own files: `schedule.toml` and `settings.toml` in `%APPDATA%\Dili Schedule` (or the `data` folder in portable mode).
- It opens web pages only when you press a link in Settings → About.
- Every release is built from this repository by GitHub Actions; `SHA256SUMS.txt` on each release lets you verify the files.
- Dependencies are checked for known vulnerabilities on every change ([cargo-deny](https://github.com/EmbarkStudios/cargo-deny)) and kept up to date by Dependabot.
