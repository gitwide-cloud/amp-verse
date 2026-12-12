import unittest

from allinone_dynamic_export import pad_hidden

try:
    import torch
except ImportError:
    torch = None


@unittest.skipIf(torch is None, "Explicit CPU Torch reference required")
class DynamicPadTests(unittest.TestCase):
    def test_padding_preserves_values_and_handles_zero_padding(self):
        for shape, window, two_d, expected in [((1, 2, 3), 5, False, (1, 5, 3)),
                                              ((1, 7, 3), 5, False, (1, 7, 3)),
                                              ((1, 4, 2, 3), 5, True, (1, 5, 5, 3)),
                                              ((1, 5, 7, 3), 5, True, (1, 5, 7, 3))]:
            with self.subTest(shape=shape):
                value = torch.ones(shape)
                result = pad_hidden(torch, value, window, two_d)
                self.assertEqual(tuple(result.shape), expected)
                self.assertEqual(float(result.sum()), float(value.sum()))
                self.assertTrue(torch.equal(value, torch.ones(shape)))
                slices = tuple(slice(0, size) for size in shape)
                self.assertTrue(torch.equal(result[slices], value))


if __name__ == "__main__":
    unittest.main()
