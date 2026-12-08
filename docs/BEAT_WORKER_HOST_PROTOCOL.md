# Beat worker host response contract

Task6 integration increment after PR87 (real-process worker parity) and PR88
(proposal-only publication). `amp_core::beat_worker_protocol` validates at most
1MiB of JSON against a pending job and its independently verified model pack.
It contains no inference, file/network IO, process launcher or neural dependency.

Bind job nonce, worker-input hash, pack/model/runtime hashes and preparation
revision. Require exact native PCM shape, expected frame/chunk geometry, CPU
threads/telemetry settings, unreviewed state, unknown confidence/meter and the
worker resource contract. Events must be finite, strictly ordered and within
source duration. Display median BPM must agree with those events. Unknown fields,
malformed JSON and out-of-bound input are rejected. A validated result has private
fields and can expose only its events, display tempo and serializable proposal.

Worker input can be an encoded snapshot rather than the owner's original MP3.
Its hash does not authorize publication: host integration must separately retain
the original audio fingerprint and exact preparation snapshot, own cancellation,
and use the existing guarded proposal writer immediately before commit. Neither
this parser nor fixture acceptance establishes that end-to-end integration.

Tests use three captured generated worker responses from native run47949009127
(evidence artifact16118372692), not owner music. Adversarial cases cover identity,
shape/provider, status/telemetry, resource receipts, duplicate/decreasing/negative/
out-of-duration events, unknown fields and size bounds. All368 core tests passed
(5ignored), including five new protocol tests, and strict all-target core Clippy
passed on Windows. Fresh Spec and Standards reviews found no issues. First Clippy
run rejected a redundant unit expression; it was removed before the passing run.
Rebased immediately onto PR82 registered-catalog initialization, with the three
task commits unchanged by range-diff; all376 combined core tests (5ignored) and
strict Clippy then passed. Receipt: benchmarks/beat-worker-host-protocol.json.
No production caller, default model selection, UI activation or installer is added.
