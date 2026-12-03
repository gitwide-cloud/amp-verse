# RC34 engine upgrade — status

This implementation is published in RC34. Automated platform checks passed;
human listening, real-device acceptance and broader calibration remain open.

## Implemented changes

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

## Verified for RC34

- Windows/Linux desktop and server builds, workspace tests, strict lint,
  generated-audio workflows and isolated fresh Windows installations passed.
- Android passed 53 selected UI interactions and seven native audio/handoff
  checks. The isolated receiver decoded 7.152 seconds of non-silent audio.
  These emulator/loopback checks do not establish physical speaker or LAN latency.
- Android's notification trace identified OS shedding burst updates. The
  requested-only 350 ms coalescer passed current-source handoff checks, including
  the posted session token, actual foreground-service state and Pause/Play.
- Public catalogs and the Full APK were downloaded and hash-verified after
  publication. The release contains Android build 78, analysis engine 1.0.23,
  matching Windows/Linux packages and a Windows desktop installer.

See the [release verification record](https://github.com/gitwide-cloud/amp-verse/releases/download/v1.1.0-rc.34/FULL-RELEASE-VERIFICATION.json)
for exact source, workflow and artifact identities, and the
[test guide](TESTING_RC34.md) for practical checks.

## Still required

- Task 3 broader energy calibration and real-song listening. Numerical evidence
  is in [the recording report](ENERGY_NUMERICAL_EVALUATION_20261203.md).
- Task 4 downbeat-hypothesis qualification and real boundary accuracy. Current
  descriptors do not verify bar 1; weak/symmetric accent evidence stays unknown.
- Task 5 full live ordering/arc acceptance, including Android musical behavior
  and indefinite stations. Automated ordering checks do not prove musical quality.
- Human-reviewed song annotations, physical phone/speaker checks and endurance
  testing. The earlier queue-fixture timing correction is not proof that every
  observed PCM failure was solely a test race.
- Optional neural Tasks 6–10 and remaining owner-queue tasks. No structure models
  are bundled in RC34.

See [engine contract](AUTO_MIX_ENERGY_TASKS.md),
[owner queue](AMP_VERSE_IMPROVEMENT_QUEUE.md) and
[annotation protocol](../evaluation/structure/README.md).