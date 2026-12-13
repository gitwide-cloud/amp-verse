"""Execute the selected native four-part separator through the owned analysis host."""
import argparse
import array
import hashlib
import json
import math
from pathlib import Path
import shutil
import subprocess

from setup_live_stems import MODEL, MODEL_LICENSE, fetch_asset


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def damage_interior_mp3(data):
    """Corrupt side information of a middle MPEG1 LayerIII frame, not its sync."""
    data = bytearray(data)
    frames = []
    i = 0
    rates = (44100, 48000, 32000)
    bitrates = (0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 0)
    while i + 4 <= len(data):
        if data[i] == 255 and data[i + 1] & 254 == 250:
            index, rate = data[i + 2] >> 4, (data[i + 2] >> 2) & 3
            if bitrates[index] and rate < 3:
                length = 144000 * bitrates[index] // rates[rate] + ((data[i + 2] >> 1) & 1)
                if i + length <= len(data):
                    frames.append((i, length))
                    i += length
                    continue
        i += 1
    if len(frames) < 10:
        raise ValueError("Generated MP3 fixture has no qualified interior frame")
    start, length = frames[len(frames) // 2]
    data[start + 4:start + min(length, 104)] = b"\xff" * (min(length, 104) - 4)
    return data


def main():
    p = argparse.ArgumentParser(description=__doc__)
    for name in ("host", "worker", "bundle", "output"):
        p.add_argument("--" + name, type=Path, required=True)
    p.add_argument("--classify", action="store_true")
    p.add_argument("--compressed", action="store_true")
    args = p.parse_args()
    if not all(x.is_absolute() for x in (args.host, args.worker, args.bundle, args.output)):
        raise ValueError("Explicit absolute selected-asset qualification paths required")
    args.output.mkdir(parents=True, exist_ok=False)
    report = dict(status="running", owner_media_touched=False, preparation_written=False,
                  musical_accuracy_qualified=False)
    try:
        # Explicit developer provisioning; the application host never downloads tools/models.
        model = args.output / "scnet.int8.onnx"
        model.write_bytes(fetch_asset(MODEL))
        (args.output / "SCNet-MIT.txt").write_bytes(fetch_asset(MODEL_LICENSE))
        # One sample beyond a full native window exercises the retained overlap
        # and the one-sample final tail, rather than only a short single window.
        count = 485101
        pcm = array.array("f")
        for i in range(count):
            left = 0.18 * math.sin(2 * math.pi * 110 * i / 44100)
            right = 0.14 * math.sin(2 * math.pi * 221 * i / 44100)
            pcm.extend((left, right))
        expected = [(float(pcm[i]) + float(pcm[i + 1])) * 0.5 for i in range(0, len(pcm), 2)]
        source = args.output / "input-stereo44100.f32"
        source.write_bytes(pcm.tobytes())
        codecs = None
        if args.compressed:
            # Builder-only selection: absolute tools and fingerprints are passed
            # to the host. The application never searches PATH for replacements.
            ffmpeg = shutil.which("ffmpeg")
            ffprobe = shutil.which("ffprobe")
            if not ffmpeg or not ffprobe:
                raise ValueError("Explicit CI codec provisioning is required")
            codecs = (Path(ffmpeg).resolve(), Path(ffprobe).resolve())
            compressed = args.output / "input.mp3"
            subprocess.run([str(codecs[0]), "-n", "-nostdin", "-hide_banner", "-loglevel", "error",
                            "-f", "f32le", "-ar", "44100", "-ac", "2", "-i", str(source),
                            "-c:a", "libmp3lame", "-b:a", "256k", str(compressed)], check=True, timeout=30)
            direct = subprocess.run([str(codecs[0]), "-nostdin", "-hide_banner", "-loglevel", "error",
                                     "-i", str(compressed), "-map", "0:a:0", "-c:a", "pcm_f32le",
                                     "-f", "f32le", "pipe:1"], check=True, capture_output=True, timeout=30)
            reference = array.array("f")
            reference.frombytes(direct.stdout)
            if len(reference) != count * 2:
                raise ValueError("Gapless MP3 fixture did not retain its exact source frame count")
            expected = [(float(reference[i]) + float(reference[i + 1])) * 0.5
                        for i in range(0, len(reference), 2)]
            source = compressed
        source_pin = digest(source)
        output = args.output / "separated"
        request = [str(args.host), str(args.bundle), digest(args.bundle), str(args.worker),
                   digest(args.worker), str(model), MODEL.sha256, str(source), source_pin,
                   "a" * 32, str(output)]
        if args.classify:
            request.insert(1, "--classify")
        if codecs:
            offset = 2 if args.classify else 1
            request[offset:offset] = ["--mp3", str(codecs[0]), digest(codecs[0]),
                                      str(codecs[1]), digest(codecs[1])]
        run = subprocess.run(request, capture_output=True, text=True, timeout=420)
        (args.output / "stderr.txt").write_text(run.stderr, encoding="utf-8")
        if run.returncode:
            raise ValueError(f"Owned native separator failed: {run.returncode}: {run.stderr[-2000:]}")
        receipt = json.loads(run.stdout)
        if (receipt["status"] != "passed" or receipt["frames"] != count or receipt["windows"] != 2
                or receipt["source_sha256"] != source_pin
                or receipt["worker_sha256"] != digest(args.worker)
                or receipt["model_sha256"] != MODEL.sha256
                or receipt["source_unchanged"] is not True
                or receipt["preparation_written"] is not False):
            raise ValueError("Native separator identity or preservation differs")
        parts = []
        for name, entry in zip(("bass", "drums", "other", "vocals"), receipt["parts"], strict=True):
            file = output / f"{name}.f32"
            if (entry["file"] != file.name or entry["bytes"] != count * 4
                    or file.stat().st_size != count * 4 or digest(file) != entry["sha256"]):
                raise ValueError("Native separated output identity or length differs")
            values = array.array("f")
            values.frombytes(file.read_bytes())
            if not all(math.isfinite(v) for v in values):
                raise ValueError("Native separated output is nonfinite")
            parts.append(values)
        reconstruction = max(abs(sum(p[i] for p in parts) - expected[i]) for i in range(count))
        if reconstruction > 1e-4 or digest(source) != source_pin or digest(model) != MODEL.sha256:
            raise ValueError("Four-part reconstruction or source/model preservation differs")
        if codecs and (receipt["decode"]["frames"] != count
                       or receipt["decode"]["sample_rate"] != 44100
                       or receipt["decode"]["channels"] != 2
                       or receipt["decode"]["source_sha256"] != source_pin
                       or receipt["decode"]["ffmpeg_sha256"] != digest(codecs[0])
                       or receipt["decode"]["ffprobe_sha256"] != digest(codecs[1])):
            raise ValueError("Compressed decoder identity or complete frame count differs")
        if args.classify:
            classification = receipt["classification"]
            frames = (count + 440) // 441
            file = output / "section-logits.f32"
            inference = classification["inference"]
            if (classification["frames"] != frames or inference["shape"] != [1, frames, 13]
                    or inference["output_bytes"] != frames * 13 * 4
                    or digest(file) != inference["output_sha256"]
                    or classification["features"]["samples"] != count):
                raise ValueError("Complete native-to-section pipeline output differs")
            values = array.array("f")
            values.frombytes(file.read_bytes())
            if len(values) != frames * 13 or not all(math.isfinite(v) for v in values):
                raise ValueError("Complete pipeline logits are missing or nonfinite")
            sections = classification["sections"]
            if (not sections or sections[0]["start"] != 0
                    or abs(sections[-1]["end"] - count / 44100) > 1e-8
                    or any(a["end"] != b["start"] for a, b in zip(sections, sections[1:]))
                    or any(s["source"] != "model" or s["bars"] is not None
                           or not 0 <= s["confidence"] <= 1 for s in sections)):
                raise ValueError("Complete pipeline sections lose duration or invent unobserved bars")
        # Existing output directories must survive a rejected repeated invocation.
        before = {p.name: digest(p) for p in output.iterdir()}
        again = subprocess.run(request, capture_output=True, text=True, timeout=20)
        if again.returncode == 0 or before != {p.name: digest(p) for p in output.iterdir()}:
            raise ValueError("Repeated invocation replaced completed separation output")
        if list(args.output.glob("section-stems-*")) or list(args.output.glob("section-decoded-*")):
            raise ValueError("Completed analysis left owned temporary audio behind")
        invalid = args.output / "nonfinite.f32"
        broken = array.array("f", pcm)
        broken[0] = float("nan")
        invalid.write_bytes(broken.tobytes())
        bad = request.copy()
        bad[-4:-2] = [str(invalid), digest(invalid)]
        bad[-1] = str(args.output / "rejected-output")
        rejected = subprocess.run(bad, capture_output=True, text=True, timeout=20)
        if (rejected.returncode == 0 or Path(bad[-1]).exists()
                or list(args.output.glob("section-stems-*")) or list(args.output.glob("section-decoded-*"))):
            raise ValueError("Invalid PCM published output or leaked owned temporary stems")
        if codecs:
            damaged = args.output / "damaged.mp3"
            damaged.write_bytes(damage_interior_mp3(source.read_bytes()))
            bad = request.copy()
            bad[-4:-2] = [str(damaged), digest(damaged)]
            bad[-1] = str(args.output / "damaged-output")
            rejected = subprocess.run(bad, capture_output=True, text=True, timeout=30)
            (args.output / "damaged-rejection.json").write_text(json.dumps({
                "returncode": rejected.returncode, "stderr": rejected.stderr[-4000:],
                "stdout": rejected.stdout[-4000:], "output_exists": Path(bad[-1]).exists(),
                "temporary_stems": [p.name for p in args.output.glob("section-stems-*")],
                "temporary_decode": [p.name for p in args.output.glob("section-decoded-*")],
            }, indent=2), encoding="utf-8")
            if (rejected.returncode == 0 or Path(bad[-1]).exists()
                    or list(args.output.glob("section-stems-*")) or list(args.output.glob("section-decoded-*"))):
                raise ValueError("Damaged MP3 published shortened audio or leaked owned temporary files")
            layer2 = args.output / "layer2.mpa"
            subprocess.run([str(codecs[0]), "-n", "-nostdin", "-hide_banner", "-loglevel", "error",
                            "-f", "f32le", "-ar", "44100", "-ac", "2", "-i",
                            str(args.output / "input-stereo44100.f32"), "-c:a", "mp2",
                            "-b:a", "256k", "-f", "mp2", str(layer2)], check=True, timeout=30)
            bad = request.copy()
            bad[-4:-2] = [str(layer2), digest(layer2)]
            bad[-1] = str(args.output / "layer2-output")
            rejected = subprocess.run(bad, capture_output=True, text=True, timeout=30)
            if (rejected.returncode == 0 or "MP3 audio stream" not in rejected.stderr
                    or Path(bad[-1]).exists() or list(args.output.glob("section-decoded-*"))):
                raise ValueError("MPEG LayerII was not explicitly rejected by the MP3 codec gate")
        if codecs and args.classify:
            proposal_request = request.copy()
            proposal_request.insert(1, "--proposal")
            proposal_request[-1] = str(args.output / "proposal")
            proposed = subprocess.run(proposal_request, capture_output=True, text=True, timeout=420)
            (args.output / "proposal-stderr.txt").write_text(proposed.stderr, encoding="utf-8")
            if proposed.returncode:
                raise ValueError(f"Complete source job failed: {proposed.stderr[-2000:]}")
            candidate = json.loads(proposed.stdout)["proposal"]
            if (candidate["source_sha256"] != source_pin or candidate["job_id"] != "a" * 32
                    or candidate["base_revision_sha256"] != "0" * 64
                    or candidate["reviewed"] is not False or candidate["preparation_written"] is not False
                    or abs(candidate["duration"] - count / 44100) > 1e-8
                    or candidate["provenance"]["separator"]["windows"] != 2
                    or not candidate["sections"] or digest(source) != source_pin
                    or list(args.output.glob("section-stems-*")) or list(args.output.glob("section-decoded-*"))):
                raise ValueError("Complete source proposal identity, duration or ownership differs")
            report["source_job_proposal"] = candidate
        report.update(status="passed", native=receipt, max_reconstruction_error=reconstruction,
                      source_unchanged=True, model_unchanged=True, temporary_stems_cleaned=True,
                      malformed_input_rejected=True, classification_executed=args.classify,
                      compressed_decode_executed=args.compressed, damaged_mp3_rejected=bool(codecs),
                      non_mp3_rejected=bool(codecs))
    except Exception as error:
        report.update(status="failed", error=str(error))
        raise
    finally:
        (args.output / "receipt.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
