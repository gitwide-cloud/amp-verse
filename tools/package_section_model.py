"""Package an already qualified optional section engine; never run or download models."""
import argparse
import hashlib
import json
import math
from pathlib import Path
import re
import shutil
import sys
import zipfile

from section_worker_platforms import PLATFORMS

RECIPE = "amp-stems-mono44100-logbands81-1"


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def read(path):
    return json.loads(path.read_text(encoding="utf-8"))


def create_layout(worker_proof, features_proof, layout, runtime_notices, worker_notices):
    """Copy only proven inputs into a fresh, unselected package directory."""
    platform = PLATFORMS[sys.platform]
    proof = read(worker_proof / "receipt.json")
    features = read(features_proof / "receipt.json")
    manifest_path = worker_proof / "pack/section.json"
    manifest = read(manifest_path)
    cases = proof["cases"]
    frame_counts = [case["frames"] for case in cases]
    if (proof["status"] != "passed" or features["status"] != "passed"
            or len(features["cases"]) < 4
            or not all(case["bit_exact"] is True for case in features["cases"])
            or digest(manifest_path) != proof["manifest_sha256"]
            or manifest["os"] != platform["os"] or manifest["arch"] != "x86_64"
            or manifest["runtime"]["sha256"] != platform["sha256"]
            or len(manifest["models"]) != 8
            or frame_counts != sorted(set(frame_counts))
            or not {65, 10241}.issubset(frame_counts)):
        raise ValueError("Section package qualification or platform differs")
    for case in cases:
        worker = case["worker"]
        if (worker["runtime_sha256"] != manifest["runtime"]["sha256"]
                or worker["model_sha256"] != [m["sha256"] for m in manifest["models"]]
                or not 0 < worker["peak_rss_bytes"] <= 2 * 1024 ** 3
                or not math.isfinite(worker["elapsed_seconds"])
                or not 0 <= worker["elapsed_seconds"] <= 240
                or not 1 <= case["frames"] <= 32768
                or worker["reviewed"] is not False
                or worker["preparation_written"] is not False
                or case["atol"] != 1e-4 or case["rtol"] != 1e-4):
            raise ValueError("Section inference identity or resource qualification differs")
    assets = [manifest["worker"], manifest["runtime"], *manifest["models"],
              *manifest["notices"], *manifest.get("runtime_support", [])]
    names = {"section.json"}
    for asset in assets:
        name = asset["file"]
        path = worker_proof / "pack" / name
        if (not re.fullmatch(r"[A-Za-z0-9_.-]+", name) or name in names
                or path.is_symlink() or not path.is_file()
                or path.stat().st_size != asset["bytes"] or digest(path) != asset["sha256"]):
            raise ValueError("Qualified section package file differs: " + name)
        names.add(name)
    if {p.name for p in (worker_proof / "pack").iterdir()} != names:
        raise ValueError("Unexpected qualified section package files")
    if (worker_notices.is_symlink() or not worker_notices.is_file()
            or not 0 < worker_notices.stat().st_size <= 4 * 1024 ** 2
            or not worker_notices.read_text(encoding="utf-8").startswith("AMP section worker dependencies")):
        raise ValueError("Complete worker dependency notices are required")
    layout.mkdir(parents=True, exist_ok=False)
    shutil.copytree(worker_proof / "pack", layout / "worker")
    (layout / "worker/section.json").rename(layout / "worker/manifest.json")
    qualification = dict(schema=1, status="passed", os=platform["os"],
        worker_sha256=manifest["worker"]["sha256"], runtime_sha256=manifest["runtime"]["sha256"],
        model_sha256=[m["sha256"] for m in manifest["models"]], recipe=RECIPE,
        feature_cases=len(features["cases"]), inference_frames=frame_counts,
        atol=1e-4, rtol=1e-4,
        peak_rss_bytes=max(c["worker"]["peak_rss_bytes"] for c in cases),
        elapsed_seconds=max(c["worker"]["elapsed_seconds"] for c in cases),
        inputs_unchanged=True, preparation_written=False, musical_accuracy_qualified=False)
    (layout / "qualification.json").write_text(json.dumps(qualification), encoding="utf-8")
    licenses = layout / "licenses"
    licenses.mkdir()
    shutil.copyfile(worker_notices, licenses / "Rust-dependencies.txt")
    for name in ("LICENSE", "ThirdPartyNotices.txt"):
        source = runtime_notices / name
        if not source.is_file() or not source.stat().st_size:
            raise ValueError("Missing ONNX Runtime distribution notice: " + name)
        shutil.copyfile(source, licenses / ("ONNXRuntime-" + name))
    shutil.copyfile(Path(__file__).resolve().parents[1] / "LICENSE", licenses / "AMP-Verse-MIT.txt")
    return qualification


def write_archive(layout, version, revision, archive):
    """Inventory the staged bytes and create a new archive without replacing one."""
    if (not re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+", version)
            or not re.fullmatch(r"[0-9a-f]{40}", revision)):
        raise ValueError("Explicit numeric model version and full source revision required")
    files = []
    for path in sorted(layout.rglob("*")):
        if path.is_symlink():
            raise ValueError("Section packages cannot contain symbolic links")
        if path.is_file() and path.name != "structure-package.json":
            files.append(dict(file=path.relative_to(layout).as_posix(),
                              bytes=path.stat().st_size, sha256=digest(path)))
    if len(files) > 40 or sum(f["bytes"] for f in files) > 256 * 1024 ** 2:
        raise ValueError("Section package exceeds installer inventory limits")
    manifest = read(layout / "worker/manifest.json")
    header = dict(schema=1, component="amp-structure-sections", version=version,
        source_revision=revision, os=manifest["os"], arch="x86_64",
        worker_manifest="worker/manifest.json",
        worker_manifest_sha256=digest(layout / "worker/manifest.json"),
        preprocessing=RECIPE, qualification="qualification.json", files=files)
    header_path = layout / "structure-package.json"
    header_path.write_text(json.dumps(header), encoding="utf-8")
    with zipfile.ZipFile(archive, "x", compression=zipfile.ZIP_DEFLATED) as output:
        for path in sorted(layout.rglob("*")):
            if path.is_file():
                output.write(path, path.relative_to(layout).as_posix())
    return archive, digest(archive), digest(header_path)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("worker-proof", "features-proof", "runtime-notices", "worker-notices", "output"):
        parser.add_argument("--" + name, type=Path, required=True)
    parser.add_argument("--revision", required=True)
    parser.add_argument("--version", required=True)
    args = parser.parse_args()
    if sys.platform not in PLATFORMS or not all(getattr(args, name).is_absolute()
            for name in ("worker_proof", "features_proof", "runtime_notices", "worker_notices", "output")):
        raise ValueError("Explicit absolute supported-platform package paths required")
    args.output.mkdir(parents=True, exist_ok=False)
    layout = args.output / "layout"
    create_layout(args.worker_proof, args.features_proof, layout, args.runtime_notices, args.worker_notices)
    name = f"amp-sections-{args.version}-{PLATFORMS[sys.platform]['os']}-x64.ampmodel"
    archive, sha, header_sha = write_archive(layout, args.version, args.revision, args.output / name)
    receipt = dict(archive=archive.name, sha256=sha, header_sha256=header_sha,
                   source_revision=args.revision, application_model_enabled=False)
    (args.output / "package.json").write_text(json.dumps(receipt, indent=2) + "\n", encoding="utf-8")
    print(json.dumps(receipt))


if __name__ == "__main__":
    main()
