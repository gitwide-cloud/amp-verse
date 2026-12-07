# Task 6: beat/downbeat evaluation

`tools/evaluate_beat_grid.py` compares exported candidate grids with annotated
timings. It does not run Beat This!, download models, analyze music or change
preparation. Model inference, preprocessing parity, resource qualification and
the owner's 10–20 hand-checked songs remain open. Synthetic test results do not
establish musical accuracy.

The event F1 definition uses one-to-one matches within a fixed timing window;
the default is 70 ms, following the published
[mir_eval beat metric](https://github.com/craffel/mir_eval/blob/main/mir_eval/beat.py).
The matching implementation here is independent and uses the standard library.
No external runtime or model is added to the base player. Unlike the common
five-second benchmark trim, this tool includes time zero by default so a bad
bar-1 estimate is visible. Set `--min-time 5` explicitly when reproducing that
benchmark convention. The report records both settings.

## Input

Export each model's beat/downbeat times in seconds under its own candidate
name. Use `source: manual` for an actually hand-checked reference, and
`source: synthetic` for generated test timings. Track IDs must be unique.
Unknown reference downbeats are `null`, not an empty list; they are reported
as unmeasured rather than credited with a perfect score.

```json
{
  "version": 1,
  "tracks": [{
    "id": "synthetic-example-only",
    "reference": {
      "source": "synthetic",
      "beats": [0, 0.5, 1, 1.5, 2],
      "downbeats": [0, 2]
    },
    "candidates": {
      "heuristic": {"beats": [0.02, 0.52, 1.02, 1.52, 2.02], "downbeats": [0.02, 2.02]},
      "beat-this-export": {"beats": [0, 0.5, 1, 1.5, 2], "downbeats": [0, 2]}
    }
  }]
}
```

The example is fabricated solely to explain the format; it contains no real
Beat This result. Omit unavailable candidates. Missing candidates count as
zero on that track and reduce reported coverage; they are never silently
removed from an engine's average. Empty predicted event lists also score zero.
Malformed, duplicated, unsorted or non-finite timestamps fail explicitly.

## Run

```sh
python tools/evaluate_beat_grid.py annotated-grids.json --output grid-report.json
python -m unittest discover -s tools -p test_evaluate_beat_grid.py
```

The output path must be new. Existing files, including the input, cannot be
overwritten. Input is bounded to 16 MiB, 100 tracks and ten named candidates;
timestamps are bounded to six hours and 200,000 events per sequence.

Reports include beat and downbeat precision/recall/F1 separately, one-to-one
matched timing errors, median tempo error, candidate coverage and per-track
quarter scores to expose late drift. Matched estimates stay in their reference
quarter; unmatched predictions use their own time, with predictions beyond the
last reference counted in the final quarter. Macro F1 gives each annotated song equal
weight. Tempo error alone is not a beat/downbeat correctness result. Matched
timing error is not evidence that unmatched events were correct.

## Qualification

Ten local tests pass: exact timing/provenance, duplicate prediction penalty,
exhaustive small-set matching against a separate optimum, wrong bar phase,
late drift, constant-offset quarter boundaries, missing-candidate coverage, unknown downbeats, invalid records and
read-only CLI behavior. Windows/Linux CI is configured separately. This is an
evaluation-tool increment, not completion of Task 6 or a production engine
change. No manually reviewed data or source music is modified.
