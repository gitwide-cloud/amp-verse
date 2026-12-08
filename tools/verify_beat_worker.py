"""Offline generated-fixture worker integration. Never installs or selects owner music."""
import argparse
import hashlib
import json
import math
import os
from pathlib import Path
import shutil
import subprocess
import threading


def fingerprint(path):
    with path.open("rb") as source:
        return hashlib.file_digest(source, "sha256").hexdigest()


def execute(command, request, timeout=130):
    data = json.dumps(request).encode()
    if len(data) > 65536:
        raise ValueError("Fixture request exceeds its bound")
    return execute_bytes(command, data, timeout=timeout)


def execute_bytes(command, data, timeout=130, maximum=1024 * 1024):
    """Bounded binary process exchange for explicitly selected fixture tools."""
    if not isinstance(data, bytes) or len(data) > 32 * 1024 * 1024 or not 0 < maximum <= 32 * 1024 * 1024 or not 0 < timeout <= 130:
        raise ValueError("Fixture process input, output or deadline exceeds its bound")
    flags = {"creationflags": subprocess.CREATE_NO_WINDOW} if os.name == "nt" else {}
    child = subprocess.Popen(command, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE, **flags)
    streams = {}
    expired = threading.Event()
    def terminate():
        expired.set()
        try:
            child.kill()
        except ProcessLookupError:
            pass
    def read(name, stream, maximum):
        data = stream.read(maximum + 1)
        streams[name] = data
        if len(data) > maximum:
            terminate()
    readers = [threading.Thread(target=read, args=("stdout", child.stdout, maximum), daemon=True),
               threading.Thread(target=read, args=("stderr", child.stderr, 65536), daemon=True)]
    timer = threading.Timer(timeout, terminate)
    timer.daemon = True
    timer.start()
    for reader in readers:
        reader.start()
    try:
        try:
            child.stdin.write(data)
            child.stdin.close()
        except BrokenPipeError:
            if expired.is_set():
                raise ValueError("Worker timeout or stream bound during input") from None
            raise
        code = child.wait()
        for reader in readers:
            reader.join(5)
        if expired.is_set() or any(reader.is_alive() for reader in readers):
            raise ValueError("Worker timeout, stream bound or EOF failure")
        return code, streams["stdout"], streams["stderr"]
    finally:
        timer.cancel()
        if child.poll() is None:
            child.kill()
            child.wait()
        for stream in (child.stdin, child.stdout, child.stderr):
            stream.close()


def controlled_rejection(code, output, error, diagnostic):
    if code != 1 or output or not error.startswith(b"AMP beat worker: ") or diagnostic.encode() not in error:
        raise ValueError("Expected controlled validation rejection, got exit " + str(code))
    return {"exit": code, "diagnostic": error.decode(errors="replace").strip()}


