"""Execute the optional worker against the eight previously qualified model exports."""
import argparse
import hashlib
import json
from pathlib import Path
import shutil
import subprocess
import sys

from allinone_onnx_cases import ENSEMBLE_LENGTHS, LENGTHS
from verify_allinone_onnx_ensemble import aggregate, load_array
from section_worker_platforms import PLATFORMS


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def asset(path, root):
    return dict(file=path.relative_to(root).as_posix(), bytes=path.stat().st_size,
                sha256=digest(path))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--proof", required=True, type=Path)
    parser.add_argument("--runner", required=True, type=Path)
    parser.add_argument("--output", required=True, type=Path)
    args = parser.parse_args()
    if sys.platform not in PLATFORMS or not all(p.is_absolute() for p in (args.proof, args.runner, args.output)):
        raise ValueError("Explicit absolute supported-platform developer paths required")
    args.output.mkdir(parents=True, exist_ok=False)
    report = dict(status="running", cases=[], owner_media_touched=False,
                  application_model_enabled=False, musical_accuracy_qualified=False,
                  tool_sha256=digest(Path(__file__)))
    try:
        import numpy as np
        import torch
        import onnxruntime as ort
        if (torch.__version__, np.__version__, ort.__version__) != ("2.6.0+cpu", "2.1.3", "1.22.0"):
            raise ValueError("Pinned qualification environment differs")
        roots = sorted(p.parent for p in args.proof.rglob("receipt.json"))
        prior = aggregate(np, roots)
        report["prior_ensemble"] = prior
        roots.sort(key=lambda p: json.loads((p / "receipt.json").read_text())["fold"])
        pack = args.output / "pack"
        pack.mkdir()
        platform = PLATFORMS[sys.platform]
        worker = pack / ("amp-section-worker" + platform["suffix"])
        shutil.copyfile(args.runner, worker)
        worker.chmod(0o700)
        runtime_source = Path(ort.__file__).parent / "capi" / platform["runtime"]
        if digest(runtime_source) != platform["sha256"]:
            raise ValueError("Official runtime identity differs")
        runtime = pack / runtime_source.name
        shutil.copyfile(runtime_source, runtime)
        support_assets = []
        for item in platform["support"]:
            source = runtime_source.parent / item["file"]
            if source.stat().st_size != item["bytes"] or digest(source) != item["sha256"]:
                raise ValueError("Official runtime support identity differs")
            target = pack / item["file"]
            shutil.copyfile(source, target)
            support_assets.append(asset(target, pack))
        models = []
        for fold, root in enumerate(roots):
            path = pack / f"fold{fold}.onnx"
            shutil.copyfile(root / path.name, path)
            models.append(asset(path, pack))
        notices = []
        for name in ("AllInOne-LICENSE-MIT", "ClubCraft-LICENSE-MIT"):
            path = pack / name
            shutil.copyfile(roots[0] / name, path)
            notices.append(asset(path, pack))
        manifest = dict(protocol=1, analysis="allinone-sections", provider="cpu",
                        os=platform["os"], arch="x86_64", runtime_version="1.22.0",
                        worker=asset(worker, pack), runtime=asset(runtime, pack),
                        models=models, notices=notices, runtime_support=support_assets)
        manifest_path = pack / "section.json"
        manifest_path.write_text(json.dumps(manifest), encoding="utf-8")
        pin = digest(manifest_path)
        report["manifest_sha256"] = pin
        torch.set_num_threads(2)
        torch.set_num_interop_threads(1)
        generator = torch.Generator(device="cpu").manual_seed(431)
        trace = torch.rand((1, 4, 10740, 81), generator=generator)
        del trace
        for frames in LENGTHS:
            sample = torch.rand((1, 4, frames, 81), generator=generator) * 2
            if frames not in ENSEMBLE_LENGTHS:
                del sample
                continue
            job = args.output / f"job-{frames}"
            job.mkdir()
            input_path = job / "input.f32"
            sample.numpy().astype("<f4").tofile(input_path)
            input_pin = digest(input_path)
            expected = []
            for root in roots:
                receipt = json.loads((root / "receipt.json").read_text())
                case = next(c for c in receipt["cases"] if c["frames"] == frames)
                if case["runtime"]["input_sha256"] != input_pin:
                    raise ValueError("Regenerated input differs from original model comparison")
                expected.append(load_array(np, root, case, "reference", frames))
            expected = np.stack(expected).astype(np.float64).mean(axis=0).astype(np.float32)
            job_id = f"{frames:032x}"
            output = job / f"section-logits-{job_id}.f32"
            request = dict(protocol=1, operation="section-logits", job_id=job_id,
                           source_sha256="b" * 64, base_revision_sha256="c" * 64,
                           pack_sha256=pin, input=str(input_path), input_sha256=input_pin,
                           frames=frames, output=str(output))
            result = subprocess.run([str(worker), str(manifest_path), pin],
                                    input=json.dumps(request), capture_output=True, text=True, timeout=250)
            (job / "stderr.txt").write_text(result.stderr, encoding="utf-8")
            if result.returncode:
                raise ValueError(f"Worker failed at {frames} frames: {result.returncode}: {result.stderr[-2000:]}")
            actual_receipt = json.loads(result.stdout)
            (job / "receipt.json").write_text(json.dumps(actual_receipt, indent=2), encoding="utf-8")
            for key in ("job_id", "source_sha256", "base_revision_sha256", "pack_sha256", "input_sha256", "frames"):
                if actual_receipt[key] != request[key]:
                    raise ValueError(f"Worker receipt identity differs: {key}")
            if (actual_receipt["model_sha256"] != [m["sha256"] for m in models]
                    or actual_receipt["runtime_sha256"] != platform["sha256"]
                    or actual_receipt["shape"] != [1, frames, 13]
                    or actual_receipt["output_bytes"] != frames * 13 * 4
                    or actual_receipt["output_sha256"] != digest(output)
                    or not 0 < actual_receipt["peak_rss_bytes"] <= 2 * 1024 ** 3
                    or actual_receipt["elapsed_seconds"] > 240
                    or actual_receipt["reviewed"] is not False
                    or actual_receipt["preparation_written"] is not False
                    or digest(input_path) != input_pin):
                raise ValueError("Worker result identity, resource budget or preservation differs")
            actual = np.fromfile(output, dtype="<f4").reshape(1, frames, 13)
            if not np.isfinite(actual).all() or not np.allclose(expected, actual, atol=1e-4, rtol=1e-4):
                raise ValueError("Worker ensemble differs from original eight-fold raw logits")
            report["cases"].append(dict(frames=frames, worker=actual_receipt,
                                        max_abs=float(np.abs(expected - actual).max()),
                                        atol=1e-4, rtol=1e-4))
            del sample, expected, actual
        if digest(manifest_path) != pin or any(digest(pack / a["file"]) != a["sha256"]
                for a in [manifest["worker"], manifest["runtime"], *support_assets, *models, *notices]):
            raise ValueError("Worker or pack changed during qualification")
        report["status"] = "passed"
    except Exception as error:
        report.update(status="failed", error=str(error))
        raise
    finally:
        (args.output / "receipt.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
