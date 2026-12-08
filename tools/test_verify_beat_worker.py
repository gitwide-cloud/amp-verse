import sys
import unittest
from verify_beat_worker import controlled_rejection, execute, execute_bytes
from beat_this_worker_oracles import post_merged


class WorkerHarnessTests(unittest.TestCase):
    def test_binary_exchange_preserves_float_bytes(self):
        data = b"\x00\xff\x01\x00" * 1024
        code, output, error = execute_bytes([sys.executable, "-c", "import sys; sys.stdout.buffer.write(sys.stdin.buffer.read())"], data, maximum=len(data))
        self.assertEqual((code, output, error), (0, data, b""))

    def test_binary_bounds_reject_before_launch(self):
        for options in ({"maximum":0}, {"maximum":32*1024*1024+1}, {"timeout":0}, {"timeout":131}):
            with self.assertRaises(ValueError):
                execute_bytes(["must-not-exist"], b"", **options)

    def test_blocked_binary_input_is_cancelled_by_deadline(self):
        with self.assertRaises(ValueError):
            execute_bytes([sys.executable, "-c", "import time; time.sleep(5)"], b"x" * (2*1024*1024), timeout=.1)

    def test_upstream_aggregate_tuple_preserves_head_order(self):
        class Head:
            def __init__(self, value):
                self.value = value

            def unsqueeze(self, axis):
                self_axis = axis
                return (self.value, self_axis)

        actual = post_merged((Head("beat"), Head("downbeat")), lambda *heads: heads)
        self.assertEqual(actual, (("beat", 0), ("downbeat", 0)))

    def test_crashes_and_deadlines_are_not_validation_success(self):
        for code in (-11, 101, 124, 2, 0):
            with self.assertRaises(ValueError):
                controlled_rejection(code, b"", b"AMP beat worker: wrong source", "wrong source")

    def test_unrelated_error_or_output_cannot_qualify(self):
        for output, error in ((b"{}", b"AMP beat worker: wrong source"), (b"", b"AMP beat worker: model failed"), (b"", b"wrong source")):
            with self.assertRaises(ValueError):
                controlled_rejection(1, output, error, "wrong source")

    def test_controlled_validation_is_recorded(self):
        result = controlled_rejection(1, b"", b"AMP beat worker: wrong source\n", "wrong source")
        self.assertEqual(result["exit"], 1)
        self.assertEqual(result["diagnostic"], "AMP beat worker: wrong source")

    def test_child_output_is_bounded(self):
        with self.assertRaises(ValueError):
            execute([sys.executable, "-c", "import sys; sys.stdout.buffer.write(b'x'*(2*1024*1024))"], {})

    def test_child_deadline_terminates_and_reaps(self):
        with self.assertRaises(ValueError):
            execute([sys.executable, "-c", "import time; time.sleep(5)"], {}, timeout=.1)


if __name__ == "__main__":
    unittest.main()
