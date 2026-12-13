import io
import json
from pathlib import Path
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import Mock, patch
import zipfile

import inspect_allinone_checkpoints as subject


class CheckpointInspectionTests(unittest.TestCase):
    def archive(self, members):
        root = tempfile.TemporaryDirectory()
        self.addCleanup(root.cleanup)
        path = Path(root.name) / "checkpoint.pth"
        with zipfile.ZipFile(path, "x") as archive:
            for name, data in members:
                archive.writestr(name, data)
        return path

    def test_pickle_globals_are_reported_without_execution(self):
        path = self.archive([("archive/data.pkl", b"cos\nsystem\n."), ("archive/data/0", b"weights")])
        result = subject.archive_inventory(path)
        self.assertEqual(result["literal_globals"], ["os system"])
        self.assertFalse(result["pickle_executed"])

    def test_archive_rejects_traversal_and_duplicate_pickle(self):
        for members in [[("../data.pkl", b"N.")], [("a/data.pkl", b"N."), ("b/data.pkl", b"N.")]]:
            with self.subTest(members=members), self.assertRaises(ValueError):
                subject.archive_inventory(self.archive(members))

    def test_archive_rejects_oversized_pickle_before_parsing(self):
        with self.assertRaises(ValueError):
            subject.archive_inventory(self.archive([("a/data.pkl", b"x" * (256 * 1024 + 1))]))

    def test_plain_config_preserves_values_and_rejects_objects(self):
        self.assertEqual(subject.plain({"input": 81, "layers": (1, 2), "enabled": True}),
                         {"input": 81, "layers": [1, 2], "enabled": True})
        for value in [object(), {1: "not a string key"}, "x" * 4097]:
            with self.subTest(value=type(value)), self.assertRaises(ValueError):
                subject.plain(value)

    def test_config_depth_and_nonfinite_json_fail(self):
        nested = None
        for _ in range(22):
            nested = [nested]
        with self.assertRaises(ValueError):
            subject.plain(nested)
        with self.assertRaises(ValueError):
            json.dumps(subject.plain({"bad": float("nan")}), allow_nan=False)

    def test_bad_download_is_retained_and_existing_file_not_replaced(self):
        with tempfile.TemporaryDirectory() as root:
            path = Path(root) / "one.pth"
            with patch.object(subject.urllib.request, "urlopen", return_value=io.BytesIO(b"bad")):
                with self.assertRaises(ValueError):
                    subject.download(path, "https://example.invalid/", 3, "0" * 64)
            self.assertEqual(path.read_bytes(), b"bad")
            with self.assertRaises(FileExistsError):
                subject.download(path, "https://example.invalid/", 3, "0" * 64)
            self.assertEqual(path.read_bytes(), b"bad")

    def test_unsupported_globals_stop_before_weight_loading(self):
        loader = Mock()
        torch = SimpleNamespace(serialization=SimpleNamespace(
            get_unsafe_globals_in_checkpoint=lambda _: ["unreviewed.CustomClass"]), load=loader)
        with self.assertRaisesRegex(ValueError, "unsupported globals"):
            subject.inspect_weights(Path("not-opened.pth"), torch)
        loader.assert_not_called()

    def test_restricted_loader_is_explicit_and_does_not_retry(self):
        loader = Mock(side_effect=ValueError("restricted load rejected"))
        torch = SimpleNamespace(serialization=SimpleNamespace(
            get_unsafe_globals_in_checkpoint=lambda _: []), load=loader)
        path = Path("not-opened.pth")
        with self.assertRaisesRegex(ValueError, "restricted load rejected"):
            subject.inspect_weights(path, torch)
        loader.assert_called_once_with(path, map_location="cpu", weights_only=True)


if __name__ == "__main__":
    unittest.main()
