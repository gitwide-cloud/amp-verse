"""Run the actual Windows CPU model worker and nine-case host proposal probe.

Developer qualification only. No app installation or owner library input.
"""
import argparse
import json
from pathlib import Path
from verify_beat_worker import execute_bytes
import sys
import zipfile
from beat_windows_candidate import fingerprint, verify_candidate

RUNTIME = "855276cd4be3cda14fe636c69eb038d75bf5bcd552bda1193a5d79c51f436dfe"
DECODER = "3ab4a9c404504ebff6662d6a48661db952f88ee7fb7d5949a711cad7a763b2cf"
PROBE = "ff181a5b52664aae7a9f673c3a718440706b33511e8a3e38064ff4f21f1a7bed"


def run_probe(command, output, label):
    code, stdout, stderr = execute_bytes(command, b"", timeout=130)
    (output / (label + ".stdout.txt")).write_bytes(stdout)
    (output / (label + ".stderr.txt")).write_bytes(stderr)
    if code:
        raise ValueError(label + " exited " + str(code) + ": " + stderr.decode(errors="replace")[-4096:])


def verify(args):
    if sys.platform != "win32":
        raise ValueError("This probe requires Windows")
    if args.output.exists():
        raise ValueError("Probe output must be new")
    args.output.mkdir(parents=True, exist_ok=False)
    receipt = {"status": "failed", "stage": "inputs", "source_commit": args.commit,
               "installed": False, "owner_media_touched": False, "codec_redistributed": False}
    try:
        verify_candidate(args.candidate, args.commit)
        if fingerprint(args.runtime_zip) != RUNTIME or fingerprint(args.decoder) != DECODER or fingerprint(args.probe) != PROBE:
            raise ValueError("Explicit runtime or decoder identity differs")
        runtime_root = args.output / "runtime"
        runtime_root.mkdir()
        prefix = "onnxruntime-win-x64-1.22.1/"
        with zipfile.ZipFile(args.runtime_zip) as archive:
            for name, limit in (("lib/onnxruntime.dll", 100 * 1024 * 1024), ("LICENSE", 1024 * 1024), ("ThirdPartyNotices.txt", 1024 * 1024)):
                matches = [i for i in archive.infolist() if i.filename == prefix + name]
                if len(matches) != 1 or not 0 < matches[0].file_size <= limit:
                    raise ValueError("Runtime archive member differs")
                (runtime_root / Path(name).name).write_bytes(archive.read(matches[0]))
        receipt["stage"] = "worker"
        run_probe([sys.executable, "tools/verify_beat_worker.py", "--worker", str(args.worker.resolve()),
                        "--model", str(args.candidate / "beat-this-final0-experiment.onnx"),
                        "--runtime", str(runtime_root / "onnxruntime.dll"),
                        "--fixtures", str(args.candidate / "worker-fixtures.json"),
                        "--output", str(args.output / "worker"),
                        "--notice", str(args.candidate / "LICENSE"),
                        "--notice", str(runtime_root / "LICENSE"),
                        "--notice", str(runtime_root / "ThirdPartyNotices.txt")], args.output, "worker")
        manifest = args.output / "worker/pack/manifest.json"
        value = json.loads(manifest.read_text())
        receipt["stage"] = "host"
        run_probe([str(args.host.resolve()), str(manifest.parent / value["worker"]["file"]), value["worker"]["sha256"],
                        str(manifest), fingerprint(manifest), str(args.candidate / "decoded-host-fixtures.json"),
                        str(args.output / "host"), str(args.decoder), DECODER, str(args.probe), PROBE], args.output, "host")
        receipt.update(status="passed", stage="complete", manifest_sha256=fingerprint(manifest),
                       runtime_archive_sha256=RUNTIME, worker_cases=5, host_cases=9)
    except Exception as error:
        receipt["error"] = str(error)
        raise
    finally:
        (args.output / "windows-probe.json").write_text(json.dumps(receipt, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    for name in ("candidate", "runtime-zip", "decoder", "probe", "worker", "host", "output"):
        p.add_argument("--" + name, type=Path, required=True)
    p.add_argument("--commit", required=True)
    verify(p.parse_args())
