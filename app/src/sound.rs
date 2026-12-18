//! Sounds the app plays itself: reminders and alarms (an alarm loops until it's stopped),
//! the clash effect, and previews in Settings.
//!
//! The built-in sounds are made here from a few simple tones, so there are no sound files
//! to ship or license. The student can also pick their own MP3 or WAV file.
//! If the computer has no sound device, nothing plays and [`Speaker::available`] says so
//! (reminders then fall back to Windows' own notification sound).

use std::{f32::consts::TAU, fs::File, num::NonZero, time::Duration};

use dili_storage::ReminderSound;
use rodio::{Decoder, DeviceSinkBuilder, MixerDeviceSink, Player, Source, buffer::SamplesBuffer};

/// Samples per second of the built-in sounds (mono).
pub const RATE: u32 = 44_100;

/// The student's own file plays at most this long as a notification or preview.
const FILE_LIMIT: Duration = Duration::from_secs(12);

/// A partial of a tone: (frequency ratio, loudness, how fast it dies away in seconds).
type Partial = (f32, f32, f32);

const BELL: &[Partial] = &[(1.0, 1.0, 1.1), (2.76, 0.45, 0.55), (5.4, 0.22, 0.3), (8.93, 0.08, 0.18)];
const GLASS: &[Partial] = &[(1.0, 1.0, 0.35), (2.0, 0.3, 0.15), (3.0, 0.1, 0.08)];
const WOOD: &[Partial] = &[(1.0, 1.0, 0.22), (4.0, 0.35, 0.05), (10.0, 0.08, 0.02)];
const THUD: &[Partial] = &[(1.0, 1.0, 0.07), (2.4, 0.45, 0.035), (5.1, 0.12, 0.02)];

/// Adds a struck note (a soft 5 ms start, then each partial dies away) at `at` seconds.
fn strike(out: &mut [f32], at: f32, freq: f32, length: f32, partials: &[Partial], loud: f32) {
    let start = (at * RATE as f32) as usize;
    let count = (length * RATE as f32) as usize;
    for i in 0..count {
        let Some(sample) = out.get_mut(start + i) else { break };
        let t = i as f32 / RATE as f32;
        let attack = (t / 0.005).min(1.0);
        let tail = ((length - t) / 0.02).clamp(0.0, 1.0);
        let wave: f32 =
            partials.iter().map(|(ratio, amp, decay)| amp * (-t / decay).exp() * (TAU * freq * ratio * t).sin()).sum();
        *sample += loud * attack * tail * wave;
    }
}

/// Adds a tone whose pitch glides from `from` to `to` Hz, with a gentle start and end.
fn glide(out: &mut [f32], at: f32, from: f32, to: f32, length: f32, loud: f32, tremolo: f32) {
    let start = (at * RATE as f32) as usize;
    let count = (length * RATE as f32) as usize;
    let mut phase = 0.0f32;
    for i in 0..count {
        let Some(sample) = out.get_mut(start + i) else { break };
        let t = i as f32 / RATE as f32;
        let freq = from + (to - from) * (t / length);
        phase = (phase + TAU * freq / RATE as f32) % TAU;
        let edge = (t / 0.02).min(1.0) * ((length - t) / 0.05).clamp(0.0, 1.0);
        let wobble = if tremolo > 0.0 { 0.55 + 0.45 * (TAU * tremolo * t).sin() } else { 1.0 };
        // A touch of the third harmonic makes it sound less like a test tone.
        *sample += loud * edge * wobble * (phase.sin() + 0.18 * (3.0 * phase).sin());
    }
}

/// Adds a short "pop": a blip that drops quickly in pitch.
fn pop(out: &mut [f32], at: f32, high: f32, loud: f32) {
    let start = (at * RATE as f32) as usize;
    let count = (0.09 * RATE as f32) as usize;
    let mut phase = 0.0f32;
    for i in 0..count {
        let Some(sample) = out.get_mut(start + i) else { break };
        let t = i as f32 / RATE as f32;
        let freq = 240.0 + high * (-t * 28.0).exp();
        phase = (phase + TAU * freq / RATE as f32) % TAU;
        let env = (t / 0.002).min(1.0) * (-t / 0.028).exp();
        *sample += loud * env * phase.sin();
    }
}

