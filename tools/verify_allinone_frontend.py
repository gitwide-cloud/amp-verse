"""Developer-only AIO frontend oracle. No models, inference or owner media.
NumPy frontend adapted from ClubCraft MIT revision9672620d024ff7010e2a043b81b1c49341cdcb12,
export_allin1.py blobc00849c8f19f462fece4ee31c3cd448a81d2b87a.
Copyright (c)2026 The ClubCraft contributors. Full license beside the Rust probe.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess

import numpy as np


def log_filterbank(n_fft=2048, sr=44100, bands=12, fmin=30.0, fmax=17000.0, fref=440.0):
    bin_freqs = np.fft.fftfreq(n_fft, 1.0 / sr)[: n_fft // 2]
    left = np.floor(np.log2(float(fmin) / fref) * bands)
    right = np.ceil(np.log2(float(fmax) / fref) * bands)
    freqs = fref * 2.0 ** (np.arange(left, right) / float(bands))
    freqs = freqs[np.searchsorted(freqs, fmin):]
    freqs = freqs[: np.searchsorted(freqs, fmax, "right")]
    idx = bin_freqs.searchsorted(freqs)
    idx = np.clip(idx, 1, len(bin_freqs) - 1)
    lf = bin_freqs[idx - 1]
    rf = bin_freqs[idx]
    idx -= freqs - lf < rf - freqs
    bins = np.unique(idx)
    fb = np.zeros((len(bin_freqs), len(bins) - 2), dtype=np.float32)
    for b in range(len(bins) - 2):
        start, center, stop = int(bins[b]), int(bins[b + 1]), int(bins[b + 2])
        if stop - start < 2:
            center = start
            stop = start + 1
        data = np.zeros(stop - start)
        data[: center - start] = np.linspace(0, 1, center - start, endpoint=False)
        data[center - start:] = np.linspace(1, 0, stop - center, endpoint=False)
        data /= np.sum(data)
        fb[start:stop, b] = data
    return fb


def spectrogram(mono, n_fft=2048, hop=441):
    n = len(mono)
    frames = int(np.ceil(n / float(hop)))
    win = np.hanning(n_fft).astype(np.float32)
    pad = np.concatenate([np.zeros(n_fft // 2, np.float32), mono.astype(np.float32), np.zeros(n_fft, np.float32)])
    idx = np.arange(frames)[:, None] * hop + np.arange(n_fft)[None, :]
    fr = pad[idx] * win
    mag = np.abs(np.fft.rfft(fr, axis=1))[:, : n_fft // 2].astype(np.float32)
    fb = log_filterbank(n_fft)
    return np.log10(mag @ fb + 1.0).astype(np.float32)



def digest(data):
    return hashlib.sha256(data).hexdigest()


def verify(binary, work, name, samples):
    samples = np.asarray(samples, dtype="<f4")
    raw = samples.tobytes()
    source, target = work / (name + ".f32le"), work / (name + ".features.f32le")
    source.write_bytes(raw)  # work is a new, exclusively created fixture directory
    run = subprocess.run([str(binary), str(source), str(target)], check=True,
                         capture_output=True, text=True, timeout=120)
    metadata = json.loads(run.stdout)
    encoded = target.read_bytes()
    expected = spectrogram(samples)
    actual = np.frombuffer(encoded, dtype="<f4").reshape(expected.shape)
    assert metadata["samples"] == samples.size
    assert metadata["frames"] == expected.shape[0] and metadata["bands"] == 81
    assert metadata["input_sha256"] == digest(raw)
    assert metadata["output_sha256"] == digest(encoded)
    assert source.read_bytes() == raw
    errors = np.abs(actual.astype(np.float64) - expected.astype(np.float64))
    maximum = float(errors.max())
    rmse = float(np.sqrt(np.mean(errors * errors)))
    assert np.isfinite(actual).all()
    assert maximum <= 1e-5 and rmse <= 2e-6, (name, maximum, rmse)
    # Existing output and the source itself must never be replaced.
    for destination in [target, source]:
        rejected = subprocess.run([str(binary), str(source), str(destination)],
                                  capture_output=True, text=True, timeout=120)
        assert rejected.returncode != 0
        assert source.read_bytes() == raw and target.read_bytes() == encoded
    return dict(name=name, samples=int(samples.size), frames=int(expected.shape[0]),
                bands=81, max_abs_error=maximum, rmse=rmse,
                input_sha256=digest(raw), output_sha256=digest(encoded),
                input_unchanged=True, existing_output_preserved=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--work-dir", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    binary = args.binary.resolve(strict=True)
    if args.output.exists() or args.work_dir.exists():
        raise ValueError("Use new fixture and report paths; existing files are protected")
    args.work_dir.mkdir(parents=False, exist_ok=False)
    rate = 44100
    cases = []
    fixtures = [
        ("single-silent-sample", np.zeros(1, np.float32)),
        ("impulse-on-first-center", np.eye(1, 441, 0, dtype=np.float32)[0]),
        ("impulse-after-hop", np.eye(1, 442, 441, dtype=np.float32)[0]),
        ("constant", np.full(2048, 0.25, np.float32)),
        ("seeded-noise-partial-frame", np.random.default_rng(20261208).normal(0, 0.1, 8801)),
    ]
    # Distinct ordered stem fixtures; this is generated audio, not separation.
    for stem, hz in [("bass", 60), ("drums", 137), ("other", 1200), ("vocals", 7000)]:
        time = np.arange(rate + 7, dtype=np.float64) / rate
        fixtures.append(("synthetic-" + stem, 0.2 * np.sin(2 * np.pi * hz * time)))
    # Check real frontend length across the exporter's102.4s attention threshold.
    # This is not inference or evidence that short inputs work with that graph.
    time = np.arange(rate * 103 + 13, dtype=np.float64) / rate
    fixtures.append(("long-centered-boundaries", 0.1 * np.sin(2 * np.pi * 97 * time)))
    for name, samples in fixtures:
        cases.append(verify(binary, args.work_dir, name, samples))
        print("Frontend parity passed:", name, flush=True)
    for name, raw in [("truncated", b"abc"), ("nonfinite", np.array([np.nan], dtype="<f4").tobytes())]:
        source, target = args.work_dir / name, args.work_dir / (name + ".out")
        source.write_bytes(raw)
        rejected = subprocess.run([str(binary), str(source), str(target)],
                                  capture_output=True, text=True, timeout=120)
        assert rejected.returncode != 0 and not target.exists() and source.read_bytes() == raw
    report = dict(schema=1, status="passed", source="generated mono44100Hz only",
                  source_head=os.environ.get("AMP_PROOF_SOURCE_HEAD"),
                  tested_merge=os.environ.get("GITHUB_SHA"),
                  reference_revision="9672620d024ff7010e2a043b81b1c49341cdcb12",
                  reference_file="tools/model-export/export_allin1.py",
                  reference_kind="ClubCraft NumPy frontend; original madmom not executed",
                  numpy_version=np.__version__, binary_sha256=digest(binary.read_bytes()),
                  frames_per_second=100, bins=81, model_run=False,
                  owner_media_touched=False, preparation_written=False, cases=cases)
    with args.output.open("x", encoding="utf-8") as stream:
        json.dump(report, stream, indent=2, allow_nan=False)
        stream.write("\n")


if __name__ == "__main__":
    main()
