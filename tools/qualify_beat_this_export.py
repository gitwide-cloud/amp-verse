"""Bounded optional-model experiment; never opens an AMP library or installs a model.

Runs against pinned upstream source in an isolated CI directory. A passing report
establishes conversion parity on these generated fixtures, not musical accuracy.
"""
import argparse
import copy
import hashlib
import importlib.metadata
import inspect
import json
from pathlib import Path
import platform
import resource
import shutil
import subprocess
import sys
import time
import urllib.parse
import urllib.request

UPSTREAM = "b95c8ab0c58c2d9fcfd40508ae8dffbc05ac4f5c"
CHECKPOINT = "https://cloud.cp.jku.at/public.php/dav/files/7ik4RrBKTS273gp/final0.ckpt"
OBSERVED_BYTES = 81_058_141
MAX_CHECKPOINT_BYTES = 90 * 1024 * 1024


def download(destination):
    digest = hashlib.sha256()
    length = 0
    with urllib.request.urlopen(CHECKPOINT, timeout=45) as response:
        final = urllib.parse.urlsplit(response.url)
        if final.scheme != "https" or final.hostname != "cloud.cp.jku.at":
            raise ValueError("Unexpected checkpoint destination")
        if int(response.headers.get("Content-Length", "0")) != OBSERVED_BYTES:
            raise ValueError("Checkpoint size changed; review its identity before another experiment")
        with destination.open("xb") as output:
            while chunk := response.read(512 * 1024):
                length += len(chunk)
                if length > MAX_CHECKPOINT_BYTES:
                    raise ValueError("Checkpoint exceeds experiment budget")
                digest.update(chunk)
                output.write(chunk)
    if length != OBSERVED_BYTES:
        raise ValueError("Incomplete checkpoint")
    return {"url": CHECKPOINT, "bytes": length, "sha256": digest.hexdigest(),
            "integrity_scope": "Locally measured SHA-256; not a maintainer-published checksum"}


