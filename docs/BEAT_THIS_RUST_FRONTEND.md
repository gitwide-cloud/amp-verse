# Task 6: bounded Rust frontend proof

This extends the merged developer export proof (PR63). It is not a production
analyzer, model pack or change to the base player. RC37's source cut predates
this work; it is independent of that release and the Library rebuild.

The standalone Rust checker now computes log-mel frames directly from a
hash-verified generated mono waveform, instead of receiving only Python's
spectrogram. It compares those frames with the upstream frontend, then feeds
its own frames into ORT and compares both model heads against PyTorch.
Fixture schema2 requires one actual waveform case, so dropping that case
cannot produce a passing frontend claim. The four existing variable-length
spectrogram cases remain.

## Independent implementation

Parameters follow the pinned Beat This frontend:22,050Hz mono, periodic Hann
window1024, centered reflection padding, hop441, magnitude divided by
sqrt1024,128Slaney triangular mel filters between30and11,000Hz without area
normalization, then `log1p(1000 * magnitude)`. Output is frame-major.

Source references:
[Beat This preprocessing](https://github.com/CPJKU/beat_this/blob/b95c8ab0c58c2d9fcfd40508ae8dffbc05ac4f5c/beat_this/preprocessing.py),
[TorchAudio2.5.1 spectrogram/mel definitions](https://github.com/pytorch/audio/blob/v2.5.1/src/torchaudio/functional/functional.py).
The implementation is independently written from those parameters and standard
window/filter definitions. RealFFT3.5.0 (MIT/Apache) is already used by AMP's
optional stem worker; here it is a dependency only of the isolated developer
tool, with its own lockfile. Production manifests are unchanged.

Input must be finite mono PCM at22,050Hz,513samples through30seconds. It is
explicitly rejected outside those bounds; no alternate decoder, resampler,
grid or inference path is chosen. This function does not decode MP3s or
resample arbitrary inputs. Full-track streaming and internal chunk-context
handling remain future work. The checker still limits model windows to1500
frames; the standalone frontend can produce1501frames for exactly30seconds.

## Qualification

Four local Rust tests pass: exact silence/frame layout, centered endpoint
reflection, bounds/non-finite refusal, and bass/high-frequency band placement.
Strict Clippy passes locally using the configured AMP Cargo cache. The earlier
registry-unpack error belonged to the older alternate cache; it is not a
current compiler failure. Python syntax compilation also passes.

CI will compare the generated audio's mel values with an absolute0.001 bound,
then run Rust-generated input through the same pinned model using the existing
logit tolerance. That numerical comparison has not yet run. No real-song
accuracy, Rust postprocessor, whole-song chunk parity, source decoding or
production packaging result is claimed.