/// Scales to a comfortable peak, so every sound starts equally loud.
fn normalize(mut out: Vec<f32>) -> Vec<f32> {
    let peak = out.iter().fold(0.0f32, |m, s| m.max(s.abs()));
    if peak > 0.0 {
        for s in &mut out {
            *s *= 0.8 / peak;
        }
    }
    out
}

fn silence(seconds: f32) -> Vec<f32> {
    vec![0.0; (seconds * RATE as f32) as usize]
}

/// A built-in sound as mono samples at [`RATE`]. Alarm sounds are one round of the loop.
/// Empty for `Silent` and `File`.
pub fn samples(sound: ReminderSound) -> Vec<f32> {
    let out = match sound {
        ReminderSound::Silent | ReminderSound::File => return Vec::new(),
        // Two bright notes, C6 then G6.
        ReminderSound::Chime => {
            let mut o = silence(1.0);
            strike(&mut o, 0.0, 1046.5, 0.85, GLASS, 0.8);
            strike(&mut o, 0.13, 1568.0, 0.85, GLASS, 0.7);
            o
        }
        // Two quick pops, the second one higher.
        ReminderSound::Pop => {
            let mut o = silence(0.3);
            pop(&mut o, 0.0, 700.0, 0.9);
            pop(&mut o, 0.12, 1100.0, 0.8);
            o
        }
        // One bell, A5.
        ReminderSound::Bell => {
            let mut o = silence(1.7);
            strike(&mut o, 0.0, 880.0, 1.65, BELL, 0.9);
            o
        }
        // C5, E5, G5 on a marimba.
        ReminderSound::Marimba => {
            let mut o = silence(0.95);
            for (i, f) in [523.25, 659.25, 784.0].into_iter().enumerate() {
                strike(&mut o, i as f32 * 0.11, f, 0.6, WOOD, 0.85);
            }
            o
        }
        // Beep-beep-beep-beep, pause.
        ReminderSound::Classic => {
            let mut o = silence(1.25);
            for i in 0..4 {
                glide(&mut o, i as f32 * 0.14, 1760.0, 1760.0, 0.08, 0.7, 0.0);
            }
            o
        }
        // A tone that climbs, again and again.
        ReminderSound::Rising => {
            let mut o = silence(1.05);
            glide(&mut o, 0.0, 520.0, 1380.0, 0.75, 0.75, 0.0);
            o
        }
        // A soft pulsing tone.
        ReminderSound::Pulse => {
            let mut o = silence(1.35);
            glide(&mut o, 0.0, 660.0, 660.0, 0.95, 0.75, 7.0);
            o
        }
        // Ding-dong.
        ReminderSound::Bells => {
            let mut o = silence(1.7);
            strike(&mut o, 0.0, 659.25, 0.9, BELL, 0.9);
            strike(&mut o, 0.45, 523.25, 1.2, BELL, 0.9);
            o
        }
    };
    normalize(out)
}

/// The clash sound: a low, friendly "bonk-bonk".
pub fn clash() -> Vec<f32> {
    let mut o = silence(0.34);
    strike(&mut o, 0.0, 233.0, 0.2, THUD, 1.0);
    strike(&mut o, 0.11, 175.0, 0.22, THUD, 1.0);
    normalize(o)
}

/// Loudness for the player from the 0–100 setting (squared, so the slider feels even).
pub fn gain(volume: u8) -> f32 {
    let v = f32::from(volume.min(100)) / 100.0;
    v * v
}

fn buffer(samples: Vec<f32>) -> SamplesBuffer {
    SamplesBuffer::new(NonZero::<u16>::MIN, NonZero::new(RATE).unwrap_or(NonZero::<u32>::MIN), samples)
}

