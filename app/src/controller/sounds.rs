//! Sounds: ringing reminders/alarms, interaction effects, and sound selection/previews in Settings.

use super::*;

impl Controller {
    /// A little interaction sound, when sound effects are on.
    pub(super) fn play_effect(&self, which: Effect) {
        let (on, volume) = {
            let st = self.state.borrow();
            (st.settings.sound_effects, st.settings.effects_volume)
        };
        if on {
            self.speaker.borrow_mut().effect(crate::sound::effect(which), volume);
            // It may just have found the speakers.
            self.with_ui(|ui| ui.global::<ReminderState>().set_can_play(!self.speaker.borrow().unavailable()));
        }
    }

    /// Plays the reminder's sound in the app (an alarm loops until it's dismissed, for at
    /// most 10 minutes). Returns the sound the notification itself should make: none when the
    /// app plays it, Windows' own when the app can't (no speakers, a file that won't play).
    /// While Windows blocks the app's notifications it stays silent: there'd be nothing to stop
    /// the sound with, or to say what it's about.
    pub(super) fn ring(&self, r: &dili_storage::ReminderSettings) -> Option<String> {
        let blocked = dili_platform::notifications_blocked();
        self.with_ui(|ui| ui.global::<ReminderState>().set_blocked(blocked));
        if blocked {
            return None;
        }
        let (sound, file) = r.sound();
        if sound == ReminderSound::Silent {
            return None;
        }
        let alarm = r.style == ReminderStyle::Alarm;
        self.stop_preview();
        let played = self.speaker.borrow_mut().play(&Play { sound, file, volume: r.volume, looping: alarm });
        match played {
            Ok(()) => {
                self.with_ui(|ui| ui.global::<ReminderState>().set_can_play(true));
                self.reminder_sounding.set(true);
                if alarm {
                    self.alarm_timer.start(slint::TimerMode::SingleShot, Duration::from_secs(600), || {
                        if let Some(c) = current() {
                            c.stop_reminder_sound();
                        }
                    });
                }
                None
            }
            Err(_) => {
                self.with_ui(|ui| ui.global::<ReminderState>().set_can_play(!self.speaker.borrow().unavailable()));
                system::sound_uri(alarm)
            }
        }
    }

    /// "Stop the alarm" is in the tray's menu while one rings.
    pub(super) fn show_ringing(&self) {
        if let Some(tray) = self.tray.borrow().as_ref().and_then(|t| t.upgrade()) {
            tray.set_ringing(!self.alarms.borrow().is_empty());
        }
    }

    /// "Stop the alarm" and "Pause reminders for today" in the tray: the same as Dismiss, the
    /// sound ends and the notification closes.
    pub(super) fn stop_alarm(&self) {
        let alarms = self.alarms.take();
        self.stop_reminder_sound();
        for tag in &alarms {
            dili_platform::close_toast(tag);
        }
    }

    pub(super) fn stop_reminder_sound(&self) {
        self.alarm_timer.stop();
        self.alarms.borrow_mut().clear();
        self.show_ringing();
        if self.reminder_sounding.replace(false) {
            self.speaker.borrow_mut().stop();
        }
    }

    // ----- Sounds in Settings -----

    /// A sound chip was tapped: choose it (and play it). "Your own file" asks for a file the first time.
    pub(super) fn pick_sound(&self, i: usize) {
        let (style, has_file) = {
            let st = self.state.borrow();
            let r = &st.settings.reminders;
            let file = match r.style {
                ReminderStyle::Notification => &r.notification_file,
                ReminderStyle::Alarm => &r.alarm_file,
            };
            (r.style, file.is_some())
        };
        let set: &[ReminderSound] =
            if style == ReminderStyle::Alarm { &ReminderSound::ALARM } else { &ReminderSound::NOTIFICATION };
        let sound = set[i.min(set.len() - 1)];
        if sound == ReminderSound::File && !has_file {
            self.choose_sound_file();
            return;
        }
        self.update_settings(|s| match s.reminders.style {
            ReminderStyle::Notification => s.reminders.notification_sound = sound,
            ReminderStyle::Alarm => s.reminders.alarm_sound = sound,
        });
        self.start_preview();
    }

    /// Asks for an MP3 or WAV file and uses it for the chosen style.
    pub(super) fn choose_sound_file(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let title = ui.global::<Messages>().invoke_pick_sound_title();
        self.stop_preview();
        let Some(path) = dili_platform::pick_sound_file(&title) else { return };
        let path = path.to_string_lossy().into_owned();
        self.update_settings(|s| match s.reminders.style {
            ReminderStyle::Notification => {
                s.reminders.notification_file = Some(path);
                s.reminders.notification_sound = ReminderSound::File;
            }
            ReminderStyle::Alarm => {
                s.reminders.alarm_file = Some(path);
                s.reminders.alarm_sound = ReminderSound::File;
            }
        });
        self.start_preview();
    }

    /// Plays the chosen sound once (an alarm's for about four seconds).
    pub(super) fn start_preview(&self) {
        self.stop_reminder_sound();
        let r = self.state.borrow().settings.reminders.clone();
        let (sound, file) = r.sound();
        let looping = r.style == ReminderStyle::Alarm;
        let result = self.speaker.borrow_mut().play(&Play { sound, file, volume: r.volume, looping });
        let playing = result.is_ok() && sound != ReminderSound::Silent;
        if let Err(e) = result
            && sound == ReminderSound::File
            && !self.speaker.borrow().unavailable()
        {
            self.warn(Some(Warning::Other(e)));
        }
        self.with_ui(|ui| {
            let rem = ui.global::<ReminderState>();
            rem.set_sound_playing(playing);
            rem.set_can_play(!self.speaker.borrow().unavailable());
        });
        if !playing {
            self.preview_started.set(None);
            return;
        }
        self.preview_started.set(Some(std::time::Instant::now()));
        self.preview_timer.start(slint::TimerMode::Repeated, Duration::from_millis(200), move || {
            if let Some(c) = current() {
                c.check_preview(looping);
            }
        });
    }

    fn check_preview(&self, looping: bool) {
        let long_enough = self.preview_started.get().is_some_and(|t| t.elapsed() > Duration::from_secs(4));
        if !self.speaker.borrow().is_playing() || (looping && long_enough) {
            self.stop_preview();
        }
    }

    pub(super) fn stop_preview(&self) {
        self.preview_timer.stop();
        if self.preview_started.take().is_some() {
            self.speaker.borrow_mut().stop();
        }
        self.with_ui(|ui| ui.global::<ReminderState>().set_sound_playing(false));
    }
}
