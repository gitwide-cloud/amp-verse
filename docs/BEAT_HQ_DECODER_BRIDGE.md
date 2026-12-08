# Explicit HQ decoder bridge — Task 6 increment

This extends the isolated host proof, not the installed analysis queue. It uses
explicit absolute FFmpeg/FFprobe paths and pinned SHA256; no PATH discovery,
download, alternate decoder, sample trimming or output-length repair. The
existing worker remains native-rate WAV only. Base playback is unchanged.

The parent probes exactly one mono/stereo MP3 stream at22050/44100/48000 Hz,
decodes native float32, promotes to float64, averages channels equally and uses
SoXR HQ only when the native rate differs. A final float32 cast supplies a
bounded owned WAV snapshot. Explicit format negotiation keeps stereo arithmetic
in double precision. Source/tool hashes are checked before and after decode.
Unsupported/mismatched inputs fail; no alternative engine is attempted.

The existing event-driven process owner now accepts an explicit PCM stdout cap;
worker JSON retains1MiB, stdin64KiB/stderr64KiB and lifecycle cleanup unchanged.
PCM is capped at the existing ten-minute model limit. The host compares samples
against independent Python decode/mean/HQ output before actual model inference,
then writes only a guarded proposal for the original compressed song. Decoded
snapshots are temporary; original audio and active preparation must stay intact.
Proposals carry original/input hashes, native geometry and decoder provenance.

Independent Windows prerequisite: exact publisher Gyan9.1 full archive
(75452955bytes, SHA2561a86f2c8b51b4990ae9a0b0f8bd4f345f5c79389d293ac3fda128a58ec507b16),
external EXE SHA2563ab4a9c404504ebff6662d6a48661db952f88ee7fb7d5949a711cad7a763b2cf.
All12 generated non-native-rate boundary/length cases matched an isolated
Windows python-soxr0.5.0.post1 oracle exactly, including sample counts; generated
MP3 single-filter conversion matched native decode/f64 mean/HQ exactly at all
three admitted rates. Receipts: `benchmarks/windows-external-hq-resample.json`
and `benchmarks/windows-external-hq-mp3.json`. No Windows model execution is
claimed by those waveform checks.

The private developer decoder is GPLv3 and is neither installed nor bundled.
Publisher sources: https://www.gyan.dev/ffmpeg/builds/#libraries and the exact
https://github.com/GyanD/codexffmpeg/releases/tag/9.1 . Production redistribution
and source obligations are a separate decision; no GPL/LGPL implementation is
copied into AMP. Existing household decoder selection is untouched.

Qualification passed: Windows10 host tests (1 owned-process fixture ignored)
and strict Clippy; Linux native run47977112857 passed41 checker,38 worker,
10 host tests (1 fixture ignored), strict Clippy and15 Python checks. All nine
actual host/worker cases matched pinned upstream events at0ms, with exactly
one proposal each and active preparation/audio unchanged. The 60-second MP3
crossed three model chunks. Receipt: `benchmarks/beat-hq-decoder-bridge.json`.
Fresh Spec/Standards reviews found no issues. The first Windows large-output
test counted an ASCII x in the test harness label; using a binary fixture byte
removed that ambiguity, then all tests passed. The
five WAV baseline cases remain available explicitly; decoded mode requires all
four MP3 cases (including60seconds/three chunks) plus those five. Missing decoder arguments never reduce the
decoded-mode requirement. Open: production caller/model pack, resource admission,
Windows inference, abrupt Linux parent-death acceptance and hand-annotated
musical accuracy. Synchronous bounded file hashing is not a prompt-cancel I/O
latency claim. Task0 file splitting remains postponed for Task32.
