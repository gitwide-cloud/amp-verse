"""Build a standalone optional structure pack from qualified local components.

No downloads, app activation, owner-library access, or replacement of outputs.
"""
import argparse
import hashlib
import json
import math
import os
from pathlib import Path
import re
import tempfile
import zipfile
from verify_beat_worker import execute_bytes

SOURCE_COMMIT = "945b592b70470e29f917f4de89b4281fbbd540c0"
SOURCE_SHA = "c3a73976077cdb7cd87325b449bb31296b377358ef00b41b91cc3623374356e2"
PREFIX = "soxr-" + SOURCE_COMMIT + "/"
CASES = {"generated-pcm16-mono", "generated-pcm16-stereo", "generated-pcm16-whole", "generated-float32-mono", "generated-float32-stereo",
         "generated-mp3-stereo", "generated-mp3-stereo-44100", "generated-mp3-stereo-48000", "generated-mp3-whole-48000"}
ABI_KEYS = ("io_size", "io_align", "io_offsets", "quality_size", "quality_align", "quality_offsets", "enum_size", "ulong_size", "float64_split", "hq", "version")
MAX_FILE = 100 * 1024 * 1024
MAX_TOTAL = 256 * 1024 * 1024
BUILD_CONFIGURATION = {"shared": True, "openmp": False, "lsr_bindings": False, "avfft": False, "dev_trace": False, "build_type": "Release"}
AUDITED_RUNTIME = {"windows": "7788f3f38e9a339003f7d7e1bf47f928287cf409bb5273273149e1282fbf503f",
                   "linux": "ad9665887025474170d3e71cd28021e7e811c5bf201bc365f953e34a2c4989cc"}
MODEL_NOTICE = "909ab6549794a18e9bb243aacfadda4a5f308436fc2846f350755c53c4f06ae1"
REQUIRED_NOTICES = {
    "windows": {MODEL_NOTICE, "c250d6278f0b47a6439fb7592b08b58a55eb9f535aa49a1db63211c3f982b674", "e00f828e0a33de591a355ae6606d2625f5758da7d2c844db7821c9dd3e3647b6"},
    "linux": {MODEL_NOTICE, "2f07c72751aed99790b8a4869cf2311df85a860b22ded05fa22803587a48922c", "e9e90971a8e75a9a8ac0c6412e29c1202d079998389915aa485f46c816c3b4cc"},
}
REPOSITORY = Path(__file__).resolve().parent.parent
REPOSITORY_MATERIALS = {"probe_source": REPOSITORY / "tools/beat_this_ort_check/soxr_abi_probe.c",
                        "amp_license": REPOSITORY / "LICENSE", "rebuild": REPOSITORY / "docs/STRUCTURE_PACK_REBUILD.md"}


def fingerprint(path, maximum=MAX_FILE):
    if path.is_symlink() or not path.is_file() or path.stat().st_size > maximum:
        raise ValueError("Component type or size differs: " + path.name)
    digest = hashlib.sha256()
    count = 0
    with path.open("rb") as stream:
        while block := stream.read(65536):
            count += len(block)
            if count > maximum:
                raise ValueError("Component grew beyond its limit")
            digest.update(block)
    return count, digest.hexdigest()


def unique_object(pairs):
    value = {}
    for key, item in pairs:
        if key in value:
            raise ValueError("Duplicate JSON field: " + key)
        value[key] = item
    return value


def read_json(path, maximum=65536):
    fingerprint(path, maximum)
    with path.open("rb") as stream:
        data = stream.read(maximum + 1)
    if len(data) > maximum:
        raise ValueError("JSON component grew beyond its limit")
    return json.loads(data, object_pairs_hook=unique_object), hashlib.sha256(data).hexdigest()


def inspect(args):
    if not args.inspector.is_absolute() or fingerprint(args.inspector, 32 * 1024 * 1024)[1] != args.inspector_sha256:
        raise ValueError("Explicit inspector identity differs")
    code, output, error = execute_bytes([str(args.inspector), str(args.manifest), args.manifest_sha256], b"", timeout=30, maximum=65536)
    if code:
        raise ValueError("Pack inspection failed: " + error.decode(errors="replace")[-4096:])
    return json.loads(output, object_pairs_hook=unique_object)


