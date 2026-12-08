# Native float input for the optional beat worker

Task 6 decoder bridge increment, isolated from installed applications.

The shared bounded WAV reader accepts PCM16 and finite IEEE float32, mono or
stereo at 22050 Hz. Float supports classic 16/18-byte format chunks and exact
40-byte extensible headers with the float GUID, 32 valid bits and a matching
or unspecified channel mask. Other encodings, rates and malformed formats fail
explicitly. Samples retain float precision and headroom; stereo uses a float64
equal-weight mean before float32 frontend input. No resampler is selected here.

The byte bound covers the existing ten-minute sample limit at stereo float32;
the worker releases encoded input before creating model tensors. Existing
2048 MiB process limits and 120-second deadline remain in force.

Qualification must include existing PCM16 cases plus independently encoded
float32 mono/stereo with non-16-bit values and samples beyond unity. The pinned
Python frontend/model/postprocessor supplies expected events; actual isolated
worker and host-to-proposal checks must compare every case, preserve source
hashes and leave active reviewed preparation unchanged. No claim of musical
accuracy follows from numerical parity.

Before: the precision/headroom regression failed with “Expected one PCM16
format chunk”. Nine bounded-decoder tests pass. Windows: 37 worker, 41 checker, 6 host
tests (1 owned-process fixture ignored), strict Clippy and 6 Python harness
tests passed. Linux native run47968408582 passed 38 worker, 41 checker,
6 host tests (1 fixture ignored) and strict Clippy. All five actual worker
and host cases matched pinned upstream events at0ms; every host case saved
exactly one proposal while preserving active preparation and audio. The
retained Windows FFmpeg produced mono/stereo float WAVs that this reader
decoded at2205frames each (no resampling or model execution). Receipt:
`benchmarks/beat-float-input.json`. Fresh Spec/Standards reviews found no issues.
The first strict Windows lint found constant chunks_exact in the new test;
corrected to array chunks, then passed. A separate transient Windows loader193
interrupted one lint launch; the same driver ran directly and the unchanged
command subsequently passed. No failed/cancelled run is counted as passed.

This does not activate a production analysis caller or publish a model pack.
The retained Windows FFmpeg decoder was separately probed using generated
silence: its selected SoXR engine is unavailable (exit -22). A qualified,
explicit preprocessing recipe is still required for compressed/source-rate
production input. No automatic alternate decoder or resampler is introduced.