def compare(reference, candidate, label, maximum=1e-3, rms_limit=1e-4):
    import numpy as np
    if reference.shape != candidate.shape or reference.dtype != candidate.dtype:
        raise ValueError(label + ": shape/dtype mismatch")
    if not np.isfinite(reference).all() or not np.isfinite(candidate).all():
        raise ValueError(label + ": nonfinite output")
    delta = reference.astype(np.float64) - candidate.astype(np.float64)
    error = float(np.max(np.abs(delta), initial=0))
    rms = float(np.sqrt(np.mean(delta * delta))) if delta.size else 0.0
    if error > maximum or rms > rms_limit:
        raise ValueError(f"{label}: maximum={error}, RMS={rms}")
    return {"maximum_abs_error": error, "rms_error": rms}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--upstream", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    upstream = args.upstream.resolve()
    source = subprocess.check_output(["git", "-C", str(upstream), "rev-parse", "HEAD"], text=True).strip()
    if source != UPSTREAM:
        raise ValueError("Unexpected upstream source")
    output = args.output.resolve()
    output.mkdir(parents=True, exist_ok=False)
    shutil.copy2(upstream / "LICENSE", output / "BEAT_THIS_LICENSE.txt")
    amp_source = subprocess.check_output(
        ["git", "-C", str(Path(__file__).resolve().parents[1]), "rev-parse", "HEAD"], text=True,
    ).strip()
    report = {"stage": "experimental_export", "amp_source": amp_source, "upstream_source": source,
              "production_qualified": False, "python": platform.python_version(),
              "packages": {d.metadata["Name"]: d.version for d in importlib.metadata.distributions()},
              "resources": {"threads": 2, "cpu_seconds_limit": resource.getrlimit(resource.RLIMIT_CPU)[0],
                            "hard_memory_cap_enforced": False, "isolation": "GitHub-hosted CPU runner"},
              "checks": [], "passed": False}
    started = time.monotonic()
    try:
        report["checkpoint"] = download(output.parent / "final0.ckpt")
        sys.path.insert(0, str(upstream))
        import numpy as np
        import onnx
        import onnxruntime as ort
        import torch
        from beat_this.model.beat_tracker import BeatThis
        from beat_this.utils import replace_state_dict_key
        from beat_this.preprocessing import LogMelSpect
        from beat_this.inference import split_piece, aggregate_prediction, split_predict_aggregate
        from beat_this.model.postprocessor import Postprocessor

        torch.set_num_threads(2)
        torch.set_num_interop_threads(1)
        torch.manual_seed(20261203)
        if torch.__version__ != "2.15.0+cpu" or ort.__version__ != "1.31.0":
            raise ValueError("Unexpected experiment runtime versions")
        checkpoint = torch.load(output.parent / "final0.ckpt", map_location="cpu", weights_only=True)
        parameters = inspect.signature(BeatThis).parameters
        hyperparameters = {key: value for key, value in checkpoint["hyper_parameters"].items() if key in parameters}
        report["checkpoint_hyperparameters"] = hyperparameters
        reference = BeatThis(**hyperparameters).cpu().float().eval()
        reference.load_state_dict(replace_state_dict_key(checkpoint["state_dict"], "model.", ""), strict=True)
        del checkpoint
        export_model = copy.deepcopy(reference)
        for module in export_model.modules():
            if hasattr(module, "cache_if_possible"):
                module.cache_if_possible = False

        class ExportLogits(torch.nn.Module):
            def __init__(self, model):
                super().__init__()
                self.model = model

            def forward(self, spectrogram):
                result = self.model(spectrogram)
                return result["beat"], result["downbeat"]

        with torch.inference_mode():
            for frames in (13, 256, 1500):
                fixture = torch.rand(1, frames, 128) * 5
                cold = reference(fixture)
                warm = reference(fixture)
                uncached = export_model(fixture)
                for head in ("beat", "downbeat"):
                    for name, candidate in (("warm", warm), ("export-copy", uncached)):
                        result = compare(cold[head].numpy(), candidate[head].numpy(), f"{name}/{frames}/{head}", 1e-5, 1e-6)
                        report["checks"].append({"scope": name, "frames": frames, "head": head, **result})

            wrapper = ExportLogits(export_model).eval()
            example = torch.zeros(1, 1500, 128, dtype=torch.float32)
            program = torch.onnx.export(
                wrapper, (example,), dynamo=True, opset_version=23,
                input_names=["spectrogram"], output_names=["beat_logits", "downbeat_logits"],
                dynamic_shapes=({1: torch.export.Dim("time", min=13, max=1500)},),
                report=True, verify=False, artifacts_dir=str(output / "export-report"),
            )
            model_path = output / "final0.onnx"
            program.save(model_path, external_data=False)
            del program, wrapper, export_model
            onnx.checker.check_model(str(model_path))
            options = ort.SessionOptions()
            options.intra_op_num_threads = 2
            options.inter_op_num_threads = 1
            session = ort.InferenceSession(str(model_path), sess_options=options, providers=["CPUExecutionProvider"])
            if [item.name for item in session.get_outputs()] != ["beat_logits", "downbeat_logits"]:
                raise ValueError("Unexpected ONNX output contract")

            def infer(spectrogram):
                values = session.run(["beat_logits", "downbeat_logits"], {"spectrogram": spectrogram.numpy()})
                return {head: torch.from_numpy(value) for head, value in zip(("beat", "downbeat"), values, strict=True)}

            for frames in (13, 36, 256, 1500):
                fixture = torch.rand(1, frames, 128) * 5
                expected, actual = reference(fixture), infer(fixture)
                for head in ("beat", "downbeat"):
                    result = compare(expected[head].numpy(), actual[head].numpy(), f"onnx/{frames}/{head}")
                    report["checks"].append({"scope": "onnx-logits", "frames": frames, "head": head, **result})

            # Generated percussion only: no private song is uploaded to this runner.
            rate, seconds = 22050, 36
            audio = torch.zeros(rate * seconds)
            generator = torch.Generator().manual_seed(20261203)
            for half_beat in range(seconds * 4):
                at = int(half_beat * rate / 4)
                count = min(int(rate * 0.18), len(audio) - at)
                time_axis = torch.arange(count) / rate
                hat = torch.randn(count, generator=generator) * torch.exp(-time_axis * 100) * 0.04
                audio[at:at + count] += hat
                if half_beat % 2 == 0:
                    accent = 1.0 if half_beat % 8 == 0 else 0.55
                    kick = torch.sin(2 * torch.pi * 65 * time_axis) * torch.exp(-time_axis * 28) * accent
                    audio[at:at + count] += kick
            spectrogram = LogMelSpect()(audio)
            if spectrogram.ndim != 2 or spectrogram.shape[1] != 128 or len(spectrogram) < 1801:
                raise ValueError("Unexpected reference frontend shape")
            report["fixtures"] = {}

            def save_fixture(name, tensor):
                data = tensor.numpy().astype("<f4", copy=False).tobytes(order="C")
                (output / name).write_bytes(data)
                report["fixtures"][name] = {"shape": list(tensor.shape), "format": "float32-little-endian",
                                             "bytes": len(data), "sha256": hashlib.sha256(data).hexdigest()}

            save_fixture("generated-audio.f32le", audio)
            save_fixture("reference-spectrogram.f32le", spectrogram[:1801])
            report["fixture_sample_rate"] = rate
            postprocess = Postprocessor(type="minimal", fps=50)
            for frames in (1, 79, 1487, 1488, 1489, 1801):
                spect = spectrogram[:frames]
                expected = split_predict_aggregate(spect, 1500, 6, "keep_first", reference)
                chunks, starts = split_piece(spect, 1500, 6, avoid_short_end=True)
                predictions = [{key: value.squeeze(0) for key, value in infer(chunk.unsqueeze(0)).items()} for chunk in chunks]
                beat, downbeat = aggregate_prediction(predictions, starts, frames, 1500, 6, "keep_first", torch.device("cpu"))
                actual = {"beat": beat, "downbeat": downbeat}
                if frames == 1801:
                    for head in ("beat", "downbeat"):
                        save_fixture("reference-" + head + "-logits.f32le", expected[head])
                for head in ("beat", "downbeat"):
                    result = compare(expected[head].numpy(), actual[head].numpy(), f"chunk/{frames}/{head}")
                    report["checks"].append({"scope": "chunked-logits", "frames": frames, "head": head, **result})
                expected_events = postprocess(expected["beat"], expected["downbeat"])
                actual_events = postprocess(actual["beat"], actual["downbeat"])
                if frames == 1801:
                    report["reference_events"] = {
                        head: values.tolist() for head, values in zip(("beat", "downbeat"), expected_events, strict=True)
                    }
                for head, left, right in zip(("beat", "downbeat"), expected_events, actual_events, strict=True):
                    if left.shape != right.shape or not np.isfinite(left).all() or not np.isfinite(right).all():
                        raise ValueError("Event count/finiteness mismatch")
                    error = float(np.max(np.abs(left - right), initial=0))
                    if error > 0.010:
                        raise ValueError(f"{head} timestamps differ by {error} seconds")
                    report["checks"].append({"scope": "events", "frames": frames, "head": head,
                                             "events": len(left), "maximum_seconds_error": error})
                    if frames == 1801 and len(left) < (4 if head == "beat" else 1):
                        raise ValueError("Generated fixture does not establish nonempty event parity")
        report["onnx_sha256"] = hashlib.file_digest(model_path.open("rb"), "sha256").hexdigest()
        report["onnx_bytes"] = model_path.stat().st_size
        shutil.copy2(upstream / "LICENSE", output / "BEAT_THIS_LICENSE.txt")
        report["passed"] = True
    except Exception as error:
        report["error"] = {"type": type(error).__name__, "message": str(error)}
        raise
    finally:
        report["wall_seconds"] = time.monotonic() - started
        report["peak_rss_kib"] = resource.getrusage(resource.RUSAGE_SELF).ru_maxrss
        (output / "qualification.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
        summary = {key: report[key] for key in ("stage", "passed", "wall_seconds", "peak_rss_kib")}
        summary.update(
            checkpoint_sha256=report.get("checkpoint", {}).get("sha256"),
            onnx_sha256=report.get("onnx_sha256"),
            checks=len(report["checks"]),
            maximum_logit_error=max((check["maximum_abs_error"] for check in report["checks"]
                                     if check["scope"] in ("onnx-logits", "chunked-logits")), default=None),
            maximum_event_seconds_error=max((check["maximum_seconds_error"] for check in report["checks"]
                                             if check["scope"] == "events"), default=None),
            long_fixture_events={head: len(values) for head, values in report.get("reference_events", {}).items()},
            fixture_files=list(report.get("fixtures", {})),
        )
        print(json.dumps(summary))


if __name__ == "__main__":
    main()
