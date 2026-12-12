"""Genuine original/gather model parity on synthetic spectra; no owner media."""
import argparse
import hashlib
import importlib.util
import json
from pathlib import Path, PurePosixPath
import subprocess
import sys

from inspect_allinone_checkpoints import BYTES, FOLDS, REVISION, archive_inventory, download, load_checked_weights
from verify_allinone_attention_indices import SOURCES, fingerprint
from verify_natten_original_package import ARCHIVE_SHA256, TOP, extract

AIO = "18e78903c0365147a2c5d4e5e57ebf88cb7d800e"
AIO_TOP = "all-in-one-" + AIO
AIO_BYTES = 190800
AIO_SHA256 = "39de8c78bded65b19c3c11d74af6df9d905aa58187ec40952bf57eb53efe48e5"
MADMOM = "27f032e8947204902c675e5e341a3faf5dc86dae"


def read(path):
    return json.loads(path.read_text(encoding="utf-8"))


def unchanged(root, hashes):
    if not isinstance(hashes, dict) or not 1 <= len(hashes) <= 512:
        raise ValueError("Missing bounded source inventory")
    for name, digest in hashes.items():
        relative = PurePosixPath(name)
        if (relative.is_absolute() or ".." in relative.parts or ":" in name or "\\" in name
                or fingerprint(root.joinpath(*relative.parts)) != digest):
            raise ValueError("Reference input changed: " + name)


def native_reference(root):
    receipt = read(root / "receipt.json")
    tool = Path(__file__).with_name("verify_natten_original_package.py")
    if (receipt.get("status") != "passed" or not receipt.get("original_build_flags_verified")
            or not receipt.get("unmodified_original_package") or len(receipt.get("cases", [])) != 6
            or receipt.get("tool_sha256") != fingerprint(tool)
            or fingerprint(root / "original-natten.tar.gz") != ARCHIVE_SHA256):
        raise ValueError("Genuine original-package prerequisite is not qualified")
    unchanged(root / "original", receipt["original_input_hashes"])
    package = root / "original" / TOP / "src/natten"
    extensions = list(package.glob("_C*.so"))
    if len(extensions) != 1 or fingerprint(extensions[0]) != receipt["extension_sha256"]:
        raise ValueError("Original native extension changed")
    return package, receipt


def require_madmom(source):
    command = ["git", "-C", str(source)]
    if subprocess.check_output(command + ["rev-parse", "HEAD"], text=True, timeout=20).strip() != MADMOM:
        raise ValueError("Original madmom revision differs")
    subprocess.run(command + ["diff", "--exit-code", "--no-ext-diff", "--no-textconv", "HEAD", "--"],
                   check=True, capture_output=True, text=True, timeout=20)


def logits(torch, output):
    return torch.cat([output.logits_beat.unsqueeze(-1), output.logits_downbeat.unsqueeze(-1),
                      output.logits_section.unsqueeze(-1), output.logits_function.transpose(1, 2)], dim=-1)


def probabilities(torch, values):
    return torch.cat([values[..., :3].sigmoid(), values[..., 3:].softmax(-1)], dim=-1)


def compare(torch, reference, actual, *, probability=False):
    atol, rtol = (1e-5, 1e-5) if probability else (1e-4, 1e-4)
    if (reference.shape != actual.shape or reference.ndim != 3 or reference.shape[-1] != 13
            or not bool(torch.isfinite(reference).all()) or not bool(torch.isfinite(actual).all())):
        raise ValueError("Model outputs have unexpected shapes or nonfinite values")
    error = (reference - actual).abs()
    metrics = dict(max_abs=float(error.max()), rms=float(error.square().mean().sqrt()), atol=atol, rtol=rtol)
    if not torch.allclose(reference, actual, atol=atol, rtol=rtol):
        raise ValueError("Original/gather model outputs differ: " + str(metrics))
    return metrics


def tensor_hash(value):
    return hashlib.sha256(value.detach().contiguous().numpy().tobytes()).hexdigest()


