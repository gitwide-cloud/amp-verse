"""An explicit native choice must fail visibly instead of discovering a substitute."""
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import beat_this_resample_oracles as module


class NativeSelectionTests(unittest.TestCase):
    def test_bad_hash_does_not_query_system_library_or_write_oracles(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            library = root / "selected.so"
            library.write_bytes(b"selected bytes")
            output = root / "oracles"
            with patch("subprocess.check_output", side_effect=AssertionError("No ambient library discovery")):
                with self.assertRaisesRegex(ValueError, "identity differs"):
                    module.generate(output, None, None, library, "0" * 64)
            self.assertFalse(output.exists())

    def test_relative_native_selection_is_not_resolved_from_ambient_paths(self):
        with patch("subprocess.check_output", side_effect=AssertionError("No ambient library discovery")):
            with self.assertRaisesRegex(ValueError, "identity differs"):
                module.generate(Path("unused"), None, None, Path("libsoxr.so.0"), "0" * 64)


if __name__ == "__main__":
    unittest.main()
