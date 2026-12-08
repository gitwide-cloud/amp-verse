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
format chunk”. Nine bounded-decoder tests now pass in the direct Rust harness;
full worker/checker/host and native-model checks are pending on this branch.

This does not activate a production analysis caller or publish a model pack.
The retained Windows FFmpeg decoder was separately probed using generated
silence: its selected SoXR engine is unavailable (exit -22). A qualified,
explicit preprocessing recipe is still required for compressed/source-rate
production input. No automatic alternate decoder or resampler is introduced.