def qualification(report, manifest_sha, worker_sha, native_sha):
    cases = report.get("cases", [])
    if (report.get("status") != "passed" or report.get("owner_media_touched") is not False
            or report.get("pack_sha256") != manifest_sha or report.get("worker_sha256") != worker_sha
            or len(cases) != 9 or {c.get("case") for c in cases} != CASES):
        raise ValueError("Nine-case pack qualification identity differs")
    for case in cases:
        errors = case.get("max_event_error_ms", [])
        if (len(errors) != 2 or any(type(v) not in (int, float) or not math.isfinite(v) or not 0 <= v <= 10 for v in errors)
                or case.get("active_preparation_unchanged") is not True or case.get("audio_unchanged") is not True
                or type(case.get("proposal_count")) is not int or case["proposal_count"] != 1):
            raise ValueError("Host qualification did not preserve data or event parity")
        if case["case"].startswith("generated-mp3-"):
            decoder = case.get("preprocessing", {}).get("decoder", {})
            if decoder.get("library_sha256") != native_sha or decoder.get("recipe") != "amp-native-f32-mean-f64-external-hq-1":
                raise ValueError("Host qualification used a different preprocessing library")
    return {"cases": 9, "max_event_error_ms": max(v for c in cases for v in c["max_event_error_ms"]),
            "audio_unchanged": True, "active_preparation_unchanged": True, "owner_media_touched": False}


def zip_member(name, executable=False):
    member = zipfile.ZipInfo(name, date_time=(1980, 1, 1, 0, 0, 0))
    member.create_system = 3
    member.compress_type = zipfile.ZIP_DEFLATED
    member.external_attr = (0o100755 if executable else 0o100644) << 16
    return member


