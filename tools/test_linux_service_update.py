"""Exercise the real helper under an isolated user systemd service (no production writes).
Usage: python3 tools/test_linux_service_update.py /absolute/path/amp-server-update
Optionally append --server-test-bin /absolute/path/amp_cast-lib-test-executable
to exercise the real server drain/exec handoff before the helper.
"""
import json, os, pathlib, shlex, subprocess, sys, tempfile, time, uuid

def ctl(*args):
    return subprocess.check_output(["systemctl", "--user", *args], text=True).strip()

def scenario(helper, rollback, leftovers=False):
    with tempfile.TemporaryDirectory(prefix="amp-service-update-") as tmp:
        root = pathlib.Path(tmp)
        app, stage = root / "app", root / "files"
        app.mkdir(); stage.mkdir()
        marker = root / "started"
        def server(version):
            probe = "import ctypes; flag=ctypes.c_int(); assert ctypes.CDLL(None).prctl(37, ctypes.byref(flag), 0, 0, 0)==0; assert flag.value==0, flag.value"
            return f'#!/bin/sh\n{shlex.quote(sys.executable)} -c {shlex.quote(probe)} || exit 1\necho "{version} $$" > "{marker}"\nexec sleep 60\n'
        for folder, version in [(app, "old"), (stage, "new")]:
            exe = folder / "amp-cast"
            exe.write_text(server(version)); exe.chmod(0o755)
        files = ["amp-cast"] + (["missing"] if rollback else [])
        job = root / "job.json"
        job.write_text(json.dumps(dict(parent=(0 if "--legacy" in sys.argv else os.getpid()), destination=str(app), stage=str(stage), files=files,
                                       result=str(root / "result"), server=True, arguments=[])))
        helper_args = [helper, *([] if "--legacy" in sys.argv else ["--in-place"]), str(job)]
        service_env = []
        if "--server-test-bin" in sys.argv:
            test_bin = str(pathlib.Path(sys.argv[sys.argv.index("--server-test-bin") + 1]).resolve())
            service_env = ["--setenv=AMP_UPDATER_TEST_HELPER=" + helper,
                           "--setenv=AMP_UPDATER_TEST_JOB=" + str(job)]
            helper_args = [test_bin, "--ignored", "--exact", "updater::tests::linux_service_handoff_fixture", "--nocapture"]
        if leftovers:
            child_script = root / "child.py"
            child_script.write_text(
                "import pathlib, subprocess, sys, time\n"
                "child = subprocess.Popen([sys.executable, '-c', 'import time; time.sleep(60)'])\n"
                f"pathlib.Path({str(root / 'grandchild')!r}).write_text(str(child.pid))\n"
                "time.sleep(60)\n")
            launcher = root / "launcher.py"
            launcher.write_text(
                "import os, pathlib, subprocess, sys, time\n"
                f"child = subprocess.Popen([sys.executable, {str(child_script)!r}])\n"
                f"pathlib.Path({str(root / 'child')!r}).write_text(str(child.pid))\n"
                f"marker = pathlib.Path({str(root / 'grandchild')!r})\n"
                "while not marker.exists(): time.sleep(.01)\n"
                f"os.execv({helper_args[0]!r}, {helper_args!r})\n")
            helper_args = [sys.executable, str(launcher)]
        unit = "amp-updater-test-" + uuid.uuid4().hex
        try:
            subprocess.run(["systemd-run", "--user", "--quiet", "--unit=" + unit,
                            "--property=Type=simple", "--property=Restart=on-failure",
                            "--property=KillMode=control-group", *service_env, *helper_args], check=True)
            deadline = time.monotonic() + 5
            while not marker.exists() and time.monotonic() < deadline:
                time.sleep(.05)
            assert marker.exists(), "service stopped before replacement server started"
            version, pid = marker.read_text().split()
            assert version == ("old" if rollback else "new"), marker.read_text()
            assert ctl("show", unit, "--property=MainPID", "--value") == pid, "replacement escaped service main PID"
            assert ctl("is-active", unit) == "active"
            assert ("failed" if rollback else "installed") in (root / "result").read_text().lower()
            if leftovers:
                for name in ["child", "grandchild"]:
                    child_pid = (root / name).read_text()
                    assert not pathlib.Path("/proc", child_pid).exists(), f"old {name} {child_pid} survived helper exec"
            print("PASS", "reaped child+grandchild" if leftovers else "no children", "rollback" if rollback else "install", "retained systemd MainPID", pid)
        finally:
            subprocess.run(["systemctl", "--user", "stop", unit], check=False, capture_output=True)
            subprocess.run(["systemctl", "--user", "reset-failed", unit], check=False, capture_output=True)

if __name__ == "__main__":
    scenario(str(pathlib.Path(sys.argv[1]).resolve()), False)
    scenario(str(pathlib.Path(sys.argv[1]).resolve()), True)
    scenario(str(pathlib.Path(sys.argv[1]).resolve()), False, True)
    scenario(str(pathlib.Path(sys.argv[1]).resolve()), True, True)
