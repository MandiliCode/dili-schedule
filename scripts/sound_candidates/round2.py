"""Round 2: softer candidates (the user picked 1C 'Cork' for pick up).

Same recipes as sounds.py, plus a gentle low-pass, slower attacks and a lower peak.
Put-down files play the chosen pick-up first, then the candidate, so they're heard as a pair.
Toggle and view-switch files play both directions.
"""

import json
import pathlib
import sys

import numpy as np
from scipy.signal import butter, lfilter

sys.path.insert(0, str(pathlib.Path(__file__).parent))
import round1 as s  # noqa: E402

RATE = s.RATE
silence, place, t_axis, sweep, swish, bandnoise = s.silence, s.place, s.t_axis, s.sweep, s.swish, s.bandnoise


def lowpass(sig, fc, order=2):
    b, a = butter(order, fc, fs=RATE)
    return lfilter(b, a, sig)


def soft(sig, fc=3500):
    return lowpass(sig, fc)


def felt(out, at, freq, length, loud, decay=0.18, attack=0.008):
    """A note struck with a felt mallet: a sine with a touch of 2nd harmonic, slow start."""
    t = t_axis(length)
    env = np.minimum(t / attack, 1) * np.exp(-t / decay) * np.clip((length - t) / 0.02, 0, 1)
    place(out, at, loud * env * (np.sin(2 * np.pi * freq * t) + 0.12 * np.sin(4 * np.pi * freq * t)))


def gentle_swish(out, at, length, lo0, hi0, lo1, hi1, loud, rise=0.4):
    """A swish with a smooth (raised sine) envelope instead of a sharp start."""
    tmp = silence(length + 0.01)
    swish(tmp, 0, length, lo0, hi0, lo1, hi1, 1.0, rise=rise)
    t = t_axis(len(tmp) / RATE)
    x = np.clip(t / length, 0, 1)
    shape = np.where(x < rise, 0.5 - 0.5 * np.cos(np.pi * x / rise), 0.5 + 0.5 * np.cos(np.pi * (x - rise) / (1 - rise)))
    place(out, at, loud * tmp[: len(shape)] * shape)


def cork_pickup(out, at):
    """1C 'Cork', exactly as in round 1 (the chosen pick-up)."""
    place(out, at, 0.5 * bandnoise(0.012, 800, 4000) * np.minimum(t_axis(0.012) / 0.001, 1) * np.exp(-t_axis(0.012) / 0.003))
    sweep(out, at + 0.004, 300, 820, 0.09, 0.9, 0.035, curve=2.0)


C = {}


def cand(event, key, name, about):
    def deco(fn):
        C.setdefault(event, []).append((key, name, about, fn))
        return fn

    return deco


# ---------------------------------------------------------------- put down (after cork pick-up)
@cand("putdown", "a", "Cork in", "The cork's mirror: the blip falls, then a tiny soft press at the end.")
def _():
    o = silence(0.75)
    cork_pickup(o, 0)
    sweep(o, 0.5, 760, 300, 0.09, 0.85, 0.04, curve=0.6)
    n = bandnoise(0.012, 600, 2500) * np.minimum(t_axis(0.012) / 0.002, 1) * np.exp(-t_axis(0.012) / 0.004)
    place(o, 0.585, 0.25 * n)
    return soft(o, 4000)


@cand("putdown", "b", "Soft thup", "A short, round 'thup' going down. No click at all.")
def _():
    o = silence(0.7)
    cork_pickup(o, 0)
    sweep(o, 0.5, 520, 220, 0.08, 0.9, 0.035, attack=0.003, curve=0.7)
    return soft(o, 3000)


@cand("putdown", "c", "Pop and settle", "The falling blip with a faint low bump under it, like setting it on a desk.")
def _():
    o = silence(0.8)
    cork_pickup(o, 0)
    sweep(o, 0.5, 640, 260, 0.08, 0.8, 0.035, curve=0.7)
    s.strike(o, 0.53, 160, 0.12, s.THUD, 0.35)
    return soft(o, 3500)


# ---------------------------------------------------------------- Week <-> Day (both directions)
@cand("viewswitch", "a", "Breath", "A soft breath of air, rising for Day, falling for Week.")
def _():
    o = silence(0.75)
    gentle_swish(o, 0, 0.26, 400, 1200, 900, 2200, 0.8)
    gentle_swish(o, 0.4, 0.26, 900, 2200, 400, 1200, 0.8)
    return soft(o, 2800)


