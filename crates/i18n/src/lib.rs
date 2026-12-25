//! Languages and locale-aware formatting.
//!
//! UI sentences are translated in the `.slint` files with `@tr(...)` and the
//! `.po` files under `app/translations/`. This crate covers what Rust formats:
//! clock times, AM/PM, and Arabic-Indic digits.
//!
//! To add a language: add an entry to [`LANGUAGES`] and a `.po` file.

#![forbid(unsafe_code)]

/// A language the app is translated into.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Language {
    /// ISO 639-1 code, also the `.po` folder name.
    pub code: &'static str,
    /// The language's own name, shown in the language picker.
    pub native_name: &'static str,
    pub right_to_left: bool,
    /// Whether the usual clock is 24-hour.
    pub uses_24h: bool,
    pub am: &'static str,
    pub pm: &'static str,
    /// Gregorian month names, January first.
    pub months: [&'static str; 12],
}

pub const LANGUAGES: [Language; 3] = [
    Language {
        code: "en",
        native_name: "English",
        right_to_left: false,
        uses_24h: false,
        am: "AM",
        pm: "PM",
        months: [
            "January",
            "February",
            "March",
            "April",
            "May",
            "June",
            "July",
            "August",
            "September",
            "October",
            "November",
            "December",
        ],
    },
    Language {
        code: "ar",
        native_name: "العربية",
        right_to_left: true,
        uses_24h: false,
        am: "ص",
        pm: "م",
        months: [
            "يناير",
            "فبراير",
            "مارس",
            "أبريل",
            "مايو",
            "يونيو",
            "يوليو",
            "أغسطس",
            "سبتمبر",
            "أكتوبر",
            "نوفمبر",
            "ديسمبر",
        ],
    },
    Language {
        code: "id",
        native_name: "Indonesia",
        right_to_left: false,
        uses_24h: true,
        am: "AM",
        pm: "PM",
        months: [
            "Januari",
            "Februari",
            "Maret",
            "April",
            "Mei",
            "Juni",
            "Juli",
            "Agustus",
            "September",
            "Oktober",
            "November",
            "Desember",
        ],
    },
];

impl Language {
    /// A default name for the n-th semester: "Semester 2", "الفصل 2", "Semester 2".
    pub fn semester_name(&self, n: usize) -> String {
        match self.code {
            "ar" => format!("الفصل {n}"),
            _ => format!("Semester {n}"),
        }
    }
}

/// The language with this code, or English.
pub fn language(code: &str) -> &'static Language {
    LANGUAGES.iter().find(|l| l.code == code).unwrap_or(&LANGUAGES[0])
}

/// The system's language if the app supports it, else "en".
pub fn system_language() -> &'static str {
    sys_locale::get_locales()
        .filter_map(|tag| {
            let primary = tag.split(['-', '_']).next()?.to_ascii_lowercase();
            LANGUAGES.iter().find(|l| l.code == primary).map(|l| l.code)
        })
        .next()
        .unwrap_or("en")
}

/// How times and numbers are written.
#[derive(Debug, Clone, Copy)]
pub struct Format {
    pub language: &'static Language,
    pub h24: bool,
    /// Use ٠١٢٣٤٥٦٧٨٩ (only applies to right-to-left Arabic).
    pub arabic_digits: bool,
}

impl Format {
    /// `h24`: `None` means the language's usual clock.
    pub fn new(code: &str, h24: Option<bool>, arabic_digits: bool) -> Format {
        let language = language(code);
        Format { language, h24: h24.unwrap_or(language.uses_24h), arabic_digits }
    }

    /// 810 → "1:30 PM", "1:30 م" or "13:30".
    pub fn time(&self, minutes_since_midnight: u32) -> String {
        let (h, m) = ((minutes_since_midnight / 60) % 24, minutes_since_midnight % 60);
        let text = if self.h24 {
            format!("{h:02}:{m:02}")
        } else {
            let suffix = if h >= 12 { self.language.pm } else { self.language.am };
            format!("{}:{m:02} {suffix}", twelve_hour(h))
        };
        self.digits(&text)
    }

    /// "11:20" (no AM/PM) or "11:20" in 24-hour time, for the small "now" pill.
    pub fn clock(&self, minutes_since_midnight: u32) -> String {
        let (h, m) = ((minutes_since_midnight / 60) % 24, minutes_since_midnight % 60);
        let text = if self.h24 { format!("{h:02}:{m:02}") } else { format!("{}:{m:02}", twelve_hour(h)) };
        self.digits(&text)
    }

    /// "11:00–12:15": both ends without AM/PM, for the week's class blocks.
    pub fn clock_range(&self, start: u32, end: u32) -> String {
        format!("{}–{}", self.clock(start), self.clock(end))
    }

    /// "8:00 – 8:50 AM" (one AM/PM when both share it), "11:00 AM – 12:15 PM", or "08:00 – 08:50".
    /// In right-to-left Arabic, an RLM mark before the en-dash keeps both same-half and mixed-half
    /// ranges flowing in the same direction.
    pub fn range(&self, start: u32, end: u32) -> String {
        let same_half = (start / 60 % 24 >= 12) == (end / 60 % 24 >= 12);
        let first = if !self.h24 && same_half {
            let (h, m) = ((start / 60) % 24, start % 60);
            self.digits(&format!("{}:{m:02}", twelve_hour(h)))
        } else {
            self.time(start)
        };
        let mark = if self.language.right_to_left { "\u{200f}" } else { "" };
        format!("{first}{mark} – {}", self.time(end))
    }

