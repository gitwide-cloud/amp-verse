import json
import os
from pathlib import Path
import select
import sys
import tempfile
import unittest

from run_bounded_analysis import run


@unittest.skipUnless(sys.platform == "linux", "Linux process-group proof")
class BoundedAnalysisTests(unittest.TestCase):
    def test_native_build_budget_is_explicit_and_still_bounded(self):
        with tempfile.TemporaryDirectory() as name:
            root = Path(name)
            command = [sys.executable, "-c", "pass"]
            with self.assertRaises(ValueError):
                run(root / "ordinary-too-long", command, 301)
            with self.assertRaises(ValueError):
                run(root / "build-too-long", command, 901, native_build=True)
            self.assertFalse((root / "ordinary-too-long").exists())
            self.assertFalse((root / "build-too-long").exists())
            self.assertEqual(run(root / "build", command, 301, native_build=True), 0)
            status = json.loads((root / "build/job-status.json").read_text())
            self.assertEqual(status["deadline_scope"], "native-build")
            self.assertEqual(status["deadline_seconds"], 301)

    def assert_stopped(self, pid):
        try:
            handle = os.pidfd_open(pid)
        except ProcessLookupError:
            return
        try:
            self.assertTrue(select.select([handle], [], [], 2)[0], "Proof descendant survived")
        finally:
            os.close(handle)

    def test_success_and_failure_keep_actual_exit_and_log(self):
        with tempfile.TemporaryDirectory() as name:
            for exit_code in [0, 7]:
                root = Path(name) / str(exit_code)
                result = run(root, [sys.executable, "-c", f"print('proof log',flush=True);raise SystemExit({exit_code})"], 5)
                self.assertEqual(result, exit_code)
                status = json.loads((root / "job-status.json").read_text())
                self.assertEqual(status["exit_code"], exit_code)
                self.assertEqual(status["status"], "passed" if exit_code == 0 else "failed")
                self.assertIn(b"proof log", (root / "process.log").read_bytes())

    def test_deadline_retains_failure_receipt_and_partial_log(self):
        with tempfile.TemporaryDirectory() as name:
            root = Path(name) / "deadline"
            result = run(root, [sys.executable, "-c", "import time;print('started',flush=True);time.sleep(10)"], 1)
            self.assertEqual(result, 124)
            status = json.loads((root / "job-status.json").read_text())
            self.assertEqual(status["status"], "failed")
            self.assertTrue(status["deadline_exceeded"])
            self.assertIn(b"started", (root / "process.log").read_bytes())

    def test_deadline_also_stops_the_childs_subprocess_group(self):
        with tempfile.TemporaryDirectory() as name:
            root = Path(name) / "descendants"
            pid_file = Path(name) / "grandchild.pid"
            code = ("import os,time;from pathlib import Path;child=os.fork();"
                    f"Path({str(pid_file)!r}).write_text(str(os.getpid())) if child==0 else None;"
                    "time.sleep(10)")
            self.assertEqual(run(root, [sys.executable, "-c", code], 1), 124)
            pid = int(pid_file.read_text())
            self.assert_stopped(pid)

    def test_early_worker_failure_cleans_its_live_child(self):
        with tempfile.TemporaryDirectory() as name:
            root = Path(name) / "early-failure"
            pid_file = Path(name) / "grandchild.pid"
            code = f'''import os,time
from pathlib import Path
read_fd,write_fd=os.pipe()
child=os.fork()
if child==0:
    os.close(read_fd)
    Path({str(pid_file)!r}).write_text(str(os.getpid()))
    os.write(write_fd,b'ready')
    time.sleep(10)
else:
    os.close(write_fd)
    os.read(read_fd,5)
    raise SystemExit(7)
'''
            self.assertEqual(run(root, [sys.executable, "-c", code], 5), 7)
            self.assert_stopped(int(pid_file.read_text()))

    def test_launch_failure_is_recorded_and_existing_output_untouched(self):
        with tempfile.TemporaryDirectory() as name:
            root = Path(name) / "missing"
            with self.assertRaises(OSError):
                run(root, ["/no-such-amp-proof-executable"], 1)
            before = (root / "job-status.json").read_bytes()
            self.assertEqual(json.loads(before)["status"], "failed")
            with self.assertRaises(FileExistsError):
                run(root, [sys.executable, "-c", "pass"], 1)
            self.assertEqual((root / "job-status.json").read_bytes(), before)


if __name__ == "__main__":
    unittest.main()