def comparison_record(torch, reference, actual, input_sha256, *, probability=False):
    return dict(**compare(torch, reference, actual, probability=probability),
                input_sha256=input_sha256, output_shape=list(actual.shape),
                original_output_sha256=tensor_hash(reference), gather_output_sha256=tensor_hash(actual))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--native-reference", type=Path, required=True)
    parser.add_argument("--madmom-source", type=Path, required=True)
    args = parser.parse_args()
    if sys.platform != "linux" or not all(p.is_absolute() for p in (args.output, args.native_reference, args.madmom_source)):
        raise ValueError("Choose explicit Linux developer paths")
    args.output.mkdir(parents=True, exist_ok=False)
    report = dict(status="running", tool_sha256=fingerprint(Path(__file__)),
                  owner_media_touched=False, full_model_executed=False, folds=[], extra_lengths=[])
    try:
        import torch
        import numpy
        if torch.__version__ != "2.6.0+cpu" or numpy.__version__ != "2.1.3":
            raise ValueError("Explicit model reference environment differs")
        torch.set_num_threads(2)
        torch.set_num_interop_threads(1)
        report["torch"], report["numpy"] = torch.__version__, numpy.__version__
        package, native = native_reference(args.native_reference)
        sys.path.insert(0, str(package.parent))
        import natten
        if Path(natten.__file__).resolve() != (package / "__init__.py").resolve():
            raise ValueError("Original NATTEN package import differs")
        require_madmom(args.madmom_source)
        import madmom
        if Path(madmom.__file__).resolve() != (args.madmom_source / "madmom/__init__.py").resolve():
            raise ValueError("Original madmom source import differs")
        archive = args.output / "original-allinone.tar.gz"
        download(archive, f"https://codeload.github.com/mir-aidj/all-in-one/tar.gz/{AIO}", AIO_BYTES, AIO_SHA256)
        original, inputs = extract(archive, args.output / "original", expected_top=AIO_TOP)
        sys.path.insert(0, str(original / "src"))
        from allin1.models.allinone import AllInOne
        from allin1.models.ensemble import Ensemble
        import allin1
        if Path(allin1.__file__).resolve() != (original / "src/allin1/__init__.py").resolve():
            raise ValueError("Original All-In-One package import differs")
        from omegaconf import OmegaConf
        references = [r for r in SOURCES if r[0] in ("export_allin1.py", "ClubCraft-LICENSE-MIT")]
        for name, url, size, digest in references:
            download(args.output / name, url, size, digest)
        spec = importlib.util.spec_from_file_location("verified_allinone_exporter", args.output / "export_allin1.py")
        gather = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(gather)
        models, gathered = [], []
        for name, digest in FOLDS:
            path = args.output / name
            download(path, f"https://huggingface.co/taejunkim/allinone/resolve/{REVISION}/{name}", BYTES, digest)
            archive_inventory(path)
            checked, metadata = load_checked_weights(path, torch)
            config = checked["config"]
            if (config.get("dim_embed") != 24 or config.get("num_heads") != 2
                    or config.get("dim_input") != 81 or config.get("data", {}).get("num_instruments") != 4
                    or config.get("data", {}).get("num_labels") != 10):
                raise ValueError("Pinned checkpoint architecture changed")
            reference = AllInOne(OmegaConf.create(config)).cpu()
            reference.load_state_dict(checked["state_dict"], strict=True)
            candidate = gather.AllInOne(config).cpu()
            candidate.load_state_dict(checked["state_dict"], strict=True)
            models.append(reference.eval())
            gathered.append(candidate.eval())
            report["folds"].append(dict(file=name, sha256=digest, config_sha256=metadata["config_sha256"],
                                        tensor_count=len(metadata["tensors"]), weights_only=True))
        generator = torch.Generator(device="cpu").manual_seed(431)
        sample = torch.rand((1, 4, 65, 81), generator=generator) * 2
        before = tensor_hash(sample)
        report["full_model_executed"] = True
        with torch.inference_mode():
            for reference, candidate, record in zip(models, gathered, report["folds"], strict=True):
                expected, actual = logits(torch, reference(sample)), candidate(sample)
                record["comparison"] = comparison_record(torch, expected, actual, before)
            expected = probabilities(torch, logits(torch, Ensemble(models).eval()(sample)))
            actual = gather.Ensemble(gathered).eval()(sample)
            report["ensemble"] = comparison_record(torch, expected, actual, before, probability=True)
            if tensor_hash(sample) != before:
                raise ValueError("Model changed the synthetic input")
            report["synthetic_input_sha256"] = before
            for length in (17, 10241):
                sample = torch.rand((1, 4, length, 81), generator=generator) * 2
                before = tensor_hash(sample)
                expected, actual = logits(torch, models[0](sample)), gathered[0](sample)
                report["extra_lengths"].append(dict(fold=0, frames=length,
                    **comparison_record(torch, expected, actual, before)))
                if tensor_hash(sample) != before:
                    raise ValueError("Model changed a short/full-window synthetic input")
        for name, digest in FOLDS:
            if fingerprint(args.output / name) != digest:
                raise ValueError("Checkpoint changed during model comparison")
        unchanged(args.output / "original", inputs)
        for name, _, _, digest in references:
            if fingerprint(args.output / name) != digest:
                raise ValueError("Gather source changed")
        native_reference(args.native_reference)
        require_madmom(args.madmom_source)
        report.update(status="passed", full_model_executed=True, original_source=AIO,
                      original_source_archive_sha256=AIO_SHA256, native_extension_sha256=native["extension_sha256"],
                      weights_revision=REVISION, original_inputs_unchanged=True, checkpoints_unchanged=True,
                      musical_accuracy_qualified=False)
    except Exception as error:
        report["status"], report["error"] = "failed", str(error)
        raise
    finally:
        import resource
        report["peak_rss_bytes"] = resource.getrusage(resource.RUSAGE_SELF).ru_maxrss * 1024
        exceeded = report["peak_rss_bytes"] > 2 * 1024 ** 3
        if exceeded:
            report["status"], report["error"] = "failed", "Model proof exceeded2GiB Python RSS budget"
        (args.output / "receipt.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
        if exceeded:
            raise ValueError(report["error"])
    print("Eight original model folds, ensemble and short/full-window lengths match", flush=True)


if __name__ == "__main__":
    main()
