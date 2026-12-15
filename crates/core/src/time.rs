use std::fmt;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// Day of the week. Stored in files as "Sun", "Mon", …
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Weekday {
    Sun,
    Mon,
    Tue,
    Wed,
    Thu,
    Fri,
    Sat,
}

impl Weekday {
    pub const ALL: [Weekday; 7] =
        [Weekday::Sun, Weekday::Mon, Weekday::Tue, Weekday::Wed, Weekday::Thu, Weekday::Fri, Weekday::Sat];

    /// 0 = Sunday … 6 = Saturday.
    pub fn index(self) -> usize {
        self as usize
    }

    pub fn from_index(i: usize) -> Weekday {
        Self::ALL[i % 7]
    }

    /// The day `n` days later.
    pub fn plus(self, n: usize) -> Weekday {
        Self::from_index(self.index() + n)
    }
}

impl fmt::Display for Weekday {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self, f)
    }
}

/// Minutes since midnight. Stored in files as "HH:MM" (24-hour).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TimeOfDay(u16);

impl TimeOfDay {
    pub const MIDNIGHT: TimeOfDay = TimeOfDay(0);

    /// Returns `None` unless `hour < 24` and `minute < 60`.
    pub fn new(hour: u16, minute: u16) -> Option<TimeOfDay> {
        (hour < 24 && minute < 60).then_some(TimeOfDay(hour * 60 + minute))
    }

    pub fn from_minutes(minutes: u16) -> Option<TimeOfDay> {
        (minutes < 24 * 60).then_some(TimeOfDay(minutes))
    }

    /// Reads what people actually type: "8", "8:30", "8.30", "830", "13:30",
    /// "1:30 pm", "1:30PM", Arabic "١:٣٠ م" / "1:30 ص".
    pub fn parse_flexible(text: &str) -> Option<TimeOfDay> {
        let mut s: String = text
            .trim()
            .chars()
            .map(|c| match c {
                '٠'..='٩' => char::from(b'0' + (c as u32 - '٠' as u32) as u8),
                _ => c.to_ascii_lowercase(),
            })
            .collect();

        let mut half = None; // Some(false) = AM, Some(true) = PM
        for (suffix, pm) in [("a.m.", false), ("p.m.", true), ("am", false), ("pm", true), ("ص", false), ("م", true)]
        {
            if let Some(rest) = s.strip_suffix(suffix) {
                half = Some(pm);
                s = rest.trim().to_owned();
                break;
            }
        }

        let (h, m): (u16, u16) = match s.split_once([':', '.']) {
            Some((h, m)) if !h.is_empty() && m.len() == 2 => (h.parse().ok()?, m.parse().ok()?),
            Some(_) => return None,
            None if s.chars().all(|c| c.is_ascii_digit()) => match s.len() {
                1 | 2 => (s.parse().ok()?, 0),
                3 | 4 => (s[..s.len() - 2].parse().ok()?, s[s.len() - 2..].parse().ok()?),
                _ => return None,
            },
            None => return None,
        };

        let h = match half {
            None => h,
            Some(_) if !(1..=12).contains(&h) => return None,
            Some(false) => h % 12,
            Some(true) => h % 12 + 12,
        };
        TimeOfDay::new(h, m)
    }

    pub fn minutes(self) -> u16 {
        self.0
    }

    pub fn hour(self) -> u16 {
        self.0 / 60
    }

    pub fn minute(self) -> u16 {
        self.0 % 60
    }
}

impl fmt::Display for TimeOfDay {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:02}:{:02}", self.hour(), self.minute())
    }
}

impl std::str::FromStr for TimeOfDay {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let bad = || format!("bad time \"{s}\", expected HH:MM like 13:30");
        let (h, m) = s.trim().split_once(':').ok_or_else(bad)?;
        if m.len() != 2 {
            return Err(bad());
        }
        let (h, m) = (h.parse().map_err(|_| bad())?, m.parse().map_err(|_| bad())?);
        TimeOfDay::new(h, m).ok_or_else(bad)
    }
}

impl Serialize for TimeOfDay {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for TimeOfDay {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        s.parse().map_err(serde::de::Error::custom)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_prints_times() {
        let t: TimeOfDay = "9:05".parse().unwrap();
        assert_eq!(t.minutes(), 9 * 60 + 5);
        assert_eq!(t.to_string(), "09:05");
        assert!("24:00".parse::<TimeOfDay>().is_err());
        assert!("12:5".parse::<TimeOfDay>().is_err());
        assert!("noon".parse::<TimeOfDay>().is_err());
    }

    #[test]
    fn parses_what_people_type() {
        let t = |s: &str| TimeOfDay::parse_flexible(s).map(|t| t.to_string());
        assert_eq!(t("8"), Some("08:00".into()));
        assert_eq!(t(" 8:30 "), Some("08:30".into()));
        assert_eq!(t("8.30"), Some("08:30".into()));
        assert_eq!(t("830"), Some("08:30".into()));
        assert_eq!(t("1330"), Some("13:30".into()));
        assert_eq!(t("1:30 PM"), Some("13:30".into()));
        assert_eq!(t("12am"), Some("00:00".into()));
        assert_eq!(t("12:15 pm"), Some("12:15".into()));
        assert_eq!(t("١:٣٠ م"), Some("13:30".into()));
        assert_eq!(t("9:05 ص"), Some("09:05".into()));
        for bad in ["", "25:00", "8:5", "13pm", "abc", "12345", ":30"] {
            assert_eq!(t(bad), None, "{bad}");
        }
    }

    #[test]
    fn weekday_wraps() {
        assert_eq!(Weekday::Sat.plus(1), Weekday::Sun);
        assert_eq!(Weekday::Thu.plus(3), Weekday::Sun);
    }
}
