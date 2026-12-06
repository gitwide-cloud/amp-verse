"""Generated, temporary-only audio and preparation for loaded-deck UI captures."""
import argparse
import array
import math
from pathlib import Path
import sys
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
                output.writeframes(values.tobytes())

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
            "energy_profile": {"version": 2, "duration": 32, "step": 1,
                "curve": [0.3] * 8 + [0.8] * 16 + [0.4] * 8,
                "sections": [
                    {"id": "quiet", "name": "Low energy", "start": 0, "end": 8, "energy": 0.3},
                    {"id": "peak", "name": "Peak energy", "start": 8, "end": 24, "energy": 0.8},
                    {"id": "reset", "name": "Lower energy", "start": 24, "end": 32, "energy": 0.4}]},
        })
        write(root, key, document)

if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=("create", "annotate"))
    parser.add_argument("root", type=Path)
    args = parser.parse_args()
    {"create": create, "annotate": annotate}[args.action](args.root)
