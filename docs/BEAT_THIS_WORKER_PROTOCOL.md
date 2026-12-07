# Explicit local-pack beat worker — integration candidate

Task6 first process seam, separate from the base player and the production
analysis queue. tools/beat_this_worker is an isolated Rust workspace. It reuses
the qualified pure WAV/frontend/chunk/event code, requires an externally pinned
local manifest and accepts one bounded JSON request on stdin. No download,
library/preparation writer, implicit model/provider selection or alternate
source route exists. Normal heuristic analysis is unchanged.

Pack: protocol1, exact CPU/OS/architecture, upstream checkpoint hash, runtime
version, worker/model/runtime files and notice files with byte counts/SHA256.
Reject links/reparse points, aliased/duplicate/extra paths, unknown fields and
out-of-bound inputs before loading. Input is currently PCM16 mono/stereo WAV
at22050Hz only, maximum10minutes; unsupported input errors explicitly. Model
and runtime must be supplied locally. No libsoxr, FFmpeg or Python is loaded
by the worker.

Request: protocol1, operation beat-events,32lowercase-hex job ID, absolute source
path, source/pack/base-preparation-revision SHA256. Result echoes identities,
variable beat/downbeat arrays, display-only median BPM, CPU/thread/elapsed/RSS
and hard-limit telemetry. Confidence/meter remain unknown and reviewed isfalse.
Numerical parity does not calibrate confidence or establish musical accuracy.
ONNX Runtime telemetry is explicitly disabled before session creation.
OS memory enforcement follows the existing optional stem worker (Linux address
space / Windows job commit),2048MiB; one-shot120second hard deadline. Parent
still owns process cancellation, source/revision/lease validation and proposal
publication. This binary never publishes analysis itself.

Qualification:34 Windows unit tests and strict Clippy passed after pack alias
protection. The Unix root-link test also runs in native CI.
Independent process qualification is pending: the workflow generates whole-piece
reference events through actual pinned upstream helpers, builds a local test pack,
runs real short mono/stereo and60-second/three-chunk jobs, then rejects malformed
protocol/pack/source identities,
unknown request fields and extra pack members. Reports retain actual event errors
and resource receipts. Crashes/timeouts cannot count as validation success: expected controlled error
exit and matching diagnostics are required. Prior syntax failure was corrected
before rerun.
No runtime/model pack is published or household install modified.

Open: real-process result, cancellation/hostile-wire and protected proposal
integration, Windows model execution, source-rate/compressed production input,
installer/model retention, annotated real-song accuracy, variable-grid approval
and consumers. Existing reviewed-grid publication follow-up PR85 is independent.
