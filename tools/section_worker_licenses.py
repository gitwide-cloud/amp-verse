"""Collect notices from the locked worker's actual non-development dependency graph."""
import argparse
import json
from pathlib import Path
import subprocess
import sys


def text(path):
    if path.is_symlink() or not path.is_file() or path.stat().st_size > 1024 ** 2:
        raise ValueError("Dependency notice is missing or oversized: " + path.name)
    return path.read_text(encoding="utf-8")


def collect(metadata):
    packages = {package["id"]: package for package in metadata["packages"]}
    nodes = {node["id"]: node for node in metadata["resolve"]["nodes"]}
    root = metadata["resolve"]["root"]
    if packages[root]["name"] != "amp-section-worker":
        raise ValueError("Section worker metadata root differs")
    pending, selected = [root], set()
    while pending:
        identity = pending.pop()
        if identity in selected:
            continue
        selected.add(identity)
        pending.extend(dependency["pkg"] for dependency in nodes[identity]["deps"]
                       if any(kind["kind"] != "dev" for kind in dependency["dep_kinds"]))
    output = ["AMP section worker dependencies\n\nOriginal distribution notices follow.\n"]
    for package in sorted((packages[i] for i in selected if packages[i]["source"]),
                          key=lambda package: (package["name"], package["version"])):
        directory = Path(package["manifest_path"]).parent
        output.append(f"\n=== {package['name']} {package['version']} ===\n"
                      f"Declared license: {package['license']}\n"
                      f"Authors: {', '.join(package.get('authors', []))}\n"
                      f"Source: {package.get('repository') or package['source']}\n")
        files = sorted(path for path in directory.iterdir() if path.is_file()
                       and path.name.upper().startswith(("LICENSE", "LICENCE", "COPYING", "NOTICE", "COPYRIGHT")))
        if not files:
            # This exact published crate declares MIT but omits a standalone license.
            # Keep its original declaration/author attribution, without inventing a copyright date.
            if (package["name"], package["version"], package["license"]) != ("realfft", "3.5.0", "MIT"):
                raise ValueError("No dependency license evidence: " + package["name"])
            vcs = json.loads(text(directory / ".cargo_vcs_info.json"))
            readme = text(directory / "README.md")
            if vcs["git"]["sha1"] != "d0d4eee0525fd27c96c8a046d6d107acd5ed84a6" or "License: MIT" not in readme:
                raise ValueError("RealFFT release license evidence differs")
            output.append("Published crate omits a standalone license. Its original MIT declaration follows.\n")
            files = [directory / "Cargo.toml.orig", directory / "README.md"]
            mit = text(Path(__file__).resolve().parents[1] / "LICENSE")
            output.append("MIT permission terms:\n" + mit[mit.index("Permission is hereby granted"):])
        for path in files:
            output.append(f"\n--- {path.name} ---\n{text(path)}\n")
    result = "".join(output)
    if len(result.encode("utf-8")) > 4 * 1024 ** 2:
        raise ValueError("Combined section dependency notices exceed the package limit")
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--manifest", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    if not args.manifest.is_absolute() or not args.output.is_absolute() or args.output.exists():
        raise ValueError("Explicit manifest and new absolute notice output required")
    target = {"win32": "x86_64-pc-windows-msvc", "linux": "x86_64-unknown-linux-gnu"}[sys.platform]
    metadata = subprocess.run(["cargo", "metadata", "--locked", "--format-version", "1",
                               "--manifest-path", str(args.manifest), "--filter-platform", target],
                              capture_output=True, text=True, check=True, timeout=120)
    notices = collect(json.loads(metadata.stdout))
    args.output.parent.mkdir(parents=True, exist_ok=True)
    with args.output.open("x", encoding="utf-8") as output:
        output.write(notices)
    print(json.dumps(dict(notices=args.output.name, bytes=args.output.stat().st_size)))


if __name__ == "__main__":
    main()
