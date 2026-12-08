import math
import json
import tempfile
from pathlib import Path
import struct
import unittest
from unittest.mock import patch

from beat_this_swr_experiment import command, convert, generate, FILTER, IDENTITY


class SwrExperimentTests(unittest.TestCase):
    def test_qualification_exception_still_writes_failure_evidence(self):
        with tempfile.TemporaryDirectory() as directory:
            output = Path(directory)
            with patch("pathlib.Path.read_bytes", return_value=b"explicit decoder"), patch("beat_this_swr_experiment.generated_file", side_effect=ValueError("injected input failure")):
                with self.assertRaises(ValueError):
                    generate(output,[{"name":"generated-boundary","input":{}}],{},None,None,None,None,None,None,None,None,None)
            receipt = output / "swr-experiment.json"
            self.assertTrue(receipt.is_file(), "Failed qualification must retain its receipt")
            result = json.loads(receipt.read_text(encoding="utf-8"))
            self.assertEqual(result["status"], "failed")
            self.assertIn("injected input failure", " ".join(result["failures"]))

    def test_recipe_is_explicit_and_does_not_repair_length(self):
        executable = Path(__file__).resolve()
        argv = command(executable, 48000)
        self.assertEqual(argv[0], str(executable))
        self.assertEqual(argv[argv.index("-af")+1], FILTER)
        self.assertIn("resampler=swr:tsf=dblp:osf=dbl", FILTER)
        for absent in ("soxr", "apad", "first_pts"):
            self.assertNotIn(absent, FILTER)
        for absent in ("-t", "-frames:a"):
            self.assertNotIn(absent, argv)
        self.assertEqual(IDENTITY, "beat-this-ffmpeg-swr64-k64-c095-v1")

    def test_native_rate_bypasses_process_and_preserves_every_byte(self):
        raw = struct.pack("<ddd",1.234567890123,-1.456789012345,0.)
        with patch("beat_this_swr_experiment.execute_bytes", side_effect=AssertionError("must not run")):
            self.assertEqual(convert(Path(__file__).resolve(),22050,raw),raw)

    def test_actual_flush_length_is_kept_including_empty_tiny_input(self):
        for output in (b"",struct.pack("<d",.123456789)):
            with patch("beat_this_swr_experiment.execute_bytes",return_value=(0,output,b"")):
                self.assertEqual(convert(Path(__file__).resolve(),44100,struct.pack("<d",.1)),output)

    def test_invalid_input_is_rejected_before_process(self):
        with patch("beat_this_swr_experiment.execute_bytes",side_effect=AssertionError("must not run")):
            for raw in (b"",b"x",struct.pack("<d",math.nan),struct.pack("<d",math.inf)):
                with self.assertRaises(ValueError):
                    convert(Path(__file__).resolve(),44100,raw)
            for rate in (0,32000,96000):
                with self.assertRaises(ValueError):
                    convert(Path(__file__).resolve(),rate,struct.pack("<d",.1))
            with self.assertRaises(ValueError):
                command(Path("relative-decoder"),44100)

    def test_failed_partial_or_nonfinite_output_is_rejected(self):
        for code,raw in ((1,b""),(0,b"x"),(0,struct.pack("<d",math.inf))):
            with patch("beat_this_swr_experiment.execute_bytes",return_value=(code,raw,b"controlled")):
                with self.assertRaises(ValueError):
                    convert(Path(__file__).resolve(),44100,struct.pack("<d",.1))


if __name__ == "__main__":
    unittest.main()
