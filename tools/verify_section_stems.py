"""Prepared-stem worker parity with the independently qualified frontend probe."""
import argparse
import array
import hashlib
import json
import math
from pathlib import Path
import subprocess
import sys

RATE, HOP, BANDS = 44100, 441, 81
NAMES = ("bass", "drums", "other", "vocals")


def sha(data):
    return hashlib.sha256(data).hexdigest()


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--worker", type=Path, required=True)
    p.add_argument("--reference", type=Path, required=True)
    p.add_argument("--output", type=Path, required=True)
    args = p.parse_args()
    if sys.byteorder != "little" or not all(x.is_absolute() for x in (args.worker, args.reference, args.output)):
        raise ValueError("Explicit absolute paths and little-endian reference required")
    args.output.mkdir(parents=True, exist_ok=False)
    report = dict(status="running", cases=[], owner_media_touched=False,
                  application_model_enabled=False, musical_accuracy_qualified=False)
    try:
        for count in (1, HOP + 1, 2051, RATE * 5 + 7):
            root = args.output / str(count)
            root.mkdir()
            files, expected = {}, bytearray()
            for index, name in enumerate(NAMES):
                hz = (60, 137, 1200, 7000)[index]
                samples = array.array("f", (0.3 * math.sin(2 * math.pi * hz * i / RATE)
                                           + (0.2 if i % (997 + index) == 0 else 0)
                                           for i in range(count)))
                data = samples.tobytes()
                path = root / f"{name}.f32"
                path.write_bytes(data)
                files[name] = dict(file=str(path), sha256=sha(data))
                reference = root / f"{name}-reference.f32"
                result = subprocess.run([str(args.reference), str(path), str(reference)],
                                        capture_output=True, text=True, timeout=60, check=True)
                receipt = json.loads(result.stdout)
                reference_bytes = reference.read_bytes()
                if (receipt["input_sha256"] != sha(data)
                        or receipt["output_sha256"] != sha(reference_bytes)):
                    raise ValueError("Independent reference changed its input/output identity")
                expected.extend(reference_bytes)
            job_id = f"{count:032x}"
            output = root / f"section-features-{job_id}.f32"
            request = dict(protocol=1, operation="section-features", job_id=job_id,
                           source_sha256="b" * 64, base_revision_sha256="c" * 64,
                           sample_rate=RATE, samples=count, stems=files, output=str(output))
            wire = json.dumps(request).encode()
            run = subprocess.run([str(args.worker), "--prepare-stems", sha(wire)], input=wire,
                                 capture_output=True, timeout=250, check=True)
            receipt = json.loads(run.stdout)
            actual = output.read_bytes()
            frames = (count + HOP - 1) // HOP
            if (actual != expected or len(actual) != 4 * frames * BANDS * 4
                    or receipt["shape"] != [1, 4, frames, BANDS]
                    or receipt["output_sha256"] != sha(actual)
                    or receipt["stem_sha256"] != [files[n]["sha256"] for n in NAMES]
                    or receipt["stem_order"] != list(NAMES)
                    or receipt["source_sha256"] != request["source_sha256"]
                    or receipt["base_revision_sha256"] != request["base_revision_sha256"]
                    or receipt["job_id"] != job_id
                    or not 0 < receipt["peak_rss_bytes"] <= 2 * 1024 ** 3
                    or receipt["elapsed_seconds"] > 240
                    or receipt["reviewed"] is not False
                    or receipt["preparation_written"] is not False):
                raise ValueError("Compiled stem frontend differs from independent reference or resource contract")
            for entry in files.values():
                if sha(Path(entry["file"]).read_bytes()) != entry["sha256"]:
                    raise ValueError("Prepared stem was changed")
            # A repeated job must preserve the complete existing output, never truncate it.
            again = subprocess.run([str(args.worker), "--prepare-stems", sha(wire)], input=wire,
                                   capture_output=True, timeout=20)
            if again.returncode == 0 or output.read_bytes() != actual:
                raise ValueError("Repeated job replaced an existing output")
            report["cases"].append(dict(samples=count, frames=frames, bit_exact=True, worker=receipt))
        report["status"] = "passed"
    except Exception as error:
        report.update(status="failed", error=str(error))
        raise
    finally:
        (args.output / "receipt.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
