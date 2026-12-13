"""The external app keeps its version while sharing the host signing identity."""
from pathlib import Path
import unittest
from unittest.mock import patch

import package_android_modules as packaging


class DownloaderPackageTests(unittest.TestCase):
    def setUp(self):
        self.entry = dict(package_id="cloud.gitwide.ampverse.downloader", version="0.1.4",
                          version_code=4, min_sdk=28, abis=["arm64-v8a"], signer_sha256="a" * 64)

    def inspect(self, **changes):
        entry = {**self.entry, **changes}
        with patch.object(packaging, "verified", return_value=entry), patch.object(
                packaging, "companion_interface", return_value={"api": 1, "min_core": 92}):
            return packaging.external_downloader(Path("app.apk"), Path("sdk"), Path("java"), "a" * 64, 93)

    def test_independent_version_and_same_signer(self):
        result = self.inspect()
        self.assertEqual((result["version"], result["version_code"]), ("0.1.4", 4))
        self.assertEqual(result["min_core"], 92)

    def test_wrong_signer_package_and_abi_are_rejected(self):
        for changed in ({"signer_sha256": "b" * 64}, {"package_id": "other.app"},
                        {"abis": ["x86_64"]}, {"version": "not-a-version"}):
            with self.subTest(changed=changed), self.assertRaises(ValueError):
                self.inspect(**changed)

    def test_interface_is_read_from_apk_and_cannot_require_newer_core(self):
        xml = ('"amp.api"\n A: android:value=(type 0x10)0x1\n'
               '"amp.minCore"\n A: android:value=(type 0x10)0x5c\n'
               '"amp.module"\n A: android:value="downloader"\n')
        with patch.object(packaging.subprocess, "check_output", return_value=xml):
            self.assertEqual(packaging.companion_interface(Path("a.apk"), Path("sdk"), "downloader", 92),
                             {"api": 1, "min_core": 92})
            with self.assertRaises(ValueError):
                packaging.companion_interface(Path("a.apk"), Path("sdk"), "downloader", 91)
        with patch.object(packaging.subprocess, "check_output", return_value=xml.replace('="downloader"', '="other"')):
            with self.assertRaises(ValueError):
                packaging.companion_interface(Path("a.apk"), Path("sdk"), "downloader", 92)


if __name__ == "__main__":
    unittest.main()
