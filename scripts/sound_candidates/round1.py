"""Candidate interaction sounds for Dili Schedule v0.6.1.

Built from the same recipes as app/src/sound.rs (struck notes with decaying partials,
pitch glides, pops) plus a soft filtered-noise "swish". Each candidate is written as a
16-bit mono WAV. Pairs (toggle on/off, Week->Day/Day->Week) play both halves with a gap.
"""

import json
import pathlib
import sys
import wave

import numpy as np

RATE = 44_100
rng = np.random.default_rng(7)

BELL = [(1.0, 1.0, 1.1), (2.76, 0.45, 0.55), (5.4, 0.22, 0.3), (8.93, 0.08, 0.18)]
GLASS = [(1.0, 1.0, 0.35), (2.0, 0.3, 0.15), (3.0, 0.1, 0.08)]
WOOD = [(1.0, 1.0, 0.22), (4.0, 0.35, 0.05), (10.0, 0.08, 0.02)]
SHORT_WOOD = [(1.0, 1.0, 0.06), (4.0, 0.35, 0.02), (10.0, 0.1, 0.008)]
THUD = [(1.0, 1.0, 0.07), (2.4, 0.45, 0.035), (5.1, 0.12, 0.02)]


def silence(sec):
    return np.zeros(int(sec * RATE), dtype=np.float64)


def place(out, at, sig):
    s = int(at * RATE)
    n = min(len(sig), len(out) - s)
    out[s : s + n] += sig[:n]


def t_axis(length):
    return np.arange(int(length * RATE)) / RATE


def strike(out, at, freq, length, partials, loud):
    t = t_axis(length)
    attack = np.minimum(t / 0.004, 1)
    tail = np.clip((length - t) / 0.015, 0, 1)
    wave_ = sum(a * np.exp(-t / d) * np.sin(2 * np.pi * freq * r * t) for r, a, d in partials)
    place(out, at, loud * attack * tail * wave_)


def sweep(out, at, f0, f1, length, loud, decay, curve=1.0, attack=0.002, harm=0.0):
    """A blip whose pitch moves from f0 to f1 (curve > 1 moves fast at first)."""
    t = t_axis(length)
    x = (t / length) ** (1 / curve)
    freq = f0 + (f1 - f0) * x
    phase = np.cumsum(2 * np.pi * freq / RATE)
    env = np.minimum(t / attack, 1) * np.exp(-t / decay) * np.clip((length - t) / 0.01, 0, 1)
    place(out, at, loud * env * (np.sin(phase) + harm * np.sin(2 * phase)))


def pop(out, at, high, loud, base=240.0, fall=28.0, decay=0.028):
    t = t_axis(0.09)
    freq = base + high * np.exp(-t * fall)
    phase = np.cumsum(2 * np.pi * freq / RATE)
    env = np.minimum(t / 0.002, 1) * np.exp(-t / decay) * np.clip((0.09 - t) / 0.02, 0, 1)
    place(out, at, loud * env * np.sin(phase))


def bandnoise(length, lo, hi):
    n = int(length * RATE)
    spec = np.fft.rfft(rng.standard_normal(n))
    f = np.fft.rfftfreq(n, 1 / RATE)
    spec[(f < lo) | (f > hi)] = 0
    sig = np.fft.irfft(spec, n)
    return sig / (np.abs(sig).max() + 1e-9)


def swish(out, at, length, lo0, hi0, lo1, hi1, loud, rise=0.3):
    """Noise whose band moves over time (built from short overlapping slices)."""
    t = t_axis(length)
    env = np.sin(np.pi * np.clip(t / length, 0, 1)) ** 2
    peak = rise
    env = np.where(t / length < peak, (t / length / peak), np.exp(-(t / length - peak) * 5))
    sig = np.zeros_like(t)
    steps = 12
    for k in range(steps):
        x = k / (steps - 1)
        band = bandnoise(length, lo0 + (lo1 - lo0) * x, hi0 + (hi1 - hi0) * x)
        w = np.exp(-(((t / length) - x) ** 2) / (2 * (0.6 / steps) ** 2))
        sig += band * w
    place(out, at, loud * env * sig / (np.abs(sig).max() + 1e-9))


def click(out, at, freq, loud, length=0.03):
    strike(out, at, freq, length, SHORT_WOOD, loud)
    n = bandnoise(0.006, 2500, 9000) * np.exp(-t_axis(0.006) / 0.0015)
    place(out, at, 0.25 * loud * n)


def finish(out, peak=0.7):
    p = np.abs(out).max()
    if p > 0:
        out = out * (peak / p)
    # trim trailing silence
    nz = np.nonzero(np.abs(out) > 1e-4)[0]
    end = nz[-1] + int(0.01 * RATE) if len(nz) else len(out)
    out = out[:end].copy()
    fade = min(len(out), int(0.004 * RATE))
    out[len(out) - fade :] *= np.linspace(1, 0, fade)
    return out


# ---------------------------------------------------------------- candidates
C = {}


