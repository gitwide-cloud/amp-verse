from pathlib import Path
from types import SimpleNamespace
import tempfile
import unittest
from unittest.mock import patch

import inspect_allinone_checkpoints as checkpoint
import verify_allinone_full_model as subject

try:
    import torch
except ImportError:
    torch = None


class FullModelTests(unittest.TestCase):
    @unittest.skipIf(torch is None, "Explicit CPU Torch reference required")
    def test_real_checkpoint_loads_once_and_remains_unchanged(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "fixture.pth"
            torch.save(dict(config={"shape": (1, 2)}, state_dict={"weight": torch.ones(2)}, unused="discard"), path)
            before = path.read_bytes()
            with patch.object(torch, "load", wraps=torch.load) as loader:
                checked, metadata = checkpoint.load_checked_weights(path, torch)
            loader.assert_called_once_with(path, map_location="cpu", weights_only=True)
            self.assertEqual(checked["config"], {"shape": [1, 2]})
            self.assertEqual(set(checked), {"config", "state_dict"})
            self.assertTrue(torch.equal(checked["state_dict"]["weight"], torch.ones(2)))
            self.assertEqual(metadata["tensor_bytes"], 8)
            self.assertEqual(path.read_bytes(), before)

    @unittest.skipIf(torch is None, "Explicit CPU Torch reference required")
    def test_original_output_layout_and_numerical_rejections(self):
        output = SimpleNamespace(logits_beat=torch.ones(1, 5), logits_downbeat=torch.ones(1, 5) * 2,
                                 logits_section=torch.ones(1, 5) * 3, logits_function=torch.ones(1, 10, 5) * 4)
        values = subject.logits(torch, output)
        self.assertEqual(tuple(values.shape), (1, 5, 13))
        self.assertEqual(values[0, 0].tolist(), [1., 2., 3.] + [4.] * 10)
        self.assertEqual(subject.compare(torch, values, values)["max_abs"], 0.)
        record = subject.comparison_record(torch, values, values.clone(), subject.tensor_hash(values))
        self.assertEqual(record["input_sha256"], subject.tensor_hash(values))
        self.assertEqual(record["output_shape"], [1, 5, 13])
        self.assertEqual(record["original_output_sha256"], subject.tensor_hash(values))
        self.assertEqual(record["gather_output_sha256"], subject.tensor_hash(values))
        probabilities = subject.probabilities(torch, values)
        self.assertTrue(torch.allclose(probabilities[..., 3:].sum(-1), torch.ones(1, 5)))
        for changed in (values + 0.01, values[..., :12], torch.full_like(values, float("nan"))):
            with self.assertRaises(ValueError):
                subject.compare(torch, values, changed)
        with self.assertRaises(ValueError):
            subject.compare(torch, probabilities, probabilities + 0.01, probability=True)


if __name__ == "__main__":
    unittest.main()