    /// 13 → "1 PM" or "13:00", for the timetable's hour labels.
    pub fn hour(&self, hour: u32) -> String {
        let h = hour % 24;
        let text = if self.h24 {
            format!("{h:02}:00")
        } else {
            let suffix = if h >= 12 { self.language.pm } else { self.language.am };
            format!("{} {suffix}", twelve_hour(h))
        };
        self.digits(&text)
    }

    /// "15 December 2026" / "15 ديسمبر 2026" / "15 Desember 2026". `month` is 1–12.
    pub fn date(&self, year: i32, month: u8, day: u8) -> String {
        let name = self.language.months[(month.clamp(1, 12) - 1) as usize];
        self.digits(&format!("{day} {name} {year}"))
    }

    /// "December" / "ديسمبر". `month` is 1–12.
    pub fn month(&self, month: u8) -> &'static str {
        self.language.months[(month.clamp(1, 12) - 1) as usize]
    }

    /// "15 December", without the year.
    pub fn day_month(&self, month: u8, day: u8) -> String {
        self.digits(&format!("{day} {}", self.month(month)))
    }

    /// Two dates of one stretch, (month, day) each: "20 – 24 December", "29 December – 2 January".
    pub fn day_range(&self, from: (u8, u8), to: (u8, u8)) -> String {
        if from == to {
            return self.day_month(from.0, from.1);
        }
        let first = if from.0 == to.0 { self.digits(&from.1.to_string()) } else { self.day_month(from.0, from.1) };
        format!("{first} – {}", self.day_month(to.0, to.1))
    }

    pub fn number(&self, n: i64) -> String {
        self.digits(&n.to_string())
    }

    /// Replaces 0–9 with Arabic-Indic digits when that option applies.
    pub fn digits(&self, text: &str) -> String {
        if !(self.arabic_digits && self.language.code == "ar") {
            return text.to_owned();
        }
        text.chars()
            .map(|c| match c.to_digit(10) {
                Some(d) => char::from_u32(0x0660 + d).unwrap_or(c),
                None => c,
            })
            .collect()
    }
}

/// 0 → 12, 13 → 1, 12 → 12.
fn twelve_hour(h: u32) -> u32 {
    match h % 12 {
        0 => 12,
        h => h,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_times_per_language() {
        assert_eq!(Format::new("en", None, false).time(810), "1:30 PM");
        assert_eq!(Format::new("en", None, false).time(0), "12:00 AM");
        assert_eq!(Format::new("ar", None, false).time(810), "1:30 م");
        assert_eq!(Format::new("id", None, false).time(810), "13:30");
        assert_eq!(Format::new("en", Some(true), false).time(545), "09:05");
    }

    #[test]
    fn ranges_of_days() {
        let f = Format::new("en", None, false);
        assert_eq!(f.day_range((12, 20), (12, 24)), "20 – 24 December");
        assert_eq!(f.day_range((12, 29), (1, 2)), "29 December – 2 January");
        assert_eq!(f.day_range((12, 29), (12, 29)), "29 December");
        assert_eq!(Format::new("ar", None, true).day_month(1, 3), "٣ يناير");
    }

    #[test]
    fn short_clock_has_no_am_pm() {
        assert_eq!(Format::new("en", None, false).clock(680), "11:20");
        assert_eq!(Format::new("en", None, false).clock(810), "1:30");
        assert_eq!(Format::new("id", None, false).clock(545), "09:05");
        assert_eq!(Format::new("ar", None, true).clock(810), "١:٣٠");
    }

    #[test]
    fn formats_ranges() {
        let en = Format::new("en", None, false);
        assert_eq!(en.range(480, 530), "8:00 – 8:50 AM");
        assert_eq!(en.range(660, 735), "11:00 AM – 12:15 PM");
        assert_eq!(Format::new("id", None, false).range(480, 530), "08:00 – 08:50");
        assert_eq!(Format::new("ar", None, true).range(780, 830), "١:٠٠\u{200f} – ١:٥٠ م");
    }

    #[test]
    fn formats_dates() {
        assert_eq!(Format::new("en", None, false).date(2026, 12, 15), "15 December 2026");
        assert_eq!(Format::new("id", None, false).date(2026, 3, 1), "1 Maret 2026");
        assert_eq!(Format::new("ar", None, true).date(2026, 12, 15), "١٥ ديسمبر ٢٠٢٦");
    }

    #[test]
    fn formats_hours() {
        assert_eq!(Format::new("en", None, false).hour(12), "12 PM");
        assert_eq!(Format::new("id", None, false).hour(8), "08:00");
    }

    #[test]
    fn arabic_digits_only_in_arabic() {
        assert_eq!(Format::new("ar", None, true).time(810), "١:٣٠ م");
        assert_eq!(Format::new("en", None, true).number(42), "42");
    }

    #[test]
    fn unknown_language_falls_back_to_english() {
        assert_eq!(language("fr").code, "en");
    }
}
