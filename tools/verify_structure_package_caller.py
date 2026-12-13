"""Qualify an explicit model archive with the production caller on four generated MP3s."""
import argparse
import hashlib
import json
import math
from pathlib import Path, PurePosixPath
import shutil
import stat
import subprocess
import tempfile
import zipfile

CASES = {"generated-mp3-stereo", "generated-mp3-stereo-44100",
         "generated-mp3-stereo-48000", "generated-mp3-whole-48000"}


def sha(path, maximum=256 * 1024 * 1024):
    digest = hashlib.sha256()
    count = 0
    with Path(path).open("rb") as stream:
        while chunk := stream.read(1024 * 1024):
            count += len(chunk)
            if count > maximum:
                raise ValueError("Selected proof input exceeds its size limit")
            digest.update(chunk)
    return digest.hexdigest()


def source_identity(expected):
    repo = Path(__file__).resolve().parent.parent
    git = ["git", "-c", "safe.directory=" + str(repo), "-C", str(repo)]
    actual = subprocess.check_output(git + ["rev-parse", "HEAD"], text=True).strip()
    if actual != expected:
        raise ValueError("Caller qualification checkout moved")
    subprocess.run(git + ["diff", "--exit-code", "--no-ext-diff", "--no-textconv", "HEAD", "--"],
                   check=True, capture_output=True)
    return subprocess.check_output(git + ["rev-parse", "HEAD^{tree}"], text=True).strip()


def proposal_identity(value, original_sha256):
    preprocessing = value["preprocessing"]
    decoded = preprocessing["worker_input_sha256"]
    if (preprocessing["original_source_sha256"] != original_sha256
            or not isinstance(decoded, str) or len(decoded) != 64
            or any(c not in "0123456789abcdef" for c in decoded)
            or value["grid"]["source_sha256"] != decoded):
        raise ValueError("Caller original/decoded audio identities differ")


def extract(archive, target):
    if archive.stat().st_size > 256 * 1024 * 1024:
        raise ValueError("Model archive exceeds bound")
    with zipfile.ZipFile(archive) as zipped:
        entries = zipped.infolist()
        if not entries or len(entries) > 64 or sum(e.file_size for e in entries) > 256 * 1024 * 1024:
            raise ValueError("Model inventory exceeds bound")
        seen = set()
        for entry in entries:
            path = PurePosixPath(entry.filename)
            if (entry.is_dir() or path.is_absolute() or ".." in path.parts
                    or "\\" in entry.filename or ":" in entry.filename
                    or entry.filename.casefold() in seen or stat.S_ISLNK(entry.external_attr >> 16)
                    or entry.file_size > 100 * 1024 * 1024):
                raise ValueError("Unsafe model member")
            seen.add(entry.filename.casefold())
        for entry in entries:
            path = target.joinpath(*PurePosixPath(entry.filename).parts)
            path.parent.mkdir(parents=True, exist_ok=True)
            with path.open("xb") as stream:
                stream.write(zipped.read(entry))
            path.chmod(0o755 if (entry.external_attr >> 16) & 0o111 else 0o644)
    return target / "structure-package.json"


