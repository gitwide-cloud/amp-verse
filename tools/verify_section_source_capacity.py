"""Qualify one maximum-length generated MP3 through the complete owned source job."""
import argparse
import hashlib
import json
import math
from pathlib import Path
import shutil
import subprocess
import time

SAMPLES = 14450688
FRAMES = 32768


def digest(path):
    with path.open("rb") as source:
        return hashlib.file_digest(source, "sha256").hexdigest()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("host", "worker", "bundle", "model", "output"):
        parser.add_argument("--" + name, type=Path, required=True)
    args = parser.parse_args()
    if not all(getattr(args, name).is_absolute() for name in ("host", "worker", "bundle", "model", "output")):
        raise ValueError("Explicit absolute capacity qualification paths required")
    args.output.mkdir(parents=True, exist_ok=False)
    report = dict(status="running", owner_media_touched=False, preparation_written=False,
                  musical_accuracy_qualified=False, samples=SAMPLES, frames=FRAMES)
    try:
        # Developer fixture provisioning only; the application never selects PATH replacements.
        codecs = [shutil.which(name) for name in ("ffmpeg", "ffprobe")]
        if not all(codecs):
            raise ValueError("Explicit CI codecs are required")
        ffmpeg, ffprobe = [Path(path).resolve() for path in codecs]
        source = args.output / "generated-capacity.mp3"
        subprocess.run([str(ffmpeg), "-n", "-nostdin", "-hide_banner", "-loglevel", "error",
                        "-f", "lavfi", "-i", "sine=frequency=110:sample_rate=44100:duration=327.68",
                        "-ac", "2", "-c:a", "libmp3lame", "-b:a", "256k", str(source)],
                       capture_output=True, check=True, timeout=30)
        source_pin, bundle_pin, model_pin = digest(source), digest(args.bundle), digest(args.model)
        output = args.output / "candidate"
        command = [str(args.host), "--proposal", "--mp3", str(ffmpeg), digest(ffmpeg),
                   str(ffprobe), digest(ffprobe), str(args.bundle), bundle_pin,
                   str(args.worker), digest(args.worker), str(args.model), model_pin,
                   str(source), source_pin, "f" * 32, str(output)]
        started = time.monotonic()
        result = subprocess.run(command, capture_output=True, text=True, timeout=600)
        report.update(wall_seconds=time.monotonic() - started, exit_code=result.returncode)
        (args.output / "stderr.txt").write_text(result.stderr, encoding="utf-8")
        if result.returncode:
            raise ValueError("Maximum source job failed: " + result.stderr[-2000:])
        receipt = json.loads(result.stdout)
        proposal = json.loads((output / "proposal.json").read_text(encoding="utf-8"))
        sections = proposal["sections"]
        inference = proposal["provenance"]["inference"]
        separation = proposal["provenance"]["separator"]
        if (receipt["status"] != "passed" or receipt["proposal"] != proposal
                or receipt["preparation_written"] is not False
                or proposal["source_sha256"] != source_pin or proposal["job_id"] != "f" * 32
                or proposal["base_revision_sha256"] != "0" * 64
                or proposal["engine"] != "amp-prep-structure-1"
                or proposal["reviewed"] is not False or proposal["preparation_written"] is not False
                or abs(proposal["duration"] - SAMPLES / 44100) > 1e-8
                or proposal["provenance"]["features"]["samples"] != SAMPLES
                or separation["windows"] != 32
                or not 0 < separation["peak_worker_rss_bytes"] <= 3072 * 1024 ** 2
                or inference["frames"] != FRAMES or inference["shape"] != [1, FRAMES, 13]
                or not 0 < inference["peak_rss_bytes"] <= 2048 * 1024 ** 2
                or not math.isfinite(inference["elapsed_seconds"]) or inference["elapsed_seconds"] > 240
                or not sections or sections[0]["start"] != 0
                or abs(sections[-1]["end"] - SAMPLES / 44100) > 1e-8
                or any(a["end"] != b["start"] for a, b in zip(sections, sections[1:]))
                or any(not math.isfinite(s["confidence"]) or not 0 <= s["confidence"] <= 1
                       or s["bars"] is not None or s["start_bar"] is not None for s in sections)
                or digest(source) != source_pin or digest(args.bundle) != bundle_pin or digest(args.model) != model_pin
                or list(args.output.glob("section-stems-*")) or list(args.output.glob("section-decoded-*"))):
            raise ValueError("Maximum source job lost identity, capacity, bounds or cleanup")
        report.update(status="passed", source_sha256=source_pin, bundle_sha256=bundle_pin,
                      proposal_sha256=digest(output / "proposal.json"), inference=inference,
                      separation=separation, source_unchanged=True, temporary_audio_cleaned=True)
    except Exception as error:
        report.update(status="failed", error=str(error))
        raise
    finally:
        (args.output / "receipt.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
