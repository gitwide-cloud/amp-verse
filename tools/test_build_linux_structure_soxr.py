"""Source/receipt preflight tests; native compilation is qualified separately on Linux."""
import hashlib
import io
import os
from pathlib import Path
import stat
import tempfile
import unittest
from unittest.mock import patch
import zipfile

import build_linux_structure_soxr as module


def archive(entries):
    data = io.BytesIO()
    with zipfile.ZipFile(data, "w") as zipped:
        for name, value in entries:
            zipped.writestr(name, value)
    return data.getvalue()


class SourceBuildTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)

    def test_bad_archive_hash_fails_before_creating_output_or_running_tools(self):
        source = self.root / "source.zip"
        source.write_bytes(archive([(module.PREFIX + "src/soxr.h", b"changed")]))
        output = self.root / "qualification"
        with patch.object(module.platform, "system", return_value="Linux"), patch.object(module.platform, "machine", return_value="x86_64"), patch.object(module, "run") as run:
            with self.assertRaisesRegex(ValueError, "archive differs"):
                module.build(source, output, self.root / "probe.c")
            run.assert_not_called()
        self.assertFalse(output.exists())

    def test_existing_evidence_survives_without_running_tools(self):
        data = archive([(module.PREFIX + "src/soxr.h", b"fixture")])
        source = self.root / "source.zip"
        source.write_bytes(data)
        output = self.root / "qualification"
        output.mkdir()
        marker = output / "keep.json"
        marker.write_bytes(b"existing receipt")
        with patch.object(module, "SOURCE_SHA", hashlib.sha256(data).hexdigest()), patch.object(module.platform, "system", return_value="Linux"), patch.object(module.platform, "machine", return_value="x86_64"), patch.object(module, "tool") as tool:
            with self.assertRaisesRegex(ValueError, "previous evidence"):
                module.build(source, output, self.root / "probe.c")
            tool.assert_not_called()
        self.assertEqual(marker.read_bytes(), b"existing receipt")

    def test_source_bytes_and_executable_mode_survive_extraction(self):
        data = io.BytesIO()
        with zipfile.ZipFile(data, "w") as zipped:
            member = zipfile.ZipInfo(module.PREFIX + "tests/check")
            member.external_attr = (stat.S_IFREG | 0o755) << 16
            zipped.writestr(member, b"original source")
        source = module.extract_source(data.getvalue(), self.root / "unpacked")
        self.assertEqual((source / "tests/check").read_bytes(), b"original source")
        if os.name == "posix":
            self.assertEqual(stat.S_IMODE((source / "tests/check").stat().st_mode), 0o755)

    @unittest.skipUnless(os.name == "posix", "Real Unix alias creation is checked on Linux")
    def test_internal_alias_keeps_original_target(self):
        data = io.BytesIO()
        with zipfile.ZipFile(data, "w") as zipped:
            zipped.writestr(module.PREFIX + "tests/check", b"original")
            member = zipfile.ZipInfo(module.PREFIX + "tests/alias")
            member.external_attr = (stat.S_IFLNK | 0o777) << 16
            zipped.writestr(member, b"check")
        source = module.extract_source(data.getvalue(), self.root / "unpacked")
        self.assertTrue((source / "tests/alias").is_symlink())
        self.assertEqual((source / "tests/alias").read_bytes(), b"original")

    def test_traversal_fails_before_output_is_created(self):
        destination = self.root / "unpacked"
        with self.assertRaisesRegex(ValueError, "Unsafe"):
            module.extract_source(archive([(module.PREFIX + "../outside", b"bad")]), destination)
        self.assertFalse(destination.exists())
        self.assertFalse((self.root / "outside").exists())

    def test_only_nine_executed_successful_tests_make_a_receipt(self):
        path = self.root / "tests.xml"
        cases = "".join(f'<testcase name="source-{i}"/>' for i in range(9))
        path.write_text("<testsuite>" + cases + "</testsuite>", encoding="utf-8")
        self.assertEqual(module.test_receipt(path), {"tests_passed": 9, "tests_failed": 0})
        for child in ["<failure/>", "<error/>", "<skipped/>"]:
            path.write_text('<testsuite><testcase name="source-0">' + child + '</testcase>' + "".join(f'<testcase name="source-{i}"/>' for i in range(1, 9)) + '</testsuite>', encoding="utf-8")
            with self.assertRaisesRegex(ValueError, "nine original"):
                module.test_receipt(path)
        path.write_text('<testsuite tests="9"><testcase name="one"/></testsuite>', encoding="utf-8")
        with self.assertRaisesRegex(ValueError, "nine original"):
            module.test_receipt(path)


if __name__ == "__main__":
    unittest.main()
