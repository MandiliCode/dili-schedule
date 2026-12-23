//! Reading what Windows keeps about "Start with Windows" (tested on Linux too).

/// The program in a startup entry: `"C:\Apps\dili-schedule.exe" --background`.
pub fn program(command: &str) -> &str {
    let command = command.trim();
    match command.strip_prefix('"') {
        Some(rest) => rest.split('"').next().unwrap_or_default(),
        None => command.split(" --").next().unwrap_or_default(),
    }
}

/// Windows doesn't tell capitals and small letters apart in paths.
pub fn same_path(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

/// Whether Task Manager (or Windows' own Settings) switched the entry off. The entry itself
/// stays; the choice is kept beside it as 12 bytes: the first is 2 or 6 for on and 3 for off.
pub fn switched_off(choice: &[u8]) -> bool {
    choice.first().is_some_and(|b| b % 2 == 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_program_of_an_entry() {
        assert_eq!(program(r#""C:\My Apps\dili-schedule.exe" --background"#), r"C:\My Apps\dili-schedule.exe");
        assert_eq!(program(r"C:\Apps\dili-schedule.exe --background"), r"C:\Apps\dili-schedule.exe");
        assert_eq!(program(""), "");
        assert!(same_path(r"C:\Apps\Dili.exe", r"c:\apps\dili.EXE"));
        assert!(!same_path(r"C:\Apps\Dili.exe", r"D:\Apps\Dili.exe"));
    }

    #[test]
    fn reads_task_managers_choice() {
        assert!(!switched_off(&[2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]));
        assert!(!switched_off(&[6, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]));
        assert!(switched_off(&[3, 0, 0, 0, 0x5C, 0x1B, 0x90, 0xA4, 0x07, 0x74, 0xDC, 0x01]));
        assert!(!switched_off(&[]));
    }
}