@cand("viewswitch", "b", "Soft swoosh", "Like round 1's swish, lower and with a slow start.")
def _():
    o = silence(0.65)
    gentle_swish(o, 0, 0.2, 600, 1800, 1500, 3500, 0.8, rise=0.5)
    gentle_swish(o, 0.36, 0.2, 1500, 3500, 600, 1800, 0.8, rise=0.5)
    return soft(o, 3500)


@cand("viewswitch", "c", "Fabric", "A soft brush with a faint tone under it, like a sheet sliding.")
def _():
    o = silence(0.65)
    gentle_swish(o, 0, 0.18, 300, 900, 500, 1400, 0.7)
    sweep(o, 0.0, 300, 420, 0.16, 0.12, 0.1, attack=0.04)
    gentle_swish(o, 0.36, 0.18, 500, 1400, 300, 900, 0.7)
    sweep(o, 0.36, 420, 300, 0.16, 0.12, 0.1, attack=0.04)
    return soft(o, 2500)


# ---------------------------------------------------------------- change day
@cand("daychange", "a", "Soft page", "Round 1's page flick, softer and rounder.")
def _():
    o = silence(0.14)
    gentle_swish(o, 0, 0.1, 1000, 3500, 2000, 5000, 0.7, rise=0.25)
    return soft(o, 5000)


@cand("daychange", "b", "Paper brush", "A lower, gentler brush of paper.")
def _():
    o = silence(0.16)
    gentle_swish(o, 0, 0.12, 700, 2500, 1200, 3500, 0.7, rise=0.3)
    return soft(o, 3500)


@cand("daychange", "c", "Card flick", "A very short flick with a tiny soft tick.")
def _():
    o = silence(0.1)
    gentle_swish(o, 0, 0.06, 1500, 4000, 1800, 5000, 0.6, rise=0.2)
    s.strike(o, 0.005, 900, 0.03, s.SHORT_WOOD, 0.15)
    return soft(o, 4500)


# ---------------------------------------------------------------- toggles and chips (on, then off)
@cand("toggle", "a", "Slide", "A faint airy slide: up when it turns on, down when it turns off.")
def _():
    o = silence(0.45)
    gentle_swish(o, 0, 0.12, 500, 1500, 1200, 3000, 0.7, rise=0.5)
    gentle_swish(o, 0.28, 0.12, 1200, 3000, 500, 1500, 0.7, rise=0.5)
    return soft(o, 3500)


@cand("toggle", "b", "Tone slide", "A very soft tone gliding up (on) or down (off).")
def _():
    o = silence(0.4)
    sweep(o, 0, 480, 760, 0.1, 0.7, 0.07, attack=0.015)
    sweep(o, 0.25, 760, 480, 0.1, 0.7, 0.07, attack=0.015)
    return soft(o, 2500)


@cand("toggle", "c", "Zip", "Air and tone together, quick and faint.")
def _():
    o = silence(0.4)
    gentle_swish(o, 0, 0.09, 700, 2000, 1500, 3500, 0.5, rise=0.5)
    sweep(o, 0, 520, 780, 0.08, 0.35, 0.05, attack=0.01)
    gentle_swish(o, 0.25, 0.09, 1500, 3500, 700, 2000, 0.5, rise=0.5)
    sweep(o, 0.25, 780, 520, 0.08, 0.35, 0.05, attack=0.01)
    return soft(o, 3000)


# ---------------------------------------------------------------- popup opens
@cand("popup", "a", "Puff", "A tiny soft puff of air.")
def _():
    o = silence(0.14)
    gentle_swish(o, 0, 0.1, 200, 900, 400, 1400, 0.8, rise=0.35)
    return soft(o, 2000)


@cand("popup", "b", "Soft bloop", "A round, low bloop that rises a little.")
def _():
    o = silence(0.14)
    sweep(o, 0, 330, 520, 0.1, 0.8, 0.05, attack=0.01, curve=1.3)
    return soft(o, 2000)


@cand("popup", "c", "Air rise", "A faint whoosh that rises, like something unfolding.")
def _():
    o = silence(0.16)
    gentle_swish(o, 0, 0.12, 500, 1200, 1000, 2400, 0.7, rise=0.6)
    return soft(o, 3000)


# ---------------------------------------------------------------- save
@cand("save", "a", "Felt two notes", "G4 then C5 on a soft felt mallet.")
def _():
    o = silence(0.5)
    felt(o, 0, 392.0, 0.35, 0.8)
    felt(o, 0.09, 523.25, 0.4, 0.8)
    return soft(o, 2500)


