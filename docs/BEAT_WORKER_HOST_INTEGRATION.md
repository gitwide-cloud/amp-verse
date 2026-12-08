# Generated-fixture beat host integration

Task6 developer acceptance increment. The isolated `tools/beat_this_host_check`
workspace joins the qualified worker, typed response validator and existing
proposal-only preparation transaction. It accepts an explicitly pinned local
worker/manifest and the three independent generated PCM16 oracles. It refuses an
existing output directory and accepts no owner-library argument. Audio is copied
into new private temporary libraries; those fixtures are removed after acceptance.
No inference dependency, model, queue/UI caller or installer is added to the base
player. This is not a published neural analysis pack.

Before execution the host checks the external manifest digest and selected worker
path/size/hash. That trusted worker performs the full pack/model/runtime inventory
checks before native loading. Host expected identities come from the pinned job,
manifest and independent oracle, not the returned worker fields. Native mono,
stereo and60-second/three-chunk cases must match nonempty reference events within
10ms. The host then saves exactly one attributable proposal while active reviewed
BPM/grid, cues, regions and source audio remain unchanged. The original generated
source is hashed again; receipts are bounded and contain no audio.

Process control uses Tokio exit/IO events, a watch notification for cancellation
and a one-shot deadline. There is no periodic process-status or server-query loop.
Input<=64KiB, stdout<=1MiB, stderr<=64KiB; the parent deadline is at most130s.
Windows creates a hidden process in a kill-on-close Job Object before it runs;
Unix owns a process group. Observe the native parent without consuming the tree
wrapper, terminate remaining namespace members on every parent outcome (including
success), then wait at most1.5s for tree cleanup and IO drain. Reporting parent exit
through whole-tree wait alone can hide failure or miss reparented grandchildren.
Cleanup failure is reported explicitly. Losing the
controller pushes cancellation. Process tests use a descendant-held loopback socket
as an event witness; only EOF or ConnectionReset is accepted after cancellation,
never arbitrary IO errors/timeouts. Arbitrary host-process death on Linux remains
unqualified; this is not an unattended reliability claim.

`publish_proposal_claimed_cancellable` preserves the existing publication APIs and
checks a monotonic atomic cancellation flag before work and again at the final
commit guard, after source fingerprinting. A test-only event injected at that real
guard proves late cancellation rolls back both file and SQLite publication without
completing the lease. No callback, allocation or polling is added to the audio path.
The initial cancelled-result test failed against the non-cancellable path, then
passed with the new guard. Full core378pass/5ignored and strict all-target core Clippy passed on Windows.

Current qualification: process tests6pass/1ignored fixture on Windows; the first
attempt had3pass/2fail because Windows reset the terminated descendant socket
rather than sending graceful EOF. Corrected to the two explicit terminal cases.
Fresh review found a parent-exits/live-detached-descendant gap. A new real-process
regression failed against the old host, then passed for both success/failure parent
exits after native-exit observation and unconditional namespace cleanup. Confirmed
against process-wrap10.0.1 source; retain the wrapper/Job Object through cleanup.
Late commit cancellation passed on both storage backends. Full core378pass/5ignored;
strict Clippy also passed. Native Linux run47963223721 passed the real model ->
host -> typed validator -> guarded proposal flow on all three generated cases,
with0ms event differences, exactly one proposal each, and active preparation/audio
unchanged. Worker elapsed0.76/0.74/3.88s and RSS317/324/1071MiB on that runner are
fixture measurements, not production promises. Receipt: benchmarks/beat-host-integration.json.
Artifact16124982424 SHA256160ddcd517f63ab22b0dde7fbe2aa762802b400a6c9c4efe668c6fb6b582699f. Numerical
parity, physical audio, annotated beat/downbeat accuracy and production operation
are separate acceptance claims. Open: abrupt-owner-death
acceptance, production compressed input, resource scheduling, job cancellation/
retry state, model installer/retention, variable-grid approval and consumers.
