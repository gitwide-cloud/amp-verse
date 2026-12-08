"""Candidate transfer rejects tampering before creating output; never stages codecs."""
import hashlib
import json
from pathlib import Path
import tempfile
import unittest
from types import SimpleNamespace
from unittest.mock import patch
import verify_beat_windows
from beat_windows_candidate import CHECKPOINT, stage, verify_candidate


class CandidateTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.source = self.root / "source"
        self.source.mkdir()
        self.output = self.root / "candidate"
        self.license = self.root / "LICENSE"
        self.license.write_text("MIT test notice")
        model = self.source / "beat-this-final0-experiment.onnx"
        model.write_bytes(b"test model")
        cases = []
        for index in range(9):
            audio = self.source / ("generated-" + str(index) + ".wav")
            audio.write_bytes(b"generated audio" + bytes([index]))
            cases.append({"name": audio.stem, "source": audio.name,
                          "source_sha256": hashlib.sha256(audio.read_bytes()).hexdigest()})
        for name, protocol, selected in (("worker-fixtures.json", 1, cases[:5]), ("decoded-host-fixtures.json", 2, cases)):
            value = {"protocol": protocol, "checkpoint_sha256": CHECKPOINT,
                     "model_sha256": hashlib.sha256(model.read_bytes()).hexdigest(), "cases": selected}
            (self.source / name).write_text(json.dumps(value))

    def run_stage(self):
        return stage(self.source, self.license, self.output, "a" * 40)

    def test_transfer_retains_notice_hashes_and_excludes_unreferenced_files(self):
        (self.source / "ffmpeg.exe").write_bytes(b"must not transfer")
        receipt = self.run_stage()
        self.assertFalse((self.output / "ffmpeg.exe").exists())
        self.assertEqual((self.output / "LICENSE").read_text(), "MIT test notice")
        self.assertFalse(receipt["codec_included"])
        self.assertEqual(len(receipt["files"]), 13)
        for item in receipt["files"]:
            self.assertEqual(hashlib.sha256((self.output / item["file"]).read_bytes()).hexdigest(), item["sha256"])

    def test_transferred_tampering_and_wrong_source_are_rejected(self):
        self.run_stage()
        verify_candidate(self.output, "a" * 40)
        with self.assertRaisesRegex(ValueError, "identity"):
            verify_candidate(self.output, "b" * 40)
        (self.output / "generated-8.wav").write_bytes(b"tampered")
        with self.assertRaisesRegex(ValueError, "asset"):
            verify_candidate(self.output, "a" * 40)

    def test_unlisted_transferred_executable_is_rejected(self):
        self.run_stage()
        (self.output / "ffmpeg.exe").write_bytes(b"unlisted")
        with self.assertRaisesRegex(ValueError, "inventory"):
            verify_candidate(self.output, "a" * 40)

    def test_changed_audio_is_rejected_before_output_creation(self):
        (self.source / "generated-8.wav").write_bytes(b"changed")
        with self.assertRaisesRegex(ValueError, "checksum"):
            self.run_stage()
        self.assertFalse(self.output.exists())

    def test_path_traversal_is_rejected_without_copying(self):
        p = self.source / "decoded-host-fixtures.json"
        value = json.loads(p.read_text())
        value["cases"][0]["source"] = "../outside.wav"
        p.write_text(json.dumps(value))
        with self.assertRaisesRegex(ValueError, "leaf"):
            self.run_stage()
        self.assertFalse(self.output.exists())

    def test_existing_destination_is_untouched(self):
        self.output.mkdir()
        keep = self.output / "keep"
        keep.write_bytes(b"existing")
        with self.assertRaisesRegex(ValueError, "must be new"):
            self.run_stage()
        self.assertEqual(keep.read_bytes(), b"existing")
        self.assertEqual(list(self.output.iterdir()), [keep])

    def test_windows_probe_retains_input_failure_receipt_without_execution(self):
        self.run_stage()
        runtime = self.root / "runtime.zip"
        runtime.write_bytes(b"wrong archive")
        output = self.root / "probe-result"
        args = SimpleNamespace(candidate=self.output, commit="a" * 40, output=output,
                               runtime_zip=runtime, decoder=runtime, probe=runtime)
        with patch.object(verify_beat_windows.sys, "platform", "win32"), patch.object(verify_beat_windows, "execute_bytes") as execute:
            with self.assertRaisesRegex(ValueError, "identity"):
                verify_beat_windows.verify(args)
            execute.assert_not_called()
        receipt = json.loads((output / "windows-probe.json").read_text())
        self.assertEqual(receipt["status"], "failed")
        self.assertEqual(receipt["stage"], "inputs")
        self.assertFalse(receipt["owner_media_touched"])

    def test_model_failure_keeps_bounded_child_diagnostics(self):
        self.output.mkdir()
        with patch.object(verify_beat_windows, "execute_bytes", return_value=(1, b"context", b"actual inference error")):
            with self.assertRaisesRegex(ValueError, "actual inference error"):
                verify_beat_windows.run_probe(["unused"], self.output, "worker")
        self.assertEqual((self.output / "worker.stderr.txt").read_bytes(), b"actual inference error")
        self.assertEqual((self.output / "worker.stdout.txt").read_bytes(), b"context")

    def test_missing_notice_is_rejected_before_output_creation(self):
        self.license.unlink()
        with self.assertRaisesRegex(ValueError, "type or size"):
            self.run_stage()
        self.assertFalse(self.output.exists())


if __name__ == "__main__":
    unittest.main()
