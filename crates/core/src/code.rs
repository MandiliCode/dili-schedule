//! Course codes as two parts: up to 4 letters (any language, shown in capitals)
//! and up to 4 digits, like "CS 201" or "CS 1101". The editor has one box for each.
//!
//! Codes saved by older versions can be anything ("CS-201L", "MATH20201"); they still load
//! and show exactly as they are. `CodeParts::split` only says whether one fits the boxes.

/// Most letters in a code.
pub const MAX_CODE_LETTERS: usize = 4;
/// Most digits in a code.
pub const MAX_CODE_DIGITS: usize = 4;

/// The two parts of a course code, as the editor shows them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CodeParts {
    /// Up to 4 letters, in capitals where the script has them.
    pub letters: String,
    /// Up to 4 digits, always 0–9.
    pub digits: String,
}

impl CodeParts {
    /// Splits a saved code into letters and digits, or `None` when it doesn't fit the two
    /// boxes (then the editor keeps showing it as one piece of text).
    ///
    /// Accepted: letters, then digits, with one optional space or hyphen between them
    /// ("CS 201", "cs201", "CS-201", "MATH", "101", "عال ١٠١"). The letters may be in any
    /// language; Arabic-Indic digits are read as 0–9.
    pub fn split(code: &str) -> Option<Self> {
        let code = code.trim();
        if code.is_empty() {
            return Some(Self::default());
        }
        let letters: String = code.chars().take_while(|c| c.is_alphabetic()).collect();
        let rest = code[letters.len()..].trim_start_matches([' ', '-']);
        // At most one separator, and only between letters and digits.
        let separators = code.len() - letters.len() - rest.len();
        if separators > 1 || (separators == 1 && (letters.is_empty() || rest.is_empty())) {
            return None;
        }
        if !rest.chars().all(|c| ascii_digit(c).is_some()) {
            return None;
        }
        let digits: String = rest.chars().filter_map(ascii_digit).collect();
        if letters.chars().count() > MAX_CODE_LETTERS || digits.len() > MAX_CODE_DIGITS {
            return None;
        }
        Some(Self { letters: letters.to_uppercase(), digits })
    }

    /// Cleans what was typed in the letters box: letters only, in capitals, at most 4.
    pub fn clean_letters(typed: &str) -> String {
        typed.chars().filter(|c| c.is_alphabetic()).flat_map(char::to_uppercase).take(MAX_CODE_LETTERS).collect()
    }

    /// Cleans what was typed in the digits box: digits only (Arabic-Indic read as 0–9), at most 4.
    pub fn clean_digits(typed: &str) -> String {
        typed.chars().filter_map(ascii_digit).take(MAX_CODE_DIGITS).collect()
    }

    /// The code as it's saved: "CS 201", or just one part when the other is empty.
    pub fn join(&self) -> String {
        let letters = Self::clean_letters(&self.letters);
        let digits = Self::clean_digits(&self.digits);
        match (letters.is_empty(), digits.is_empty()) {
            (false, false) => format!("{letters} {digits}"),
            (false, true) => letters,
            _ => digits,
        }
    }
}

/// 0–9 for a digit in Latin, Arabic-Indic or Eastern Arabic-Indic (Persian) form.
fn ascii_digit(c: char) -> Option<char> {
    let value = match c {
        '0'..='9' => c as u32 - '0' as u32,
        '٠'..='٩' => c as u32 - '٠' as u32,
        '۰'..='۹' => c as u32 - '۰' as u32,
        _ => return None,
    };
    char::from_digit(value, 10)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parts(letters: &str, digits: &str) -> Option<CodeParts> {
        Some(CodeParts { letters: letters.into(), digits: digits.into() })
    }

    #[test]
    fn splits_codes_that_fit() {
        assert_eq!(CodeParts::split("CS 201"), parts("CS", "201"));
        assert_eq!(CodeParts::split("cs201"), parts("CS", "201"));
        assert_eq!(CodeParts::split("MATH-202"), parts("MATH", "202"));
        assert_eq!(CodeParts::split("MATH2020"), parts("MATH", "2020"));
        assert_eq!(CodeParts::split("CS 1101"), parts("CS", "1101"));
        assert_eq!(CodeParts::split("  ENG 1 "), parts("ENG", "1"));
        assert_eq!(CodeParts::split("ENG"), parts("ENG", ""));
        assert_eq!(CodeParts::split("101"), parts("", "101"));
        assert_eq!(CodeParts::split("عال ١٠١"), parts("عال", "101"));
        assert_eq!(CodeParts::split(""), parts("", ""));
    }

    #[test]
    fn keeps_old_codes_that_dont_fit() {
        for code in ["CS-201L", "MATH20201", "PHYSX 110", "CS  201", "CS 2 01", "-201", "CS-", "C++ 1", "CS 201 A"] {
            assert_eq!(CodeParts::split(code), None, "{code}");
        }
    }

    #[test]
    fn cleans_typing() {
        assert_eq!(CodeParts::clean_letters("cs 2x"), "CSX");
        assert_eq!(CodeParts::clean_letters("abcdef"), "ABCD");
        assert_eq!(CodeParts::clean_letters("عال1"), "عال");
        assert_eq!(CodeParts::clean_digits("2a0١98"), "2019");
        assert_eq!(CodeParts::clean_digits("۱۲"), "12");
    }

    #[test]
    fn joins() {
        assert_eq!(CodeParts { letters: "cs".into(), digits: "201".into() }.join(), "CS 201");
        assert_eq!(CodeParts { letters: "MATH".into(), digits: "".into() }.join(), "MATH");
        assert_eq!(CodeParts { letters: "".into(), digits: "١٠١".into() }.join(), "101");
        assert_eq!(CodeParts::default().join(), "");
    }
}
