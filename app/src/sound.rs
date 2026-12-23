//! Sounds the app plays itself: reminders and alarms (an alarm loops until it's stopped),
//! the little interaction sounds and the clash effect, and previews in Settings.
//!
//! The built-in sounds are made here from a few simple tones, so there are no sound files
//! to ship or license. The student can also pick their own MP3 or WAV file.
//! If the computer has no sound device, nothing plays and [`Speaker::available`] says so
//! (reminders then fall back to Windows' own notification sound).

use std::{
    f32::consts::TAU,
    fs::File,
    num::NonZero,
    time::{Duration, Instant},
};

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

/// The clash sound: a low, friendly "bonk-bonk", a little louder than the interaction
/// sounds (it's a warning) but in the same family.
pub fn clash() -> Vec<f32> {
    let mut o = silence(0.34);
    strike(&mut o, 0.0, 233.0, 0.2, THUD, 1.0);
    strike(&mut o, 0.11, 175.0, 0.22, THUD, 1.0);
    finish(o, EFFECT_LEVEL * 1.3)
}

// ----- Interaction sounds -----
// Soft and faint on purpose (the maintainer picked them from candidates made by
// scripts/sound_candidates/, then asked for them softer and quieter still).

/// A little sound for something the student just did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    /// A class picked up after the hold: a tiny cork "thup" that bubbles up.
    PickUp,
    /// A class put down: a round "thup" going down.
    PutDown,
    /// Switched to the Day view: a soft breath of air, rising.
    ViewDay,
    /// Back to the Week view: the same breath, falling.
    ViewWeek,
    /// Another day in the Day view: a soft page flick.
    DayChange,
    /// A toggle, chip or day turned on: a faint tone sliding up.
    ToggleOn,
    /// Turned off: sliding down.
    ToggleOff,
    /// A course's details pop up: a low, round bloop.
    Popup,
    /// Saved: two notes on a felt mallet.
    Save,
    /// Deleted: a relaxed whoosh with a falling tone under it.
    Delete,
    /// Undone: a faint "fwip" going backwards.
    Undo,
}

impl Effect {
    #[cfg(test)]
    pub const ALL: [Effect; 11] = [
        Effect::PickUp,
        Effect::PutDown,
        Effect::ViewDay,
        Effect::ViewWeek,
        Effect::DayChange,
        Effect::ToggleOn,
        Effect::ToggleOff,
        Effect::Popup,
        Effect::Save,
        Effect::Delete,
        Effect::Undo,
    ];
}

/// Small, repeatable noise (the same sound every time).
struct Noise(u32);

impl Noise {
    fn next(&mut self) -> f32 {
        // xorshift32
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        (x as f32 / u32::MAX as f32) * 2.0 - 1.0
    }
}

/// Adds a blip whose pitch moves from `from` to `to` Hz (`curve` > 1 moves fast at first),
/// starting over `attack` seconds and dying away over `decay`.
#[allow(clippy::too_many_arguments)]
fn sweep(out: &mut [f32], at: f32, from: f32, to: f32, length: f32, loud: f32, decay: f32, attack: f32, curve: f32) {
    let start = (at * RATE as f32) as usize;
    let count = (length * RATE as f32) as usize;
    let mut phase = 0.0f32;
    for i in 0..count {
        let Some(sample) = out.get_mut(start + i) else { break };
        let t = i as f32 / RATE as f32;
        let x = (t / length).powf(1.0 / curve);
        let freq = from + (to - from) * x;
        phase = (phase + TAU * freq / RATE as f32) % TAU;
        let env = (t / attack).min(1.0) * (-t / decay).exp() * ((length - t) / 0.01).clamp(0.0, 1.0);
        *sample += loud * env * phase.sin();
    }
}

/// Adds a swish of air: noise through a band that glides from around `from` to `to` Hz,
/// with a smooth rise (a `rise` share of the length) and fall.
#[allow(clippy::too_many_arguments)]
fn swish(out: &mut [f32], at: f32, length: f32, from: f32, to: f32, width: f32, loud: f32, seed: u32) {
    let start = (at * RATE as f32) as usize;
    let count = (length * RATE as f32) as usize;
    let rise = 0.3;
    let mut noise = Noise(seed | 1);
    // Two state-variable band-pass filters in a row (a narrower, softer band), whose
    // centre moves.
    let (mut low, mut band) = (0.0f32, 0.0f32);
    let (mut low2, mut band2) = (0.0f32, 0.0f32);
    let mut tmp = Vec::with_capacity(count);
    for i in 0..count {
        let x = i as f32 / count as f32;
        let centre = from * (to / from).powf(x);
        let f = 2.0 * (std::f32::consts::PI * centre / RATE as f32).sin();
        // Kept at 0.7 or more: a lower Q makes this filter unstable.
        let q = (centre / width).max(0.7);
        let input = noise.next();
        low += f * band;
        let high = input - low - band / q;
        band += f * high;
        low2 += f * band2;
        let high2 = band - low2 - band2 / q;
        band2 += f * high2;
        let shape = if x < rise {
            0.5 - 0.5 * (std::f32::consts::PI * x / rise).cos()
        } else {
            0.5 + 0.5 * (std::f32::consts::PI * (x - rise) / (1.0 - rise)).cos()
        };
        tmp.push(band2 * shape);
    }
    let peak = tmp.iter().fold(0.0f32, |m, s| m.max(s.abs())).max(1e-6);
    for (i, v) in tmp.into_iter().enumerate() {
        let Some(sample) = out.get_mut(start + i) else { break };
        *sample += loud * v / peak;
    }
}

