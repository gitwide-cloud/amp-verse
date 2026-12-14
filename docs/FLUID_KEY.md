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
