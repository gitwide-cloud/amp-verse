# Android source-event planning backend

Task6 continuation after shared-policy PR148. This is a planning backend, not
completed DJ scheduling or permission to enable model-grid approval.

## Implementation

- `PhoneBeatClock` accepts only a reviewed version1 record bound to the
  preparation hash AND the caller's verified current audio/bundle hash. Explicit
  invalid/future/stale records throw, including changed audio with a manual flag.
  Timing authority uses canonical flat fields only; nested-only reviewed records
  explicitly refuse. Snapshots detach from
  mutable JSON and expose copied arrays. No phone-side analysis is performed.
- `PhoneSourceTiming` keeps Immediate and pairs with no variable record on their
  unchanged host route. Mixed pairs require a source-matched reliable scalar
  partner under the same Core confidence/review rules. A mandatory owner-generation
  predicate guards entry and return. It has no timers, workers, retry or audio I/O.
- Raw metadata is parsed directly, without the old catch-and-empty adapter. Before
  Android's recursive JSON parser, an iterative standard-syntax check enforces a
  4Mi UTF-16 size limit,64-container depth and128-character numeric-token limit.
  Quoted/escaped delimiters cannot hide nesting; lenient/unquoted syntax refuses.
- The JNI function copies typed arrays through jni0.22.4 region calls. Every
  length is checked before any native allocation/copy: maximum30000 per array,
  120000 combined across four arrays, preserving Core's full allowed event range.
  Scalar/variable kinds are explicit. Unknown anchors use a documented NaN sentinel;
  invalid anchors/events/rates/modes refuse the request. JNI errors throw; a numeric
  JNI default is never a successful plan.
- `EventClock` shares observed-coordinate interpolation between Core and JNI,
  including unknown intros/tails and supplied downbeat intervals. Core's reviewed
  timeline transfers its already parsed vectors without copying. Geometry alone
  grants no review/source authority. Legacy scalar half-time routing is unchanged.
- JNI is an Android-only direct dependency, with default/invocation features off;
  it was already pinned in the workspace lockfile. License texts and attribution
  ship in source and APK assets. No model, codec or new dependency version is added.

The internal JNI method's named scalar arguments are a mechanical bridge behind
the host clock snapshot. Both Java and Rust validate it; it is never called on the
PCM callback. A later scheduler MUST check the owner generation again when it
commits/executes a returned launch, and preserve manual controls. Streaming callers
must supply a verified current identity; copying a stale preparation hash is not
verification. No DJ engine call is wired to this backend yet.

## Qualification checkpoint

Core library:382 passed,2 ignored. The first new geometry test compared a
floating bar position bit-for-bit and failed at0.5000000000000001 vs0.5; its
assertion now uses1e-12 tolerance. Production geometry and loudness tolerances
were unchanged; the subsequent policy run passed19/19. Failed logs remain.

A private Windows JVM probe compiles the actual JNI source and uses ONLY a
version-returning bootstrap shim to load the unchanged Java adapter. It is not
the full Android library or production-loader acceptance. The candidate-locked
HotSpot checked-JNI run passed16 tests, including real array transfers, repeated
calls, exact caps, refusal/recovery, scalar partners, stale generations, depth
bounds and canonical-only authority. Every registry version/checksum in this
probe matches the candidate lock. Earlier unpinned probe evidence is retained
separately; it is not the final dependency proof. No Android pass is claimed.

The emulator runner's8 tests pass, including rejecting physical devices before
any CheckJNI mutation and failing if the requested property is not enabled. The
first local attempt imported an older worktree through embedded Python's pinned
search path; the corrected command asserts the imported source path explicitly.
CI uses normal Python. The native workflow now requests/verifies CheckJNI, starts
a new disposable app process and includes seven bridge instrumentation tests,
including actual Android parser depth and mixed-source authority cases.

Evidence: `V:/AMPVerse/Build/android-event-clock-r1/`. Both final source reviews
clear after correcting the depth/nested-authority findings. Core/policy strict all-target Clippy and direct rustfmt checks also pass. The cargo-fmt launcher failed before execution with Windows OS193; direct rustfmt independently checked the same changed Rust modules. Android-target compile,
disposable-emulator JNI and full platform qualification
remain pending. No household app/device, library, music, cues, playlists or
analysis changed. Musical accuracy, phone speakers and live mix timing are unproven.

CI checkpoint: the first exact-source export run48233513381 stopped at
`--locked` because the two standalone Core/model proof lockfiles lacked the
new target-specific JNI edge. Their locks now include that dependency closure;
all previously locked versions/checksums are retained (including errno0.3.15).
Both standalone `cargo tree --locked` resolutions pass. This correction does
not change runtime source or waive/retry an unchanged failure. New exact-source
platform/export results are still required; the failed run remains evidence.

## Android native qualification — final backend source

PR149 source6a8fb41f432938ee615b24a38ef48f9d0daeddd3 merged107935ae.
Actual disposable Android native run48234179105 passed25 instrumentation tests,
including all seven source-event bridge cases. The downloaded artifact receipt
verifies CheckJNI requested/property enabled and identifies both APK hashes.
Android beta48234179175 and corrected model export48234179132 pass. Both
platforms' workspace tests/strict lint pass; broader release packaging/UI were
running at source merge. This does not wire/qualify live DJ scheduling, physical
speakers or LAN latency, and does not enable model approval.
