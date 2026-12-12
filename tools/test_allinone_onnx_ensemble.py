import hashlib
import json
from pathlib import Path
import tempfile
import unittest

from inspect_allinone_checkpoints import FOLDS
from verify_allinone_attention_indices import SOURCES, fingerprint
from verify_allinone_onnx_ensemble import ENSEMBLE_LENGTHS, LENGTHS, aggregate, probabilities

try:
    import numpy as np
except ImportError:
    np = None


@unittest.skipIf(np is None, "Explicit NumPy reference required")
class EnsembleEvidenceTests(unittest.TestCase):
    def fixtures(self, base):
        roots = []
        for fold in range(8):
            root = base / str(fold)
            root.mkdir()
            model = root / f"fold{fold}.onnx"
            model.write_bytes(b"synthetic identity fixture, not an executable model")
            receipt = dict(status="passed", fold=fold, checkpoint_sha256=FOLDS[fold][1],
                tool_sha256=fingerprint(Path(__file__).with_name("verify_allinone_dynamic_onnx.py")),
                candidate_sha256=fingerprint(Path(__file__).with_name("allinone_dynamic_export.py")),
                references_unchanged=True, owner_media_touched=False, application_model_enabled=False,
                peak_rss_bytes=1000, versions=dict(torch="2.6.0+cpu", numpy="2.1.3", onnx="1.17.0", ort="1.22.0"),
                model_bytes=model.stat().st_size, model_sha256=fingerprint(model), cases=[],
                reference_qualification=dict(workflow=48990593606, artifact=16624087473,
                    source="a0e4461d4caf2c85b2ddc67a28795a181b2ae2d7",
                    gather_sha256=next(d for n, _, _, d in SOURCES if n == "export_allin1.py")))
            for length in LENGTHS:
                record = dict(frames=length, runtime=dict(input_sha256="same synthetic input"))
                if length in ENSEMBLE_LENGTHS:
                    record["ensemble_arrays"] = {}
                    values = np.full((1, length, 13), fold - 4, dtype=np.float32)
                    for role, key in (("reference", "original_output_sha256"), ("runtime", "gather_output_sha256")):
                        path = root / f"{role}-{length}.npy"
                        np.save(path, values, allow_pickle=False)
                        record["ensemble_arrays"][role] = dict(file=path.name, bytes=path.stat().st_size, sha256=fingerprint(path))
                        record["runtime"][key] = hashlib.sha256(values.tobytes()).hexdigest()
                receipt["cases"].append(record)
            (root / "receipt.json").write_text(json.dumps(receipt))
            roots.append(root)
        return roots

    def test_all_folds_required_and_probability_order(self):
        with tempfile.TemporaryDirectory() as tmp:
            roots = self.fixtures(Path(tmp))
            result = aggregate(np, list(reversed(roots)))
            self.assertTrue(result["eight_exported_folds_qualified"])
            self.assertEqual([r["fold"] for r in result["folds"]], list(range(8)))
            for bad in (roots[:-1], roots[:-1] + [roots[0]]):
                with self.assertRaises(ValueError):
                    aggregate(np, bad)
        logits = np.array([[[0.] * 13], [[4.] * 13]], dtype=np.float32)
        self.assertGreater(abs(float(probabilities(np, logits.mean(axis=0))[0, 0]
                             - probabilities(np, logits).mean(axis=0)[0, 0])), .1)

    def test_reference_revision_mismatch_rejected(self):
        with tempfile.TemporaryDirectory() as tmp:
            roots = self.fixtures(Path(tmp))
            path = roots[0] / "receipt.json"
            data = json.loads(path.read_text())
            data["reference_qualification"]["gather_sha256"] = "different revision"
            path.write_text(json.dumps(data))
            with self.assertRaisesRegex(ValueError, "different source/runtime"):
                aggregate(np, roots)

    def test_modified_array_or_mismatched_inputs_rejected(self):
        with tempfile.TemporaryDirectory() as tmp:
            roots = self.fixtures(Path(tmp))
            path = roots[0] / "runtime-65.npy"
            before = path.read_bytes()
            path.write_bytes(before[:-1] + bytes([before[-1] ^ 1]))
            with self.assertRaisesRegex(ValueError, "identity"):
                aggregate(np, roots)
            path.write_bytes(before)
            path = roots[0] / "receipt.json"
            data = json.loads(path.read_text())
            next(c for c in data["cases"] if c["frames"] == 65)["runtime"]["input_sha256"] = "different"
            path.write_text(json.dumps(data))
            with self.assertRaisesRegex(ValueError, "inputs differ"):
                aggregate(np, roots)


if __name__ == "__main__":
    unittest.main()
