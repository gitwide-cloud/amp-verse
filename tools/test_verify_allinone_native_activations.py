import unittest

import verify_allinone_native_activations as subject

try:
    import torch
except ImportError:
    torch = None


class NativeActivationTests(unittest.TestCase):
    def test_pinned_kernels_and_actual_attention_paths_are_covered(self):
        self.assertEqual(len(subject.KERNELS), 4)
        self.assertEqual(len({n for n, _, _ in subject.KERNELS}), 4)
        self.assertTrue(all(size > 10000 and len(digest) == 64 for _, size, digest in subject.KERNELS))
        self.assertEqual(len(subject.cases()), 34)
        self.assertEqual(len(set(subject.cases())), 34)
        self.assertIn(("1d", (1, 2, 10241, 12), 2048), subject.cases())
        self.assertIn(("2d", (1, 2, 5, 6, 12), 1), subject.cases())
        self.assertIn(("2d", (1, 2, 10, 11, 12), 2), subject.cases())
        self.assertIn(("1d", (1, 3, 10241, 32), 2048), subject.cases())
        self.assertIn(("2d", (1, 3, 5, 6, 32), 1), subject.cases())
        self.assertIn(("2d", (1, 3, 10, 11, 32), 2), subject.cases())

    @unittest.skipIf(torch is None, "Explicit CPU Torch reference is required for numerical tests")
    def test_output_corruption_nonfinite_and_shape_changes_fail(self):
        expected = torch.tensor([0.1, -0.2, 0.3])
        self.assertEqual(subject.compare(torch, expected, expected.clone()), dict(max_abs=0., rms=0.))
        for changed in (expected + 0.01, torch.tensor([float("nan"), 0., 0.]),
                        torch.tensor([float("inf"), 0., 0.]), expected[:2]):
            with self.subTest(changed=changed), self.assertRaises(ValueError):
                subject.compare(torch, expected, changed)
        with self.assertRaises(ValueError):
            subject.compare(torch, torch.tensor([float("nan")]), torch.tensor([0.]))


if __name__ == "__main__":
    unittest.main()
