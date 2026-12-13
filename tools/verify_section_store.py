"""Install/rollback the actually qualified worker pack in disposable model storage."""
import argparse
import json
from pathlib import Path
import subprocess
import sys

from section_worker_platforms import PLATFORMS
from package_section_model import create_layout, write_archive, digest


def main():
    p = argparse.ArgumentParser(description=__doc__)
    for name in ("worker-proof", "features-proof", "section-store", "beat-store", "worker-notices", "output"):
        p.add_argument("--" + name, type=Path, required=True)
    p.add_argument("--revision", required=True)
    args = p.parse_args()
    if (sys.platform not in PLATFORMS or len(args.revision) != 40
            or any(c not in "0123456789abcdef" for c in args.revision)
            or not all(getattr(args, n).is_absolute() for n in
                       ("worker_proof", "features_proof", "section_store", "beat_store", "worker_notices", "output"))):
        raise ValueError("Explicit absolute supported-platform qualification paths/revision required")
    args.output.mkdir(parents=True, exist_ok=False)
    report = dict(status="running", owner_media_touched=False, model_loaded=False,
                  application_model_enabled=False, actions=[])
    try:
        import onnxruntime
        layout = args.output / "layout"
        create_layout(args.worker_proof, args.features_proof, layout,
                      Path(onnxruntime.__file__).parent, args.worker_notices)
        archives = [write_archive(layout, version, args.revision,
                                  args.output / f"section-{version}.zip")
                    for version in ("0.1.0", "0.1.1")]
        storage = args.output / "models"

        def run(binary, *action, success=True, version=None):
            result = subprocess.run([str(binary), str(storage), *map(str, action)],
                                    capture_output=True, text=True, timeout=60)
            report["actions"].append(dict(action=list(map(str, action)), expected_success=success,
                                          exit_code=result.returncode, stderr=result.stderr[-2000:]))
            if (result.returncode == 0) != success:
                raise ValueError("Model-store action had the wrong result: " + str(action))
            if success:
                receipt = json.loads(result.stdout)
                if receipt["loaded"] is not False or receipt["qualified_frames"] != [65, 10241]:
                    raise ValueError("Model-store inspection claims unexpected execution/qualification")
                if version is not None and receipt["version"] != version:
                    raise ValueError("Model-store version differs")
                return receipt

        one, two = archives
        run(args.section_store, "install", one[0], one[1], version="0.1.0")
        run(args.section_store, "install", two[0], two[1], version="0.1.1")
        run(args.section_store, "inspect", version="0.1.1")
        run(args.section_store, "rollback", version="0.1.0")
        run(args.section_store, "rollback", version="0.1.1")
        selection = storage / "sections-selected.json"
        before = selection.read_bytes()
        run(args.section_store, "install", one[0], "0" * 64, success=False)
        run(args.beat_store, "install", one[0], one[1], success=False)
        if selection.read_bytes() != before or (storage / "selected.json").exists():
            raise ValueError("A failed/wrong-kind import changed a selection")
        previous_model = storage / "versions" / one[2] / "worker/fold0.onnx"
        previous_model.write_bytes(b"deliberately broken disposable previous version")
        run(args.section_store, "rollback", success=False)
        if selection.read_bytes() != before:
            raise ValueError("Failed rollback changed the working selection")
        run(args.section_store, "inspect", version="0.1.1")
        report.update(status="passed", archive_sha256=[x[1] for x in archives],
                      legacy_selection_unchanged=True, failed_update_preserved_selection=True,
                      failed_rollback_preserved_selection=True)
    except Exception as error:
        report.update(status="failed", error=str(error))
        raise
    finally:
        (args.output / "receipt.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