def verify(archive, host, fixtures, ffmpeg, ffprobe, output, source_commit):
    if output.exists():
        raise ValueError("Keep prior proof; select a fresh output directory")
    if len(source_commit) != 40 or any(c not in "0123456789abcdef" for c in source_commit):
        raise ValueError("Explicit source revision required")
    if fixtures.stat().st_size > 1024 * 1024:
        raise ValueError("Fixture manifest exceeds bound")
    rows = json.loads(fixtures.read_text(encoding="utf-8"))["cases"]
    cases = [c for c in rows if c["source"].endswith(".mp3")]
    if len(cases) != 4 or {c["name"] for c in cases} != CASES or len({c["source"] for c in cases}) != 4:
        raise ValueError("All four mandatory generated MP3 cases are required")
    tree = source_identity(source_commit)
    output.mkdir(parents=True)
    receipt = dict(status="running", source_commit=source_commit, source_tree=tree, model_archive_sha256=sha(archive),
                   host_sha256=sha(host), ffmpeg_sha256=sha(ffmpeg), ffprobe_sha256=sha(ffprobe),
                   scope="Generated MP3 production-caller parity only; not musical accuracy or listening",
                   preparation_written=None, household_installation=False, cases=[])
    try:
        with tempfile.TemporaryDirectory(prefix="generated-caller-", dir=output) as directory:
            scratch = Path(directory).resolve()
            if not scratch.is_relative_to(output.resolve()):
                raise ValueError("Generated scratch escaped owned output")
            header = extract(archive, scratch / "pack")
            pin = sha(header)
            for case in cases:
                name = case["source"]
                if not name or PurePosixPath(name).name != name or "\\" in name or ":" in name:
                    raise ValueError("Generated fixture path must be a single filename")
                source = fixtures.parent / name
                if source.is_symlink() or source.stat().st_size > 128 * 1024 * 1024:
                    raise ValueError("Generated fixture type or size differs")
                before = sha(source, 128 * 1024 * 1024)
                if before != case["source_sha256"]:
                    raise ValueError("Generated fixture identity differs")
                copied = scratch / name
                shutil.copy2(source, copied)
                run = subprocess.run([str(host), str(header), pin, str(copied), before,
                                      str(ffmpeg), receipt["ffmpeg_sha256"], str(ffprobe), receipt["ffprobe_sha256"]],
                                     capture_output=True, text=True, encoding="utf-8", timeout=180)
                (output / (case["name"] + ".stdout.json")).write_text(run.stdout, encoding="utf-8")
                (output / (case["name"] + ".stderr.txt")).write_text(run.stderr, encoding="utf-8")
                if run.returncode:
                    raise ValueError("Production caller failed: " + case["name"])
                value = json.loads(run.stdout)
                if value.get("preparation_written") is True:
                    receipt["preparation_written"] = True
                if value["status"] != "passed" or value["preparation_written"] is not False:
                    raise ValueError("Caller did not return a proposal-only result")
                proposal_identity(value, before)
                errors = []
                for key in ("beats", "downbeats"):
                    actual, expected = value["grid"][key], case[key]
                    if len(actual) != len(expected):
                        raise ValueError("Caller event count differs: " + case["name"] + "/" + key)
                    errors.extend(abs(a - b) * 1000 for a, b in zip(actual, expected))
                if any(not math.isfinite(e) for e in errors) or max(errors, default=0) > 10:
                    raise ValueError("Caller event timing exceeds 10 ms")
                if sha(source) != before or sha(copied) != before:
                    raise ValueError("Generated source bytes changed")
                receipt["cases"].append(dict(name=case["name"], max_event_error_ms=max(errors, default=0),
                                            audio_unchanged=True, preparation_written=False))
        for path, key in [(archive, "model_archive_sha256"), (host, "host_sha256"),
                          (ffmpeg, "ffmpeg_sha256"), (ffprobe, "ffprobe_sha256")]:
            if sha(path) != receipt[key]:
                raise ValueError("Selected model, caller or decoder changed")
        if source_identity(source_commit) != tree:
            raise ValueError("Caller qualification source tree changed")
        receipt["preparation_written"] = False
        receipt["status"] = "passed"
    except Exception as error:
        receipt["status"] = "failed"
        receipt["error"] = str(error)
        raise
    finally:
        with (output / "receipt.json").open("x", encoding="utf-8") as stream:
            json.dump(receipt, stream, indent=2, allow_nan=False)
            stream.write("\n")
    return receipt


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for key in ("archive", "host", "fixtures", "ffmpeg", "ffprobe", "output"):
        parser.add_argument("--" + key, type=Path, required=True)
    parser.add_argument("--source-commit", required=True)
    args = parser.parse_args()
    paths = {key: getattr(args, key).resolve(strict=True) for key in ("archive", "host", "fixtures", "ffmpeg", "ffprobe")}
    print(json.dumps(verify(**paths, output=args.output.resolve(), source_commit=args.source_commit)))
