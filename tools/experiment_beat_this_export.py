#!/usr/bin/env python3
"""Explicit developer-only Beat This -> ONNX feasibility experiment.

No network access, model installation, audio-file reads or production changes.
The caller provisions the pinned upstream source, checkpoint and Python tools.
"""
import argparse
import hashlib
import inspect
import json
from pathlib import Path
import subprocess
import sys
import time
import traceback

SOURCE = "b95c8ab0c58c2d9fcfd40508ae8dffbc05ac4f5c"
CHECKPOINT_SHA256 = "8c328b45f59d8dd3dff219253ff6a8d6482be57d0133a29140e2febbf8eb8331"
CHECKPOINT_BYTES = 81058141


def fingerprint(path):
    digest = hashlib.sha256()
    with path.open("rb") as source:
        while block := source.read(1024 * 1024):
            digest.update(block)
    return digest.hexdigest()


def verify_checkpoint(path):
    if path.stat().st_size != CHECKPOINT_BYTES or fingerprint(path) != CHECKPOINT_SHA256:
        raise ValueError("Checkpoint is not the verified upstream final0 artifact")


def verify_source(path):
    def git(*args):
        return subprocess.check_output(["git", "-C", str(path), *args], text=True, timeout=10).strip()
    if git("rev-parse", "HEAD") != SOURCE or git("status", "--porcelain"):
        raise ValueError("Experiment requires a clean checkout of the pinned Beat This source")



