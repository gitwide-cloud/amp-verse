# Task 6: whole-waveform frontend proof

This developer-only increment joins the existing frontend and whole-piece chunk
proof. It adds one generated 60-second mono 22050 Hz signal with a non-hop-aligned
endpoint and impulses around both model seams. The pinned upstream frontend
processes the whole waveform once; Rust must reproduce all mel frames within
0.001, then run bounded model chunks and global event decoding against the same
reference logits/events. No independently padded audio chunks are allowed.

The old 30-second frontend entry remains bounded. The explicit whole-piece entry
accepts at most 30000 centered frames, matching the planner. Inputs must be finite.
Schema 5 retains the nine existing chunk oracles and adds this tenth waveform
case. No file decoder/resampler or production optional worker is introduced.
The decoder research in BEAT_THIS_DECODE_RESEARCH.md defines the next separate
proof; full-song musical accuracy still requires annotated recordings.

Local tests, strict Clippy and independent Python/Rust parity must be recorded
before this increment is qualified. No owner audio, cues, preparation, app
installation or RC37 assets are changed.

## Qualification

Source921be9b:24localtests and strictClippy passed. Fresh Spec review's missing-
waveform bypass was fixed and regression-tested; Standards review had no hard
findings. Independent Python/Rust workflow47909053606 passed all10chunk cases.
The whole-waveform case produced155beats/49downbeats with0ms event deltas;
mel maximum error0.0000455976 and chunk/merged logit maximum error0.0000538826.
These synthetic event counts are parity observations, not musical truth labels.
Verbatim report and archive provenance are in docs/benchmarks/beat-this-whole-
frontend-{rust-report,provenance}.json. No owner recordings were read.
