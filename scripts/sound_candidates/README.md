# Interaction sound candidates (v0.6.2)

Prototypes of the interaction sounds, made from the same recipes as `app/src/sound.rs`
(struck notes, glides, pops) plus filtered-noise swishes. They write WAV files for the
maintainer to listen to and pick from; the chosen ones get ported to Rust in `sound.rs`.

    python3 -I scripts/sound_candidates/round1.py /tmp/round1   # 27 files
    python3 -I scripts/sound_candidates/round2.py /tmp/round2   # softer, 25 files

Needs numpy and scipy. Round 1 pick so far: pick up = 1C "Cork".
