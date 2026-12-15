"""Deterministic, original benchmark material; no external songs or codecs needed."""
import math
import struct
import wave
from pathlib import Path


def chart(title, measures, music="tone.wav"):
    return (f"#TITLE:{title};\n#ARTIST:Quatrill synthetic;\n#MUSIC:{music};\n"
            "#OFFSET:0;\n#BPMS:0=120;\n#NOTES:\n dance-single:\n benchmark:\n"
            " Medium:\n 7:\n 0,0,0,0,0:\n" + ",\n".join(measures) + "\n;\n")


def make(root: Path, library_count: int):
    root.mkdir()
    # Periodic, quiet stereo signal with a beat envelope; 48 kHz signed PCM.
    # Exactly 40 s; every beat has integral sample count and phase continuity.
    beat = bytearray()
    for i in range(24000):
        t = i / 48000
        envelope = .12 + .55 * math.exp(-t * 18)
        left = int(6000 * envelope * math.sin(2 * math.pi * 220 * t))
        right = int(6000 * envelope * math.sin(2 * math.pi * 330 * t))
        beat.extend(struct.pack("<hh", left, right))
    with wave.open(str(root / "tone.wav"), "wb") as out:
        out.setparams((2, 2, 48000, 0, "NONE", "not compressed"))
        for _ in range(80):
            out.writeframesraw(beat)
    low = "1000\n0100\n0010\n0001"
    # Hold and roll tails are within the same measure; mines never overlap a head.
    mixed = "2000\n0100\n0010\n3001\n0400\n0010\n100M\n0310"
    high = "\n".join(("1100", "0010", "0001", "1010", "0100", "0011", "1000", "0101") * 2)
    for name, measure in (("low", low), ("medium", mixed), ("high", high)):
        (root / f"{name}.sm").write_text(chart(name, [measure] * 20), encoding="utf-8")
    (root / "options.toml").write_text('style = "block-flat"\nbackground_brightness = 0.0\n'
                                       'background_video = false\nmusic_volume = 0.2\nhit_volume = 0.2\n')
    songs = root / "Songs"
    songs.mkdir()
    for i in range(library_count):
        song = songs / f"Pack-{i // 50:03d}" / f"Song-{i:05d}"
        song.mkdir(parents=True)
        # Distinct note content for a representative cache scan (not just copied IDs).
        rows = ["1000", "0100", "0010", "0001"]
        variant = "\n".join(rows[(i >> (2*j)) & 3] for j in range(8))
        (song / "chart.sm").write_text(chart(f"Benchmark {i:05d}", [low, variant, mixed, low]))
        # Same legal synthetic audio, no redundant multi-MiB copies.
        (song / "tone.wav").symlink_to(root / "tone.wav")
    return songs
