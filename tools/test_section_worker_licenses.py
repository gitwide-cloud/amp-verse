"""Notice collection follows release dependencies, not development-only packages."""
from pathlib import Path
import tempfile
import unittest

from section_worker_licenses import collect


class NoticeTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.dependency = self.root / "dependency"
        self.dependency.mkdir()
        (self.dependency / "LICENSE-MIT").write_text("Original copyright and permission notice", encoding="utf-8")
        self.metadata = dict(packages=[
            dict(id="root", name="amp-section-worker", source=None),
            dict(id="normal", name="dependency", version="1.0.0", license="MIT", source="registry+fixture", repository="https://example.org/upstream", authors=["Original author"], manifest_path=str(self.dependency / "Cargo.toml")),
            dict(id="dev", name="test-only", version="1.0.0", source="registry+fixture")],
            resolve=dict(root="root", nodes=[
                dict(id="root", deps=[dict(pkg="normal", dep_kinds=[dict(kind=None)]), dict(pkg="dev", dep_kinds=[dict(kind="dev")])]),
                dict(id="normal", deps=[]), dict(id="dev", deps=[])]))

    def test_original_notices_and_author_are_preserved_without_dev_dependencies(self):
        result = collect(self.metadata)
        self.assertIn("Original copyright and permission notice", result)
        self.assertIn("Original author", result)
        self.assertNotIn("test-only", result)

    def test_missing_notice_does_not_silently_omit_a_dependency(self):
        (self.dependency / "LICENSE-MIT").unlink()
        with self.assertRaisesRegex(ValueError, "No dependency license evidence"):
            collect(self.metadata)

    def test_wrong_root_is_rejected(self):
        self.metadata["packages"][0]["name"] = "unrelated-worker"
        with self.assertRaisesRegex(ValueError, "metadata root differs"):
            collect(self.metadata)


if __name__ == "__main__":
    unittest.main()
