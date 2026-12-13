import unittest
import json
from pathlib import Path
import tempfile
from unittest.mock import patch
import zipfile
import subprocess
from package_unsigned import valid_version, package

class VersionTest(unittest.TestCase):
    def test_published_channel_versions(self):
        for value in ("0.3.2-beta.6", "1.1.0-rc.1", "1.1.0-rc.2", "1.1.0"):
            with self.subTest(value=value): self.assertTrue(valid_version(value))
    def test_rejects_unversioned_or_malformed_builds(self):
        for value in ("1.1.0-preview.1", "1.1.0-rc.0", "1.1.0-rc.02", "01.1.0", "1.1.0-rc.2/../../x"):
            with self.subTest(value=value): self.assertFalse(valid_version(value))



class UnsignedDownloaderTests(unittest.TestCase):
    def fixture(self, root):
        android = root / "android"
        android.mkdir()
        (android / "release.properties").write_text("versionName=1.1.0-rc.49", encoding="utf-8")
        tools = root / "sdk/build-tools/35.0.0"
        (tools / "lib").mkdir(parents=True)
        (tools / "lib/apksigner.jar").write_bytes(b"fixture tool")
        for module in ("lite", "full", "dj", "lab", "cast", "podcasts", "remote", "downloader"):
            directory = android / (f"app/build/outputs/apk/{module}/release" if module in ("lite", "full") else f"modules/{module}/build/outputs/apk/release")
            directory.mkdir(parents=True)
            with zipfile.ZipFile(directory / "app-release-unsigned.apk", "w") as archive:
                archive.writestr("lib/arm64-v8a/fixture.so", b"fixture")
            (directory / "output-metadata.json").write_text(json.dumps({"elements": [{"outputFile": "app-release-unsigned.apk"}]}), encoding="utf-8")
        return android, android / "modules/downloader/build/outputs/apk/release/app-release-unsigned.apk"

    def badging(self, command, **kwargs):
        if "xmltree" in command:
            return ('"amp.api"\n A: android:value=(type 0x10)0x1\n'
                    '"amp.minCore"\n A: android:value=(type 0x10)0x5c\n'
                    '"amp.module"\n A: android:value="downloader"\n')
        path = Path(command[-1])
        module = path.parts[path.parts.index("modules") + 1] if "modules" in path.parts else path.parts[-3]
        is_core = module in ("lite", "full")
        package_id = "cloud.gitwide.ampverse" + ("" if is_core else "." + module)
        version, code = ("0.1.4", 4) if module == "downloader" else ("1.1.0-rc.49", 93)
        return f"package: name='{package_id}' versionCode='{code}' versionName='{version}'"

    def test_eighth_apk_keeps_its_version_and_core_release_identity(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            android, downloader = self.fixture(root)
            with patch("package_unsigned.subprocess.check_output", side_effect=self.badging), patch("package_unsigned.subprocess.run", side_effect=lambda cmd, **kw: subprocess.CompletedProcess(cmd, 1 if "verify" in cmd else 0, "DOES NOT VERIFY" if "verify" in cmd else "", "")):
                package(android, root / "dist", root / "sdk", downloader)
            report = json.loads((root / "dist/unsigned-manifest.json").read_text(encoding="utf-8"))
            self.assertEqual((report["version"], report["version_code"]), ("1.1.0-rc.49", 93))
            self.assertEqual(len(report["packages"]), 8)
            self.assertEqual(report["packages"][-1]["edition"], "downloader")
            self.assertEqual(report["packages"][-1]["version_code"], 4)
            self.assertFalse(report["packages"][-1]["signed"])

if __name__ == "__main__": unittest.main()