/// What to play.
pub struct Play<'a> {
    pub sound: ReminderSound,
    /// The student's file, for [`ReminderSound::File`].
    pub file: Option<&'a str>,
    pub volume: u8,
    /// Alarms repeat until [`Speaker::stop`].
    pub looping: bool,
}

/// The app's sound output. Opened on first use and kept open.
#[derive(Default)]
pub struct Speaker {
    sink: Option<MixerDeviceSink>,
    tried: bool,
    /// Reminders, alarms and previews: one at a time.
    main: Option<Player>,
    /// Little effects (the clash sound), mixed on top.
    effect: Option<Player>,
}

impl Speaker {
    fn sink(&mut self) -> Option<&MixerDeviceSink> {
        if !self.tried {
            self.tried = true;
            self.sink = DeviceSinkBuilder::open_default_sink().ok().map(|mut sink| {
                sink.log_on_drop(false);
                sink
            });
        }
        self.sink.as_ref()
    }

    /// True once opening the sound device has failed (until then it's assumed to work).
    pub fn unavailable(&self) -> bool {
        self.tried && self.sink.is_none()
    }

    /// Plays a reminder, alarm or preview, replacing whatever was playing.
    pub fn play(&mut self, what: &Play) -> Result<(), String> {
        self.stop();
        if what.sound == ReminderSound::Silent {
            return Ok(());
        }
        let Some(sink) = self.sink() else { return Err("No sound device".into()) };
        let player = Player::connect_new(sink.mixer());
        player.set_volume(gain(what.volume));
        if what.sound == ReminderSound::File {
            let path = what.file.ok_or("No sound file chosen")?;
            let file = File::open(path).map_err(|e| format!("Could not open {path}: {e}"))?;
            let decoded = Decoder::try_from(file).map_err(|e| format!("Could not play {path}: {e}"))?;
            if what.looping {
                player.append(decoded.repeat_infinite());
            } else {
                player.append(decoded.take_duration(FILE_LIMIT));
            }
        } else {
            let sound = buffer(samples(what.sound));
            if what.looping {
                player.append(sound.repeat_infinite());
            } else {
                player.append(sound);
            }
        }
        self.main = Some(player);
        Ok(())
    }

    /// Stops a reminder, alarm or preview.
    pub fn stop(&mut self) {
        if let Some(player) = self.main.take() {
            player.stop();
        }
    }

    /// Whether a reminder, alarm or preview is still playing.
    pub fn is_playing(&self) -> bool {
        self.main.as_ref().is_some_and(|p| !p.empty())
    }

    /// Plays a short effect on top of anything else.
    pub fn effect(&mut self, samples: Vec<f32>, volume: u8) {
        let Some(sink) = self.sink() else { return };
        let player = Player::connect_new(sink.mixer());
        player.set_volume(gain(volume));
        player.append(buffer(samples));
        self.effect = Some(player);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn built_in_sounds_are_short_and_not_too_loud() {
        for sound in ReminderSound::NOTIFICATION.into_iter().chain(ReminderSound::ALARM) {
            let s = samples(sound);
            if matches!(sound, ReminderSound::Silent | ReminderSound::File) {
                assert!(s.is_empty(), "{sound:?}");
                continue;
            }
            let seconds = s.len() as f32 / RATE as f32;
            assert!((0.2..=2.0).contains(&seconds), "{sound:?}: {seconds} s");
            let peak = s.iter().fold(0.0f32, |m, x| m.max(x.abs()));
            assert!((0.79..=0.81).contains(&peak), "{sound:?}: peak {peak}");
            assert!(s.iter().all(|x| x.is_finite()));
            // Starts and ends quietly (no click).
            assert!(s[0].abs() < 0.05 && s[s.len() - 1].abs() < 0.05, "{sound:?}");
        }
        assert!(!clash().is_empty());
    }

    #[test]
    fn volume_feels_even() {
        assert_eq!(gain(0), 0.0);
        assert_eq!(gain(100), 1.0);
        assert!((gain(50) - 0.25).abs() < 1e-6);
        assert_eq!(gain(200), 1.0);
    }
}
