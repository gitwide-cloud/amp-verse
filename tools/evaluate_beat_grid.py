#!/usr/bin/env python3
"""Read-only beat/downbeat comparison for Task 6; never runs a model or edits music.

Event F1 uses one-to-one matching within a fixed tolerance, independently
implemented. Metric reference: https://github.com/craffel/mir_eval/blob/main/mir_eval/beat.py
Unlike common benchmark trimming, defaults retain time zero to test bar 1.
"""
import argparse
import json
import math
from pathlib import Path
import statistics

MAX_BYTES = 16 * 1024 * 1024
MAX_EVENTS = 200_000


def events(value, field):
    if not isinstance(value, list) or len(value) > MAX_EVENTS:
        raise ValueError(f"{field}: expected at most {MAX_EVENTS} timestamps")
    previous = -1.0
    for time in value:
        if (isinstance(time, bool) or not isinstance(time, (int, float))
                or not math.isfinite(time) or not 0 <= time <= 21600
                or time <= previous):
            raise ValueError(f"{field}: timestamps must be finite, increasing seconds within six hours")
        previous = time
    return value


def matched_pairs(reference, predicted, tolerance):
    """Maximum-cardinality ordered matching for equal-width time intervals."""
    i = j = 0
    pairs = []
    while i < len(reference) and j < len(predicted):
        error = predicted[j] - reference[i]
        if abs(error) <= tolerance + 1e-12:
            pairs.append((i, j))
            i += 1
            j += 1
        elif error < 0:
            j += 1
        else:
            i += 1
    return pairs


def matched_errors(reference, predicted, tolerance):
    return [predicted[j] - reference[i] for i, j in matched_pairs(reference, predicted, tolerance)]


def score(reference, predicted, tolerance):
    errors = matched_errors(reference, predicted, tolerance)
    return metrics(len(reference), len(predicted), errors)


def metrics(reference_count, predicted_count, errors):
    matched = len(errors)
    precision = matched / predicted_count if predicted_count else 0.0
    recall = matched / reference_count if reference_count else 0.0
    return {
        "reference_events": reference_count, "predicted_events": predicted_count,
        "matched_events": matched, "precision": precision, "recall": recall,
        "f1": 2 * matched / (reference_count + predicted_count) if reference_count or predicted_count else 0.0,
        "median_abs_error_ms": statistics.median(abs(e) for e in errors) * 1000 if errors else None,
        "max_abs_error_ms": max(abs(e) for e in errors) * 1000 if errors else None,
    }


def median_bpm(beats):
    return 60 / statistics.median(b - a for a, b in zip(beats, beats[1:])) if len(beats) > 1 else None


