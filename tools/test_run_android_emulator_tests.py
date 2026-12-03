import unittest
import sys
from unittest.mock import patch

import run_android_emulator_tests as runner


class EmulatorRunnerTest(unittest.TestCase):
    def test_requires_real_completed_nonempty_result(self):
        self.assertEqual(runner.result_count("OK (57 tests)\nINSTRUMENTATION_CODE: -1\n"), 57)
        self.assertEqual(runner.result_count("OK (1 test)\nINSTRUMENTATION_CODE: -1\n"), 1)
        for invalid in ("", "OK (0 tests)\nINSTRUMENTATION_CODE: -1\n",
                        "OK (3 tests)\n", "INSTRUMENTATION_CODE: -1\n",
                        "FAILURES!!!\nOK (1 test)\nINSTRUMENTATION_CODE: -1\n",
                        "INSTRUMENTATION_STATUS_CODE: -2\nOK (1 test)\nINSTRUMENTATION_CODE: -1\n",
                        "INSTRUMENTATION_STATUS_CODE: -1\nOK (1 test)\nINSTRUMENTATION_CODE: -1\n",
                        "INSTRUMENTATION_ABORTED: process crashed"):
            with self.subTest(invalid=invalid), self.assertRaises(RuntimeError):
                runner.result_count(invalid)

    @patch.object(runner.subprocess, "check_output", return_value="Pixel_7\n")
    def test_rejects_physical_phone_before_any_other_command(self, command):
        with self.assertRaisesRegex(RuntimeError, "physical device"):
            runner.emulator_adb()
        self.assertEqual(command.call_count, 1)

    @patch.object(runner.subprocess, "run")
    @patch.object(runner.subprocess, "check_output", return_value="Pixel_7\n")
    def test_main_never_installs_on_a_physical_phone(self, output, run):
        with patch.object(sys, "argv", ["runner", "--classes", "cloud.Test", "--output", "unused"]):
            with self.assertRaisesRegex(RuntimeError, "physical device"):
                runner.main()
        run.assert_not_called()

    @patch.object(runner.subprocess, "check_output", side_effect=["emulator-5554\n", "0\n"])
    def test_requires_emulator_property_as_well_as_serial(self, command):
        with self.assertRaisesRegex(RuntimeError, "not a disposable emulator"):
            runner.emulator_adb()

    @patch.object(runner.subprocess, "check_output", side_effect=["emulator-5554\n", "1\n"])
    def test_every_later_command_is_pinned_to_verified_emulator(self, command):
        self.assertEqual(runner.emulator_adb(), ["adb", "-s", "emulator-5554"])


if __name__ == "__main__":
    unittest.main()
