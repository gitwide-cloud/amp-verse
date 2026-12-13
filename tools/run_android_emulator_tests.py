#!/usr/bin/env python3
"""Run compiled instrumentation APKs directly, only on a disposable emulator.

Uses Android's documented am instrument interface, without Gradle/UTP downloads
after compilation: https://developer.android.com/studio/test/command-line
This is the single CI runner, not a retry or alternate application code path.
"""
import argparse
import hashlib
import json
from pathlib import Path
import re
import shlex
import subprocess


def result_count(output):
    if re.search(r"INSTRUMENTATION_(?:FAILED|ABORTED)|FAILURES!!!|"
                 r"INSTRUMENTATION_STATUS_CODE: -(?:1|2)\s*$", output, re.M):
        raise RuntimeError("Android instrumentation reported a failure")
    matches = re.findall(r"^OK \(([1-9][0-9]*) tests?\)\s*$", output, re.M)
    if len(matches) != 1 or not re.search(r"^INSTRUMENTATION_CODE: -1\s*$", output, re.M):
        raise RuntimeError("Android instrumentation did not finish a nonempty test run")
    return int(matches[0])


def emulator_adb():
    serial = subprocess.check_output(["adb", "get-serialno"], text=True, timeout=10).strip()
    if not re.fullmatch(r"emulator-[0-9]+", serial):
        raise RuntimeError("This fixture cannot install or run tests on a physical device")
    adb = ["adb", "-s", serial]
    qemu = subprocess.check_output(adb + ["shell", "getprop", "ro.kernel.qemu"],
                                   text=True, timeout=10).strip()
    if qemu != "1":
        raise RuntimeError("Android device is not a disposable emulator")
    return adb


def one_apk(folder):
    files = list(folder.glob("*.apk"))
    if len(files) != 1:
        raise RuntimeError(f"Expected exactly one precompiled APK in {folder}")
    return files[0]


def enable_check_jni(adb):
    """Called only after emulator_adb verifies/pins the disposable device."""
    subprocess.run(adb + ["shell", "setprop", "debug.checkjni", "1"], check=True, timeout=10)
    value = subprocess.check_output(adb + ["shell", "getprop", "debug.checkjni"], text=True, timeout=10)
    if value.strip() != "1":
        raise RuntimeError("Disposable emulator did not enable CheckJNI")
    # CheckJNI is read on process startup. Never reuse an older application VM.
    subprocess.run(adb + ["shell", "am", "force-stop", "cloud.gitwide.ampverse"], check=True, timeout=10)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--classes", required=True)
    parser.add_argument("--argument", action="append", default=[])
    parser.add_argument("--check-jni", action="store_true")
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    if not re.fullmatch(r"[A-Za-z0-9_.$#,]+", args.classes):
        parser.error("Expected explicit instrumentation class/method names")
    arguments = []
    for value in args.argument:
        key, separator, value = value.partition("=")
        if (not separator or not re.fullmatch(r"[A-Za-z0-9_.-]+", key)
                or key in ("class", "log", "debug", "additionalTestOutputDir")):
            parser.error("Invalid or reserved instrumentation argument")
        arguments.extend(["-e", key, value])
    # Verify the device before any installation or mutation, even if APKs exist.
    adb = emulator_adb()
    root = Path(__file__).resolve().parents[1]
    app = one_apk(root / "android/app/build/outputs/apk/full/debug")
    tests = one_apk(root / "android/app/build/outputs/apk/androidTest/full/debug")
    args.output.mkdir(parents=True, exist_ok=True)
    receipt = args.output / "instrumentation.json"
    if receipt.exists():
        raise RuntimeError("Use a fresh test-output directory; refusing a stale passing receipt")
    for apk in (app, tests):
        subprocess.run(adb + ["install", "-r", "-t", str(apk)], check=True, timeout=120)
    if args.check_jni:
        enable_check_jni(adb)
    # The Activity's getExternalFilesDir creates this as the application UID.
    # Shell-created child directories are not writable by the app on Android 15.
    device_output = "/sdcard/Android/data/cloud.gitwide.ampverse/files"
    instrument = ["am", "instrument", "-w", "-r", "-e", "class", args.classes,
                     "-e", "additionalTestOutputDir", device_output] + arguments + [
                         "cloud.gitwide.ampverse.test/androidx.test.runner.AndroidJUnitRunner"]
    command = adb + ["shell", shlex.join(instrument)]
    try:
        run = subprocess.run(command, capture_output=True, text=True, timeout=1200)
        output = run.stdout + run.stderr
        (args.output / "instrumentation.txt").write_text(output, encoding="utf-8")
        print(output, flush=True)
        run.check_returncode()
        count = result_count(output)
        present = subprocess.run(adb + ["shell", "test", "-d", device_output], timeout=10)
        if present.returncode == 0:
            subprocess.run(adb + ["pull", device_output, str(args.output / "device-output")],
                           check=True, timeout=30)
        elif present.returncode != 1:
            present.check_returncode()
        receipt.write_text(json.dumps({
            "check_jni_requested": args.check_jni,
            "check_jni_property_verified": args.check_jni,
            "passed": True, "tests": count, "classes": args.classes,
            "device": "disposable-emulator", "app_sha256": hashlib.sha256(app.read_bytes()).hexdigest(),
            "tests_sha256": hashlib.sha256(tests.read_bytes()).hexdigest(),
        }, indent=2) + "\n", encoding="utf-8")
    finally:
        with (args.output / "logcat.txt").open("w", encoding="utf-8") as log:
            try:
                subprocess.run(adb + ["logcat", "-d"], stdout=log, stderr=subprocess.STDOUT,
                               timeout=10, check=False)
            except (OSError, subprocess.TimeoutExpired) as error:
                log.write(f"Could not collect emulator diagnostics: {error}\n")


if __name__ == "__main__":
    main()
