# Security policy

## Supported versions

Security fixes go into the latest release. Please update before reporting.

## Reporting a vulnerability

Please **don't open a public issue** for security problems. Instead, report them privately through GitHub: go to the repository's **Security** tab and choose **Report a vulnerability**.

Include what you found, how to reproduce it, and which version you used. You'll get a reply within a week, and a fix or a plan as soon as possible after that. Once fixed, the report is credited in the release notes unless you'd rather stay anonymous.

## What Dili Schedule does and doesn't do

- It works **offline**. It sends no data anywhere and has no telemetry or accounts.
- It only reads and writes its own files: `schedule.toml` (and copies of it), `settings.toml`, `crash.log` and its icon in `%APPDATA%\Dili Schedule` (or the `data` folder in portable mode).
- In the registry it writes only under your user (no admin rights): its name and icon for notifications (`HKCU\Software\Classes\AppUserModelId\MandiliCode.DiliSchedule`) and, if you turn on Start with Windows, one value under `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`. Uninstalling removes both. It also reads whether Task Manager switched that entry off (`…\Explorer\StartupApproved\Run`), and removes that mark when you turn Start with Windows back on.
- It opens web pages only when you press something: a link in Settings → About, or **Join** on an online class (its card, the Now card or its reminder). Join opens the link you saved for that class, and only if it starts with `https://`. The app never opens or checks a link by itself.
- Every release is built from this repository by GitHub Actions; `SHA256SUMS.txt` on each release lets you verify the files.
- Dependencies are checked for known vulnerabilities on every change ([cargo-deny](https://github.com/EmbarkStudios/cargo-deny)) and kept up to date by Dependabot.
