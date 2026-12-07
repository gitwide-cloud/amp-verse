import hashlib
from pathlib import Path
import tempfile
import struct
import unittest
import wave

import dj_ui_fixture as fixture
from fixture_catalog import read, write

class LoadedDeckFixtureTests(unittest.TestCase):
    def test_generated_fixture_preserves_audio_and_existing_preparation(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            fixture.create(root)
            hashes = {}
            for name in fixture.NAMES:
                audio = root / name
                with wave.open(str(audio), "rb") as decoded:
                    self.assertEqual((8000, 1, 256000), (decoded.getframerate(), decoded.getnchannels(), decoded.getnframes()))
                hashes[name] = hashlib.sha256(audio.read_bytes()).hexdigest()
                write(root, "tracks/" + name + ".json", {"source_sha256": hashes[name], "cue_out": 31.5})
            fixture.annotate(root)
            for deck, name in enumerate(fixture.NAMES):
                preparation = read(root, "tracks/" + name + ".json")
                self.assertEqual(hashes[name], hashlib.sha256((root / name).read_bytes()).hexdigest())
                self.assertEqual(hashes[name], preparation["source_sha256"])
                self.assertEqual(31.5, preparation["cue_out"])
                self.assertEqual(deck, preparation["ui_fixture_deck"])
                self.assertEqual(list(range(1, 9)), [cue["number"] for cue in preparation["manual_cues"]])
            with self.assertRaises(ValueError):
                fixture.create(root)
    def test_capture_dimensions_reject_a_monitor_clamped_image(self):
        with tempfile.TemporaryDirectory() as temporary:
            image = Path(temporary) / "clamped.png"
            image.write_bytes(b"\x89PNG\r\n\x1a\n" + struct.pack(">I", 13) + b"IHDR" + struct.pack(">II", 1280, 720))
            self.assertEqual((1280, 720), fixture.verify_png(image, "1280x720"))
            with self.assertRaisesRegex(ValueError, "clamped or resized"):
                fixture.verify_png(image, "2560x1440")
            image.write_bytes(b"not a captured image")
            with self.assertRaises(ValueError):
                fixture.verify_png(image, "1280x720")
    def test_capture_rejects_an_unmarked_or_outside_root(self):
        with tempfile.TemporaryDirectory() as temporary:
            with self.assertRaises(FileNotFoundError):
                fixture.annotate(temporary)
        with self.assertRaises(ValueError):
            fixture.create(Path(tempfile.gettempdir()).resolve().parent / "not-a-capture")

if __name__ == "__main__":
    unittest.main()
