"""Real Git regression for reference-source identity; generated temporary repo only."""
import os
from pathlib import Path
import subprocess
import tempfile
import unittest

from verify_allinone_original_frontend import require_pristine_source


class OriginalSourceTests(unittest.TestCase):
    def test_unstaged_and_staged_source_changes_are_both_rejected(self):
        with tempfile.TemporaryDirectory(prefix="amp-original-source-guard-") as directory:
            root = Path(directory)
            hooks = root / "empty-hooks"
            hooks.mkdir()
            env = dict(os.environ, GIT_CONFIG_NOSYSTEM="1", GIT_CONFIG_GLOBAL=os.devnull)

            def git(*args):
                subprocess.run(["git", "-c", "commit.gpgsign=false", "-c",
                                "core.hooksPath=" + str(hooks), "-C", str(root), *args],
                               env=env, check=True, capture_output=True, text=True)

            git("init")
            source = root / "extractor.py"
            source.write_text("# Original generated fixture\n", encoding="utf-8")
            git("add", "extractor.py")
            git("-c", "user.name=Generated fixture", "-c",
                "user.email=fixture@example.invalid", "commit", "-m", "Generated source")
            require_pristine_source(root)
            source.write_text("# Changed generated fixture\n", encoding="utf-8")
            with self.assertRaises(subprocess.CalledProcessError):
                require_pristine_source(root)
            git("add", "extractor.py")
            with self.assertRaises(subprocess.CalledProcessError):
                require_pristine_source(root)


if __name__ == "__main__":
    unittest.main()