def build(args, inspector=inspect):
    if (not re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+", args.version)
            or not re.fullmatch(r"[0-9a-f]{40}", args.source_commit)
            or args.output.suffix != ".ampmodel" or not args.output.is_absolute() or args.output.exists()
            or not args.manifest.is_absolute() or args.manifest.name != "manifest.json"
            or fingerprint(args.manifest, 65536)[1] != args.manifest_sha256):
        raise ValueError("Package version, source, output or manifest identity differs")
    material_hashes = {}
    for name, reference in REPOSITORY_MATERIALS.items():
        expected = fingerprint(reference, 1024 * 1024)[1]
        if fingerprint(getattr(args, name), 1024 * 1024)[1] != expected:
            raise ValueError("Repository rebuild material differs: " + name)
        material_hashes[name] = expected
    index = inspector(args)
    if index.get("schema") != 1 or index.get("os") not in ("windows", "linux") or index.get("arch") != "x86_64":
        raise ValueError("Only qualified Windows/Linux x64 packs can be built")
    if index.get("runtime_version") != "1.22.1" or index.get("runtime_sha256") != AUDITED_RUNTIME[index["os"]]:
        raise ValueError("Audited native runtime identity differs")
    if not REQUIRED_NOTICES[index["os"]].issubset(set(index.get("notice_sha256", []))):
        raise ValueError("Complete model/runtime license notices are required")
    evidence, evidence_sha = read_json(args.host_report, 1024 * 1024)
    abi, abi_sha = read_json(args.abi)
    native_bytes, native_sha = fingerprint(args.resampler, 5 * 1024 * 1024)
    qualified = qualification(evidence, args.manifest_sha256, index["worker_sha256"], native_sha)
    if (abi.get("native_library_sha256") != native_sha
            or Path(abi.get("native_library_path", "")).resolve() != args.resampler.resolve()
            or abi.get("version") != "libsoxr-0.1.3"):
        raise ValueError("Native ABI receipt is not bound to the selected library")
    abi_core = {k: abi[k] for k in ABI_KEYS}
    expected = {"io_size": 32, "io_align": 8, "io_offsets": [0, 4, 8, 16, 24],
                "quality_size": 48, "quality_align": 8, "quality_offsets": [0, 8, 16, 24, 32, 40],
                "enum_size": 4, "ulong_size": 4 if index["os"] == "windows" else 8, "float64_split": 5, "hq": 4,
                "version": "libsoxr-0.1.3"}
    if json.dumps(abi_core, sort_keys=True) != json.dumps(expected, sort_keys=True) or fingerprint(args.source_archive, 4 * 1024 * 1024)[1] != SOURCE_SHA:
        raise ValueError("Native layout or complete upstream source archive differs")
    with zipfile.ZipFile(args.source_archive) as archive:
        license_text = archive.read(PREFIX + "LICENCE")
        lgpl = archive.read(PREFIX + "COPYING.LGPL")
        authors = archive.read(PREFIX + "AUTHORS")
        if hashlib.sha256(archive.read(PREFIX + "src/soxr.h")).hexdigest() != abi.get("header_sha256"):
            raise ValueError("Probed header differs from the complete source archive")
    for field in ("header_sha256", "compiler_sha256", "probe_sha256"):
        if not re.fullmatch(r"[0-9a-f]{64}", abi.get(field, "")):
            raise ValueError("Native build provenance missing")
    build_receipt, build_sha = read_json(args.build_receipt)
    if (build_receipt.get("status") != "passed" or build_receipt.get("source_commit") != SOURCE_COMMIT
            or build_receipt.get("source_archive_sha256") != SOURCE_SHA or build_receipt.get("library_sha256") != native_sha
            or build_receipt.get("compiler_sha256") != abi["compiler_sha256"] or build_receipt.get("unmodified_source") is not True
            or build_receipt.get("probe_sha256") != abi["probe_sha256"] or build_receipt.get("probe_source_sha256") != material_hashes["probe_source"]
            or type(build_receipt.get("tests_passed")) is not int or build_receipt["tests_passed"] != 9
            or type(build_receipt.get("tests_failed")) is not int or build_receipt["tests_failed"] != 0
            or json.dumps(build_receipt.get("configuration"), sort_keys=True) != json.dumps(BUILD_CONFIGURATION, sort_keys=True)):
        raise ValueError("Successful native source-build receipt differs")
    build_summary = {k: build_receipt[k] for k in ("status", "source_commit", "source_archive_sha256", "library_sha256", "compiler_sha256", "probe_sha256", "probe_source_sha256", "unmodified_source", "tests_passed", "tests_failed", "configuration")}
    attestation = {"schema": 1, "library_sha256": native_sha, "source_archive_sha256": SOURCE_SHA, "source_commit": SOURCE_COMMIT, "abi_receipt_sha256": abi_sha,
                   "source_build_receipt_sha256": build_sha,
                   "probe_source_sha256": material_hashes["probe_source"],
                   "abi": abi_core, **{k: abi[k] for k in ("header_sha256", "compiler_sha256", "probe_sha256")}}
    assets = {}

    def add(name, path=None, data=None, size=None, sha=None):
        if not re.fullmatch(r"[A-Za-z0-9._/-]+", name) or any(p in ("", ".", "..") for p in name.split("/")) or name.lower() in assets:
            raise ValueError("Package path is unsafe or duplicated")
        if data is not None:
            size, sha = len(data), hashlib.sha256(data).hexdigest()
        elif size is None:
            size, actual = fingerprint(path)
            if sha is not None and sha != actual:
                raise ValueError("Selected package component identity changed")
            sha = actual
        if type(size) is not int or not 0 < size <= MAX_FILE or not isinstance(sha, str) or not re.fullmatch(r"[0-9a-f]{64}", sha):
            raise ValueError("Package asset size or hash differs")
        assets[name.lower()] = (name, path, data, size, sha)

    entries = index.get("assets", [])
    if not 4 <= len(entries) <= 19:
        raise ValueError("Worker pack inventory count differs")
    if not REQUIRED_NOTICES[index["os"]].issubset({item["sha256"] for item in entries}):
        raise ValueError("Declared license notices are absent from package assets")
    if sum(item["file"] == index.get("worker_file") and item["sha256"] == index["worker_sha256"] for item in entries) != 1:
        raise ValueError("Worker pack executable identity differs")
    for item in entries:
        add("worker/" + item["file"], args.manifest.parent / item["file"], size=item["bytes"], sha=item["sha256"])
    add("worker/manifest.json", args.manifest, size=args.manifest.stat().st_size, sha=args.manifest_sha256)
    native_name = "preprocess/soxr.dll" if index["os"] == "windows" else "preprocess/libsoxr.so.0"
    add(native_name, args.resampler, size=native_bytes, sha=native_sha)
    add("preprocess/attestation.json", data=(json.dumps(attestation, sort_keys=True, indent=2) + "\n").encode())
    add("preprocess/source-build.json", data=(json.dumps(build_summary, sort_keys=True, indent=2) + "\n").encode())
    add("sources/soxr-0.1.3.zip", args.source_archive, sha=SOURCE_SHA)
    add("sources/soxr_abi_probe.c", args.probe_source, sha=material_hashes["probe_source"])
    add("licenses/soxr-LICENCE", data=license_text)
    add("licenses/soxr-COPYING.LGPL", data=lgpl)
    add("licenses/soxr-AUTHORS", data=authors)
    add("licenses/AMP-Verse-MIT.txt", args.amp_license, sha=material_hashes["amp_license"])
    add("REBUILD.md", args.rebuild, sha=material_hashes["rebuild"])
    qualified["host_report_sha256"] = evidence_sha
    add("qualification.json", data=(json.dumps(qualified, sort_keys=True, indent=2) + "\n").encode())
    if len(assets) > 40 or sum(v[3] for v in assets.values()) > MAX_TOTAL:
        raise ValueError("Complete pack exceeds its inventory bound")
    package = {"schema": 1, "component": "amp-structure", "version": args.version, "source_revision": args.source_commit,
               "os": index["os"], "arch": index["arch"], "worker_manifest": "worker/manifest.json", "worker_manifest_sha256": args.manifest_sha256,
               "preprocessing": {"recipe": "amp-native-f32-mean-f64-external-hq-1", "library": native_name, "attestation": "preprocess/attestation.json"},
               "files": [{"file": a[0], "bytes": a[3], "sha256": a[4]} for a in sorted(assets.values())]}
    parent = args.output.parent.resolve(strict=True)
    with tempfile.TemporaryDirectory(dir=parent, prefix=".amp-model-build-") as temporary:
        stage = Path(temporary).resolve()
        if not stage.is_relative_to(parent) or stage == parent:
            raise ValueError("Owned package scratch escaped its output directory")
        archive_path = stage / "payload.zip"
        with zipfile.ZipFile(archive_path, "x", compression=zipfile.ZIP_DEFLATED, compresslevel=6) as archive:
            for name, path, data, size, sha in sorted(assets.values()):
                member = zip_member(name, name == "worker/" + index["worker_file"])
                actual = hashlib.sha256()
                count = 0
                with archive.open(member, "w") as target:
                    if data is not None:
                        target.write(data); actual.update(data); count = len(data)
                    else:
                        with path.open("rb") as source:
                            while block := source.read(65536):
                                count += len(block)
                                if count > size:
                                    raise ValueError("Package component grew while copying")
                                actual.update(block); target.write(block)
                if count != size or actual.hexdigest() != sha:
                    raise ValueError("Package component changed while copying")
            archive.writestr(zip_member("structure-package.json"), json.dumps(package, sort_keys=True, indent=2) + "\n")
        # Atomic create without replacing an existing output; no alternate publish recipe.
        if archive_path.stat().st_size > MAX_TOTAL:
            raise ValueError("Compressed package exceeds its limit")
        os.link(archive_path, args.output)
    return {"status": "built", "bytes": args.output.stat().st_size, "sha256": fingerprint(args.output, MAX_TOTAL)[1],
            "files": len(assets) + 1, "version": args.version, "installed": False, "owner_media_touched": False}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("manifest", "inspector", "host-report", "resampler", "abi", "build-receipt", "source-archive", "probe-source", "amp-license", "rebuild", "output"):
        parser.add_argument("--" + name, type=Path, required=True)
    for name in ("manifest-sha256", "inspector-sha256", "source-commit", "version"):
        parser.add_argument("--" + name, required=True)
    print(json.dumps(build(parser.parse_args())))
