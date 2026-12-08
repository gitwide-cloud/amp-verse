"""Explicit SWR variant experiment, generated inputs only; no production selection."""
import hashlib
import json
import math
from pathlib import Path
import struct

from verify_beat_worker import execute_bytes

IDENTITY = "beat-this-ffmpeg-swr64-k64-c095-v1"
FILTER = ("aresample=22050:resampler=swr:tsf=dblp:osf=dbl:ochl=mono:"
          "filter_size=64:phase_shift=10:exact_rational=1:linear_interp=1:"
          "filter_type=kaiser:kaiser_beta=9:cutoff=0.95:flags=0:dither_method=0:"
          "async=0:min_comp=3.4028234663852886e+38:max_soft_comp=0")


def command(executable, rate):
    if rate not in (16000, 44100, 48000) or not Path(executable).is_absolute():
        raise ValueError("SWR experiment needs an explicit decoder and admitted source rate")
    return [str(executable), "-nostdin", "-hide_banner", "-loglevel", "error",
            "-threads", "1", "-filter_threads", "1", "-f", "f64le", "-ar", str(rate),
            "-ac", "1", "-i", "pipe:0", "-map", "0:a:0", "-af", FILTER,
            "-c:a", "pcm_f64le", "-f", "f64le", "pipe:1"]


def convert(executable, rate, raw):
    if len(raw) % 8 or not raw or len(raw) > rate * 30 * 8:
        raise ValueError("SWR input exceeds finite 30-second mono proof bounds")
    if any(not math.isfinite(v[0]) for v in struct.iter_unpack("<d", raw)):
        raise ValueError("SWR input is nonfinite")
    if rate == 22050:
        return raw  # The model's native rate explicitly bypasses conversion.
    code, output, error = execute_bytes(command(executable, rate), raw, timeout=20, maximum=22050*31*8)
    if code or len(output) % 8:
        raise ValueError("Explicit SWR process failed or returned partial samples: " + error.decode(errors="replace")[:1000])
    if any(not math.isfinite(v[0]) for v in struct.iter_unpack("<d", output)):
        raise ValueError("SWR output is nonfinite")
    return output  # Preserve actual EOF/flush length, including empty tiny cases.


def generated_file(root, description, maximum):
    path = root / description["file"]
    if path.name != description["file"] or path.is_symlink() or not path.is_file() or path.stat().st_size > maximum:
        raise ValueError("SWR generated file descriptor differs")
    raw = path.read_bytes()
    if hashlib.sha256(raw).hexdigest() != description["sha256"]:
        raise ValueError("SWR generated input checksum differs")
    return raw


def generate(output, resample_cases, encoded_cases, reference, session, frontend, torch, np, soxr, split_piece, aggregate_prediction, post):
    from beat_this_worker_oracles import post_merged
    executable = Path("/usr/bin/ffmpeg")
    result = {"variant":IDENTITY, "status":"pending", "scope":"generated developer experiment; not HQ equivalence or production approval",
              "filter":FILTER,
              "boundary_cases":[], "model_cases":[], "failures":[], "owner_media_touched":False}
    try:
        result["stage"] = "decoder identity"
        result["decoder_sha256"] = hashlib.sha256(executable.read_bytes()).hexdigest()
        for case in resample_cases:
            result["stage"] = "boundary:" + case["name"]
            raw = generated_file(output, case["input"], 48000*30*8)
            expected = np.frombuffer(generated_file(output, case["output"], 22050*31*8), dtype="<f8")
            actual_raw = convert(executable, case["source_rate"], raw)
            actual = np.frombuffer(actual_raw, dtype="<f8")
            overlap = min(len(actual), len(expected))
            difference = actual[:overlap] - expected[:overlap]
            result["boundary_cases"].append({"name":case["name"], "source_rate":case["source_rate"],
                "source_samples":case["source_samples"], "hq_samples":len(expected), "swr_samples":len(actual),
                "sample_count_delta":len(actual)-len(expected), "empty":len(actual)==0,
                "max_waveform_delta":float(np.max(np.abs(difference))) if overlap else None,
                "rms_waveform_delta":float(np.sqrt(np.mean(difference*difference))) if overlap else None})
        def infer(signal, use_ort):
            with torch.inference_mode():
                spect = frontend(torch.from_numpy(signal.astype(np.float32)))
                pieces, starts = split_piece(spect, 1500, border_size=6, avoid_short_end=True)
                predictions = []
                for piece in pieces:
                    if use_ort:
                        heads = session.run(None, {"log_mel":piece.unsqueeze(0).numpy()})
                        predictions.append({head:torch.from_numpy(value[0]) for head,value in zip(("beat","downbeat"),heads)})
                    else:
                        heads = reference(piece.unsqueeze(0))
                        predictions.append({head:heads[head][0] for head in ("beat","downbeat")})
                merged = aggregate_prediction(predictions, starts, spect.shape[0], 1500, 6, "keep_first", spect.device)
                events = post_merged(merged, post)
                return [head.numpy() for head in merged], [head[0].numpy() for head in events]
        for name in ("generated-mp3-stereo-44100", "generated-mp3-stereo-48000"):
            result["stage"] = "model:" + name
            _, _, source, rate, count = encoded_cases[name]
            raw = (output / (name + ".mean.f64")).read_bytes()
            if len(raw) != count*8:
                raise ValueError("Native decoder mean length differs")
            mean = np.frombuffer(raw, dtype="<f8")
            swr = np.frombuffer(convert(executable, rate, raw), dtype="<f8")
            hq = soxr.resample(mean, rate, 22050)
            swr_heads, swr_events = infer(swr, False)
            ort_heads, ort_events = infer(swr, True)
            hq_heads, hq_events = infer(hq, False)
            implementation = []
            events = []
            for label, a, b, own, exported, target in zip(("beat","downbeat"),swr_heads,ort_heads,swr_events,ort_events,hq_events):
                np.testing.assert_allclose(a,b,atol=.001,rtol=.0001)
                if len(own) != len(exported) or not len(own) or not np.allclose(own,exported,atol=.01,rtol=0):
                    raise ValueError("Same-SWR-waveform Python/ORT event parity failed")
                implementation.append({"head":label,"max_logit_delta":float(np.max(np.abs(a-b)))})
                equal = len(own) == len(target) and len(own) > 0
                delta = float(np.max(np.abs(own-target)))*1000 if equal else None
                passed = equal and delta <= 10
                events.append({"head":label,"swr_count":len(own),"hq_count":len(target),"max_paired_event_delta_ms":delta,"passed":passed})
                if not passed:
                    result["failures"].append(name+":"+label+" differs from HQ beyond the predeclared event bound")
            result["model_cases"].append({"name":name,"source_sha256":hashlib.sha256(source.read_bytes()).hexdigest(),
                "source_samples":count,"swr_samples":len(swr),"hq_samples":len(hq),
                "swr_frames":len(swr_heads[0]),"hq_frames":len(hq_heads[0]),
                "same_waveform_implementation":implementation,"swr_vs_hq_events":events})
        if result["failures"]:
            raise ValueError("SWR variant failed predeclared qualification")
        result["status"] = "passed"
        result["stage"] = "complete"
    except Exception as error:
        result["status"] = "failed"
        result["failures"].append(result.get("stage", "setup") + ": " + type(error).__name__ + ": " + str(error)[:2000])
        raise
    finally:
        (output / "swr-experiment.json").write_text(json.dumps(result,indent=2,allow_nan=False)+"\n",encoding="utf-8")
    return result
