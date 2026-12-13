"""Aggregate eight independently executed ONNX folds; synthetic evidence only."""
import argparse
import json
from pathlib import Path

from allinone_onnx_cases import ENSEMBLE_LENGTHS, LENGTHS
from inspect_allinone_checkpoints import FOLDS
from verify_allinone_attention_indices import SOURCES, fingerprint


def probabilities(np, logits):
    # Match the qualified original ensemble: average raw logits first.
    rhythm = logits[..., :3]
    sigmoid = np.empty_like(rhythm)
    positive = rhythm >= 0
    sigmoid[positive] = 1 / (1 + np.exp(-rhythm[positive]))
    exp = np.exp(rhythm[~positive])
    sigmoid[~positive] = exp / (1 + exp)
    labels = logits[..., 3:]
    exp = np.exp(labels - labels.max(axis=-1, keepdims=True))
    return np.concatenate((sigmoid, exp / exp.sum(axis=-1, keepdims=True)), axis=-1)


def load_array(np, root, record, role, length):
    entry = record["ensemble_arrays"][role]
    name = f"{role}-{length}.npy"
    path = root / name
    if (entry["file"] != name or path.is_symlink() or not path.is_file()
            or not 0 < path.stat().st_size <= 1024 * 1024
            or path.stat().st_size != entry["bytes"] or fingerprint(path) != entry["sha256"]):
        raise ValueError("Synthetic logit file identity differs")
    value = np.load(path, allow_pickle=False)
    if value.dtype != np.float32 or value.shape != (1, length, 13) or not np.isfinite(value).all():
        raise ValueError("Synthetic logits have invalid shape, dtype or values")
    key = "original_output_sha256" if role == "reference" else "gather_output_sha256"
    import hashlib
    if hashlib.sha256(value.tobytes()).hexdigest() != record["runtime"][key]:
        raise ValueError("Synthetic logits differ from executed comparison")
    return value


def aggregate(np, roots):
    if len(roots) != 8:
        raise ValueError("Exactly eight distinct folds are required")
    receipts, seen = [], set()
    tool = fingerprint(Path(__file__).with_name("verify_allinone_dynamic_onnx.py"))
    candidate = fingerprint(Path(__file__).with_name("allinone_dynamic_export.py"))
    reference_pin = dict(workflow=48990593606, artifact=16624087473,
        source="a0e4461d4caf2c85b2ddc67a28795a181b2ae2d7",
        gather_sha256=next(digest for name, _, _, digest in SOURCES if name == "export_allin1.py"))
    for root in roots:
        path = root / "receipt.json"
        receipt = json.loads(path.read_text(encoding="utf-8"))
        fold = receipt.get("fold")
        if type(fold) is not int or not 0 <= fold < 8 or fold in seen:
            raise ValueError("Missing or duplicate fold identity")
        seen.add(fold)
        if (receipt.get("status") != "passed" or receipt.get("tool_sha256") != tool
                or receipt.get("candidate_sha256") != candidate
                or receipt.get("checkpoint_sha256") != FOLDS[fold][1]
                or receipt.get("reference_qualification") != reference_pin
                or receipt.get("references_unchanged") is not True
                or receipt.get("owner_media_touched") is not False
                or receipt.get("application_model_enabled") is not False
                or not 0 < receipt.get("peak_rss_bytes", 0) <= 2 * 1024 ** 3
                or receipt.get("versions") != dict(torch="2.6.0+cpu", numpy="2.1.3", onnx="1.17.0", ort="1.22.0")):
            raise ValueError("Fold proof is incomplete or from different source/runtime")
        model = root / f"fold{fold}.onnx"
        if (model.is_symlink() or not model.is_file() or not 0 < model.stat().st_size <= 16 * 1024 ** 2
                or model.stat().st_size != receipt["model_bytes"]
                or fingerprint(model) != receipt["model_sha256"]):
            raise ValueError("Exported model identity differs")
        if tuple(c["frames"] for c in receipt["cases"]) != LENGTHS:
            raise ValueError("Fold proof lacks short/full/long numerical cases")
        receipts.append((root, receipt, fingerprint(path)))
    receipts.sort(key=lambda item: item[1]["fold"])
    results = []
    for length in ENSEMBLE_LENGTHS:
        expected, actual, input_hashes = [], [], set()
        for root, receipt, _ in receipts:
            record = next(c for c in receipt["cases"] if c["frames"] == length)
            input_hashes.add(record["runtime"]["input_sha256"])
            expected.append(load_array(np, root, record, "reference", length))
            actual.append(load_array(np, root, record, "runtime", length))
        if len(input_hashes) != 1:
            raise ValueError("Fold inputs differ; they cannot form an ensemble")
        reference = probabilities(np, np.stack(expected).mean(axis=0))
        runtime = probabilities(np, np.stack(actual).mean(axis=0))
        if not np.isfinite(reference).all() or not np.isfinite(runtime).all():
            raise ValueError("Ensemble probabilities are nonfinite")
        error = np.abs(reference - runtime)
        if not np.allclose(reference, runtime, atol=1e-5, rtol=1e-5):
            raise ValueError("Eight-fold runtime ensemble differs")
        results.append(dict(frames=length, shape=list(runtime.shape), input_sha256=input_hashes.pop(),
                            max_abs=float(error.max()), rms=float(np.sqrt(np.mean(error ** 2))),
                            atol=1e-5, rtol=1e-5))
    for root, _, digest in receipts:
        if fingerprint(root / "receipt.json") != digest:
            raise ValueError("Fold receipt changed during aggregation")
    return dict(status="passed", folds=[dict(fold=r["fold"], receipt_sha256=h,
                model_sha256=r["model_sha256"], peak_rss_bytes=r["peak_rss_bytes"]) for _, r, h in receipts],
                ensembles=results, eight_exported_folds_qualified=True,
                musical_accuracy_qualified=False, application_model_enabled=False, owner_media_touched=False)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=False)
    report = dict(status="failed", tool_sha256=fingerprint(Path(__file__)))
    try:
        import numpy as np
        if np.__version__ != "2.1.3":
            raise ValueError("Explicit NumPy reference required")
        roots = sorted(p.parent for p in args.root.rglob("receipt.json"))
        report.update(aggregate(np, roots))
    except Exception as error:
        report["error"] = str(error)
        raise
    finally:
        (args.output / "receipt.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
