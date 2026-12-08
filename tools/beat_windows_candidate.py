"""Stage only the MIT model and generated oracles for an explicit Windows probe.

No runtime, decoder, checkpoint, owner media or production activation is bundled.
"""
import argparse
import hashlib
import json
from pathlib import Path
import re
import shutil

CHECKPOINT = "8c328b45f59d8dd3dff219253ff6a8d6482be57d0133a29140e2febbf8eb8331"


def fingerprint(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def stage(source, license_path, destination, commit):
    if not re.fullmatch(r"[0-9a-f]{40}", commit):
        raise ValueError("An exact source commit is required")
    if destination.exists():
        raise ValueError("Candidate destination must be new")
    selected = {}

    def admit(path, limit, expected=None):
        if path.is_symlink() or not path.is_file() or not 0 < path.stat().st_size <= limit:
            raise ValueError("Candidate input type or size differs")
        sha = fingerprint(path)
        if expected is not None and sha != expected:
            raise ValueError("Candidate input checksum differs")
        previous = selected.get(path.name)
        if previous is not None and previous[1] != sha:
            raise ValueError("Candidate filename collision")
        selected[path.name] = (path, sha)

    for name, protocol, count in (("worker-fixtures.json", 1, 5), ("decoded-host-fixtures.json", 2, 9)):
        path = source / name
        admit(path, 65536)
        value = json.loads(path.read_text(encoding="utf-8"))
        if value["protocol"] != protocol or value["checkpoint_sha256"] != CHECKPOINT or len(value["cases"]) != count:
            raise ValueError("Mandatory oracle protocol/count/checkpoint differs")
        admit(source / "beat-this-final0-experiment.onnx", 100 * 1024 * 1024, value["model_sha256"])
        names = set()
        for case in value["cases"]:
            if case["name"] in names:
                raise ValueError("Duplicate oracle case")
            names.add(case["name"])
            files = [(case["source"], case["source_sha256"])]
            if "reference" in case:
                files.append((case["reference"]["file"], case["reference"]["sha256"]))
            for filename, expected in files:
                if not re.fullmatch(r"[A-Za-z0-9._-]+", filename) or filename in (".", ".."):
                    raise ValueError("Oracle filename is not a leaf")
                admit(source / filename, 64 * 1024 * 1024, expected)
    if license_path.name in selected:
        raise ValueError("License filename collision")
    admit(license_path, 1024 * 1024)
    if len(selected) > 32 or sum(p.stat().st_size for p, _ in selected.values()) > 200 * 1024 * 1024:
        raise ValueError("Candidate inventory exceeds its bound")
    destination.mkdir(parents=True, exist_ok=False)
    inventory = []
    for name, (path, sha) in sorted(selected.items()):
        target = destination / name
        shutil.copy2(path, target)
        if fingerprint(target) != sha:
            raise ValueError("Candidate input changed during copy")
        inventory.append({"file": name, "bytes": target.stat().st_size, "sha256": sha})
    receipt = {"schema": 1, "source_commit": commit, "checkpoint_sha256": CHECKPOINT,
               "scope": "MIT model and generated fixtures only; not an installed model pack",
               "codec_included": False, "runtime_included": False, "owner_media_touched": False,
               "files": inventory}
    (destination / "candidate.json").write_text(json.dumps(receipt, indent=2) + "\n", encoding="utf-8")
    return receipt


def verify_candidate(root, commit):
    index = root / "candidate.json"
    if index.is_symlink() or not index.is_file() or index.stat().st_size > 65536:
        raise ValueError("Candidate receipt type or size differs")
    receipt = json.loads(index.read_text(encoding="utf-8"))
    if receipt["schema"] != 1 or receipt["source_commit"] != commit or receipt["checkpoint_sha256"] != CHECKPOINT:
        raise ValueError("Candidate source identity differs")
    expected = {"candidate.json"}
    if not 1 <= len(receipt["files"]) <= 32:
        raise ValueError("Candidate inventory count differs")
    for entry in receipt["files"]:
        name = entry["file"]
        if not re.fullmatch(r"[A-Za-z0-9._-]+", name) or name in (".", "..") or name in expected:
            raise ValueError("Candidate inventory name differs")
        expected.add(name)
        path = root / name
        if path.is_symlink() or not path.is_file() or not 0 < entry["bytes"] <= 100 * 1024 * 1024 or path.stat().st_size != entry["bytes"] or fingerprint(path) != entry["sha256"]:
            raise ValueError("Candidate transferred asset differs")
    if {p.name for p in root.iterdir()} != expected:
        raise ValueError("Candidate transferred inventory differs")
    return receipt


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--source", type=Path, required=True)
    parser.add_argument("--license", type=Path, required=True)
    parser.add_argument("--destination", type=Path, required=True)
    parser.add_argument("--commit", required=True)
    args = parser.parse_args()
    stage(args.source, args.license, args.destination, args.commit)
