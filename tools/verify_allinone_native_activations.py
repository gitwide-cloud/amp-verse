"""Developer-only CPU attention activations; no checkpoints, model or owner media."""
import argparse
import importlib.util
import json
import math
import os
from pathlib import Path
import subprocess
import sys

from inspect_allinone_checkpoints import download
from verify_allinone_attention_indices import NATTEN, SOURCES, fingerprint

KERNELS = (
    ("natten1dav_cpu_kernel.cpp", 10657, "d3a7baf98900a24d01c5ec3d95b703754066096069db077f8bcf6fffb561119c"),
    ("natten1dqkrpb_cpu_kernel.cpp", 13043, "c19c53e260e1ad4a01256bfac780da854c40a41e2c8fc07bd3a05b605fe70b26"),
    ("natten2dav_cpu_kernel.cpp", 12432, "b27f4a40884627a42f23ce3a73c66771716de1f491f34ca465461c7bb184e067"),
    ("natten2dqkrpb_cpu_kernel.cpp", 15281, "a0e253faa81cf82709127563c30eea5eb4000461fd5d6a7c1703756593cce43d"),
)
ATOL = 2e-6
RTOL = 1e-5


def cases():
    result = []
    # Pinned fold configs: dim_embed24 / num_heads2 = head width12.
    # Retain the earlier three32-wide-head cases as broader controls.
    for heads, width in ((2, 12), (3, 32)):
        result += [("1d", (1, heads, 5 * d + 1, width), d)
                   for d in (1, 2, 3, 4, 8, 16, 32, 64, 128, 256, 512, 1024, 2048)]
        # Four stems padded to five exercise specialized gather; d2 tests generic2D.
        result += [("2d", (1, heads, 5, length, width), 1) for length in (5, 6, 17)]
        result.append(("2d", (1, heads, 10, 11, width), 2))
    return result


def compare(torch, native, gathered):
    if native.shape != gathered.shape or not torch.isfinite(native).all() or not torch.isfinite(gathered).all():
        raise ValueError("Attention outputs differ in shape or contain nonfinite values")
    error = (native - gathered).abs()
    metrics = dict(max_abs=float(error.max()), rms=float(error.square().mean().sqrt()))
    if not torch.allclose(native, gathered, rtol=RTOL, atol=ATOL):
        raise ValueError("Native/gather activations exceed fixed tolerances: " + str(metrics))
    return metrics


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--compiler", type=Path, required=True)
    parser.add_argument("--compiler-sha256", required=True)
    args = parser.parse_args()
    if sys.platform != "linux" or not args.output.is_absolute() or not args.compiler.is_absolute():
        raise ValueError("Choose explicit Linux developer output/compiler paths")
    args.output.mkdir(parents=True, exist_ok=False)
    report = dict(status="running", tool_sha256=fingerprint(Path(__file__)),
                  owner_media_touched=False, model_executed=False, atol=ATOL, rtol=RTOL,
                  reference_sources=[], cases=[])
    try:
        if not args.compiler.is_file() or fingerprint(args.compiler) != args.compiler_sha256:
            raise ValueError("Explicit compiler identity differs")
        report["compiler_sha256"] = args.compiler_sha256
        report["compiler_version"] = subprocess.check_output([str(args.compiler), "--version"], text=True, timeout=20)
        sources = list(SOURCES) + [(n, f"https://raw.githubusercontent.com/SHI-Labs/NATTEN/{NATTEN}/src/natten/csrc/cpu/{n}", s, h)
                                   for n, s, h in KERNELS]
        for name, url, size, digest in sources:
            report["reference_sources"].append(dict(file=name, url=url, bytes=size, sha256=digest))
            download(args.output / name, url, size, digest)
        import torch
        import numpy
        if torch.__version__ != "2.6.0+cpu" or numpy.__version__ != "2.1.3":
            raise ValueError("Explicit CPU reference environment differs")
        torch.set_num_threads(2)
        torch.set_num_interop_threads(1)
        report["torch"], report["numpy"] = torch.__version__, numpy.__version__
        os.environ["CXX"] = str(args.compiler)
        os.environ["MAX_JOBS"] = "1"
        from torch.utils.cpp_extension import load
        bindings = Path(__file__).with_name("allinone_native_attention_bindings.cpp")
        report["bindings_sha256"] = fingerprint(bindings)
        build = args.output / "build"
        build.mkdir()
        report["native_compile_flags"] = ["-O1"]
        native = load(name="amp_original_natten_attention", sources=[str(bindings)] +
                      [str(args.output / n) for n, _, _ in KERNELS],
                      extra_include_paths=[str(args.output)], extra_cflags=report["native_compile_flags"],
                      build_directory=str(build), with_cuda=False, verbose=True)
        report["native_extension_sha256"] = fingerprint(Path(native.__file__))
        spec = importlib.util.spec_from_file_location("verified_allinone_exporter", args.output / "export_allin1.py")
        module = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(module)
        generator = torch.Generator(device="cpu").manual_seed(431)
        with torch.inference_mode():
            for kind, shape, dilation in cases():
                q, k, v = [torch.randn(shape, generator=generator) for _ in range(3)]
                q = (q / math.sqrt(shape[-1])).contiguous()
                heads = shape[1]
                rpb = torch.randn((heads, 9) if kind == "1d" else (heads, 9, 9), generator=generator)
                if kind == "1d":
                    reference = native.av1(native.qk1(q, k, rpb, dilation).softmax(-1), v, dilation)
                    gathered = module.na1d(q, k, v, rpb, 5, dilation)
                else:
                    reference = native.av2(native.qk2(q, k, rpb, dilation).softmax(-1), v, dilation)
                    gathered = module.na2d(q, k, v, rpb, 5, dilation)
                metrics = compare(torch, reference, gathered)
                report["cases"].append(dict(kind=kind, shape=shape, dilation=dilation, **metrics))
        for name, _, _, digest in sources:
            if fingerprint(args.output / name) != digest:
                raise ValueError("Reference source changed during comparison")
        if fingerprint(args.compiler) != args.compiler_sha256 or fingerprint(bindings) != report["bindings_sha256"]:
            raise ValueError("Compiler or bindings changed during comparison")
        report["unmodified_reference_sources"] = True
        report["status"] = "passed"
    except Exception as error:
        report["status"], report["error"] = "failed", str(error)
        raise
    finally:
        import resource
        report["python_peak_rss_bytes"] = resource.getrusage(resource.RUSAGE_SELF).ru_maxrss * 1024
        report["child_peak_rss_bytes"] = resource.getrusage(resource.RUSAGE_CHILDREN).ru_maxrss * 1024
        exceeded = report["python_peak_rss_bytes"] > 2 * 1024 ** 3
        if exceeded:
            report["status"], report["error"] = "failed", "Python worker exceeded2GiB RSS budget"
        (args.output / "receipt.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
        if exceeded:
            raise ValueError(report["error"])
    print(f"Original native/gather activations: {len(report['cases'])} cases", flush=True)


if __name__ == "__main__":
    main()