def generated_decode_cases(output, frontend, torch, torchaudio, np, soxr):
    """Generated decode/downmix/HQ-resample chain, explicit tools and no fallback."""
    import wave
    fixtures = {}
    t = np.arange(22050 * 8 + 17, dtype=np.float64) / 22050
    rhythm = .5 * np.sin(2 * np.pi * 83 * t) * np.exp(-25 * np.remainder(t, .5))
    for channels, label in ((1, "mono"), (2, "stereo")):
        left = (rhythm * 32767).astype("<i2")
        left[:5] = [-32768, -1, 0, 1, 32767]
        pcm = left[:, None] if channels == 1 else np.stack((left, np.roll(left, 37) // 2), axis=1)
        pcm[10:523] = 0
        if channels == 2:
            pcm[523:1037, 1] = -pcm[523:1037, 0]
            pcm[1037:1551, 1] = pcm[1037:1551, 0]
            pcm[1551:1555] = [[32767,0],[0,-32768],[-32768,0],[0,32767]]
        name = f"generated-pcm16-{label}"
        path = output / f"{name}.wav"
        with wave.open(str(path), "wb") as target:
            target.setnchannels(channels)
            target.setsampwidth(2)
            target.setframerate(22050)
            target.writeframes(pcm.astype("<i2").tobytes())
        decoded, rate = torchaudio.load(str(path), channels_first=False, backend="ffmpeg")
        expected = pcm.astype(np.float32) / 32768
        if rate != 22050 or not np.array_equal(decoded.numpy(), expected):
            raise ValueError("Pinned TorchAudio PCM16 decode changed")
        mean = decoded.numpy().astype(np.float64).mean(axis=1)
        mono = mean.astype(np.float32)
        decoded_path = output / f"{name}.decoded.f32"
        mean_path = output / f"{name}.mean.f64"
        decoded_path.write_bytes(decoded.numpy().astype("<f4").tobytes())
        mean_path.write_bytes(mean.astype("<f8").tobytes())
        tensor = torch.from_numpy(mono)
        with torch.inference_mode():
            mel = frontend(tensor).unsqueeze(0)
        fixtures[name] = (mel, mono, path, rate, len(mean))
    def mp3_oracle(name, source, source_rate, bitrate):
        path = output / f"{name}.mp3"
        subprocess.run(["/usr/bin/ffmpeg", "-nostdin", "-hide_banner", "-loglevel", "error",
            "-i", str(source), "-map_metadata", "-1", "-c:a", "libmp3lame", "-b:a", bitrate, str(path)], check=True, timeout=20)
        decoded, rate = torchaudio.load(str(path), channels_first=False, backend="ffmpeg")
        if rate != source_rate or decoded.shape[1] != 2:
            raise ValueError("Generated MP3 source rate/channel identity changed")
        mean = decoded.numpy().astype(np.float64).mean(axis=1)
        (output / f"{name}.decoded.f32").write_bytes(decoded.numpy().astype("<f4").tobytes())
        (output / f"{name}.mean.f64").write_bytes(mean.astype("<f8").tobytes())
        if rate != 22050:
            resampled = soxr.resample(mean, rate, 22050)
            (output / f"{name}.resampled.f64").write_bytes(resampled.astype("<f8").tobytes())
        else:
            resampled = mean
        mono = resampled.astype(np.float32)
        with torch.inference_mode():
            mel = frontend(torch.from_numpy(mono)).unsqueeze(0)
        fixtures[name] = (mel, mono, path, rate, len(mean))

    mp3_oracle("generated-mp3-stereo", output / "generated-pcm16-stereo.wav", 22050, "128k")
    for source_rate in (44100, 48000):
        name = f"generated-mp3-stereo-{source_rate}"
        time_axis = np.arange(source_rate * 8 + 17, dtype=np.float64) / source_rate
        drive = .45 * np.sin(2 * np.pi * 83 * time_axis) * np.exp(-25 * np.remainder(time_axis, .5))
        drive += .04 * np.sin(2 * np.pi * 7800 * time_axis) * np.exp(-70 * np.remainder(time_axis, .25))
        pcm = np.stack((drive, np.roll(drive, 37) * .5), axis=1)
        pcm[10:523] = 0
        pcm[523:1037, 1] = -pcm[523:1037, 0]
        source = output / f"{name}.source.wav"
        with wave.open(str(source), "wb") as target:
            target.setnchannels(2)
            target.setsampwidth(2)
            target.setframerate(source_rate)
            target.writeframes((pcm * 32767).astype("<i2").tobytes())
        mp3_oracle(name, source, source_rate, "192k")
    return fixtures



def native_decoder_identity():
    """Constrain this proof to the same observed default codec-library build."""
    prefixes = ("libavcodec", "libavformat", "libavutil", "libswresample", "libavfilter", "libswscale", "libavdevice")
    loaded = set()
    for line in Path("/proc/self/maps").read_text().splitlines():
        fields = line.split(maxsplit=5)
        if len(fields) == 6 and fields[5].startswith("/"):
            path = Path(fields[5])
            if path.name.startswith(prefixes):
                loaded.add(path.resolve())
    linked = set()
    for line in subprocess.check_output(["ldd", "/usr/bin/ffmpeg"], text=True, timeout=10).splitlines():
        if " => " in line:
            target = line.split(" => ", 1)[1].split(" (", 1)[0].strip()
            if target.startswith("/") and Path(target).name.startswith(prefixes):
                linked.add(Path(target).resolve())
    for prefix in ("libavcodec", "libavformat", "libavutil"):
        torch_paths = {p for p in loaded if p.name.startswith(prefix + ".so")}
        cli_paths = {p for p in linked if p.name.startswith(prefix + ".so")}
        if len(torch_paths) != 1 or torch_paths != cli_paths:
            raise ValueError("TorchAudio and CLI must use the same observed default codec build")
    libraries = []
    for path in sorted(loaded | linked):
        package = subprocess.check_output(["dpkg-query", "-S", str(path)], text=True, timeout=10).strip()
        owner = package.rsplit(": ", 1)[0]
        version = subprocess.check_output(["dpkg-query", "-W", "-f=${Package} ${Version} ${Architecture}", owner], text=True, timeout=10).strip()
        libraries.append({"path": str(path), "sha256": fingerprint(path), "package": package, "package_version": version,
                          "torchaudio_loaded": path in loaded, "ffmpeg_linked": path in linked})
    return {"scope": "Observed default decoders of these same recorded codec libraries only; not generic cross-build codec parity",
            "libraries": libraries}


def experiment(source, checkpoint, output, resample_abi, swr_experiment=False):
    verify_source(source)
    verify_checkpoint(checkpoint)
    if sys.platform != "linux":
        raise ValueError("This developer experiment currently requires Linux CPU tools")
    import resource
    sys.path.insert(0, str(source))
    import copy
    import numpy as np
    import onnx
    import onnxruntime as ort
    import torch
    import torchaudio
    import soxr
    from beat_this_resample_oracles import generate as generate_resample_oracles
    from torchaudio.utils import ffmpeg_utils
    from beat_this.model.beat_tracker import BeatThis
    from beat_this.model.postprocessor import Postprocessor
    from beat_this.preprocessing import LogMelSpect
    from beat_this.inference import split_piece, aggregate_prediction

    torch.set_num_threads(2)
    torch.set_num_interop_threads(1)
    torch.manual_seed(20261207)
    saved = torch.load(checkpoint, map_location="cpu", weights_only=True)
    parameters = inspect.signature(BeatThis).parameters
    arguments = {key: value for key, value in saved["hyper_parameters"].items() if key in parameters}
    reference = BeatThis(**arguments).cpu().eval()
    reference.load_state_dict({key.removeprefix("model."): value for key, value in saved["state_dict"].items()}, strict=True)
    exported = copy.deepcopy(reference)
    caches = 0
    for module in exported.modules():
        if hasattr(module, "cache_if_possible"):
            module.cache_if_possible = False
            caches += 1
    if not caches:
        raise ValueError("Pinned rotary cache control is missing; do not guess an exporter workaround")

    class Heads(torch.nn.Module):
        def __init__(self, model):
            super().__init__()
            self.model = model

        def forward(self, mel):
            result = self.model(mel)
            return result["beat"], result["downbeat"]

    wrapper = Heads(exported).eval()
    model_path = output / "beat-this-final0-experiment.onnx"
    sample = torch.rand(1, 300, 128) * 8
    started = time.monotonic()
    with torch.inference_mode():
        torch.onnx.export(wrapper, (sample,), str(model_path), opset_version=17,
                          dynamo=False, input_names=["log_mel"], output_names=["beat", "downbeat"],
                          dynamic_axes={"log_mel": {1: "frames"}, "beat": {1: "frames"}, "downbeat": {1: "frames"}})
    onnx.checker.check_model(str(model_path), full_check=True)
    options = ort.SessionOptions()
    options.intra_op_num_threads = 2
    options.inter_op_num_threads = 1
    session = ort.InferenceSession(str(model_path), sess_options=options, providers=["CPUExecutionProvider"])
    if session.get_providers() != ["CPUExecutionProvider"]:
        raise ValueError("Unexpected inference provider")
    post = Postprocessor(type="minimal", fps=50)
    cases = []
    rust_cases = []
    tensors = [(f"seeded-log-mel-{frames}", torch.rand(1, frames, 128) * 8)
               for frames in (128, 300, 511, 1500)]
    # A generated rhythmic signal checks the upstream frontend contract too.
    # It is not an annotated real-song or musical-accuracy fixture.
    t = torch.arange(22050 * 8, dtype=torch.float32) / 22050
    signal = .3 * torch.sin(2 * torch.pi * 80 * t) * torch.exp(-30 * torch.remainder(t, .5))
    signal += .05 * torch.sin(2 * torch.pi * 8000 * t) * torch.exp(-80 * torch.remainder(t, .25))
    frontend = LogMelSpect(device="cpu").eval()
    with torch.inference_mode():
        tensors.append(("synthetic-audio-upstream-frontend", frontend(signal).unsqueeze(0)))
    encoded_cases = generated_decode_cases(output, frontend, torch, torchaudio, np, soxr)
    tensors.extend((name, data[0]) for name, data in encoded_cases.items())
    for name, mel in tensors:
        case_started = time.monotonic()
        with torch.inference_mode():
            result = reference(mel)
            expected = [result["beat"], result["downbeat"]]
        actual = session.run(["beat", "downbeat"], {"log_mel": mel.numpy()})
        differences = []
        for old, new in zip(expected, actual):
            old = old.numpy()
            if old.shape != new.shape or not np.isfinite(new).all():
                raise ValueError(f"{name}: output shape or finite-value parity failed")
            error = float(np.max(np.abs(old - new)))
            differences.append(error)
            if not np.allclose(old, new, atol=.001, rtol=.0001):
                raise ValueError(f"{name}: logits differ beyond tolerance; maximum absolute error {error}")
        reference_events = post(*expected)
        exported_events = post(*(torch.from_numpy(value) for value in actual))
        event_counts = []
        event_errors_ms = []
        for old, new in zip(reference_events, exported_events):
            old, new = old[0], new[0]
            if len(old) != len(new) or len(old) and float(np.max(np.abs(old - new))) > .01:
                raise ValueError(f"{name}: postprocessed event timing differs by more than 10 ms")
            event_counts.append(len(old))
            event_errors_ms.append(float(np.max(np.abs(old - new))) * 1000 if len(old) else 0.0)
        files = {}
        for kind, array in [("input", mel.numpy()), ("beat", expected[0].numpy()), ("downbeat", expected[1].numpy())]:
            path = output / f"{name}.{kind}.f32"
            path.write_bytes(array.astype("<f4").tobytes(order="C"))
            files[kind] = {"file": path.name, "sha256": fingerprint(path)}
        for kind, events in zip(("beat_events", "downbeat_events"), reference_events):
            path = output / f"{name}.{kind}.f64"
            path.write_bytes(events[0].astype("<f8").tobytes(order="C"))
            files[kind] = {"file": path.name, "sha256": fingerprint(path)}
        rust_case = {"name": name, "frames": int(mel.shape[1]), "files": files,
                     "event_counts": event_counts}
        if name == "synthetic-audio-upstream-frontend":
            wave_path = output / "generated-audio.pcm.f32"
            wave_path.write_bytes(signal.numpy().astype("<f4").tobytes(order="C"))
            rust_case["waveform"] = {"file": wave_path.name, "sha256": fingerprint(wave_path),
                                     "samples": len(signal), "sample_rate": 22050}
        if name in encoded_cases:
            _, mono, encoded_path, source_rate, source_samples = encoded_cases[name]
            mono_path = output / f"{name}.mono.f32"
            mono_path.write_bytes(mono.astype("<f4").tobytes())
            rust_case["waveform"] = {"file": mono_path.name, "sha256": fingerprint(mono_path),
                "samples": len(mono), "sample_rate": 22050,
                ("mp3" if encoded_path.suffix == ".mp3" else "wav"): {"file": encoded_path.name, "sha256": fingerprint(encoded_path), "bytes": encoded_path.stat().st_size,
                    "channels": 1 if name.endswith("-mono") else 2, "sample_rate": source_rate, "samples": source_samples,
                    "decoded": {"file": f"{name}.decoded.f32", "sha256": fingerprint(output / f"{name}.decoded.f32")},
                    "mean": {"file": f"{name}.mean.f64", "sha256": fingerprint(output / f"{name}.mean.f64")}}}
            if source_rate != 22050:
                rust_case["waveform"]["mp3"]["resampled"] = {"file": f"{name}.resampled.f64", "sha256": fingerprint(output / f"{name}.resampled.f64")}
        rust_cases.append(rust_case)
        cases.append({"name": name, "frames": int(mel.shape[1]), "max_abs_logit_error": differences,
                      "beat_events": event_counts[0], "downbeat_events": event_counts[1],
                      "max_event_time_error_ms": event_errors_ms,
                      "seconds": time.monotonic() - case_started})
    resample_cases, resample_identity = generate_resample_oracles(
        output, np, soxr, resample_abi["native_library_path"], resample_abi["native_library_sha256"]
    )
    event_cases = []
    specifications = [
        ("strict-zero", 8, [], []),
        ("single-frame", 1, [(0, 1.)], [(0, 1.)]),
        ("edge-pool", 20, [(0, 1.), (3, 2.), (19, 3.)], []),
        ("plateau", 10, [(i, 1.) for i in range(4)], []),
        ("nearest-tie", 8, [(0, 1.), (2, 1.)], [(1, 1.)]),
        ("duplicate-snap", 20, [(10, 1.)], [(4, 1.), (15, 1.)]),
        ("no-beats", 20, [], [(4, 1.), (15, 1.)]),
        ("far-snap", 64, [(0, 1.)], [(63, 1.)]),
    ]
    for name, frames, beat_peaks, downbeat_peaks in specifications:
        heads = [torch.full((1, frames), -1., dtype=torch.float32) for _ in range(2)]
        if name == "strict-zero":
            heads = [torch.zeros((1, frames), dtype=torch.float32) for _ in range(2)]
        for head, peaks in zip(heads, (beat_peaks, downbeat_peaks)):
            for index, value in peaks:
                head[0, index] = value
        expected_events = post(*heads)
        files = {}
        for kind, values, dtype in [("beat", heads[0].numpy(), "<f4"),
                                    ("downbeat", heads[1].numpy(), "<f4"),
                                    ("beat_events", expected_events[0][0], "<f8"),
                                    ("downbeat_events", expected_events[1][0], "<f8")]:
            path = output / f"event-{name}.{kind}.bin"
            path.write_bytes(values.astype(dtype).tobytes(order="C"))
            files[kind] = {"file": path.name, "sha256": fingerprint(path)}
        event_cases.append({"name": name, "frames": frames, "files": files,
                            "event_counts": [len(values[0]) for values in expected_events]})
    # Whole-piece oracles call the actual pinned helpers, including their
    # surprising 1488-frame threshold and keep-first final overlap behavior.
    def store_chunk_values(prefix, kind, values, dtype="<f4"):
        path = output / f"{prefix}.{kind}.bin"
        path.write_bytes(np.asarray(values, dtype=dtype).tobytes(order="C"))
        return {"file": path.name, "sha256": fingerprint(path)}

    chunk_cases = []
    for frames, kind in [(n, "helper") for n in (1, 1487, 1488, 1489, 1500, 2976, 2977, 6001)] + [(3001, "model"), (3001, "waveform")]:
        use_model, use_waveform = kind != "helper", kind == "waveform"
        name = f"{kind}-whole-{frames}"
        whole_signal = None
        spect = torch.rand(frames, 128) * 8 if use_model else (torch.arange(frames, dtype=torch.float32) + 1).unsqueeze(1).repeat(1, 128)
        if use_waveform:
            # Non-hop-aligned endpoint and transients around model seams verify
            # full-waveform STFT centering, not independently padded audio chunks.
            time_axis = torch.arange(22050 * 60 + 293, dtype=torch.float32) / 22050
            whole_signal = .25 * torch.sin(2 * torch.pi * 75 * time_axis) * torch.exp(-24 * torch.remainder(time_axis, .5))
            whole_signal += .06 * torch.sin(2 * torch.pi * 7100 * time_axis) * torch.exp(-65 * torch.remainder(time_axis, .25))
            for at in (0, 1488 * 441 - 1, 1488 * 441, 2976 * 441, len(whole_signal) - 1):
                whole_signal[at] += .35
            with torch.inference_mode():
                spect = frontend(whole_signal)
            if tuple(spect.shape) != (frames, 128):
                raise ValueError("Whole-waveform oracle frame shape changed")
        pieces, starts = split_piece(spect, 1500, border_size=6, avoid_short_end=True)
        predictions, descriptors = [], []
        for index, (piece, start) in enumerate(zip(pieces, starts)):
            start, length = int(start), int(piece.shape[0])
            with torch.inference_mode():
                if use_model:
                    output_heads = reference(piece.unsqueeze(0))
                    prediction = {head: output_heads[head][0] for head in ("beat", "downbeat")}
                else:
                    local = torch.arange(length, dtype=torch.float32)
                    beat = 10000 * (index + 1) + local
                    downbeat = -20000 * (index + 1) - 2 * local
                    # Context-dependent negative baselines still prove overlap
                    # precedence while seam peaks exercise global event decoding.
                    seam_patterns = {
                        1489: ([(1487, 1.), (1488, 1.)], [(1486, 3.), (1488, 3.)]),
                        2976: ([(n, 1.) for n in range(1486, 1490)], [(1485, 2.), (1490, 2.)]),
                        2977: ([(1487, 1.), (1491, 2.)], [(1489, 1.)]),
                        6001: ([], [(1488, 2.), (2976, 3.)]),
                    }
                    if frames in seam_patterns:
                        beat.fill_(-100. * (index + 1))
                        downbeat.fill_(-200. * (index + 1))
                        global_frames = local + start
                        for head, peaks in zip((beat, downbeat), seam_patterns[frames]):
                            for position, value in peaks:
                                head[global_frames == position] = value
                    beat[:6] = beat[-6:] = 900000
                    downbeat[:6] = downbeat[-6:] = 800000
                    prediction = {"beat": beat, "downbeat": downbeat}
            prefix = f"chunk-{name}-{index}"
            files = {"input": store_chunk_values(prefix, "input", piece.numpy())}
            files.update({head: store_chunk_values(prefix, head, prediction[head].numpy()) for head in ("beat", "downbeat")})
            descriptors.append({"start": start, "input_start": max(start, 0), "input_end": min(start + 1500, frames),
                "pad_left": max(0, -start), "pad_right": max(0, min(6, start + 1500 - frames)),
                "chunk_frames": length, "dest_start": start + 6, "dest_end": min(frames, start + 1494), "files": files})
            predictions.append(prediction)
        merged = aggregate_prediction(predictions, starts, frames, 1500, 6, "keep_first", spect.device)
        expected_events = post(*(head.unsqueeze(0) for head in merged))
        files = {"input": store_chunk_values(name, "input", spect.numpy())}
        files.update({head: store_chunk_values(name, head, values.numpy()) for head, values in zip(("beat", "downbeat"), merged)})
        files.update({head: store_chunk_values(name, head, values[0], "<f8") for head, values in zip(("beat_events", "downbeat_events"), expected_events)})
        chunk_cases.append({"name": name, "frames": frames, "model": use_model, "chunks": descriptors, "files": files,
            "event_counts": [len(values[0]) for values in expected_events]})
        if whole_signal is not None:
            pcm = store_chunk_values(name, "pcm", whole_signal.numpy())
            chunk_cases[-1]["waveform"] = {**pcm, "samples": len(whole_signal), "sample_rate": 22050}
    if swr_experiment:
        from beat_this_swr_experiment import generate as generate_swr_experiment
        generate_swr_experiment(output, resample_cases, encoded_cases, reference, session,
                                frontend, torch, np, soxr, split_piece, aggregate_prediction, post)
    from beat_this_worker_oracles import generate as generate_worker_oracles
    generate_worker_oracles(output, encoded_cases, reference, torch, split_piece,
                            aggregate_prediction, post, fingerprint(model_path), CHECKPOINT_SHA256, frontend, torchaudio, np, soxr)
    (output / "rust-fixtures.json").write_text(json.dumps({"version": 9, "model_sha256": fingerprint(model_path),
        "checkpoint_sha256": CHECKPOINT_SHA256, "cases": rust_cases,
        "event_cases": event_cases, "chunk_cases": chunk_cases,
        "resample_cases": resample_cases, "resample_abi": resample_abi, "resample_oracle": resample_identity,
        "resample_library_sha256": resample_identity["native_sha256"]}, indent=2) + "\n", encoding="utf-8")
    return {"status": "passed", "scope": "synthetic fixed-batch dynamic-frame export parity only",
            "source_commit": SOURCE, "checkpoint_sha256": CHECKPOINT_SHA256,
            "checkpoint_bytes": CHECKPOINT_BYTES, "onnx_sha256": fingerprint(model_path),
            "onnx_bytes": model_path.stat().st_size, "torch": torch.__version__,
            "torchaudio": torchaudio.__version__, "onnx": onnx.__version__, "onnxruntime": ort.__version__,
            "resample_identity": resample_identity, "resample_abi": resample_abi,
            "native_decoder_identity": native_decoder_identity(),
            "ffmpeg_cli_version": subprocess.check_output(["/usr/bin/ffmpeg", "-version"], text=True, timeout=10),
            "ffmpeg_cli_buildconf": subprocess.check_output(["/usr/bin/ffmpeg", "-buildconf"], text=True, stderr=subprocess.STDOUT, timeout=10),
            "ffmpeg_cli_sha256": fingerprint(Path("/usr/bin/ffmpeg")),
            "wav_backend": "torchaudio.ffmpeg", "ffmpeg_libraries": ffmpeg_utils.get_versions(), "wav_decoder": "independent bounded Rust PCM16/IEEE float32 RIFF reader", "mp3_decoder": "explicit external FFmpeg, same recorded default codec build",
            "adversarial_event_oracles": len(event_cases), "whole_piece_chunk_oracles": len(chunk_cases),
            "swr_experiment_requested": swr_experiment, "export_rotary_cache_disabled": True, "reference_rotary_cache_unchanged": True,
            "export_and_comparison_seconds": time.monotonic() - started,
            "process_peak_rss_bytes": resource.getrusage(resource.RUSAGE_SELF).ru_maxrss * 1024,
            "cases": cases,
            "open": ["real-song preprocessing/chunk/postprocessor parity", "Rust ORT integration",
                     "10–20 hand-annotated tracks and tempo-drift accuracy", "model-pack licensing and distribution"]}


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--source", type=Path, required=True)
    parser.add_argument("--checkpoint", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True, help="Must be a new directory")
    parser.add_argument("--resample-abi", type=Path, required=True, help="Native C header ABI probe JSON")
    parser.add_argument("--swr-experiment", action="store_true", help="Explicitly evaluate the disqualified SWR variant; failure is retained and exits nonzero")
    args = parser.parse_args(argv)
    # Never replace an existing experiment, source checkout or checkpoint.
    args.output.mkdir(parents=True, exist_ok=False)
    try:
        if args.resample_abi.stat().st_size > 16384:
            raise ValueError("Native ABI probe exceeds bounds")
        resample_abi = json.loads(args.resample_abi.read_text(encoding="utf-8"))
        report = experiment(args.source.resolve(), args.checkpoint.resolve(), args.output, resample_abi, args.swr_experiment)
    except Exception as error:
        report = {"status": "failed", "source_commit": SOURCE, "checkpoint_sha256": CHECKPOINT_SHA256,
                  "error": f"{type(error).__name__}: {error}", "traceback": traceback.format_exc()}
        code = 1
    else:
        code = 0
    (args.output / "report.json").write_text(json.dumps(report, indent=2, allow_nan=False) + "\n", encoding="utf-8")
    print(json.dumps(report, indent=2))
    return code


if __name__ == "__main__":
    raise SystemExit(main())