def evaluate(document, tolerance=0.07, min_time=0.0):
    if (not math.isfinite(tolerance) or not 0 < tolerance <= 1
            or not math.isfinite(min_time) or not 0 <= min_time < 21600):
        raise ValueError("Invalid tolerance or minimum time")
    if not isinstance(document, dict) or document.get("version") != 1:
        raise ValueError("Expected evaluation document version 1")
    tracks = document.get("tracks")
    if not isinstance(tracks, list) or not 1 <= len(tracks) <= 100:
        raise ValueError("Supply 1–100 annotated tracks")
    names, seen = set(), set()
    for track in tracks:
        if not isinstance(track, dict):
            raise ValueError("Invalid track record")
        identity = track.get("id")
        if not isinstance(identity, str) or not identity.strip() or identity in seen:
            raise ValueError("Track IDs must be nonempty and unique")
        seen.add(identity)
        reference = track.get("reference")
        if not isinstance(reference, dict) or reference.get("source") not in ("manual", "synthetic"):
            raise ValueError(f"{identity}: reference source must be manual or synthetic")
        if not events(reference.get("beats"), f"{identity}.reference.beats"):
            raise ValueError(f"{identity}: reference beats cannot be empty")
        if reference.get("downbeats") is not None:
            if not events(reference["downbeats"], f"{identity}.reference.downbeats"):
                raise ValueError(f"{identity}: unknown downbeats must be null, not an empty annotation")
        candidates = track.get("candidates")
        if not isinstance(candidates, dict) or not candidates or len(candidates) > 10:
            raise ValueError(f"{identity}: supply 1–10 candidate grids")
        for name, candidate in candidates.items():
            if not isinstance(name, str) or not name.strip() or not isinstance(candidate, dict):
                raise ValueError(f"{identity}: invalid candidate")
            names.add(name)
            for kind in ("beats", "downbeats"):
                events(candidate.get(kind, []), f"{identity}.{name}.{kind}")
    if len(names) > 10:
        raise ValueError("At most ten named candidates across the dataset")
    rows = []
    for track in tracks:
        reference = track["reference"]
        beats = [t for t in reference["beats"] if t >= min_time]
        if not beats:
            raise ValueError(f"{track['id']}: minimum time removes all reference beats")
        downbeats = reference.get("downbeats")
        downbeats = None if downbeats is None else [t for t in downbeats if t >= min_time]
        if downbeats == []:
            raise ValueError(f"{track['id']}: minimum time removes all reference downbeats")
        row = {"id": track["id"], "reference_source": reference["source"], "candidates": {}}
        for name in sorted(names):
            candidate = track["candidates"].get(name, {})
            predicted = [t for t in candidate.get("beats", []) if t >= min_time]
            predicted_downbeats = [t for t in candidate.get("downbeats", []) if t >= min_time]
            result = {"provided": name in track["candidates"], "beats": score(beats, predicted, tolerance),
                      "downbeats": None if downbeats is None else score(downbeats, predicted_downbeats, tolerance)}
            reference_bpm, predicted_bpm = median_bpm(beats), median_bpm(predicted)
            result["median_bpm"] = predicted_bpm
            result["tempo_error_percent"] = (100 * abs(predicted_bpm / reference_bpm - 1)
                                               if reference_bpm and predicted_bpm else None)
            # Show late drift explicitly; a good early section cannot hide it.
            span = beats[-1] - min_time
            def bucket(time):
                return min(3, int(4 * (time - min_time) / span)) if span else 0
            reference_buckets = [bucket(t) for t in beats]
            pairs = matched_pairs(beats, predicted, tolerance)
            matched_predictions = {j: reference_buckets[i] for i, j in pairs}
            # A matched estimate belongs with its reference, even across a
            # quarter boundary. Unmatched estimates use their time bucket;
            # estimates beyond the last reference remain in the final bucket.
            predicted_buckets = [matched_predictions.get(j, bucket(t)) for j, t in enumerate(predicted)]
            result["quarters"] = []
            for quarter in range(4):
                expected = reference_buckets.count(quarter)
                actual = predicted_buckets.count(quarter)
                errors = [predicted[j] - beats[i] for i, j in pairs if reference_buckets[i] == quarter]
                result["quarters"].append(metrics(expected, actual, errors) if expected else None)
            row["candidates"][name] = result
        rows.append(row)
    summary = {}
    for name in sorted(names):
        items = [row["candidates"][name] for row in rows]
        annotated = [item["downbeats"] for item in items if item["downbeats"] is not None]
        summary[name] = {
            "tracks_provided": sum(item["provided"] for item in items), "tracks_total": len(rows),
            "beat_macro_f1": statistics.mean(item["beats"]["f1"] for item in items),
            "downbeat_tracks": len(annotated),
            "downbeat_macro_f1": statistics.mean(item["f1"] for item in annotated) if annotated else None,
        }
    return {"version": 1, "tolerance_seconds": tolerance, "minimum_time_seconds": min_time,
            "manual_tracks": sum(row["reference_source"] == "manual" for row in rows),
            "synthetic_tracks": sum(row["reference_source"] == "synthetic" for row in rows),
            "summary": summary, "tracks": rows}


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("input", type=Path)
    parser.add_argument("--output", type=Path, required=True, help="New JSON report; existing files are never overwritten")
    parser.add_argument("--tolerance-ms", type=float, default=70)
    parser.add_argument("--min-time", type=float, default=0, help="Explicit optional trim in seconds; default retains bar 1")
    args = parser.parse_args(argv)
    try:
        with args.input.open("rb") as source:
            data = source.read(MAX_BYTES + 1)
        if len(data) > MAX_BYTES:
            raise ValueError("Evaluation input exceeds 16 MiB")
        report = evaluate(json.loads(data), args.tolerance_ms / 1000, args.min_time)
        text = json.dumps(report, indent=2, allow_nan=False) + "\n"
        with args.output.open("x", encoding="utf-8") as output:
            output.write(text)
    except (ValueError, OSError) as error:
        parser.exit(2, f"Beat evaluation failed: {error}\n")
    print(f"Compared {len(report['tracks'])} tracks; report: {args.output}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
