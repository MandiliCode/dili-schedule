//! A crash leaves a trace: `crash.log` in the data folder, for bug reports.

use std::{
    fs,
    io::Write,
    panic::PanicHookInfo,
    path::{Path, PathBuf},
};

const FILE: &str = "crash.log";
/// Older crashes go when it gets bigger than this.
const LIMIT: u64 = 64 * 1024;

/// From now on a crash is written down before the app closes.
pub fn write_crashes_to(dir: &Path) {
    let path = dir.join(FILE);
    let usual = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let _ = add(&path, &describe(info));
        usual(info);
    }));
}

/// When, which version, where in the code, and what it said. Nothing from the schedule.
fn describe(info: &PanicHookInfo) -> String {
    let said = info.payload_as_str().unwrap_or("(no message)");
    let place = info.location().map(ToString::to_string).unwrap_or_default();
    let now = jiff::ZonedDateTime::now().strftime("%Y-%m-%d %H:%M:%S %:z").to_string();
    let (version, os, arch) = (env!("CARGO_PKG_VERSION"), std::env::consts::OS, std::env::consts::ARCH);
    format!("{now}\nDili Schedule {version} ({os} {arch})\n{place}\n{said}\n\n")
}

fn add(path: &PathBuf, text: &str) -> std::io::Result<()> {
    let too_big = fs::metadata(path).is_ok_and(|m| m.len() > LIMIT);
    let mut file = fs::File::options().create(true).append(!too_big).write(true).truncate(too_big).open(path)?;
    file.write_all(text.as_bytes())?;
    file.sync_all()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crashes_are_added_up_to_a_limit() {
        let path = std::env::temp_dir().join(format!("dili-crash-test-{}.log", std::process::id()));
        let _ = fs::remove_file(&path);
        add(&path, "one\n").unwrap();
        add(&path, "two\n").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "one\ntwo\n");
        add(&path, &"x".repeat(LIMIT as usize)).unwrap();
        add(&path, "new\n").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "new\n");
        fs::remove_file(&path).unwrap();
    }
}
