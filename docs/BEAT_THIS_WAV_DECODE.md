# Task6: generated PCM16 WAV decode proof

Developer tool only. Schema6 adds two generated8second mono/stereo PCM16 WAV
cases at22050Hz. Python explicitly selects TorchAudio's ffmpeg backend and
requires exact channel decode against the integer source. It promotes decoded
float32 to float64, averages channels, then casts float32. Rust independently
parses a bounded RIFF/WAVE PCM16 subset and requires exact equality with that
mono PCM before the existing frontend/model/event comparisons. Decoded
interleaved channels and float64 means are also hash-verified and compared
exactly. Mandatory unique mono/stereo names and channel counts prevent one
case from silently replacing the other. Three frontend
cases, including two WAV cases, are mandatory before success can be reported.

The reader deliberately supports only PCM16,1/2channels,22050Hz, at least2frames.
It rejects inconsistent RIFF/chunk lengths, duplicate format/data chunks,
unsupported formats/rates, incomplete frames and oversized input. Unknown chunks
are skipped with checked odd-byte padding. It is not a general audio decoder;
MP3/FLAC/PCM24/PCM32, resampling and production worker/pack remain open. No new
dependencies, owner file reads, library/preparation writes or app installation.

Local30tests and Python syntax passed; strictClippy and independent Python/Rust
qualification results must be recorded before claiming decode parity. Existing
whole-waveform and chunk proofs remain mandatory and unchanged.

This is the first decode increment, narrower than the full research proposal.
The composed cases run the single-call frontend/ORT/event path; joining decoded
WAV to the whole-piece merge remains a follow-up. Local decoder tests cover
513/514/4410 lengths, signed endpoints, stereo cancellation and odd metadata;
the Python fixtures additionally include silence, identical/opposite channels
and left/right impulses. Full-bound/larger format and resample oracles remain
open. Synthetic tests do not establish musical beat/downbeat accuracy.

First independent run47911076484 failed before decode: the hosted environment
exposed no TorchAudio backend. Evidence archive is retained at Build/beat-this-
export/wav-decode-failed-evidence.zip. The workflow now explicitly installs
Ubuntu24.04 FFmpeg6 and selects TORIO_USE_FFMPEG_VERSION=6, asserts the
backend exists, and reports linked library versions. This is development-only;
no decoder substitution or application dependency was introduced. New parity
qualification remains pending.

Decoder provisioning follows the version-specific primary installation contract:
https://docs.pytorch.org/audio/2.5.0/installation.html#optional-dependencies .
The selector is TORIO_USE_FFMPEG_VERSION for this pinned release.

## Qualified first decode increment

Source6e78a3b passed independent workflow47911538214 after explicit backend
provisioning. Both mono/stereo fixtures matched exact interleaved decode,
float64 means and float32 mono. Each had17beats/16downbeats and0ms event
differences; these are synthetic parity counts, not accuracy labels. Maximum
melerror0.0000703894 and maximum modelerror0.0000333787 remained within the
existing bounds. Local30tests/strictClippy/Python syntax passed. Fresh reviews
found no parser bug; missing intermediate and identity checks were fixed.
Verbatim Python/Rust reports and archive provenance are in docs/benchmarks/
beat-this-wav-decode-*.json. Broader app inputs are unchanged from240b204;
redundant app runs were canceled, not reported as passes. Broadrun47907895087
was retained. MP3, resampling, whole-WAV chunk joining, full-bound qualification,
optional packaging and annotated musical accuracy remain open.
