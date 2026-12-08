"""Tiny generated components exercise packaging; these are not model claims."""
import hashlib
import json
from pathlib import Path
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch
import zipfile
import package_structure_model as module


def sha(data):
    return hashlib.sha256(data).hexdigest()


class PackagingTests(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary.cleanup)
        self.root = Path(self.temporary.name).resolve()
        pack = self.root / "pack"
        pack.mkdir()
        self.entries = []
        for name, data in (("worker.bin", b"worker"), ("model.onnx", b"model"), ("runtime.bin", b"runtime"), ("LICENSE", b"notice")):
            (pack / name).write_bytes(data)
            self.entries.append(dict(file=name, bytes=len(data), sha256=sha(data)))
        self.manifest = pack / "manifest.json"
        self.notice_hashes = [sha(b"notice")]
        self.manifest.write_text("{}", encoding="utf-8")
        self.native = self.root / "soxr.dll"
        self.native.write_bytes(b"native")
        self.native_sha = sha(b"native")
        abi = dict(io_size=32, io_align=8, io_offsets=[0, 4, 8, 16, 24], quality_size=48, quality_align=8,
                   quality_offsets=[0, 8, 16, 24, 32, 40], enum_size=4, ulong_size=4, float64_split=5, hq=4,
                   version="libsoxr-0.1.3", native_library_sha256=self.native_sha, native_library_path=str(self.native),
                   header_sha256=sha(b"header"), compiler_sha256="c" * 64, probe_sha256="d" * 64)
        self.abi = self.root / "abi.json"
        self.abi.write_text(json.dumps(abi), encoding="utf-8")
        self.source = self.root / "source.zip"
        with zipfile.ZipFile(self.source, "x") as archive:
            for name, data in (("LICENCE", b"license fixture"), ("COPYING.LGPL", b"LGPL fixture"), ("AUTHORS", b"author fixture"), ("src/soxr.h", b"header")):
                archive.writestr(module.PREFIX + name, data)
        self.source_sha = module.fingerprint(self.source)[1]
        self.build_receipt = self.root / "build.json"
        self.build_receipt.write_text(json.dumps(dict(status="passed", source_commit=module.SOURCE_COMMIT, source_archive_sha256=self.source_sha,
            library_sha256=self.native_sha, compiler_sha256="c" * 64, probe_sha256="d" * 64, probe_source_sha256=sha(b"build/source/license fixture"), unmodified_source=True, tests_passed=9, tests_failed=0, configuration=module.BUILD_CONFIGURATION)), encoding="utf-8")
        self.extra = self.root / "extra.txt"
        self.extra.write_text("build/source/license fixture", encoding="utf-8")
        manifest_sha = module.fingerprint(self.manifest)[1]
        self.report = dict(status="passed", owner_media_touched=False, pack_sha256=manifest_sha, worker_sha256=sha(b"worker"), cases=[])
        for name in sorted(module.CASES):
            case = dict(case=name, max_event_error_ms=[0, 0], active_preparation_unchanged=True, audio_unchanged=True, proposal_count=1)
            if name.startswith("generated-mp3-"):
                case["preprocessing"] = dict(decoder=dict(library_sha256=self.native_sha, recipe="amp-native-f32-mean-f64-external-hq-1"))
            self.report["cases"].append(case)
        self.report_path = self.root / "host.json"
        self.save_report()
        self.args = SimpleNamespace(version="0.1.0", source_commit="a" * 40, output=self.root / "first.ampmodel",
            manifest=self.manifest, manifest_sha256=manifest_sha, host_report=self.report_path, abi=self.abi,
            resampler=self.native, build_receipt=self.build_receipt, source_archive=self.source, probe_source=self.extra, amp_license=self.extra, rebuild=self.extra)

    def save_report(self):
        self.report_path.write_text(json.dumps(self.report), encoding="utf-8")

    def inspect(self, _):
        # Reverse ordering to prove executable permission does not depend on slot 0.
        return dict(schema=1, os="windows", arch="x86_64", runtime_version="1.22.1", runtime_sha256=sha(b"runtime"), notice_sha256=self.notice_hashes,
                    worker_file="worker.bin", worker_sha256=sha(b"worker"), assets=list(reversed(self.entries)))

    def build(self):
        with patch.object(module, "SOURCE_SHA", self.source_sha), patch.object(module, "REQUIRED_NOTICES", {"windows": {sha(b"notice")}}), patch.object(module, "AUDITED_RUNTIME", {"windows": sha(b"runtime")}), patch.object(module, "REPOSITORY_MATERIALS", {name: self.extra for name in ("probe_source", "amp_license", "rebuild")}):
            return module.build(self.args, self.inspect)

    def test_complete_pack_is_deterministic_and_preserves_sources(self):
        original = self.manifest.read_bytes()
        first = self.build()
        self.args.output = self.root / "second.ampmodel"
        second = self.build()
        self.assertEqual(first["sha256"], second["sha256"])
        self.assertEqual(self.manifest.read_bytes(), original)
        with zipfile.ZipFile(self.args.output) as archive:
            self.assertIsNone(archive.testzip())
            package = json.loads(archive.read("structure-package.json"))
            self.assertEqual(len(archive.namelist()), len(package["files"]) + 1)
            for entry in package["files"]:
                data = archive.read(entry["file"])
                self.assertEqual((len(data), sha(data)), (entry["bytes"], entry["sha256"]))
            self.assertEqual(archive.getinfo("worker/worker.bin").external_attr >> 16, 0o100755)
            attestation = archive.read("preprocess/attestation.json").decode()
            self.assertNotIn(str(self.root), attestation)
            self.assertEqual(archive.read("sources/soxr-0.1.3.zip"), self.source.read_bytes())

    def test_existing_output_is_never_replaced(self):
        self.args.output.write_bytes(b"previous package")
        with self.assertRaises(ValueError):
            self.build()
        self.assertEqual(self.args.output.read_bytes(), b"previous package")

    def test_changed_component_never_publishes_a_package(self):
        (self.manifest.parent / "model.onnx").write_bytes(b"changed")
        with self.assertRaisesRegex(ValueError, "component (grew|changed)"):
            self.build()
        self.assertFalse(self.args.output.exists())

    def test_report_must_match_worker_manifest_and_native_recipe(self):
        for field in ("worker_sha256", "pack_sha256"):
            original = self.report[field]
            self.report[field] = "0" * 64
            self.save_report()
            with self.assertRaises(ValueError):
                self.build()
            self.report[field] = original
        self.save_report()
        mp3 = next(c for c in self.report["cases"] if c["case"].startswith("generated-mp3-"))
        mp3["preprocessing"]["decoder"]["library_sha256"] = "0" * 64
        self.save_report()
        with self.assertRaisesRegex(ValueError, "different preprocessing"):
            self.build()
        self.assertFalse(self.args.output.exists())

    def test_bad_parity_or_changed_preparation_is_rejected(self):
        for field, value in (("max_event_error_ms", [0, 20]), ("active_preparation_unchanged", False), ("proposal_count", True)):
            case = self.report["cases"][0]
            original = case[field]
            case[field] = value
            self.save_report()
            with self.assertRaises(ValueError):
                self.build()
            case[field] = original
        self.assertFalse(self.args.output.exists())

    def test_wrong_source_is_rejected(self):
        self.source.write_bytes(b"not the selected upstream source")
        with self.assertRaises(ValueError):
            self.build()
        self.assertFalse(self.args.output.exists())

    def test_wrong_native_receipt_is_rejected(self):
        abi = json.loads(self.abi.read_text(encoding="utf-8"))
        abi["io_offsets"][1] = 99
        self.abi.write_text(json.dumps(abi), encoding="utf-8")
        with self.assertRaisesRegex(ValueError, "Native layout"):
            self.build()
        self.assertFalse(self.args.output.exists())

    def test_library_without_matching_source_build_is_not_packaged(self):
        receipt = json.loads(self.build_receipt.read_text(encoding="utf-8"))
        receipt["tests_passed"] = 0
        self.build_receipt.write_text(json.dumps(receipt), encoding="utf-8")
        with self.assertRaisesRegex(ValueError, "source-build receipt"):
            self.build()
        self.assertFalse(self.args.output.exists())

    def test_missing_runtime_notices_are_rejected(self):
        self.notice_hashes = []
        with self.assertRaisesRegex(ValueError, "license notices"):
            self.build()
        self.assertFalse(self.args.output.exists())

    def test_duplicate_receipt_fields_are_rejected(self):
        self.report_path.write_text('{"status":"failed","status":"passed"}', encoding="utf-8")
        with self.assertRaisesRegex(ValueError, "Duplicate JSON field"):
            self.build()
        self.assertFalse(self.args.output.exists())

    def test_unrelated_probe_license_or_rebuild_file_is_rejected(self):
        wrong = self.manifest.parent / "model.onnx"
        for name in ("probe_source", "amp_license", "rebuild"):
            original = getattr(self.args, name)
            setattr(self.args, name, wrong)
            with self.assertRaisesRegex(ValueError, "Repository rebuild material differs"):
                self.build()
            setattr(self.args, name, original)
        self.assertFalse(self.args.output.exists())

    def test_probe_source_must_match_the_completed_build(self):
        receipt = json.loads(self.build_receipt.read_text(encoding="utf-8"))
        receipt["probe_source_sha256"] = "0" * 64
        self.build_receipt.write_text(json.dumps(receipt), encoding="utf-8")
        with self.assertRaisesRegex(ValueError, "source-build receipt"):
            self.build()
        self.assertFalse(self.args.output.exists())


if __name__ == "__main__":
    unittest.main()
