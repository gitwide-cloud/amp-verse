"""Publisher-side package failures must not produce a releasable archive."""
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch
import zipfile

import package_section_model as package


class PackageTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.proof = self.root / "proof"
        self.features = self.root / "features"
        self.notices = self.root / "notices"
        for path in (self.proof / "pack", self.features, self.notices):
            path.mkdir(parents=True)

        def asset(name):
            path = self.proof / "pack" / name
            path.write_bytes(name.encode())
            return dict(file=name, bytes=path.stat().st_size, sha256=package.digest(path))

        manifest = dict(os="windows", arch="x86_64", worker=asset("worker.exe"),
                        runtime=asset("runtime.dll"), models=[asset(f"fold{i}.onnx") for i in range(8)],
                        notices=[asset("model-LICENSE")], runtime_support=[])
        self.manifest = manifest
        self.write(self.proof / "pack/section.json", manifest)
        self.report = dict(status="passed",
            manifest_sha256=package.digest(self.proof / "pack/section.json"),
            cases=[dict(frames=frames, atol=1e-4, rtol=1e-4, worker=dict(
                runtime_sha256=manifest["runtime"]["sha256"],
                model_sha256=[m["sha256"] for m in manifest["models"]],
                peak_rss_bytes=100000, elapsed_seconds=2., reviewed=False,
                preparation_written=False)) for frames in (65, 10241)])
        self.save_report()
        self.write(self.features / "receipt.json", dict(status="passed", cases=[dict(bit_exact=True)] * 4))
        for name in ("LICENSE", "ThirdPartyNotices.txt"):
            (self.notices / name).write_text("test notice", encoding="utf-8")
        self.worker_notices = self.root / "worker-notices.txt"
        self.worker_notices.write_text("AMP section worker dependencies\nFixture original notices", encoding="utf-8")
        self.platform = patch.dict(package.PLATFORMS, {
            package.sys.platform: dict(os="windows", sha256=manifest["runtime"]["sha256"])})
        self.platform.start()
        self.addCleanup(self.platform.stop)

    @staticmethod
    def write(path, value):
        path.write_text(json.dumps(value), encoding="utf-8")

    def save_report(self):
        self.write(self.proof / "receipt.json", self.report)

    def layout(self):
        target = self.root / "layout"
        package.create_layout(self.proof, self.features, target, self.notices, self.worker_notices)
        return target

    def test_inventory_notices_and_no_overwrite(self):
        layout = self.layout()
        archive = self.root / "model.ampmodel"
        _, before, _ = package.write_archive(layout, "0.1.0", "a" * 40, archive)
        with zipfile.ZipFile(archive) as opened:
            header = json.loads(opened.read("structure-package.json"))
            self.assertEqual(set(opened.namelist()),
                             {"structure-package.json", *(a["file"] for a in header["files"])})
            self.assertIn("licenses/ONNXRuntime-ThirdPartyNotices.txt", opened.namelist())
            self.assertIn("licenses/Rust-dependencies.txt", opened.namelist())
            self.assertFalse(json.loads(opened.read("qualification.json"))["musical_accuracy_qualified"])
        with self.assertRaises(FileExistsError):
            package.write_archive(layout, "0.1.1", "b" * 40, archive)
        self.assertEqual(package.digest(archive), before)

    def test_failed_or_unqualified_receipt_rejects_before_copy(self):
        for change in ("status", "budget", "frames"):
            with self.subTest(change=change):
                original = json.loads(json.dumps(self.report))
                if change == "status":
                    self.report["status"] = "failed"
                elif change == "budget":
                    self.report["cases"][0]["worker"]["peak_rss_bytes"] = 2 * 1024 ** 3 + 1
                else:
                    self.report["cases"] = self.report["cases"][:1]
                self.save_report()
                with self.assertRaises(ValueError):
                    self.layout()
                self.assertFalse((self.root / "layout").exists())
                self.report = original

    def test_changed_or_extra_file_rejects(self):
        model = self.proof / "pack/fold0.onnx"
        original = model.read_bytes()
        model.write_bytes(b"changed")
        with self.assertRaises(ValueError):
            self.layout()
        model.write_bytes(original)
        (self.proof / "pack/extra.dll").write_bytes(b"unexpected")
        with self.assertRaises(ValueError):
            self.layout()
        self.assertFalse((self.root / "layout").exists())

    def test_missing_distribution_notice_cannot_be_published(self):
        (self.notices / "ThirdPartyNotices.txt").unlink()
        with self.assertRaisesRegex(ValueError, "distribution notice"):
            self.layout()
        self.assertFalse(list(self.root.glob("*.ampmodel")))

    def test_missing_worker_notices_reject_before_staging(self):
        self.worker_notices.unlink()
        with self.assertRaisesRegex(ValueError, "worker dependency notices"):
            self.layout()
        self.assertFalse((self.root / "layout").exists())

    def test_unsafe_names_reject_before_copy(self):
        self.manifest["models"][0]["file"] = "../outside"
        self.write(self.proof / "pack/section.json", self.manifest)
        self.report["manifest_sha256"] = package.digest(self.proof / "pack/section.json")
        self.save_report()
        with self.assertRaises(ValueError):
            self.layout()
        self.assertFalse((self.root / "layout").exists())


if __name__ == "__main__":
    unittest.main()