@cand("save", "b", "Warm chime", "Two warm, rounded notes (C5 and G5), quiet and smooth.")
def _():
    o = silence(0.7)
    felt(o, 0, 523.25, 0.6, 0.7, decay=0.3, attack=0.012)
    felt(o, 0.07, 784.0, 0.6, 0.55, decay=0.3, attack=0.012)
    return soft(o, 3000)


@cand("save", "c", "Felt tap", "One soft felt note, like a gentle 'done'.")
def _():
    o = silence(0.4)
    felt(o, 0, 587.33, 0.35, 0.8, decay=0.14)
    return soft(o, 2500)


# ---------------------------------------------------------------- delete (relaxed 'Whoosh away')
@cand("delete", "a", "Relaxed whoosh", "Round 1's 'Whoosh away', slower, lower and smoother.")
def _():
    o = silence(0.38)
    gentle_swish(o, 0, 0.32, 1800, 4500, 300, 900, 0.8, rise=0.3)
    return soft(o, 4000)


@cand("delete", "b", "Slow drift", "Even calmer: drifts down and away.")
def _():
    o = silence(0.45)
    gentle_swish(o, 0, 0.4, 1200, 3000, 200, 700, 0.8, rise=0.35)
    return soft(o, 3000)


@cand("delete", "c", "Whoosh and tone", "The relaxed whoosh with a faint falling tone under it.")
def _():
    o = silence(0.4)
    gentle_swish(o, 0, 0.32, 1600, 4000, 300, 900, 0.7, rise=0.3)
    sweep(o, 0.03, 600, 300, 0.26, 0.18, 0.15, attack=0.03)
    return soft(o, 3500)


# ---------------------------------------------------------------- undo
@cand("undo", "a", "Reverse breath", "A soft breath that swells in, as if played backwards.")
def _():
    o = silence(0.2)
    gentle_swish(o, 0, 0.16, 500, 1500, 900, 2500, 0.8, rise=0.85)
    return soft(o, 3000)


@cand("undo", "b", "Soft rewind", "A gentle tone gliding back down.")
def _():
    o = silence(0.18)
    sweep(o, 0, 700, 420, 0.13, 0.8, 0.08, attack=0.012, curve=0.8)
    return soft(o, 2500)


@cand("undo", "c", "Faint fwip", "A short, faint 'fwip' going backwards.")
def _():
    o = silence(0.12)
    gentle_swish(o, 0, 0.08, 1500, 3500, 600, 1500, 0.6, rise=0.3)
    return soft(o, 3500)


EVENTS = {
    "putdown": "Put a class down (after the Cork pick-up you chose)",
    "viewswitch": "Week \u2194 Day switch (Week\u2192Day, then Day\u2192Week)",
    "daychange": "Change day (Day view)",
    "toggle": "Toggles and chips (on, then off)",
    "popup": "Course details open",
    "save": "Save",
    "delete": "Delete",
    "undo": "Undo",
}
NUM = {"putdown": 2, "viewswitch": 3, "daychange": 4, "toggle": 5, "popup": 6, "save": 7, "delete": 8, "undo": 9}


def even(sig, target=0.11, peak=0.5):
    """Scales to an even loudness (RMS over the audible part), never above `peak`."""
    loud = np.abs(sig) > 0.02 * np.abs(sig).max()
    rms = np.sqrt((sig[loud] ** 2).mean()) if loud.any() else 1.0
    return sig * min(peak / np.abs(sig).max(), target / rms)


def main(out_dir):
    out = pathlib.Path(out_dir)
    out.mkdir(parents=True, exist_ok=True)
    index = []
    ref = silence(0.15)
    cork_pickup(ref, 0)
    ref = even(s.finish(ref))
    s.write_wav(out / "01-pickup-chosen-cork.wav", ref)
    index.append({"event": "pickup", "label": "Pick up a class (your pick, for reference)", "key": "C", "name": "Cork",
                  "about": "Round 1's 'Cork', unchanged.", "file": "01-pickup-chosen-cork.wav", "ms": round(len(ref) / RATE * 1000)})
    for event, label in EVENTS.items():
        for key, name, about, fn in C[event]:
            sig = even(s.finish(fn()))
            fname = f"{NUM[event]:02d}-{event}-{key}-{name.lower().replace(' ', '-')}.wav"
            s.write_wav(out / fname, sig)
            index.append({"event": event, "label": label, "key": key.upper(), "name": name, "about": about,
                          "file": fname, "ms": round(len(sig) / RATE * 1000)})
    (out / "index.json").write_text(json.dumps(index, indent=1), encoding="utf-8")
    print(len(index), "files")


if __name__ == "__main__":
    main(sys.argv[1])
