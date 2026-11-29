"""Exercise the real helper under an isolated user systemd service (no production writes).
Usage: python3 tools/test_linux_service_update.py /absolute/path/amp-server-update
"""
import json, os, pathlib, subprocess, sys, tempfile, time, uuid

def ctl(*args):
    return subprocess.check_output(["systemctl", "--user", *args], text=True).strip()

def scenario(helper, rollback):
    with tempfile.TemporaryDirectory(prefix="amp-service-update-") as tmp:
        root = pathlib.Path(tmp)
        app, stage = root / "app", root / "files"
        app.mkdir(); stage.mkdir()
        marker = root / "started"
        def server(version):
            return f'#!/bin/sh\necho "{version} $$" > "{marker}"\nexec sleep 60\n'
        for folder, version in [(app, "old"), (stage, "new")]:
            exe = folder / "amp-cast"
            exe.write_text(server(version)); exe.chmod(0o755)
        files = ["amp-cast"] + (["missing"] if rollback else [])
        job = root / "job.json"
        job.write_text(json.dumps(dict(parent=(0 if "--legacy" in sys.argv else os.getpid()), destination=str(app), stage=str(stage), files=files,
                                       result=str(root / "result"), server=True, arguments=[])))
        unit = "amp-updater-test-" + uuid.uuid4().hex
        try:
            subprocess.run(["systemd-run", "--user", "--quiet", "--unit=" + unit,
                            "--property=Type=simple", "--property=Restart=on-failure",
                            "--property=KillMode=control-group", helper, *([] if "--legacy" in sys.argv else ["--in-place"]), str(job)], check=True)
            deadline = time.monotonic() + 5
            while not marker.exists() and time.monotonic() < deadline:
                time.sleep(.05)
            assert marker.exists(), "service stopped before replacement server started"
            version, pid = marker.read_text().split()
            assert version == ("old" if rollback else "new"), marker.read_text()
            assert ctl("show", unit, "--property=MainPID", "--value") == pid, "replacement escaped service main PID"
            assert ctl("is-active", unit) == "active"
            assert ("failed" if rollback else "installed") in (root / "result").read_text().lower()
            print("PASS", "rollback" if rollback else "install", "retained systemd MainPID", pid)
        finally:
            subprocess.run(["systemctl", "--user", "stop", unit], check=False, capture_output=True)
            subprocess.run(["systemctl", "--user", "reset-failed", unit], check=False, capture_output=True)

if __name__ == "__main__":
    scenario(str(pathlib.Path(sys.argv[1]).resolve()), False)
    scenario(str(pathlib.Path(sys.argv[1]).resolve()), True)
