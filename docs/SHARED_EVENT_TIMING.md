# Shared source-event launch policy

Task6 prerequisite for Android parity: move the existing reviewed-event launch
decision into `amp-dj-policy`, which Android already ships, without importing
Core analysis, codecs or model runtimes into the base Android policy library.

`SourceClock` supplies observed beat/bar coordinates and explicit phrase anchors.
The host adapter owns source identity, review state and reliable scalar-partner
validation. Unknown intro/tail coordinates and missing anchors remain unknown.
`Alignment` validates the launch request and chooses the last compatible outgoing
boundary, checking actual local intervals at the effective playback rates and
beat-phase tolerance. It does not continuously warp audio or approve proposals.

Core remains the production adapter for desktop/server. Its all-scalar branch
keeps the existing `safe_grid_at_rates` half-time/rate policy unchanged. Reviewed
variable records still pass through `Timeline::read`, including source identity
and version checks; invalid records never fall into the scalar branch.

`Timing` moves to the shared policy and is re-exported from its original Core
path, retaining every variant, default, label and serialized representation.
No current caller changes its public interface. No callback, cue, preparation,
playlist, file, model or household installation is changed by this extraction.

The policy also rejects unrepresentable effective intervals (division overflow
or underflow) rather than accepting a NaN comparison. This only tightens invalid
numeric inputs; existing finite musical ranges retain the same decisions.

The eight Core event-alignment integration test bodies are preserved unchanged.
New policy checks cover rates, supplied 3/5-beat bar coordinates, explicit phrase
anchors, immediate mode, invalid requests and unrepresentable intervals.

This is not completed Android support. Android still needs a validated native
clock adapter, JNI wiring, engine scheduling, source-change invalidation and
cross-device tests. Model-grid approval remains disabled. No musical-accuracy or
physical-listening acceptance is implied.

## Qualification checkpoint

All17 `amp-dj-policy` library tests passed locally, including the three new
shared-alignment checks. Both Spec and Standards reviews clear. The unchanged
eight Core integration tests are still compiling at this checkpoint; final
Windows/Linux/Android source qualification is pending. Evidence:
`V:/AMPVerse/Build/desktop-variable-timing-r1/shared-policy-r1.log` and
`shared-policy-core-r1.log`. Do not infer Android wiring or musical accuracy.
