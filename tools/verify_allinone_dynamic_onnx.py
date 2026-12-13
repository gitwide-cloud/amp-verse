"""Developer-only single-fold dynamic ONNX pilot; no app deployment or owner audio."""
import argparse
import gc
import importlib.util
import json
from pathlib import Path
import sys

from allinone_dynamic_export import create_model
from allinone_onnx_cases import ENSEMBLE_LENGTHS, LENGTHS
from inspect_allinone_checkpoints import BYTES, FOLDS, REVISION, archive_inventory, download, load_checked_weights
from verify_allinone_attention_indices import SOURCES, fingerprint
from verify_allinone_full_model import comparison_record, tensor_hash


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--fold", type=int, choices=range(8), default=0)
    parser.add_argument("--ensemble-evidence", action="store_true",
                        help="Save bounded synthetic logits for independent eight-fold aggregation")
    args = parser.parse_args()
    if sys.platform != "linux" or not args.output.is_absolute():
        raise ValueError("Choose a fresh absolute Linux developer output")
    args.output.mkdir(parents=True, exist_ok=False)
    report = dict(status="running", tool_sha256=fingerprint(Path(__file__)), fold=args.fold,
                  owner_media_touched=False, application_model_enabled=False, cases=[])
    try:
        import torch
        import numpy as np
        import onnx
        import onnxruntime as ort
        if (torch.__version__ != "2.6.0+cpu" or np.__version__ != "2.1.3"
                or onnx.__version__ != "1.17.0" or ort.__version__ != "1.22.0"):
            raise ValueError("Explicit export/runtime environment differs")
        torch.set_num_threads(2)
        torch.set_num_interop_threads(1)
        report["versions"] = dict(torch=torch.__version__, numpy=np.__version__, onnx=onnx.__version__, ort=ort.__version__)
        candidate_file = Path(__file__).with_name("allinone_dynamic_export.py")
        report["candidate_sha256"] = fingerprint(candidate_file)
        sources = [r for r in SOURCES if r[0] in ("export_allin1.py", "ClubCraft-LICENSE-MIT")]
        sources.append(("AllInOne-LICENSE-MIT",
            "https://raw.githubusercontent.com/mir-aidj/all-in-one/18e78903c0365147a2c5d4e5e57ebf88cb7d800e/LICENSE",
            1066, "f75e7cd094466fd9a06b31eff35068d07f120fcd0c04e2893df75384ae1c4abf"))
        for name, url, size, digest in sources:
            download(args.output / name, url, size, digest)
        spec = importlib.util.spec_from_file_location("qualified_allinone_gather", args.output / "export_allin1.py")
        reference_module = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(reference_module)
        name, digest = FOLDS[args.fold]
        checkpoint = args.output / name
        download(checkpoint, f"https://huggingface.co/taejunkim/allinone/resolve/{REVISION}/{name}", BYTES, digest)
        archive_inventory(checkpoint)
        checked, metadata = load_checked_weights(checkpoint, torch)
        reference = reference_module.AllInOne(checked["config"]).cpu().eval()
        candidate = create_model(torch, reference_module, checked["config"]).cpu().eval()
        reference.load_state_dict(checked["state_dict"], strict=True)
        candidate.load_state_dict(checked["state_dict"], strict=True)
        report["checkpoint_sha256"] = digest
        report["config_sha256"] = metadata["config_sha256"]
        report["reference_qualification"] = dict(workflow=48990593606, artifact=16624087473,
            source="a0e4461d4caf2c85b2ddc67a28795a181b2ae2d7",
            gather_sha256=fingerprint(args.output / "export_allin1.py"))
        generator = torch.Generator(device="cpu").manual_seed(431)
        trace = torch.rand((1, 4, 10740, 81), generator=generator) * 2
        model_path = args.output / f"fold{args.fold}.onnx"
        with torch.no_grad():
            torch.onnx.export(candidate, (trace,), str(model_path), input_names=["spec"],
                              output_names=["logits"], dynamic_axes={"spec": {2: "frames"}, "logits": {1: "frames"}},
                              opset_version=17, dynamo=False)
        # Release the tracing input and unreachable exporter objects before loading ORT.
        # Neither is needed for the independent runtime cases.
        del trace
        gc.collect()
        model = onnx.load(str(model_path), load_external_data=False)
        if any(t.data_location == onnx.TensorProto.EXTERNAL for t in model.graph.initializer):
            raise ValueError("Pilot model unexpectedly uses external tensor files")
        onnx.checker.check_model(model)
        del model
        model_digest = fingerprint(model_path)
        options = ort.SessionOptions()
        options.intra_op_num_threads, options.inter_op_num_threads = 2, 1
        options.enable_cpu_mem_arena = False
        options.enable_mem_pattern = False
        session = ort.InferenceSession(str(model_path), sess_options=options, providers=["CPUExecutionProvider"])
        if session.get_providers() != ["CPUExecutionProvider"]:
            raise ValueError("Unexpected runtime provider")
        with torch.inference_mode():
            for length in LENGTHS:
                sample = torch.rand((1, 4, length, 81), generator=generator) * 2
                before = tensor_hash(sample)
                expected = reference(sample)
                eager = candidate(sample)
                eager_result = comparison_record(torch, expected, eager, before)
                actual = torch.from_numpy(session.run(["logits"], {"spec": sample.numpy()})[0])
                result = comparison_record(torch, expected, actual, before)
                record = dict(frames=length, candidate_eager=eager_result, runtime=result)
                if args.ensemble_evidence and length in ENSEMBLE_LENGTHS:
                    record["ensemble_arrays"] = {}
                    for role, value in (("reference", expected), ("runtime", actual)):
                        output = args.output / f"{role}-{length}.npy"
                        np.save(output, value.numpy(), allow_pickle=False)
                        record["ensemble_arrays"][role] = dict(file=output.name,
                            sha256=fingerprint(output), bytes=output.stat().st_size)
                report["cases"].append(record)
                if tensor_hash(sample) != before:
                    raise ValueError("Export/runtime changed the synthetic input")
                # Do not retain the previous case while allocating the next one.
                del sample, expected, eager, actual
        if fingerprint(checkpoint) != digest or fingerprint(candidate_file) != report["candidate_sha256"]:
            raise ValueError("Checkpoint/candidate changed")
        if fingerprint(model_path) != model_digest:
            raise ValueError("Exported model changed after runtime loading")
        for name, _, _, expected in sources:
            if fingerprint(args.output / name) != expected:
                raise ValueError("Qualified gather source changed")
        report.update(status="passed", model_sha256=model_digest, model_bytes=model_path.stat().st_size,
                      references_unchanged=True, musical_accuracy_qualified=False, all_eight_folds_qualified=False)
    except Exception as error:
        report["status"], report["error"] = "failed", str(error)
        raise
    finally:
        import resource
        report["peak_rss_bytes"] = resource.getrusage(resource.RUSAGE_SELF).ru_maxrss * 1024
        exceeded = report["peak_rss_bytes"] > 2 * 1024 ** 3
        if exceeded:
            report["status"], report["error"] = "failed", "Dynamic export pilot exceeded2GiB RSS budget"
        (args.output / "receipt.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
        if exceeded:
            raise ValueError(report["error"])
    print(f"Fold{args.fold} dynamic ONNX matches on six short/full/longer-than-trace inputs", flush=True)


if __name__ == "__main__":
    main()
