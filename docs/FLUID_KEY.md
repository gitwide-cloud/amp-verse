# Fluid key acceptance contract

Task 8 extends the existing chroma estimator. Generated analysis records a bounded, source-bound timeline; no audio, cues, tags or playlists are changed. Manual/reviewed preparation receives a proposal. No automatic library reanalysis.

Required checks:
- 32 bars in one key followed by a semitone modulation: change within one bar of bar33; a steady track has one known-key segment.
- All24 tonic/mode states, silence, ambiguous evidence and gain invariance.
- Short contradictory evidence does not cause a key jump; section boundaries reduce the change penalty.
- Timeline version/source/duration/order/finite values/counts validated before use. Unknown portions remain unknown; invalid present records are errors.
- Track key comes from its longest sustained known segment. Explicit manual key stays authoritative.
- Ranking uses outgoing exit and incoming entry keys, shared policy remains the only harmonic-cost implementation. Android parity and current-position UI must be qualified before Task8 is called complete.

Status: implementation in progress; no new release or accuracy claim. Tests use generated fixtures until owner listening is available. Existing19/21 loudness result is unchanged.

Implementation checkpoint: bounded Viterbi/chroma math and real native-FFT modulation test pass in the isolated NAS harness(12 passed,1 existing ignored benchmark). Source-bound records, longest-segment scalar, proposal routing and explicit timeline review are implemented but whole-crate qualification is pending. Transition-point ranking and Android timeline/UI parity remain in progress. No Task8 completion or release claimed.

Review follow-up: independent full-section estimates are now retained alongside the smoothed timeline; all24 timeline states and ambiguity are covered. Explicit timeline approval may stand on its own source-bound duration for legacy records without AnalysisInfo, while mismatching existing duration is rejected. Scalar-key approval establishes manual provenance. Regression tests added for both approval cases and longest-stretch selection. These full-crate tests still await CI; the isolated native harness now passes13 tests with1 existing ignored benchmark.

Transition-point integration checkpoint: desktop passes planned outgoing source end; headless radio passes decoded outgoing source end and its prepared snapshot. Shared ranking uses the selected incoming section position, rejects malformed timeline candidates with a diagnostic, and calls the existing harmonic-cost policy. Android strict reader shares the Rust JSON fixture, respects manual phone overrides, and uses confidence/rates through a primitive-only JNI adapter. Invalid outgoing evidence disables AutoMix selection while retaining current audio. Current-position display/caching and full updated-source qualification remain pending. Initial reviewed analysis slice Linux engine workflow passed; this does not qualify later uncommitted integration.

Display integration now uses validated source-position cursors: native main/mixer/auxiliary decks and Android. Native cache changes detect metadata edits even without revision stamps, and runtime caches never serialize into saved deck settings. Android keeps immutable primitive cursors and refreshes them when prepared metadata changes. Explicit scalar keys remain authoritative even if unrelated generated timelines are stale. Native trick compatibility/clash checks read the same source-time keys; full updated-source platform/render/native checks and final reviews remain pending.

Latest control-path work: cached current-position readouts include main/mixer/auxiliary decks and Android; main-deck helper and cursor immutability regressions added. Trick admission shares candidate-entry selection and validates key observations at source positions. Server effective target is bound once before both ranking and decode; isolated ranking regression protects against applying the learned offset twice. Native outgoing evidence is being kept outside repeated per-candidate parsing. Updated-source CI and final review remain required before merge/release.

Reviewed variable timing: when a valid reviewed grid supplies enough downbeats, eight-bar measurement boundaries use its source events instead of periodic resnapping. A variable-spacing regression verifies a44s change stays at44s. Unverified constant-tempo measurement remains explicitly estimated4/4 and does not grant a reviewed grid. Full-key generation and rendering still await final-source qualification.

Final-review correction: playback owners now supply their exact session start plan to ranking. Desktop shares section/minimum-passage, matched rate and trick pre-roll logic with decoder loading; radio uses prepare_start with the same effective outgoing tempo and target. Regressions cover a ten-second pre-roll crossing a modulation and short versus long fade passage selection. The NAS smoke helper now closes fixture SQLite handles before the next analysis process; earlier laptop retry failed on fixture-held SMB locks, not reported as a product pass. Final-source checks remain pending.

Radio follow-up: the prefetch worker now receives the bound target, and retries retain an immutable prepared outgoing snapshot, decoded source end and effective tempo. Base targets remain unchanged for regular queues. Regression fixtures make raw-versus-learned target section choices differ and retain a shortened runtime exit across metadata changes. Laptop Windows/NAS generated preparation smoke now passes after fixture handles close; this evidence is from the earlier qualified a13 merge artifact, not the final source.

Laptop decoder evidence: a generated128-second WAV modulating from C major to C-sharp major at64s produced8B then3B with its boundary at63.855s (145ms early). Input hash unchanged. This validates decoding and timeline generation on the earlier qualified c0ca8635 merge artifact; inferred BPM was unknown on this synthetic chord fixture, and this is not a real-song accuracy or listening result. Full latest-source CI remains required.