/// Adds a note struck with a felt mallet: round, with a slow start.
fn felt(out: &mut [f32], at: f32, freq: f32, length: f32, loud: f32, decay: f32, attack: f32) {
    let start = (at * RATE as f32) as usize;
    let count = (length * RATE as f32) as usize;
    for i in 0..count {
        let Some(sample) = out.get_mut(start + i) else { break };
        let t = i as f32 / RATE as f32;
        let env = (t / attack).min(1.0) * (-t / decay).exp() * ((length - t) / 0.02).clamp(0.0, 1.0);
        *sample += loud * env * ((TAU * freq * t).sin() + 0.12 * (2.0 * TAU * freq * t).sin());
    }
}

/// A gentle two-pole low-pass: takes the edge off.
fn lowpass(samples: &mut [f32], cutoff: f32) {
    let w = TAU * cutoff / RATE as f32;
    let alpha = w.sin() / (2.0 * std::f32::consts::FRAC_1_SQRT_2);
    let cos = w.cos();
    let a0 = 1.0 + alpha;
    let (b0, b1, b2) = ((1.0 - cos) / 2.0 / a0, (1.0 - cos) / a0, (1.0 - cos) / 2.0 / a0);
    let (a1, a2) = (-2.0 * cos / a0, (1.0 - alpha) / a0);
    let (mut x1, mut x2, mut y1, mut y2) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
    for s in samples.iter_mut() {
        let x = *s;
        let y = b0 * x + b1 * x1 + b2 * x2 - a1 * y1 - a2 * y2;
        x2 = x1;
        x1 = x;
        y2 = y1;
        y1 = y;
        *s = y;
    }
}

/// Trims the silent tail, fades the last 4 ms and sets an even, quiet loudness: `loudness`
/// is the level over the audible part (so tones and swishes sound equally loud), never
/// peaking above 0.5.
fn finish(mut out: Vec<f32>, loudness: f32) -> Vec<f32> {
    let peak = out.iter().fold(0.0f32, |m, s| m.max(s.abs()));
    if peak <= 0.0 {
        return out;
    }
    let end =
        out.iter().rposition(|s| s.abs() > peak * 1e-3).map_or(out.len(), |i| (i + RATE as usize / 100).min(out.len()));
    out.truncate(end);
    let fade = (RATE as usize * 4 / 1000).min(out.len());
    let len = out.len();
    for (k, s) in out[len - fade..].iter_mut().enumerate() {
        *s *= 1.0 - k as f32 / fade as f32;
    }
    let audible: Vec<f32> = out.iter().copied().filter(|s| s.abs() > peak * 0.02).collect();
    let rms = (audible.iter().map(|s| s * s).sum::<f32>() / audible.len().max(1) as f32).sqrt().max(1e-6);
    let scale = (0.5 / peak).min(loudness / rms);
    for s in &mut out {
        *s *= scale;
    }
    out
}

/// The level every interaction sound is made at (the volume slider comes on top).
const EFFECT_LEVEL: f32 = 0.1;

