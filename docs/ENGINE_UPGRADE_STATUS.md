# Section-aware engine upgrade — candidate status

This branch is work in progress, not a published app update. Public version and
update catalogs remain RC33 until the platform and listening gates qualify.

## Implemented candidate changes

- Explicit incoming section-energy ranking, normalized Profile v2 and engine 6.
  Legacy profiles load without mixing raw loudness into normalized comparisons.
- Legacy generated RMS levels are excluded even when their old preparation has
  no perceptual-energy value. Their curves stay readable, and within-recording
  relative Hype timing estimates remain available without exporting raw levels
  into ranking. Historical protected/standalone numeric values remain usable;
  new manual energy edits carry field-specific provenance, including unknown.
- Atomic review of section measurements and companion energy/provenance fields;
  existing manual cues and reviewed preparation remain protected.
- Reused FFT band weights, spectral centroid and positive magnitude-shape flux;
  bounded normalized rhythm/bass descriptors and exported provisional weights.
- Local checkerboard section-change evidence, with bounded 50 ms refinement using
  existing envelope and harmonic evidence before beat snapping. Non-round 128/130/137
  BPM synthetic section tests pass; energy descriptors remain compact two-second bins.
  No-clear-change blocks are labelled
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
- Continuous onset weights avoid hard hit-count changes from rounded LUFS.
  Four real-song copies passed numerical checks; the +6.02 dB comparison passed
  both curve and section-energy tolerances with identical section boundaries.
- Prepared exit choices preserve desktop/Android fade-horizon behavior instead
  of discarding later lulls when the first is too soon for the current fade.
- Default desktop arcs have their own playlist counter, reset on a new source
  and restored through session recovery independently of transition-effect counts.
- Default preparation ordering now refines its greedy seed with at most four
  local-move passes and an eight-position radius. It retains native tempo/key
  costs, the first song and repeated entries; explicit energy targets bypass
  refinement. Provisional target/jump weights address reproduced Hype release
  and Steady step regressions. This is a local recommendation, not a guaranteed
  energy arc or proof of musical quality. It does not complete live Android or
  indefinite-station ordering qualification.

## Still required

- Task 3 broader energy calibration and real-song listening. Numerical evidence
  is in [the four-recording report](ENERGY_NUMERICAL_EVALUATION_20261203.md).
- Task 4 downbeat-hypothesis qualification and real boundary accuracy. Boundary
  search is refined, but current descriptors do not verify bar 1. The
  conservative 4/4 accent hypothesis leaves symmetric/weak evidence unknown.
- Task 5 full ordering/arc and playback coverage, including explicit requests,
  repeated songs, playlist changes and Android runtime behavior.
- Current-source Windows/Linux workspace tests, strict lint, Android JVM/device
  checks and playback/casting regression gates. A synthetic queue-fixture timing
  correction requires device confirmation; it does not prove the earlier failure
  was solely a test race.
- Human-reviewed song annotations and actual transition listening. No musical
  accuracy or physical speaker result is claimed by compilation/unit tests.
- Android native transport still fails qualification: the service can remain
  foreground with both decks playing while its notification references the prior
  deck. A combined-tree run also reproduced an actual PCM capacity rejection.
  These are release blockers. A test-only provider trace and audio-priority
  consumer change are being evaluated; no larger buffer is used to hide failure.
- The notification trace identified Android rejecting burst updates at 6.247
  enqueues per second. A requested-only, 350 ms coalescer now resolves the current
  source at publication. Its focused tests pass; native confirmation is pending.
  Lifecycle acceptance now checks the OS service foreground state directly,
  alongside the posted session token and real Pause/Play, rather than inferring
  that state from a notification flag that can change on an ordinary refresh.
- Optional neural Tasks 6–10 and remaining master queue tasks are requirements,
  not implemented features. No models have been bundled by this candidate.

See [engine contract](AUTO_MIX_ENERGY_TASKS.md),
[owner queue](AMP_VERSE_IMPROVEMENT_QUEUE.md) and
[annotation protocol](../evaluation/structure/README.md).