def cand(event, key, name, about):
    def deco(fn):
        C.setdefault(event, []).append((key, name, about, fn))
        return fn

    return deco


# Pick up a class (after the 1 s hold).
@cand("pickup", "a", "Bubble", "A round blip that bubbles upward. Closest to a game item pop.")
def _():
    o = silence(0.15)
    sweep(o, 0, 380, 1150, 0.11, 1.0, 0.045, curve=1.6, harm=0.12)
    return o


@cand("pickup", "b", "Double pluck", "Two quick plucks, low then high, like lifting something light.")
def _():
    o = silence(0.2)
    pop(o, 0, 520, 0.8, base=420, fall=40, decay=0.022)
    pop(o, 0.055, 900, 0.9, base=640, fall=40, decay=0.03)
    return o


@cand("pickup", "c", "Cork", "A tiny cork 'thup' with an upward lift.")
def _():
    o = silence(0.16)
    place(o, 0, 0.5 * bandnoise(0.012, 800, 4000) * np.minimum(t_axis(0.012) / 0.001, 1) * np.exp(-t_axis(0.012) / 0.003))
    sweep(o, 0.004, 300, 820, 0.09, 0.9, 0.035, curve=2.0)
    return o


# Put a class down.
@cand("putdown", "a", "Plop", "The pop falling in pitch: the mirror of 'Bubble'.")
def _():
    o = silence(0.14)
    pop(o, 0, 760, 1.0, base=210, fall=34, decay=0.032)
    return o


@cand("putdown", "b", "Wood thock", "A soft knock on a wooden desk.")
def _():
    o = silence(0.2)
    strike(o, 0, 300, 0.16, THUD, 1.0)
    strike(o, 0.0, 900, 0.05, SHORT_WOOD, 0.25)
    return o


@cand("putdown", "c", "Settle", "A low thud with a little tick, like a block landing in place.")
def _():
    o = silence(0.2)
    strike(o, 0, 180, 0.15, THUD, 1.0)
    click(o, 0.035, 1500, 0.35)
    return o


# Week <-> Day switch (each file: Week->Day, then Day->Week).
@cand("viewswitch", "a", "Swish", "A short air swish; higher going to Day, lower going back.")
def _():
    o = silence(0.55)
    swish(o, 0, 0.16, 800, 2000, 2500, 6000, 0.7)
    swish(o, 0.3, 0.16, 2500, 6000, 800, 2000, 0.7)
    return o


@cand("viewswitch", "b", "Two steps", "Two wooden notes: up for Day, down for Week.")
def _():
    o = silence(0.7)
    strike(o, 0, 587, 0.18, WOOD, 0.8)
    strike(o, 0.07, 880, 0.22, WOOD, 0.8)
    strike(o, 0.38, 880, 0.18, WOOD, 0.8)
    strike(o, 0.45, 587, 0.22, WOOD, 0.8)
    return o


@cand("viewswitch", "c", "Slide", "A short tone sliding up (Day) or down (Week).")
def _():
    o = silence(0.55)
    sweep(o, 0, 480, 760, 0.12, 0.7, 0.08, attack=0.01)
    sweep(o, 0.3, 760, 480, 0.12, 0.7, 0.08, attack=0.01)
    return o


# Day change in the Day view.
@cand("daychange", "a", "Tick", "A tiny wooden tick, like a clock hand.")
def _():
    o = silence(0.06)
    click(o, 0, 1250, 1.0)
    return o


@cand("daychange", "b", "Page", "A soft paper flick, like turning a page.")
def _():
    o = silence(0.12)
    swish(o, 0, 0.08, 1500, 4000, 3000, 9000, 0.8, rise=0.15)
    return o


@cand("daychange", "c", "Glass blip", "A very short bright blip.")
def _():
    o = silence(0.12)
    strike(o, 0, 1568, 0.1, [(1.0, 1.0, 0.03), (2.0, 0.25, 0.015)], 0.8)
    return o


# Toggles and chips (each file: on, then off).
@cand("toggle", "a", "Click", "A crisp switch click; a bit higher for on, lower for off.")
def _():
    o = silence(0.4)
    click(o, 0, 1800, 1.0)
    click(o, 0.25, 1200, 1.0)
    return o


@cand("toggle", "b", "Bubble tick", "A tiny bubble: up for on, down for off.")
def _():
    o = silence(0.4)
    sweep(o, 0, 700, 1300, 0.05, 1.0, 0.02, curve=1.5)
    sweep(o, 0.25, 1100, 600, 0.05, 1.0, 0.02, curve=1.5)
    return o


@cand("toggle", "c", "Wood tap", "A soft marimba tap, two pitches.")
def _():
    o = silence(0.5)
    strike(o, 0, 1046, 0.12, [(1.0, 1.0, 0.05), (4.0, 0.3, 0.015)], 0.9)
    strike(o, 0.25, 784, 0.12, [(1.0, 1.0, 0.05), (4.0, 0.3, 0.015)], 0.9)
    return o