/// An interaction sound as mono samples at [`RATE`].
pub fn effect(which: Effect) -> Vec<f32> {
    let (mut o, cutoff, level) = match which {
        Effect::PickUp => {
            let mut o = silence(0.15);
            // A tiny tick of air, then the blip bubbling up.
            let mut noise = Noise(0x9E37);
            let tick = (0.012 * RATE as f32) as usize;
            let (mut low, mut band) = (0.0f32, 0.0f32);
            let f = 2.0 * (std::f32::consts::PI * 1800.0 / RATE as f32).sin();
            for (i, s) in o.iter_mut().take(tick).enumerate() {
                let t = i as f32 / RATE as f32;
                low += f * band;
                let high = noise.next() - low - band / 0.6;
                band += f * high;
                *s += 0.5 * band * (t / 0.001).min(1.0) * (-t / 0.003).exp();
            }
            sweep(&mut o, 0.004, 300.0, 820.0, 0.09, 0.9, 0.035, 0.002, 2.0);
            (o, 6000.0, 1.0)
        }
        Effect::PutDown => {
            let mut o = silence(0.12);
            sweep(&mut o, 0.0, 520.0, 220.0, 0.08, 0.9, 0.035, 0.003, 0.7);
            (o, 3000.0, 1.0)
        }
        // "Breath", softer still.
        Effect::ViewDay | Effect::ViewWeek => {
            let mut o = silence(0.28);
            let (from, to) = if which == Effect::ViewDay { (600.0, 1600.0) } else { (1600.0, 600.0) };
            swish(&mut o, 0.0, 0.26, from, to, 900.0, 0.8, 0x51F1);
            (o, 2000.0, 0.7)
        }
        Effect::DayChange => {
            let mut o = silence(0.12);
            swish(&mut o, 0.0, 0.1, 1900.0, 3200.0, 2500.0, 0.7, 0x7A3);
            (o, 5000.0, 0.9)
        }
        // "Tone slide", softer and quieter.
        Effect::ToggleOn | Effect::ToggleOff => {
            let mut o = silence(0.12);
            let (from, to) = if which == Effect::ToggleOn { (480.0, 760.0) } else { (760.0, 480.0) };
            sweep(&mut o, 0.0, from, to, 0.1, 0.7, 0.07, 0.02, 1.0);
            (o, 1800.0, 0.6)
        }
        Effect::Popup => {
            let mut o = silence(0.12);
            sweep(&mut o, 0.0, 330.0, 520.0, 0.1, 0.8, 0.05, 0.01, 1.3);
            (o, 2000.0, 0.9)
        }
        // "Felt two notes", softer and quieter.
        Effect::Save => {
            let mut o = silence(0.5);
            felt(&mut o, 0.0, 392.0, 0.35, 0.8, 0.18, 0.012);
            felt(&mut o, 0.09, 523.25, 0.4, 0.8, 0.18, 0.012);
            (o, 1800.0, 0.65)
        }
        // "Whoosh and tone", quieter.
        Effect::Delete => {
            let mut o = silence(0.36);
            swish(&mut o, 0.0, 0.32, 2600.0, 550.0, 1500.0, 0.7, 0xD31);
            sweep(&mut o, 0.03, 600.0, 300.0, 0.26, 0.18, 0.15, 0.03, 1.0);
            (o, 3500.0, 0.7)
        }
        Effect::Undo => {
            let mut o = silence(0.1);
            swish(&mut o, 0.0, 0.08, 2300.0, 950.0, 1500.0, 0.6, 0x0DD);
            (o, 3500.0, 0.85)
        }
    };
    // Twice: a steeper slope, so nothing hisses above the sound itself.
    lowpass(&mut o, cutoff);
    lowpass(&mut o, cutoff);
    finish(o, EFFECT_LEVEL * level)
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

/// After a failure, the little effects wait this long before looking for a device again.
const LOOK_AGAIN: Duration = Duration::from_secs(10);

/// The app's sound output. Opened on first use and kept open; without a device, the next sound
/// looks for one again (speakers plugged in, a headset switched on).
#[derive(Default)]
pub struct Speaker {
    sink: Option<MixerDeviceSink>,
    /// When opening it failed last.
    failed: Option<Instant>,
    /// Reminders, alarms and previews: one at a time.
    main: Option<Player>,
    /// Little effects (interaction sounds, the clash sound), mixed on top. A few can
    /// overlap; finished ones are dropped.
    effects: Vec<Player>,
}

impl Speaker {
    fn sink(&mut self) -> Option<&MixerDeviceSink> {
        if self.sink.is_none() {
            self.sink = DeviceSinkBuilder::open_default_sink().ok().map(|mut sink| {
                sink.log_on_drop(false);
                sink
            });
            self.failed = self.sink.is_none().then(Instant::now);
        }
        self.sink.as_ref()
    }

    /// True while there's no sound device (until the first sound it's assumed there is one).
    pub fn unavailable(&self) -> bool {
        self.failed.is_some()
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
        // Looking for a device takes a moment, and these come with every click.
        let just_failed = self.failed.is_some_and(|at| at.elapsed() < LOOK_AGAIN);
        if volume == 0 || samples.is_empty() || just_failed {
            return;
        }
        let Some(sink) = self.sink() else { return };
        let player = Player::connect_new(sink.mixer());
        player.set_volume(gain(volume));
        player.append(buffer(samples));
        self.effects.retain(|p| !p.empty());
        if self.effects.len() >= 6 {
            self.effects.remove(0);
        }
        self.effects.push(player);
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
    fn interaction_sounds_are_short_soft_and_clean() {
        for which in Effect::ALL {
            let s = effect(which);
            let seconds = s.len() as f32 / RATE as f32;
            assert!((0.03..=0.5).contains(&seconds), "{which:?}: {seconds} s");
            assert!(s.iter().all(|x| x.is_finite()), "{which:?}");
            let peak = s.iter().fold(0.0f32, |m, x| m.max(x.abs()));
            assert!(peak > 0.01 && peak <= 0.5 + 1e-4, "{which:?}: peak {peak}");
            // Starts and ends quietly (no click).
            assert!(s[0].abs() < 0.05 && s[s.len() - 1].abs() < 0.01, "{which:?}");
        }
    }

    #[test]
    fn volume_feels_even() {
        assert_eq!(gain(0), 0.0);
        assert_eq!(gain(100), 1.0);
        assert!((gain(50) - 0.25).abs() < 1e-6);
        assert_eq!(gain(200), 1.0);
    }
}
