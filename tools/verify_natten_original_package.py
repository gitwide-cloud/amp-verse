"""Developer-only original NATTEN package/build gate; no model or owner media."""
import argparse
import importlib.util
import json
import math
import os
from pathlib import Path, PurePosixPath
import subprocess
import sys
import tarfile

from inspect_allinone_checkpoints import download
from verify_allinone_attention_indices import NATTEN, SOURCES, fingerprint
from verify_allinone_native_activations import ATOL, RTOL, compare

TOP = "NATTEN-" + NATTEN
ARCHIVE_BYTES = 2613385
ARCHIVE_SHA256 = "04f37b8a0f6fc9e330bc47f9d3608c807dfa95a8052058211e45dafe59ad28cd"
SETUP_SHA256 = "02c27a8a6954636a0e23746dcb114951de3f52ea8f439de928d80c563c1f48eb"


def validate_members(members, *, expected_top=TOP):
    if (not expected_top or expected_top in (".", "..") or ":" in expected_top
            or "\\" in expected_top or PurePosixPath(expected_top).parts != (expected_top,)):
        raise ValueError("Choose one explicit source archive root name")
    if not 1 <= len(members) <= 512 or sum(m.size for m in members) > 16 * 1024 ** 2:
        raise ValueError("Original source archive exceeds inventory bounds")
    names = set()
    for member in members:
        path = PurePosixPath(member.name)
        if (path.is_absolute() or not path.parts or path.parts[0] != expected_top
                or ".." in path.parts or ":" in member.name or "\\" in member.name
                or path.as_posix() != member.name.rstrip("/")
                or (len(path.parts) == 1 and not member.isdir())
                or not (member.isfile() or member.isdir())
                or path.as_posix() in names or member.size < 0):
            raise ValueError("Unexpected original source archive member")
        names.add(path.as_posix())


def extract(archive, destination, *, expected_top=TOP):
    destination.mkdir()
    hashes = {}
    with tarfile.open(archive) as source:
        members = source.getmembers()
        validate_members(members, expected_top=expected_top)
        for member in members:
            target = destination.joinpath(*PurePosixPath(member.name).parts)
            if member.isdir():
                target.mkdir(parents=True, exist_ok=True)
            else:
                target.parent.mkdir(parents=True, exist_ok=True)
                with source.extractfile(member) as incoming, target.open("xb") as output:
                    output.write(incoming.read())
                hashes[member.name] = fingerprint(target)
    return destination / expected_top, hashes


