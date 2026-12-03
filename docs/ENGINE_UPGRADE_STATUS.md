# Section-aware engine upgrade — candidate status

This branch is work in progress, not a published app update. Public version and
update catalogs remain RC33 until the platform and listening gates qualify.

## Implemented candidate changes

- Explicit incoming section-energy ranking, normalized Profile v2 and engine 6.
  Legacy profiles load without mixing raw loudness into normalized comparisons.
- Atomic review of section measurements and companion energy/provenance fields;
  existing manual cues and reviewed preparation remain protected.
- Reused FFT band weights, spectral centroid and positive magnitude-shape flux;
  bounded normalized rhythm/bass descriptors and exported provisional weights.
- Local checkerboard section-change evidence; no-clear-change blocks are labelled
  unverified estimates. This does not establish semantic chorus/drop accuracy.
- Shared style curves and nonlinear jump costs, with explicit targets/progression
  taking precedence. Desktop selection, indefinite server-cycle targets and
  Android policy calls are wired for validation.
- Android consumes versioned offline entry/lull decisions and scores entry
  section energy instead of silently preferring the whole-track score.
- Smart cycles preserve score ordering and shuffle only equal-cost choices.
  Desktop outgoing-section energy is explicit runtime context, not a cloned
  metadata override that can be hidden by the whole-track score.
- Android retains explicit progression ordering and refreshes a waiting deck's
  planned entry after a style/source change, including when its song is unchanged.

## Still required

- Finish Task 3 high-band onset qualification and real-song listening.
- Task 4 confidence-aware downbeat estimation and finer boundary timing; current
  arrangement descriptors use two-second bins and do not verify bar 1.
- Task 5 full ordering/arc and playback coverage, including explicit requests,
  repeated songs, playlist changes and Android runtime behavior.
- Current-source Windows/Linux workspace tests, strict lint, Android JVM/device
  checks and playback/casting regression gates. A synthetic queue-fixture timing
  correction requires device confirmation; it does not prove the earlier failure
  was solely a test race.
- Human-reviewed song annotations and actual transition listening. No musical
  accuracy or physical speaker result is claimed by compilation/unit tests.
- Optional neural Tasks 6–10 and remaining master queue tasks are requirements,
  not implemented features. No models have been bundled by this candidate.

See [engine contract](AUTO_MIX_ENERGY_TASKS.md),
[owner queue](AMP_VERSE_IMPROVEMENT_QUEUE.md) and
[annotation protocol](../evaluation/structure/README.md).