def verify(args):
    if args.fixtures.is_symlink() or args.fixtures.stat().st_size > 65536:
        raise ValueError("Worker oracle type or size differs")
    fixtures = json.loads(args.fixtures.read_text(encoding="utf-8"))
    if fixtures["protocol"] != 1 or {case["name"] for case in fixtures["cases"]} != {"generated-pcm16-mono", "generated-pcm16-stereo", "generated-pcm16-whole", "generated-float32-mono", "generated-float32-stereo"} or len(fixtures["cases"]) != 5:
        raise ValueError("Mandatory independent worker oracles missing")
    root = args.output.resolve()
    root.mkdir(parents=True, exist_ok=False)
    pack = root / "pack"
    pack.mkdir()
    def asset(source, name, maximum):
        if source.is_symlink() or not source.is_file() or source.stat().st_size > maximum:
            raise ValueError("Pack source exceeds its explicit bound")
        target = pack / name
        target.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(source, target)
        if fingerprint(source) != fingerprint(target):
            raise ValueError("Pack copy checksum differs")
        return {"file": name, "bytes": target.stat().st_size, "sha256": fingerprint(target)}
    worker_name = "amp-beat-worker" + (".exe" if os.name == "nt" else "")
    manifest = {"protocol": 1, "provider": "cpu", "os": "windows" if os.name == "nt" else "linux", "arch": "x86_64",
                "checkpoint_sha256": fixtures["checkpoint_sha256"], "runtime_version": "1.22.1",
                "worker": asset(args.worker, worker_name, 32 * 1024 * 1024),
                "model": asset(args.model, "model.onnx", 100 * 1024 * 1024),
                "runtime": asset(args.runtime, "runtime/" + args.runtime.name, 100 * 1024 * 1024),
                "notices": [asset(notice, f"licenses/{index}-{notice.name}", 1024 * 1024) for index, notice in enumerate(args.notice)]}
    if manifest["model"]["sha256"] != fixtures["model_sha256"]:
        raise ValueError("Model differs from independent reference")
    path = pack / "manifest.json"
    path.write_text(json.dumps(manifest, indent=2) + "\n", encoding="utf-8")
    pack_hash = fingerprint(path)
    command = [str(pack / worker_name), str(path), pack_hash]
    results = []
    rejections = []
    def rejection(request, diagnostic):
        code, output, error = execute(command, request)
        rejections.append(controlled_rejection(code, output, error, diagnostic))
    for case in fixtures["cases"]:
        source = (args.fixtures.parent / case["source"]).resolve()
        if source.parent != args.fixtures.parent.resolve() or fingerprint(source) != case["source_sha256"]:
            raise ValueError("Generated source identity differs")
        request = {"protocol": 1, "operation": "beat-events", "job_id": "a" * 32,
                   "source_file": str(source), "source_sha256": case["source_sha256"],
                   "pack_sha256": pack_hash, "base_revision_sha256": hashlib.sha256(b"isolated preparation snapshot").hexdigest()}
        code, output, error = execute(command, request)
        if code:
            raise ValueError("Real worker failed: " + error.decode(errors="replace")[:4000])
        result = json.loads(output)
        for field in ("protocol", "job_id", "source_sha256", "pack_sha256", "base_revision_sha256"):
            if result[field] != request[field]:
                raise ValueError("Worker identity echo differs")
        if result["model_sha256"] != fixtures["model_sha256"] or result["runtime_sha256"] != manifest["runtime"]["sha256"] or result["provider"] != "cpu" or result["telemetry"] is not False or result["reviewed"] or result["confidence"] is not None:
            raise ValueError("Worker provider/model/confidence differs")
        if result["frames"] != case["frames"] or result["chunks"] != case["chunks"] or case["name"].endswith("whole") and result["chunks"] < 3:
            raise ValueError("Worker did not execute the independent whole-piece geometry")
        errors = []
        for field in ("beats", "downbeats"):
            if not result[field] or len(result[field]) != len(case[field]):
                raise ValueError("Worker/reference event counts differ")
            if any(not isinstance(value, (int, float)) or not math.isfinite(value) or value < 0 or value > case["duration"] for value in result[field]) or any(b <= a for a, b in zip(result[field], result[field][1:])):
                raise ValueError("Worker event sequence is invalid")
            error = max(abs(a-b) for a, b in zip(result[field], case[field]))
            if error > .01:
                raise ValueError("Worker/reference event timing differs")
            errors.append(error * 1000)
        if result["memory_limit_mib"] != 2048 or result["deadline_seconds"] != 120 or result["peak_rss_bytes"] <= 0 or not 0 <= result["elapsed_seconds"] < 120:
            raise ValueError("Worker resource receipt differs")
        if fingerprint(source) != case["source_sha256"]:
            raise ValueError("Worker changed generated audio")
        results.append({"case": case["name"], "max_event_error_ms": errors, "result": result})
        for field, value in [("protocol", 99), ("pack_sha256", "f" * 64), ("source_sha256", "e" * 64), ("unknown", True)]:
            invalid = dict(request, **{field: value})
            diagnostic = {"source_sha256": "Selected audio checksum changed", "unknown": "unknown field"}.get(field, "Worker request identity")
            rejection(invalid, diagnostic)
        if fingerprint(source) != case["source_sha256"]:
            raise ValueError("Rejected worker request changed generated audio")
    extra = pack / "unexpected.dll"
    extra.write_bytes(b"not executable")
    try:
        rejection(request, "Unexpected pack file")
    finally:
        extra.unlink()
    if fingerprint(source) != case["source_sha256"]:
        raise ValueError("Rejected pack changed generated audio")
    receipt = {"status": "passed", "scope": "isolated generated PCM16/float32 local-pack process, not installed/library publication/real-song accuracy", "manifest_sha256": pack_hash,
               "manifest": manifest, "cases": results, "rejected": ["wrong protocol", "wrong pack", "wrong source", "unknown request field", "unknown pack file"], "controlled_rejections": rejections, "owner_media_touched": False}
    (root / "worker-report.json").write_text(json.dumps(receipt, indent=2) + "\n", encoding="utf-8")
    print(json.dumps({"status": "passed", "cases": len(results), "report": str(root / "worker-report.json")}))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("worker", "model", "runtime", "fixtures", "output"):
        parser.add_argument("--" + name, type=Path, required=True)
    parser.add_argument("--notice", action="append", type=Path, required=True)
    verify(parser.parse_args())
