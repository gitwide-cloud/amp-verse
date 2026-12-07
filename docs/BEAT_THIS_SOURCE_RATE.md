# Source-rate MP3 to beat events — developer proof

Continues Tasks6's isolated parity experiment, not a shipped neural worker.
Schema9 requires10unique model cases: existing seed/frontend/PCM16/22050MP3
cases plus generated stereo MP3s at44100 and48000Hz. Both nonmatching rates
follow the complete chain: explicit FFmpeg decode at the source rate (no-ac/-ar),
float64 channel mean, the qualified HQ SoXR adapter, float32 cast, Rust log-mel,
ONNX inference and global event decoding. Python uses explicit TorchAudio
FFmpeg and the pinned SoXR wheel. PCM, means and resampled doubles must match
exactly before the existing mel/logit/event tolerances are checked.

Decoded source rate/count and post-resample target count are separate fields.
FFprobe must confirm the declared source rate/channels. Native output remains
byte/deadline bounded; source data is limited to30seconds and twochannels in
this proof. Existing source-hash/codec/native-ABI/oracle identity checks remain.
The48k/44.1k signals include silence, stereo cancellation, unequal channels,
percussive transients and a non-hop-aligned end. No owner audio is read.

Local38unit tests, strictClippy and Python syntax passed. Fresh Spec/Standards
reviews found and resolved pre-read bounds ordering; exact mandatory case names
and shapes are now checked, with an absolute16MiB encoded-file cap. Independent
native oracle47933039353 passed on ac6ddef. Generated44100Hz returned27beats/
11downbeats;48000Hz30/14, both0ms event error. Maximum mel error6.1043e-5;
logit error3.6121e-5. Intermediate source PCM, float64 means and resampled
doubles matched exactly. Reports: benchmarks/beat-this-source-rate-*.json. Existing whole-waveform/chunk tests
remain mandatory but are not yet combined with a whole-song compressed input.
Production worker/model-pack integration, bounded long-song decode, protected
analysis proposals and hand-annotated musical accuracy remain open.
