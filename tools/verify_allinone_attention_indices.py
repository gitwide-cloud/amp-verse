"""Compare pinned gather window indices with original compiled NATTEN helpers.

Developer-only integer indexing proof, not attention activations or model parity.
"""
import argparse
import hashlib
import importlib.util
import json
from pathlib import Path
import subprocess
import sys

from inspect_allinone_checkpoints import download

NATTEN = "3b54c76185904f3cb59a49fff7bc044e4513d106"
CLUBCRAFT = "9672620d024ff7010e2a043b81b1c49341cdcb12"
SOURCES = (
    ("natten_cpu_commons.h", f"https://raw.githubusercontent.com/SHI-Labs/NATTEN/{NATTEN}/src/natten/csrc/cpu/natten_cpu_commons.h", 11073, "bb4edbc61c095c7cc26cdc174daaa5409dbcd4e8994fe82f955a5245d108f3d1"),
    ("NATTEN-LICENSE", f"https://raw.githubusercontent.com/SHI-Labs/NATTEN/{NATTEN}/LICENSE", 1069, "b52c367031ba8ce93cedcf77a3a22fedd4d2170ddac29f9ac533089d3789c1e9"),
    ("export_allin1.py", f"https://raw.githubusercontent.com/beneaze/ClubCraft/{CLUBCRAFT}/tools/model-export/export_allin1.py", 17590, "046d814f69210e6e5d7dbbe7ba23624d56ab428d2017c15c237b58e5d55c03f7"),
    ("ClubCraft-LICENSE-MIT", f"https://raw.githubusercontent.com/beneaze/ClubCraft/{CLUBCRAFT}/LICENSE-MIT", 1083, "10e9d4aec7a7b5f901c601ebaaa6896d6ee8ac3e7906ef86d925d4675c7b4b94"),
)


def fingerprint(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def parse_native(output, length, kernel, dilation):
    lines = output.splitlines()
    if len(lines) != length:
        raise ValueError("Native index probe returned the wrong number of rows")
    result = []
    for line in lines:
        fields = line.split()
        if len(fields) != 2:
            raise ValueError("Native index probe returned an invalid row")
        start, bias = map(int, fields)
        if not (0 <= start <= length - 1 - (kernel - 1) * dilation and 0 <= bias < kernel):
            raise ValueError("Native index probe returned out-of-range indices")
        result.append([start, bias])
    return result


def compare(reference, starts, biases):
    actual = [list(pair) for pair in zip(starts, biases, strict=True)]
    if len(actual) != len(reference):
        raise ValueError("Gather index count differs")
    for index, (expected, found) in enumerate(zip(reference, actual, strict=True)):
        if expected != found:
            raise ValueError(f"Index {index} differs: native={expected}, gather={found}")


def cases():
    selected = set()
    # Actual kernel5 model layers and doubled attention: powers of two to2048.
    # Just-valid, nondivisible and right-edge lengths exercise original padding rules.
    for dilation in [1, 2, 3, 4, 7, 8, 16, 32, 64, 128, 256, 512, 1024, 2048]:
        for length in [5 * dilation, 5 * dilation + 1, 6 * dilation - 1, 5 * dilation + 17]:
            selected.add((length, 5, dilation))
    for kernel in [3, 7, 9, 11, 13]:
        for dilation in [1, 3]:
            selected.add((kernel * dilation + 1, kernel, dilation))
    return sorted(selected)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--compiler", type=Path, required=True)
    parser.add_argument("--compiler-sha256", required=True)
    args = parser.parse_args()
    if sys.platform != "linux":
        raise ValueError("This developer proof is qualified only for Linux")
    if not args.output.is_absolute() or not args.compiler.is_absolute():
        raise ValueError("Choose absolute developer output/compiler paths")
    args.output.mkdir(parents=True, exist_ok=False)
    report = dict(status="running", scope=__doc__.splitlines()[2],
                  tool_sha256=fingerprint(Path(__file__)), native_source=NATTEN,
                  gather_source=CLUBCRAFT, owner_media_touched=False,
                  reference_sources=[dict(file=n, url=u, bytes=s, sha256=h) for n, u, s, h in SOURCES],
                  model_executed=False, attention_activations_compared=False, cases=[])
    try:
        if not args.compiler.is_file() or fingerprint(args.compiler) != args.compiler_sha256:
            raise ValueError("Explicit native compiler identity differs")
        report["compiler_sha256"] = args.compiler_sha256
        report["compiler_version"] = subprocess.check_output([str(args.compiler), "--version"], text=True, timeout=20)
        for name, url, size, digest in SOURCES:
            download(args.output / name, url, size, digest)
        probe = Path(__file__).with_name("allinone_attention_index_probe.cpp")
        report["probe_source_sha256"] = fingerprint(probe)
        executable = args.output / "native-index-probe"
        command = [str(args.compiler), "-std=c++17", "-O2", "-I", str(args.output), str(probe), "-o", str(executable)]
        try:
            completed = subprocess.run(command, capture_output=True, text=True, timeout=60)
        except subprocess.TimeoutExpired as error:
            captured = (error.stdout or b"") + (error.stderr or b"")
            (args.output / "compile.log").write_bytes(captured)
            raise
        (args.output / "compile.log").write_text(completed.stdout + completed.stderr, encoding="utf-8")
        completed.check_returncode()
        report["native_probe_sha256"] = fingerprint(executable)
        # Import the complete, unmodified, hash-verified exporter. No AST slices,
        # fake modules, patched imports or alternate index implementation.
        spec = importlib.util.spec_from_file_location("verified_allinone_exporter", args.output / "export_allin1.py")
        module = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(module)
        import torch
        import numpy
        if torch.__version__ != "2.6.0+cpu" or numpy.__version__ != "2.1.3":
            raise ValueError("Explicit CPU reference environment differs")
        torch.set_num_threads(2)
        torch.set_num_interop_threads(1)
        report["torch"], report["numpy"] = torch.__version__, numpy.__version__
        for length, kernel, dilation in cases():
            output = subprocess.check_output([str(executable), str(length), str(kernel), str(dilation)], text=True, timeout=10)
            reference = parse_native(output, length, kernel, dilation)
            starts, biases = module._window(length, kernel, dilation)
            compare(reference, starts.tolist(), biases.tolist())
            report["cases"].append(dict(length=length, kernel=kernel, dilation=dilation,
                                        indices_compared=length, exact=True,
                                        native_output_sha256=hashlib.sha256(output.encode()).hexdigest()))
        for name, _, _, digest in SOURCES:
            if fingerprint(args.output / name) != digest:
                raise ValueError("Reference source changed during proof")
        if fingerprint(args.compiler) != args.compiler_sha256:
            raise ValueError("Native compiler changed during proof")
        report["unmodified_reference_sources"] = True
        report["indices_compared"] = sum(c["indices_compared"] for c in report["cases"])
        report["status"] = "passed"
    except Exception as error:
        report["status"], report["error"] = "failed", str(error)
        raise
    finally:
        import resource
        report["peak_rss_bytes"] = resource.getrusage(resource.RUSAGE_SELF).ru_maxrss * 1024
        exceeded = report["peak_rss_bytes"] > 2 * 1024 ** 3
        if exceeded:
            report["status"], report["error"] = "failed", "Index proof exceeded the2GiB observed RSS budget"
        (args.output / "receipt.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
        if exceeded:
            raise ValueError(report["error"])
    print(f"Exact native/gather index parity: {len(report['cases'])} cases", flush=True)


if __name__ == "__main__":
    main()