def cases():
    return [("1d", (1, 2, length, 12), dilation)
            for length, dilation in ((6, 1), (41, 8), (10241, 2048))] + [
                ("2d", (1, 2, 5, 6, 12), 1),
                ("2d", (1, 2, 5, 17, 12), 1),
                ("2d", (1, 2, 10, 11, 12), 2)]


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
                  references=[], cases=[])
    try:
        if not args.compiler.is_file() or fingerprint(args.compiler) != args.compiler_sha256:
            raise ValueError("Explicit compiler identity differs")
        report["compiler_sha256"] = args.compiler_sha256
        comparison = Path(__file__).with_name("verify_allinone_native_activations.py")
        report["comparison_tool_sha256"] = fingerprint(comparison)
        report["compiler_version"] = subprocess.check_output([str(args.compiler), "--version"], text=True, timeout=20)
        archive = args.output / "original-natten.tar.gz"
        url = f"https://codeload.github.com/SHI-Labs/NATTEN/tar.gz/{NATTEN}"
        report["original_source"] = dict(url=url, revision=NATTEN, bytes=ARCHIVE_BYTES, sha256=ARCHIVE_SHA256)
        download(archive, url, ARCHIVE_BYTES, ARCHIVE_SHA256)
        source, inputs = extract(archive, args.output / "original")
        if fingerprint(source / "setup.py") != SETUP_SHA256:
            raise ValueError("Original setup.py identity differs")
        report["original_input_hashes"] = inputs
        references = [r for r in SOURCES if r[0] in ("export_allin1.py", "ClubCraft-LICENSE-MIT")]
        for name, url, size, digest in references:
            download(args.output / name, url, size, digest)
            report["references"].append(dict(file=name, url=url, bytes=size, sha256=digest))
        import torch
        import numpy
        if torch.__version__ != "2.6.0+cpu" or numpy.__version__ != "2.1.3":
            raise ValueError("Explicit CPU reference environment differs")
        torch.set_num_threads(2)
        torch.set_num_interop_threads(1)
        report["torch"], report["numpy"] = torch.__version__, numpy.__version__
        environment = dict(os.environ, CXX=str(args.compiler), MAX_JOBS="1", FORCE_CUDA="0")
        command = [sys.executable, "-B", "setup.py", "build_ext", "--inplace",
                   "--build-temp", str(args.output / "build-temp")]
        report["build_command"] = command
        with (args.output / "compile.log").open("x", encoding="utf-8") as log:
            subprocess.run(command, cwd=source, env=environment, stdout=log,
                           stderr=subprocess.STDOUT, check=True, timeout=840)
        build_log = (args.output / "compile.log").read_text(encoding="utf-8")
        for marker in (str(args.compiler), "-DAVX_INT=1", "-DTORCH_113=1", "-O3"):
            if marker not in build_log:
                raise ValueError("Original build did not evidence expected compiler/flags: " + marker)
        report["original_build_flags_verified"] = True
        sys.path.insert(0, str(source / "src"))
        import natten
        from natten import _C, functional
        if (Path(natten.__file__).resolve() != (source / "src/natten/__init__.py").resolve()
                or Path(_C.__file__).resolve().parent != (source / "src/natten").resolve()
                or natten.__version__ != "0.14.6"):
            raise ValueError("Imported NATTEN is not the complete newly built original package")
        report["extension_sha256"] = fingerprint(Path(_C.__file__))
        report["natten"] = natten.__version__
        spec = importlib.util.spec_from_file_location("verified_allinone_exporter", args.output / "export_allin1.py")
        module = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(module)
        generator = torch.Generator(device="cpu").manual_seed(431)
        with torch.inference_mode():
            for kind, shape, dilation in cases():
                q, k, v = [torch.randn(shape, generator=generator) for _ in range(3)]
                q = (q / math.sqrt(shape[-1])).contiguous()
                bias = torch.randn((2, 9) if kind == "1d" else (2, 9, 9), generator=generator)
                if kind == "1d":
                    attention = functional.natten1dqkrpb(q, k, bias, 5, dilation).softmax(-1)
                    reference = functional.natten1dav(attention, v, 5, dilation)
                    gathered = module.na1d(q, k, v, bias, 5, dilation)
                else:
                    attention = functional.natten2dqkrpb(q, k, bias, 5, dilation).softmax(-1)
                    reference = functional.natten2dav(attention, v, 5, dilation)
                    gathered = module.na2d(q, k, v, bias, 5, dilation)
                report["cases"].append(dict(kind=kind, shape=shape, dilation=dilation,
                                           **compare(torch, reference, gathered)))
        for name, digest in inputs.items():
            if fingerprint(args.output / "original" / name) != digest:
                raise ValueError("Original package input changed: " + name)
        for name, _, _, digest in references:
            if fingerprint(args.output / name) != digest:
                raise ValueError("Gather reference changed")
        if fingerprint(args.compiler) != args.compiler_sha256 or fingerprint(archive) != ARCHIVE_SHA256:
            raise ValueError("Compiler/source archive changed")
        if fingerprint(comparison) != report["comparison_tool_sha256"]:
            raise ValueError("Comparison helper changed")
        report["unmodified_original_package"] = True
        report["status"] = "passed"
    except Exception as error:
        report["status"], report["error"] = "failed", str(error)
        raise
    finally:
        import resource
        report["python_peak_rss_bytes"] = resource.getrusage(resource.RUSAGE_SELF).ru_maxrss * 1024
        report["child_peak_rss_bytes"] = resource.getrusage(resource.RUSAGE_CHILDREN).ru_maxrss * 1024
        report["child_peak_rss_scope"] = "Reaped descendant accounting; may omit a live compiler on interruption"
        exceeded = report["python_peak_rss_bytes"] > 2 * 1024 ** 3
        if exceeded:
            report["status"], report["error"] = "failed", "Python worker exceeded2GiB RSS budget"
        (args.output / "receipt.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
        if exceeded:
            raise ValueError(report["error"])
    print(f"Complete original NATTEN package parity: {len(report['cases'])} cases", flush=True)


if __name__ == "__main__":
    main()