# A popup opens (course details).
@cand("popup", "a", "Pop open", "A light rising pop.")
def _():
    o = silence(0.12)
    sweep(o, 0, 500, 980, 0.07, 1.0, 0.03, curve=1.4)
    return o


@cand("popup", "b", "Soft ping", "A gentle glass ping, quiet and short.")
def _():
    o = silence(0.65)
    strike(o, 0, 1318, 0.6, GLASS, 0.6)
    return o


@cand("popup", "c", "Whoomp", "A soft low puff that rises, like something unfolding.")
def _():
    o = silence(0.2)
    swish(o, 0, 0.12, 300, 900, 900, 2500, 0.6, rise=0.5)
    sweep(o, 0.02, 220, 440, 0.1, 0.5, 0.06, attack=0.02)
    return o


# Save in the editor.
@cand("save", "a", "Two glass notes", "E6 then A6: short, bright, done.")
def _():
    o = silence(0.95)
    strike(o, 0, 1318.5, 0.7, GLASS, 0.75)
    strike(o, 0.08, 1760, 0.8, GLASS, 0.75)
    return o


@cand("save", "b", "Marimba up", "C5, E5, G5 quickly on a marimba.")
def _():
    o = silence(0.5)
    for i, f in enumerate([523.25, 659.25, 784.0]):
        strike(o, i * 0.06, f, 0.35, WOOD, 0.85)
    return o


@cand("save", "c", "Pop + ping", "A pop with a little ping on top, like a stamp.")
def _():
    o = silence(0.8)
    pop(o, 0, 600, 0.9)
    strike(o, 0.05, 1568, 0.7, GLASS, 0.5)
    return o


# Delete (a course, a class time).
@cand("delete", "a", "Crumple", "A short paper crumple.")
def _():
    o = silence(0.25)
    for i in range(5):
        at = i * 0.035 + rng.uniform(0, 0.01)
        place(o, at, (0.9 - i * 0.12) * bandnoise(0.03, 1200, 6000) * np.exp(-t_axis(0.03) / 0.008))
    return o


@cand("delete", "b", "Down two", "Two wooden notes going down: G5 then C5.")
def _():
    o = silence(0.4)
    strike(o, 0, 784, 0.2, WOOD, 0.85)
    strike(o, 0.09, 523.25, 0.28, WOOD, 0.85)
    return o


@cand("delete", "c", "Whoosh away", "A swish that falls away.")
def _():
    o = silence(0.25)
    swish(o, 0, 0.2, 2500, 7000, 400, 1200, 0.8, rise=0.2)
    return o


# Undo.
@cand("undo", "a", "Rewind", "A quick tone winding back down, then a tiny blip.")
def _():
    o = silence(0.25)
    sweep(o, 0, 1100, 520, 0.11, 0.8, 0.07, attack=0.008, curve=0.7)
    pop(o, 0.12, 400, 0.6)
    return o


@cand("undo", "b", "Reverse pop", "A pop played backwards: swells in and cuts off.")
def _():
    o = silence(0.12)
    sweep(o, 0, 380, 1150, 0.11, 1.0, 0.045, curve=1.6, harm=0.12)
    return o[::-1].copy()


@cand("undo", "c", "Bloop back", "Two glass notes going down: A6 then E6.")
def _():
    o = silence(0.9)
    strike(o, 0, 1760, 0.6, GLASS, 0.7)
    strike(o, 0.08, 1318.5, 0.75, GLASS, 0.7)
    return o


EVENTS = {
    "pickup": "Pick up a class",
    "putdown": "Put a class down",
    "viewswitch": "Week \u2194 Day switch (Week\u2192Day, then Day\u2192Week)",
    "daychange": "Change day (Day view)",
    "toggle": "Toggles and chips (on, then off)",
    "popup": "Course details open",
    "save": "Save",
    "delete": "Delete",
    "undo": "Undo",
}


def write_wav(path, sig):
    data = (np.clip(sig, -1, 1) * 32767).astype("<i2").tobytes()
    with wave.open(str(path), "wb") as w:
        w.setnchannels(1)
        w.setsampwidth(2)
        w.setframerate(RATE)
        w.writeframes(data)


def main(out_dir):
    out = pathlib.Path(out_dir)
    out.mkdir(parents=True, exist_ok=True)
    index = []
    for n, (event, label) in enumerate(EVENTS.items(), 1):
        for key, name, about, fn in C[event]:
            sig = finish(fn())
            fname = f"{n:02d}-{event}-{key}-{name.lower().replace(' ', '-').replace('+', 'and')}.wav"
            write_wav(out / fname, sig)
            index.append({"event": event, "label": label, "key": key.upper(), "name": name, "about": about,
                          "file": fname, "ms": round(len(sig) / RATE * 1000)})
    (out / "index.json").write_text(json.dumps(index, indent=1), encoding="utf-8")
    print(len(index), "files")


if __name__ == "__main__":
    main(sys.argv[1])
