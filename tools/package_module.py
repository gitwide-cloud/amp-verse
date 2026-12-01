"""Package a locally built process module. Does not fetch or execute code."""
import argparse
import json
from pathlib import Path
import zipfile


def package(manifest_path, executable, output):
    executable = Path(executable)
    manifest = json.loads(Path(manifest_path).read_text(encoding="utf-8"))
    name = "bin/tuner.exe" if executable.suffix.lower() == ".exe" else "bin/tuner"
    manifest["runtime"]["exec"] = name
    output = Path(output)
    output.parent.mkdir(parents=True, exist_ok=True)
    with output.open("xb") as destination:
        with zipfile.ZipFile(destination, "w", zipfile.ZIP_DEFLATED) as archive:
            archive.writestr("plugin.json", json.dumps(manifest, indent=2))
            archive.write(executable, name)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--manifest", required=True)
    parser.add_argument("--executable", required=True)
    parser.add_argument("--output", required=True)
    args = parser.parse_args()
    package(args.manifest, args.executable, args.output)
