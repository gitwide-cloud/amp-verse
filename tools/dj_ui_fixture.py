"""Generated, temporary-only audio and preparation for loaded-deck UI captures."""
import argparse
import array
import math
from pathlib import Path
import sys
import struct
import tempfile
import wave

from fixture_catalog import read, write

MARKER = "amp-verse-generated-ui-fixture-v1"
NAMES = [f"Deck-{side}{bank}.wav" for bank in (1, 2, 3) for side in ("A", "B")]

def fixture_root(path):
    path = Path(path)
    if path.is_symlink():
        raise ValueError("Fixture root cannot be a symlink")
    root = path.resolve()
    if not root.is_relative_to(Path(tempfile.gettempdir()).resolve()):
        raise ValueError("Only generated temporary fixtures may be edited")
    return root

def create(path):
    root = fixture_root(path)
    root.mkdir(parents=True, exist_ok=True)
    if any(root.iterdir()):
        raise ValueError("A capture fixture must start in an empty directory")
    (root / ".amp-ui-fixture").write_text(MARKER, encoding="utf-8")
    rate = 8000
    for deck, name in enumerate(NAMES):
        with wave.open(str(root / name), "wb") as output:
            output.setparams((1, 2, rate, 0, "NONE", "not compressed"))
            for start in range(0, rate * 32, 4096):
                values = array.array("h", (
                    int(6000 * math.sin(2 * math.pi * (180 + deck * 30) * i / rate)
                        * (0.4 + 0.6 * math.exp(-((i / rate) % (60 / 128)) * 18)))
                    for i in range(start, min(start + 4096, rate * 32))))
                if sys.byteorder != "little":
                    values.byteswap()
                output.writeframesraw(values.tobytes())

def annotate(path):
    root = fixture_root(path)
    if (root / ".amp-ui-fixture").read_text(encoding="utf-8") != MARKER:
        raise ValueError("Not a generated UI capture fixture")
    for deck, name in enumerate(NAMES):
        key = "tracks/" + name + ".json"
        document = read(root, key)
        document.update({
            "ui_fixture_deck": deck,
            "title": f"{name[:-4]} - Generated long title with an extended intro and a deliberately readable scrolling performance name",
            "artist": "Generated fixture ensemble with a deliberately long artist credit",
            "bpm": 128 if deck % 2 == 0 else 129,
            "beat_offset": 0,
            "harmonic_key": "8A" if deck % 2 == 0 else "9A",
            "manual_override": True,
            "mix_bar_anchor": 0,
            "mix_phrase_anchor": 0,
            "duration_seconds": 32,
            "perceptual_energy": 0.55,
            "manual_cues": [{"id": f"fixture-{n}", "label": f"Named cue {n}",
                             "seconds": n * 3, "kind": "hot", "number": n}
                            for n in range(1, 9)],
            "energy_profile": {"version": 3, "duration": 32, "step": 1,
                "curve": [0.3] * 8 + [0.8] * 16 + [0.4] * 8,
                "sections": [
                    {"id": "quiet", "name": "Intro", "label": "intro", "confidence": 0.8, "source": "manual", "start": 0, "end": 8, "energy": 0.3},
                    {"id": "peak", "name": "Chorus", "label": "chorus", "confidence": 0.8, "source": "manual", "start": 8, "end": 24, "energy": 0.8},
                    {"id": "reset", "name": "Outro", "label": "outro", "confidence": 0.8, "source": "manual", "start": 24, "end": 32, "energy": 0.4}]},
        })
        write(root, key, document)

def verify_png(path, size):
    expected = tuple(int(value) for value in size.split("x"))
    if len(expected) != 2 or min(expected) <= 0:
        raise ValueError("Expected image size must be WIDTHxHEIGHT")
    with Path(path).open("rb") as image:
        header = image.read(24)
    if len(header) != 24 or header[:8] != b"\x89PNG\r\n\x1a\n" or header[12:16] != b"IHDR":
        raise ValueError("Capture is not a PNG with image dimensions")
    actual = struct.unpack(">II", header[16:24])
    if actual != expected:
        raise ValueError(f"Capture was clamped or resized: expected {expected}, got {actual}")
    return actual

if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=("create", "annotate", "verify-image"))
    parser.add_argument("root", type=Path)
    parser.add_argument("--size")
    args = parser.parse_args()
    if args.action == "verify-image":
        if not args.size:
            parser.error("verify-image requires --size WIDTHxHEIGHT")
        verify_png(args.root, args.size)
    else:
        {"create": create, "annotate": annotate}[args.action](args.root)
