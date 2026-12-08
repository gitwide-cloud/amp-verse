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
out-of-bound inputs before loading. Input accepts PCM16 or finite float32 mono/stereo WAV
at22050Hz (classic/exact extensible float headers), maximum10minutes; unsupported input errors explicitly. Model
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

Initial PCM16 qualification:34 Windows /35 Linux worker unit tests, strict Clippy on both,
and6 Python harness tests passed. Native run47949009127 exercised the actual
model/runtime/worker in a separate process. Short mono/stereo each produced
17beat/16downbeat events; the60-second,3001-frame/three-chunk input produced
236/65. All event timing differences were0ms against pinned upstream output.
Elapsed times were1.07s,1.07s and5.82s on that CI machine; peak RSS was322,
319 and1135MiB respectively, below the2048MiB address-space limit. These are
fixture measurements, not production speed/memory promises or real-song accuracy.
Thirteen invalid identity/request/pack invocations exited with the expected
controlled error, rather than a crash or deadline. Generated source hashes stayed
unchanged. Receipt: benchmarks/beat-this-worker-process.json; evidence artifact
16118372692 SHA256a805bc7286c5966dc694b09fc12c26c9449ea47350701857dc1d899d143a274f.
The first native attempt47947988236 failed in the new Python oracle before
worker execution (upstream aggregate returns a tuple). Corrected using the same
head order as the existing qualified oracle, with a regression test; the failed
run remains in history.
No runtime/model pack is published or household install modified.

Hostile-wire/cancellation and protected-proposal integration are qualified
separately in `BEAT_WORKER_HOST_INTEGRATION.md`. Float-input qualification:
`BEAT_FLOAT_INPUT.md` (five independent generated worker/host cases).

Open: Windows model execution, source-rate/compressed production input,
installer/model retention, annotated real-song accuracy, variable-grid approval
and consumers. Existing reviewed-grid publication follow-up PR85 is independent.
