//! Links to online classes: tidying what was typed, and recognising the platform.

use crate::Schedule;

/// Where an online class takes place, told from the link's address.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    Teams,
    Zoom,
    Meet,
    Blackboard,
    Moodle,
    Canvas,
    Other,
}

impl Platform {
    /// The platform's own name, or `None` for one we don't know.
    pub fn name(self) -> Option<&'static str> {
        match self {
            Platform::Teams => Some("Teams"),
            Platform::Zoom => Some("Zoom"),
            Platform::Meet => Some("Meet"),
            Platform::Blackboard => Some("Blackboard"),
            Platform::Moodle => Some("Moodle"),
            Platform::Canvas => Some("Canvas"),
            Platform::Other => None,
        }
    }

    /// The platform of a link that [`clean_link`] accepted.
    pub fn of(link: &str) -> Platform {
        let host = host(link).unwrap_or_default();
        // The address itself or something under it: not "notzoom.us".
        let is = |domain: &str| host == domain || host.strip_suffix(domain).is_some_and(|rest| rest.ends_with('.'));
        // Universities run these on their own addresses: "blackboard.uni.edu.sa".
        let named = |name: &str| host.split('.').any(|label| label.contains(name));
        if ["teams.microsoft.com", "teams.live.com", "teams.cloud.microsoft"].into_iter().any(is) {
            Platform::Teams
        } else if is("zoom.us") || is("zoom.com") {
            Platform::Zoom
        } else if is("meet.google.com") {
            Platform::Meet
        } else if named("blackboard") {
            Platform::Blackboard
        } else if named("moodle") {
            Platform::Moodle
        } else if is("instructure.com") || host.split('.').any(|label| label == "canvas") {
            Platform::Canvas
        } else {
            Platform::Other
        }
    }
}

/// The link's host in lower case, without a port. `None` unless it's a plain https address.
fn host(link: &str) -> Option<String> {
    let rest = link.strip_prefix("https://")?;
    let authority = rest.split(['/', '?', '#']).next()?;
    let (host, port) = authority.split_once(':').unwrap_or((authority, "443"));
    let label = |l: &str| !l.is_empty() && l.chars().all(|c| c.is_alphanumeric() || c == '-');
    let fine = host.contains('.') && host.split('.').all(label) && port.parse::<u16>().is_ok();
    fine.then(|| host.to_lowercase())
}

/// A typed or pasted link, ready to save and open: always https (added when missing, and
/// http is raised to it). `None` when it isn't a web address, so nothing else ever opens.
pub fn clean_link(text: &str) -> Option<String> {
    let text = text.trim();
    if text.chars().any(|c| c.is_whitespace() || c.is_control() || matches!(c, '"' | '<' | '>' | '\\')) {
        return None;
    }
    let scheme =
        |name: &str| text.get(..name.len()).filter(|s| s.eq_ignore_ascii_case(name)).map(|_| &text[name.len()..]);
    let rest = scheme("https://").or_else(|| scheme("http://")).unwrap_or(text);
    let link = format!("https://{rest}");
    host(&link).map(|_| link)
}

impl Schedule {
    /// The link of one class: its own, or its course's. Links written by hand in the file
    /// are checked here too.
    pub fn link_for(&self, course: usize, meeting: usize) -> Option<String> {
        let course = self.courses.get(course)?;
        let own = course.meetings.get(meeting).and_then(|m| m.link.as_deref());
        clean_link(own.or(course.link.as_deref())?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_are_always_https() {
        assert_eq!(clean_link(" https://zoom.us/j/123?pwd=a%20b#x ").unwrap(), "https://zoom.us/j/123?pwd=a%20b#x");
        assert_eq!(clean_link("meet.google.com/abc").unwrap(), "https://meet.google.com/abc");
        assert_eq!(clean_link("HTTP://lms.uni.edu.sa:8080/x").unwrap(), "https://lms.uni.edu.sa:8080/x");
        for bad in [
            "",
            "B11-204",
            "javascript:alert(1)",
            "file:///C:/Windows/notepad.exe",
            "ms-settings:display",
            "\\\\server\\share",
            "https://",
            "https://zoom.us@evil.example/x",
            "https://a..b/",
            "zoom.us/j 1",
            "zoom.us/\"x",
        ] {
            assert_eq!(clean_link(bad), None, "{bad}");
        }
    }

    #[test]
    fn platforms_are_told_by_their_address() {
        let of = |s: &str| Platform::of(&clean_link(s).unwrap());
        assert_eq!(of("teams.microsoft.com/l/meetup-join/1"), Platform::Teams);
        assert_eq!(of("https://us02web.zoom.us/j/1"), Platform::Zoom);
        assert_eq!(of("https://Meet.Google.com/abc"), Platform::Meet);
        assert_eq!(of("https://blackboard.uni.edu.sa/ultra"), Platform::Blackboard);
        assert_eq!(of("https://moodle2.uni.ac.id/course"), Platform::Moodle);
        assert_eq!(of("https://uni.instructure.com/courses/1"), Platform::Canvas);
        assert_eq!(of("https://canvas.uni.edu/courses/1"), Platform::Canvas);
        // Look-alikes and mentions elsewhere in the link don't count.
        assert_eq!(of("https://notzoom.us/j/1"), Platform::Other);
        assert_eq!(of("https://example.com/zoom.us"), Platform::Other);
    }
}
