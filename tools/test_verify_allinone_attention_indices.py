import unittest

import verify_allinone_attention_indices as subject


class AttentionIndexTests(unittest.TestCase):
    def test_native_rows_are_exactly_sized_and_bounded(self):
        self.assertEqual(subject.parse_native("0 2\n0 1\n0 0\n", 3, 3, 1),
                         [[0, 2], [0, 1], [0, 0]])
        for output in ["0 2\n", "0 2 extra\n0 1\n0 0\n", "-1 2\n0 1\n0 0\n",
                       "0 3\n0 1\n0 0\n", "1 2\n0 1\n0 0\n"]:
            with self.subTest(output=output), self.assertRaises(ValueError):
                subject.parse_native(output, 3, 3, 1)

    def test_single_index_or_bias_error_fails_instead_of_approximating(self):
        reference = [[0, 2], [0, 1], [0, 0]]
        subject.compare(reference, [0, 0, 0], [2, 1, 0])
        for starts, biases in [([0, 1, 0], [2, 1, 0]), ([0, 0, 0], [2, 2, 0]),
                               ([0], [2]), ([0, 0, 0], [2])]:
            with self.subTest(starts=starts, biases=biases), self.assertRaises(ValueError):
                subject.compare(reference, starts, biases)

    def test_cases_cover_model_max_dilation_and_nondivisible_lengths(self):
        cases = subject.cases()
        self.assertIn((10240, 5, 2048), cases)
        self.assertIn((10241, 5, 2048), cases)
        self.assertIn((5, 5, 1), cases)
        self.assertEqual(len(cases), len(set(cases)))
        self.assertTrue(all(length >= kernel * dilation and length <= 24577
                            for length, kernel, dilation in cases))


if __name__ == "__main__":
    unittest.main()
