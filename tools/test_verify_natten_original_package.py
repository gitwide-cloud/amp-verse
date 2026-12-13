import io
from pathlib import Path
import tarfile
import tempfile
import unittest

import verify_natten_original_package as subject


def member(name, kind=tarfile.REGTYPE, size=0):
    item = tarfile.TarInfo(name)
    item.type, item.size = kind, size
    return item


class OriginalPackageTests(unittest.TestCase):
    def test_source_inventory_rejects_escapes_links_duplicates_and_size_overflow(self):
        top = subject.TOP
        valid = member(top + "/setup.py", size=5)
        subject.validate_members([member(top, tarfile.DIRTYPE), valid])
        invalid = [member("/" + top + "/file"), member(top + "/../escape"),
                   member(top + "/C:file"), member(top + "/back\\slash"),
                   member(top + "//ambiguous"), member("other/file"), member(top),
                   member(top + "/link", tarfile.SYMTYPE),
                   member(top + "/link", tarfile.LNKTYPE),
                   member(top + "/device", tarfile.CHRTYPE),
                   member(top + "/file", size=16 * 1024 ** 2 + 1),
                   member(top + "/file", size=-1)]
        for item in invalid:
            with self.subTest(name=item.name, kind=item.type), self.assertRaises(ValueError):
                subject.validate_members([item])
        for inventory in ([], [valid, valid], [valid] * 513):
            with self.assertRaises(ValueError):
                subject.validate_members(inventory)

    def test_extract_preserves_inputs_and_refuses_existing_output(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            archive = root / "source.tar.gz"
            with tarfile.open(archive, "w:gz") as output:
                output.addfile(member(subject.TOP, tarfile.DIRTYPE))
                output.addfile(member(subject.TOP + "/setup.py", size=5), io.BytesIO(b"hello"))
            source, hashes = subject.extract(archive, root / "original")
            self.assertEqual((source / "setup.py").read_bytes(), b"hello")
            self.assertEqual(hashes[subject.TOP + "/setup.py"], subject.fingerprint(source / "setup.py"))
            with self.assertRaises(FileExistsError):
                subject.extract(archive, root / "original")
            self.assertEqual((source / "setup.py").read_bytes(), b"hello")

    def test_cases_use_checkpoint_heads_and_cover_both_native_apis(self):
        cases = subject.cases()
        self.assertEqual(len(cases), 6)
        self.assertTrue(all(shape[1] == 2 and shape[-1] == 12 for _, shape, _ in cases))
        self.assertIn(("1d", (1, 2, 10241, 12), 2048), cases)
        self.assertIn(("2d", (1, 2, 10, 11, 12), 2), cases)

    def test_another_explicit_archive_root_does_not_weaken_path_validation(self):
        entries = [member("all-in-one-reference", tarfile.DIRTYPE),
                   member("all-in-one-reference/setup.py", size=5)]
        with self.assertRaises(ValueError):
            subject.validate_members(entries)
        subject.validate_members(entries, expected_top="all-in-one-reference")
        for root in ("", "..", "../escape", "C:drive", "a\\b"):
            with self.subTest(root=root), self.assertRaises(ValueError):
                subject.validate_members(entries, expected_top=root)


if __name__ == "__main__":
    unittest.main()
