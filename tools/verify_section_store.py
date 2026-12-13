"""Install/rollback the actually qualified worker pack in disposable model storage."""
import argparse
import hashlib
import json
from pathlib import Path
import shutil
import subprocess
import sys
import zipfile

from section_worker_platforms import PLATFORMS


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def main():
    p = argparse.ArgumentParser(description=__doc__)
    for name in ("worker-proof", "features-proof", "section-store", "beat-store", "output"):
        p.add_argument("--" + name, type=Path, required=True)
    p.add_argument("--revision", required=True)
    args = p.parse_args()
    if (sys.platform not in PLATFORMS or len(args.revision) != 40
            or any(c not in "0123456789abcdef" for c in args.revision)
            or not all(getattr(args, n).is_absolute() for n in
                       ("worker_proof", "features_proof", "section_store", "beat_store", "output"))):
        raise ValueError("Explicit absolute supported-platform qualification paths/revision required")
    args.output.mkdir(parents=True, exist_ok=False)
    report = dict(status="running", owner_media_touched=False, model_loaded=False,
                  application_model_enabled=False, actions=[])
    try:
        import onnxruntime
        platform = PLATFORMS[sys.platform]
        worker_report = json.loads((args.worker_proof / "receipt.json").read_text())
        features = json.loads((args.features_proof / "receipt.json").read_text())
        if worker_report["status"] != "passed" or features["status"] != "passed":
            raise ValueError("Current compiled-worker prerequisites did not pass")
        if len(features["cases"]) < 4 or not all(c["bit_exact"] for c in features["cases"]):
            raise ValueError("Prepared-stem frontend lacks qualified comparisons")
        layout = args.output / "layout"
        layout.mkdir()
        shutil.copytree(args.worker_proof / "pack", layout / "worker")
        (layout / "worker/section.json").rename(layout / "worker/manifest.json")
        manifest_path = layout / "worker/manifest.json"
        manifest = json.loads(manifest_path.read_text())
        cases = worker_report["cases"]
        if (digest(manifest_path) != worker_report["manifest_sha256"]
                or not all(c["worker"]["runtime_sha256"] == manifest["runtime"]["sha256"]
                           and c["worker"]["model_sha256"] == [m["sha256"] for m in manifest["models"]]
                           for c in cases)):
            raise ValueError("Qualified pack identities differ")
        qualification = dict(schema=1, status="passed", os=platform["os"],
            worker_sha256=manifest["worker"]["sha256"], runtime_sha256=manifest["runtime"]["sha256"],
            model_sha256=[m["sha256"] for m in manifest["models"]],
            recipe="amp-stems-mono44100-logbands81-1", feature_cases=len(features["cases"]),
            inference_frames=[c["frames"] for c in cases], atol=1e-4, rtol=1e-4,
            peak_rss_bytes=max(c["worker"]["peak_rss_bytes"] for c in cases),
            elapsed_seconds=max(c["worker"]["elapsed_seconds"] for c in cases),
            inputs_unchanged=True, preparation_written=False, musical_accuracy_qualified=False)
        (layout / "qualification.json").write_text(json.dumps(qualification), encoding="utf-8")
        licenses = layout / "licenses"
        licenses.mkdir()
        shutil.copyfile(Path(onnxruntime.__file__).parent / "LICENSE", licenses / "ONNXRuntime-MIT.txt")
        shutil.copyfile(Path(__file__).resolve().parents[1] / "LICENSE", licenses / "AMP-Verse-MIT.txt")
        files = [dict(file=f.relative_to(layout).as_posix(), bytes=f.stat().st_size, sha256=digest(f))
                 for f in sorted(layout.rglob("*")) if f.is_file()]
        archives = []
        for version in ("0.1.0", "0.1.1"):
            header = dict(schema=1, component="amp-structure-sections", version=version,
                          source_revision=args.revision, os=platform["os"], arch="x86_64",
                          worker_manifest="worker/manifest.json", worker_manifest_sha256=digest(manifest_path),
                          preprocessing=qualification["recipe"], qualification="qualification.json", files=files)
            header_path = layout / "structure-package.json"
            header_path.write_text(json.dumps(header), encoding="utf-8")
            archive = args.output / f"section-{version}.zip"
            with zipfile.ZipFile(archive, "x", compression=zipfile.ZIP_DEFLATED) as z:
                for f in sorted(layout.rglob("*")):
                    if f.is_file():
                        z.write(f, f.relative_to(layout).as_posix())
            archives.append((archive, digest(archive), digest(header_path)))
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
