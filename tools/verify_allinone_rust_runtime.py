"""Developer-only Rust ORT binding parity on synthetic section-model inputs."""
import argparse
import json
from pathlib import Path
import subprocess
import sys

from allinone_onnx_cases import LENGTHS
from verify_allinone_attention_indices import fingerprint
from verify_allinone_full_model import comparison_record, tensor_hash

MODEL = "e14ba67972487c79224c0d7871d29f4caa69dbdd769b4f432534796849c8222d"
# Official CPython3.11 manylinux x86_64 wheel SHA-256:
# b978aa63a9a22095479c38371a9b359d4c15173cbb164eaad5f2cd27d666aa65.
# This is1.22.0, deliberately separate from the BeatThis pack's1.22.1 pin.
RUNTIME = "7520bc1b4f649ee8fa956442a66ded303e8fd3b465b0159b7e893bdc87df4e38"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--proof", type=Path, required=True)
    parser.add_argument("--runner", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    if sys.platform != "linux" or not all(p.is_absolute() for p in (args.proof, args.runner, args.output)):
        raise ValueError("Explicit absolute Linux developer paths required")
    args.output.mkdir(parents=True, exist_ok=False)
    report = dict(status="running", tool_sha256=fingerprint(Path(__file__)), cases=[],
                  owner_media_touched=False, application_model_enabled=False)
    try:
        import torch
        import numpy as np
        import onnxruntime as ort
        if (torch.__version__, np.__version__, ort.__version__) != ("2.6.0+cpu", "2.1.3", "1.22.0"):
            raise ValueError("Pinned runtime proof environment differs")
        proof = json.loads((args.proof / "receipt.json").read_text())
        if (proof.get("status") != "passed" or proof.get("fold") != 0
                or proof.get("tool_sha256") != fingerprint(Path(__file__).with_name("verify_allinone_dynamic_onnx.py"))
                or proof.get("references_unchanged") is not True
                or not 0 < proof.get("peak_rss_bytes", 0) <= 2 * 1024 ** 3):
            raise ValueError("Current-source Python runtime prerequisite is not qualified")
        model = args.proof / "fold0.onnx"
        runtime = Path(ort.__file__).parent / "capi/libonnxruntime.so.1.22.0"
        report["component_identity"] = dict(model_sha256=fingerprint(model),
            runtime_sha256=fingerprint(runtime), runner_present=args.runner.is_file())
        if report["component_identity"] != dict(model_sha256=MODEL, runtime_sha256=RUNTIME, runner_present=True):
            raise ValueError("Qualified model/runtime/runner identity differs")
        runner_digest = fingerprint(args.runner)
        report.update(model_sha256=MODEL, runtime_sha256=RUNTIME, runner_sha256=runner_digest,
                      python_proof_sha256=fingerprint(args.proof / "receipt.json"))
        torch.set_num_threads(2)
        torch.set_num_interop_threads(1)
        generator = torch.Generator(device="cpu").manual_seed(431)
        # Consume the exact export-trace draw before regenerating test samples.
        trace = torch.rand((1, 4, 10740, 81), generator=generator)
        del trace
        options = ort.SessionOptions()
        options.intra_op_num_threads, options.inter_op_num_threads = 2, 1
        options.enable_cpu_mem_arena = False
        options.enable_mem_pattern = False
        session = ort.InferenceSession(str(model), sess_options=options, providers=["CPUExecutionProvider"])
        for length, prior in zip(LENGTHS, proof["cases"], strict=True):
            sample = torch.rand((1, 4, length, 81), generator=generator) * 2
            before = tensor_hash(sample)
            if prior["frames"] != length or prior["runtime"]["input_sha256"] != before:
                raise ValueError("Regenerated synthetic input differs from qualified Python proof")
            input_path, output_path = args.output / f"input-{length}.f32le", args.output / f"output-{length}.f32le"
            sample.numpy().astype("<f4").tofile(input_path)
            expected = torch.from_numpy(session.run(["logits"], {"spec": sample.numpy()})[0])
            run = subprocess.run([str(args.runner), str(model), MODEL, str(runtime), RUNTIME,
                                  str(input_path), before, str(length), str(output_path)],
                                 check=True, capture_output=True, text=True, timeout=60)
            result = json.loads(run.stdout)
            if (result.get("model_sha256") != MODEL or result.get("runtime_sha256") != RUNTIME
                    or result.get("input_sha256") != before or result.get("shape") != [1, length, 13]
                    or result.get("provider") != "CPUExecutionProvider"
                    or output_path.stat().st_size != length * 13 * 4
                    or fingerprint(output_path) != result["output_sha256"]):
                raise ValueError("Rust output identity/shape differs")
            actual = torch.from_numpy(np.fromfile(output_path, dtype="<f4").reshape(1, length, 13))
            comparison = comparison_record(torch, expected, actual, before)
            if tensor_hash(sample) != before or fingerprint(input_path) != before:
                raise ValueError("Runtime changed the synthetic input")
            report["cases"].append(dict(frames=length, rust=result, comparison=comparison))
            del sample, expected, actual
        if fingerprint(args.runner) != runner_digest or fingerprint(model) != MODEL or fingerprint(runtime) != RUNTIME:
            raise ValueError("Runtime components changed")
        report["status"] = "passed"
    except Exception as error:
        report["status"], report["error"] = "failed", str(error)
        raise
    finally:
        import resource
        report["python_peak_rss_bytes"] = resource.getrusage(resource.RUSAGE_SELF).ru_maxrss * 1024
        report["rust_peak_rss_bytes"] = resource.getrusage(resource.RUSAGE_CHILDREN).ru_maxrss * 1024
        exceeded = max(report["python_peak_rss_bytes"], report["rust_peak_rss_bytes"]) > 2 * 1024 ** 3
        if exceeded:
            report["status"], report["error"] = "failed", "Python or Rust proof exceeded2GiB lifetime RSS"
        (args.output / "receipt.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
        if exceeded:
            raise ValueError(report["error"])


if __name__ == "__main__":
    main()
