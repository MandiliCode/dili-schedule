//! Builds the XML Windows uses to describe a notification.
//! Plain string building, so it's tested on every system.

use crate::Toast;

/// The notification as Windows toast XML.
pub fn toast_xml(t: &Toast) -> String {
    let mut x = String::new();
    // Alarms stay on screen until the user acts; ordinary reminders behave like normal notifications.
    let scenario = if t.alarm { r#" scenario="alarm""# } else { "" };
    x.push_str(&format!(r#"<toast{scenario} launch="{}" activationType="foreground">"#, esc(&t.launch)));
    x.push_str(r#"<visual><binding template="ToastGeneric">"#);
    x.push_str(&format!("<text>{}</text>", esc(&t.title)));
    if !t.body.is_empty() {
        x.push_str(&format!("<text>{}</text>", esc(&t.body)));
    }
    x.push_str(r#"<text placement="attribution">Dili Schedule</text>"#);
    x.push_str("</binding></visual>");

    if !t.actions.is_empty() {
        x.push_str("<actions>");
        for a in &t.actions {
            match &a.argument {
                Some(arg) => x.push_str(&format!(
                    r#"<action content="{}" arguments="{}" activationType="foreground"/>"#,
                    esc(&a.label),
                    esc(&encode_argument(arg))
                )),
                // Windows' own Dismiss (an empty label gets the localized "Dismiss").
                None => x.push_str(&format!(
                    r#"<action content="{}" arguments="dismiss" activationType="system"/>"#,
                    esc(&a.label)
                )),
            }
        }
        x.push_str("</actions>");
    }

    match &t.sound {
        Some(src) if t.alarm => x.push_str(&format!(r#"<audio src="{}" loop="true"/>"#, esc(src))),
        Some(src) => x.push_str(&format!(r#"<audio src="{}"/>"#, esc(src))),
        None => x.push_str(r#"<audio silent="true"/>"#),
    }
    x.push_str("</toast>");
    x
}

/// For text in the XML. An invisible character pasted along with a name (a line break from Word,
/// for example) isn't allowed there, and the whole notification would fail: a space instead.
fn esc(s: &str) -> String {
    let s: String = s.chars().map(|c| if is_unwelcome(c) { ' ' } else { c }).collect();
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&apos;")
}

fn is_unwelcome(c: char) -> bool {
    c.is_control() || matches!(c, '\u{fffe}' | '\u{ffff}')
}

/// A button's argument has to come back exactly as it was (it names the thing it's about), so
/// characters that can't be in the XML are spelled out: "%b%" is a vertical tab.
fn encode_argument(argument: &str) -> String {
    let mut out = String::with_capacity(argument.len());
    for c in argument.chars() {
        if c == '%' || is_unwelcome(c) {
            out.push_str(&format!("%{:x}%", u32::from(c)));
        } else {
            out.push(c);
        }
    }
    out
}

/// What [`encode_argument`] was given.
#[cfg(any(windows, test))]
pub fn decode_argument(encoded: &str) -> String {
    let spelled = |code: &str| u32::from_str_radix(code, 16).ok().and_then(char::from_u32);
    let parts = encoded.split('%').enumerate();
    parts.map(|(i, part)| if i % 2 == 1 { spelled(part).into_iter().collect() } else { part.to_owned() }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Action;

    fn toast(alarm: bool, sound: Option<&str>) -> Toast {
        Toast {
            tag: "0-0".into(),
            title: "CS 201 starts in 10 min".into(),
            body: "Data Structures · 8:00 AM · Lab <3>".into(),
            launch: "open:0".into(),
            alarm,
            sound: sound.map(Into::into),
            actions: vec![
                Action { label: "Snooze 5 min".into(), argument: Some("snooze:0:0".into()) },
                Action { label: String::new(), argument: None },
            ],
        }
    }

    #[test]
    fn builds_a_reminder() {
        let x = toast_xml(&toast(false, Some("ms-winsoundevent:Notification.Reminder")));
        assert!(x.starts_with(r#"<toast launch="open:0" activationType="foreground">"#), "{x}");
        assert!(x.contains("<text>Data Structures · 8:00 AM · Lab &lt;3&gt;</text>"));
        assert!(x.contains(r#"arguments="snooze:0:0" activationType="foreground""#));
        assert!(x.contains(r#"arguments="dismiss" activationType="system""#));
        assert!(x.contains(r#"<audio src="ms-winsoundevent:Notification.Reminder"/>"#));
        assert!(x.ends_with("</toast>"));
    }

    #[test]
    fn alarms_stay_and_loop() {
        let x = toast_xml(&toast(true, Some("ms-winsoundevent:Notification.Looping.Alarm")));
        assert!(x.starts_with(r#"<toast scenario="alarm""#));
        assert!(x.contains(r#"loop="true""#));
    }

    #[test]
    fn invisible_characters_dont_break_it() {
        let mut t = toast(false, None);
        let text = "Lab\u{b}report\r\n50% <done>\u{ffff}";
        t.title = text.into();
        t.actions[0].argument = Some(format!("done|{text}"));
        let x = toast_xml(&t);
        assert!(x.contains("<text>Lab report  50% &lt;done&gt; </text>"), "{x}");
        assert!(!x.contains(is_unwelcome), "{x}");
        // The button still names the same thing.
        assert_eq!(decode_argument(&encode_argument(text)), text);
        assert_eq!(decode_argument("snooze|2026-12-24|480|CS 201"), "snooze|2026-12-24|480|CS 201");
    }

    #[test]
    fn silent_and_escaped() {
        let mut t = toast(false, None);
        t.title = r#"Tom & "Jerry's""#.into();
        let x = toast_xml(&t);
        assert!(x.contains(r#"<audio silent="true"/>"#));
        assert!(x.contains("<text>Tom &amp; &quot;Jerry&apos;s&quot;</text>"));
    }
}
