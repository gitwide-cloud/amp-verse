"""Preservation and archive checks; real model parity runs separately on Linux."""
import json
from pathlib import Path
import stat
import tempfile
import unittest
from unittest.mock import patch
import zipfile

import verify_structure_package_caller as module


class CallerProofTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)

    def test_original_mp3_and_decoded_worker_identities_remain_distinct(self):
        value = {"grid": {"source_sha256": "b" * 64}, "preprocessing": {
            "original_source_sha256": "a" * 64, "worker_input_sha256": "b" * 64}}
        module.proposal_identity(value, "a" * 64)
        with self.assertRaisesRegex(ValueError, "identities differ"):
            module.proposal_identity(value, "c" * 64)
        value["grid"]["source_sha256"] = "a" * 64
        with self.assertRaisesRegex(ValueError, "identities differ"):
            module.proposal_identity(value, "a" * 64)

    def archive(self, entries):
        path = self.root / "candidate.ampmodel"
        with zipfile.ZipFile(path, "x") as zipped:
            for name, data in entries:
                zipped.writestr(name, data)
        return path

    def test_existing_proof_is_not_replaced_or_executed(self):
        output = self.root / "proof"
        output.mkdir()
        (output / "receipt.json").write_bytes(b"prior failed result")
        absent = self.root / "absent"
        with patch.object(module.subprocess, "run") as run:
            with self.assertRaisesRegex(ValueError, "prior proof"):
                module.verify(absent, absent, absent, absent, absent, output, "a" * 40)
            run.assert_not_called()
        self.assertEqual((output / "receipt.json").read_bytes(), b"prior failed result")

    def test_incomplete_case_set_fails_before_source_check_or_execution(self):
        fixture = self.root / "fixtures.json"
        fixture.write_text(json.dumps({"cases": []}), encoding="utf-8")
        output = self.root / "proof"
        absent = self.root / "absent"
        with patch.object(module, "source_identity") as identity:
            with self.assertRaisesRegex(ValueError, "four mandatory"):
                module.verify(absent, absent, fixture, absent, absent, output, "a" * 40)
            identity.assert_not_called()
        self.assertFalse(output.exists())

    def test_four_labels_cannot_reuse_one_source_file(self):
        fixture = self.root / "fixtures.json"
        fixture.write_text(json.dumps({"cases": [{"name": name, "source": "one.mp3"} for name in module.CASES]}), encoding="utf-8")
        absent = self.root / "absent"
        with self.assertRaisesRegex(ValueError, "four mandatory"):
            module.verify(absent, absent, fixture, absent, absent, self.root / "proof", "a" * 40)

    def test_traversal_archive_cannot_write_outside_owned_scratch(self):
        archive = self.archive([("../outside", b"bad")])
        target = self.root / "pack"
        with self.assertRaisesRegex(ValueError, "Unsafe"):
            module.extract(archive, target)
        self.assertFalse(target.exists())
        self.assertFalse((self.root / "outside").exists())

    def test_model_symlink_is_rejected_before_any_member_is_written(self):
        member = zipfile.ZipInfo("linked")
        member.external_attr = (stat.S_IFLNK | 0o777) << 16
        path = self.root / "candidate.ampmodel"
        with zipfile.ZipFile(path, "x") as zipped:
            zipped.writestr("structure-package.json", b"{}")
            zipped.writestr(member, b"../outside")
        target = self.root / "pack"
        with self.assertRaisesRegex(ValueError, "Unsafe"):
            module.extract(path, target)
        self.assertFalse(target.exists())


if __name__ == "__main__":
    unittest.main()
