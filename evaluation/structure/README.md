# Structure analysis qualification set

Status: annotation protocol only. No human-verified recordings or accuracy
results are supplied by this directory yet.

Choose 10–20 recordings from the owner's library: EDM with builds/drops, pop,
hip-hop or verse-only material, a live drummer with tempo drift, a sustained
intro, a key modulation, and an unusual section length. Keep audio private;
do not commit MP3s, local NAS paths, or listening credentials.

For each recording create a JSON annotation with these fields:

- `schema_version`: 1; `track_id`: private evaluation identifier.
- `audio_sha256`: hash of the exact decoded-source file being annotated.
- `duration_seconds`, `annotator`, `reviewed`: explicit human verification.
- `beats_seconds` and `downbeats_seconds`: ordered human-corrected timestamps.
- `meter_regions`: start/end seconds and beats_per_bar, including changes.
- `sections`: start/end seconds, label, start_bar and actual bars. Preserve odd
  lengths and mark uncertain labels/counts with null instead of guessing.
- `key_regions`: optional start/end seconds, key and confidence/uncertainty.
- `notes`: ambiguity, pickup beats, partial bars and source edition details.

Model output may help place initial markers, but it is never ground truth until
a person listens and corrects it. Hold out tracks from weight/threshold tuning.
Report track coverage, matching tolerance and unresolved annotations with scores.

Required evidence:

1. Beat This reference/export parity: timestamp differences, 10 ms target.
2. One-to-one beat/downbeat precision, recall and F-measure with a stated
   tolerance; tempo drift and phase errors reported separately.
3. Section boundary hit rate within one annotated beat, label accuracy, and
   unusual-bar count correctness; no forced chorus for verse-only material.
4. Twenty transition listening records: track IDs, outgoing exit, incoming
   landing, style, blend bars, vocal overlap, pass/fail and audible reason.

Record analyzer/checkpoint hashes, preprocessing version, platform, and engine
version for reproducibility. Synthetic render tests remain separate from human
musical accuracy and listening results.
