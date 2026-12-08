"""Compare the Rust proof against the unmodified original AIO/madmom extractor.

Generated PCM WAVs only. No weights, separation, inference or preparation writes.
"""
import argparse
import importlib.metadata
import importlib.util
import json
import os
import platform
from pathlib import Path
import resource
import subprocess
import urllib.request
import wave

import numpy as np

from verify_allinone_frontend import digest, verify

MADMOM = "27f032e8947204902c675e5e341a3faf5dc86dae"
AIO = "18e78903c0365147a2c5d4e5e57ebf88cb7d800e"
EXTRACTOR_SHA = "14fb203a73e44e2b0a585e5b829b4e2964e5839ea8dd4bd9e4a5fea2c5a23cf9"
STEMS = ["bass", "drums", "other", "vocals"]
RATE = 44100


def git(root, *args):
    return subprocess.check_output(["git", "-C", str(root), *args], text=True).strip()


def require_pristine_source(root):
    # Compare both the index and working tree with the actual pinned commit.
    subprocess.run(["git", "-C", str(root), "diff", "--exit-code", "--no-ext-diff",
                    "--no-textconv", "HEAD", "--"], check=True, capture_output=True, text=True)


def original_extractor(work):
    url = f"https://raw.githubusercontent.com/mir-aidj/all-in-one/{AIO}/src/allin1/spectrogram.py"
    with urllib.request.urlopen(url, timeout=30) as response:
        source = response.read(65537)
    if len(source) > 65536 or digest(source) != EXTRACTOR_SHA:
        raise ValueError("Pinned original extractor bytes differ")
    path = work / "original_spectrogram.py"
    with path.open("xb") as stream:
        stream.write(source)
    spec = importlib.util.spec_from_file_location("amp_original_aio_extractor", path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def write_wav(path, samples):
    with path.open("xb") as stream:
        with wave.open(stream, "wb") as output:
            output.setnchannels(1)
            output.setsampwidth(2)
            output.setframerate(RATE)
            output.writeframes(samples.astype("<i2").tobytes())


def qualify(binary, extractor, work, name, count):
    folder = work / name
    folder.mkdir()
    time = np.arange(count, dtype=np.float64) / RATE
    originals = {}
    signals = []
    for index, (stem, hz) in enumerate(zip(STEMS, [60, 137, 1200, 7000])):
        pcm = np.rint(np.sin(2 * np.pi * hz * time) * 0.35 * 32767).astype("<i2")
        if name == "edge-impulses":
            pcm.fill(0)
            pcm[min(index * 147, count - 1)] = -32768 if index % 2 else 32767
        path = folder / (stem + ".wav")
        write_wav(path, pcm)
        originals[stem] = digest(path.read_bytes())
        # Original madmom scales the integer FFT window by dtype maximum.
        # Compare identical quantized samples; not pre-quantization floats.
        signals.append(pcm.astype(np.float32) / np.float32(np.iinfo(np.int16).max))
    specs = work / (name + "-original-features")
    specs.mkdir()
    paths = extractor.extract_spectrograms([folder], specs, multiprocess=False)
    if len(paths) != 1 or not paths[0].is_file():
        raise ValueError("Original extractor did not produce one fresh tensor")
    original = np.load(paths[0], allow_pickle=False)
    expected_shape = (4, (count + 440) // 441, 81)
    if original.shape != expected_shape or not np.isfinite(original).all():
        raise ValueError(f"Invalid original extractor tensor: {original.shape}")
    results = []
    for index, (stem, samples) in enumerate(zip(STEMS, signals)):
        # Reuse the already qualified Rust/NumPy and file-preservation checks,
        # then compare the same native output to the original four-stem chain.
        result = verify(binary, folder, stem, samples)
        actual = np.fromfile(folder / (stem + ".features.f32le"), dtype="<f4")
        actual = actual.reshape(original[index].shape)
        errors = np.abs(actual.astype(np.float64) - original[index].astype(np.float64))
        maximum = float(errors.max())
        rmse = float(np.sqrt(np.mean(errors * errors)))
        if maximum > 1e-5 or rmse > 2e-6:
            raise ValueError(f"Original frontend mismatch {name}/{stem}: max={maximum}, RMSE={rmse}")
        if digest((folder / (stem + ".wav")).read_bytes()) != originals[stem]:
            raise ValueError("Generated source WAV changed")
        results.append(dict(stem=stem, original_max_abs_error=maximum,
                            original_rmse=rmse, wav_sha256=originals[stem],
                            wav_unchanged=True, rust_numpy=result))
    return dict(name=name, samples=count, shape=list(original.shape), stems=results)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--madmom-source", type=Path, required=True)
    parser.add_argument("--work-dir", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    binary = args.binary.resolve(strict=True)
    source = args.madmom_source.resolve(strict=True)
    if args.output.exists() or args.work_dir.exists():
        raise ValueError("Use new fixture and report paths")
    if git(source, "rev-parse", "HEAD") != MADMOM:
        raise ValueError("Original madmom checkout revision differs")
    require_pristine_source(source)
    models = source / "madmom" / "models"
    if not models.is_dir() or any(path.is_file() for path in models.rglob("*")):
        raise ValueError("Require the untouched, uninitialized model namespace with no payloads")
    if importlib.util.find_spec("pyfftw") is not None:
        raise ValueError("This reference run requires the documented SciPy FFT path")
    import madmom
    import_path = Path(madmom.__file__).resolve()
    model_paths = [Path(path).resolve() for path in madmom.models.__path__]
    if import_path.parent != source / "madmom":
        raise ValueError("Installed madmom did not resolve to the pinned editable source")
    if model_paths != [models.resolve()]:
        raise ValueError("Original model namespace resolves outside its pinned source")
    args.work_dir.mkdir(parents=False, exist_ok=False)
    extractor = original_extractor(args.work_dir)
    cases = []
    for name, count in [("edge-impulses", 443), ("partial-second", RATE + 7),
                        ("long-103-seconds", RATE * 103 + 13)]:
        cases.append(qualify(binary, extractor, args.work_dir, name, count))
        print("Original extractor parity passed:", name, flush=True)
    require_pristine_source(source)
    if any(path.is_file() for path in models.rglob("*")):
        raise ValueError("Unrelated model payload appeared during frontend qualification")
    report = dict(schema=1, status="passed", source_head=os.environ.get("AMP_PROOF_SOURCE_HEAD"),
                  tested_merge=os.environ.get("GITHUB_SHA"), madmom_source=MADMOM,
                  aio_source=AIO, original_extractor_sha256=EXTRACTOR_SHA,
                  binary_sha256=digest(binary.read_bytes()), fft_path="scipy.fftpack; pyfftw absent",
                  madmom_import_path=str(import_path),
                  model_namespace_paths=[str(path) for path in model_paths],
                  python_version=platform.python_version(),
                  python_build_compiler=platform.python_compiler(),
                  sample_contract="Generated mono44100Hz PCM16 normalized by dtype maximum",
                  stem_order=STEMS, cases=cases,
                  versions={name: importlib.metadata.version(name) for name in
                            ["numpy", "scipy", "Cython", "mido", "tqdm", "madmom",
                             "setuptools", "wheel", "packaging", "pytest-runner"]},
                  peak_rss_kib=resource.getrusage(resource.RUSAGE_SELF).ru_maxrss,
                  model_payloads_present=False, inference_run=False,
                  owner_media_touched=False, preparation_written=False)
    with args.output.open("x", encoding="utf-8") as stream:
        json.dump(report, stream, indent=2, allow_nan=False)
        stream.write("\n")


if __name__ == "__main__":
    main()
