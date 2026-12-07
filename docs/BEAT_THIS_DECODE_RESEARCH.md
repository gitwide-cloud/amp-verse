# Beat This: bounded decode and resample parity research

Reviewed 2026-12-07. Research only; no decoder, resampler, runtime dependency,
model pack or installed-app change is implemented by this note. Existing
whole-waveform/frontend and chunk proofs remain distinct from source-file parity.

## Exact upstream file contract

For pinned commit `b95c8ab0c58c2d9fcfd40508ae8dffbc05ac4f5c`,
[`load_audio`](https://github.com/CPJKU/beat_this/blob/b95c8ab0c58c2d9fcfd40508ae8dffbc05ac4f5c/beat_this/preprocessing.py#L6-L23)
first calls TorchAudio with channels last, squeezes singleton dimensions, and
converts the resulting NumPy array to float64 by default. Any exception tries
SoundFile with that dtype, then madmom; exhaustion raises RuntimeError.
Consequently a Beat This commit alone does not identify one decoder/backend.
Fallback libraries and available codecs affect actual input semantics.

[`Audio2Frames.signal2spect` and `File2Beats`](https://github.com/CPJKU/beat_this/blob/b95c8ab0c58c2d9fcfd40508ae8dffbc05ac4f5c/beat_this/inference.py#L243-L287)
connect file loading to this sequence:

1. A two-dimensional `[time, channel]` signal is averaged across axis1. A
   one-dimensional signal is retained; other ranks raise ValueError.
2. If source rate differs from22050, call `soxr.resample` for22050Hz, omitting
   the quality argument. Matching-rate signals bypass resampling entirely.
3. Convert the result to a float32 tensor on the selected device; compute mel.

For normal file loading, the channel mean and resampler I/O therefore use
float64, but the initial successful TorchAudio decode has already rounded to
float32. There is no loudness normalization, gain matching, channel-layout
weighting or clipping in this wrapper. All channels have equal weight. Mean
before resampling and final casting are part of the numerical contract.

An upstream corner case: squeeze on a one-frame multichannel file produces a
one-dimensional channel vector, rather than preserving time/channel identity.
A bounded Rust proof should reject this input rather than claim generic parity.

[TorchAudio2.5 load documentation](https://docs.pytorch.org/audio/2.5.0/generated/torchaudio.load.html)
specifies float32 output by default, channels-last shape when requested, and
backend-dependent format support. Its normalization means sample-type
conversion, not volume normalization. Thus PCM32 decode must reproduce the
float32 rounding before float64 mixing; treating original PCM32 as exact
float64 is a different pipeline. The
[pinned Beat This dependencies](https://github.com/CPJKU/beat_this/blob/b95c8ab0c58c2d9fcfd40508ae8dffbc05ac4f5c/pyproject.toml#L19-L26)
do not pin TorchAudio or SoXR versions. Our developer workflow does:
Torch/TorchAudio2.5.1, NumPy2.1.3, python-soxr0.5.0.post1.

## Resampler details that matter

The exact installed wrapper's
[`resample`](https://github.com/dofuuz/python-soxr/blob/v0.5.0.post1/src/soxr/__init__.py#L155-L200)
default is HQ; ndarray float64 remains float64. It dispatches to the typed
native routine; it is not TorchAudio's resampling transform. Record both
`soxr.__version__` and `soxr.__libsoxr_version__` in future receipts.

Its [native implementation](https://github.com/dofuuz/python-soxr/blob/v0.5.0.post1/src/soxr_ext.cpp#L163-L223)
creates libsoxr with explicit input/output sample type, quality recipe plus
flags0, and default runtime settings. It processes blocks of approximately
48000 output samples, allocates `floor(N*out_rate/in_rate)+1` capacity, flushes
with NULL input, and returns the actual produced length. Capacity is not the
output length. Do not infer a floor/ceil length rule from that allocation.

The [libsoxr API](https://github.com/chirlu/soxr/blob/master/src/soxr.h)
identifies HQ as20-bit quality with linear phase by default. The streaming
constructor defaults to HQ, but `soxr_oneshot` defaults to LQ if no quality
specification is supplied. A future Rust binding must set HQ explicitly,
preserve float64 I/O, consume all input, flush, and retain the actual output
length. Delays and endpoint ringing must be compared directly; shifting,
trimming, or padding outputs to make them agree would invalidate parity.

These are source-derived expectations, not an executed Rust resample result.
Using the same native resampler would establish Rust orchestration parity; it
would not be an independent numerical reimplementation of the SoXR algorithm.

## Existing repository building blocks

Inspected this worktree's code; local paths below are the primary evidence:

| Code | Existing behavior | Reuse implication |
| --- | --- | --- |
| `crates/amp-core/src/analysis.rs` near469 | FFmpeg subprocess produces mono11025Hz f32le; downstream checks incomplete/nonfinite samples | Process/PCM validation pattern only; rate and automatic downmix differ |
| `apps/amp-player/src/sampler.rs:62` | Bounded FFmpeg stereo/device-rate f32le decode with process cleanup and size checks | Useful lifecycle/budget pattern; not this frontend contract |
| `apps/amp-player/src/onnx_stem_stream.rs`, `Output::emit` | Linear interpolation from44100Hz stem output to device rate | Playback interpolation is not HQ SoXR parity |
| `tools/beat_this_ort_check/src/frontend.rs` | Accepts finite mono float32 at22050; lower length513; current30second cap | Receives already prepared PCM; it does not prove any decode/downmix/resample stage |
| `tools/experiment_beat_this_export.py` | Synthesizes already-mono22050Hz waveform; exports hash-verified tensors | Existing fixture/receipt conventions can carry the next independent stage |

No Symphonia, Rubato or libsoxr Rust dependency appeared in the inspected Rust
manifests/lockfiles. FFmpeg `-ac 1 -ar 22050` is not enough evidence of parity:
explicit averaging, sample-type transitions and the selected resampler must be
proved. Do not replace production analysis or playback paths for this proof.

## Smallest next independent proof

Recommendation: first prove **generated PCM WAV decode and channel mean at
22050Hz**, in the standalone developer tool, with an explicit supported subset.
This isolates a new stage without choosing a native resampling dependency.
Keep whole-waveform frontend/chunk evidence separate: a longer generated mono
array extends that evidence, but cannot close file decoding or resampling.

Generate RIFF/WAVE PCM16 little-endian mono and stereo using integer sample
formulas, not owner music or a lossy encoder. Select an explicit TorchAudio
backend for the oracle, fail if unavailable, and assert this first loader path
succeeds; fallback success must not silently qualify the fixture. A tiny bounded
WAV reader can be independent, or an explicit decoder subprocess can emit
unchanged source-rate/source-channel PCM. Whichever is used, identify it in the
receipt and compare its output before averaging. Never request FFmpeg downmix
or resampling for this first stage.

Proposed cases and acceptance (new thresholds are proposals, not measurements):

- Mono integer ramp including -32768, -1,0,1,32767; stereo unequal ramps;
  left-only/right-only impulses; opposite channels; identical channels; silence.
  Use dyadic normalized values to require exact decoded channel values, exact
  float64 mean, exact final float32 waveform and exact sample/channel counts.
- At least one8second rhythmic stereo case through independent Rust decode,
  mean, existing frontend, ORT, chunk merge and global postprocessor. Preserve
  existing mel `atol=.001`, logits `atol=.001, rtol=.0001`, equal event counts
  and maximum timing error10ms. These end-to-end tolerances supplement, never
  replace, exact PCM/downmix checks.
- Exercise lengths513,514,4410 and a declared bound consistent with the actual
  frontend cap. Reject malformed RIFF sizes, truncated sample/frame data,
  unsupported encoding/channel/rate, empty/too-short input, oversized allocation
  and nonfinite floating input if float-WAV is later added. Recognize or reject
  odd-size chunk padding deliberately; do not assume a fixed44byte header.
- Emit hash-verified WAV bytes, decoded channels, float64 mono, final float32,
  mel/heads/events and metadata. Verify expected fixtures cannot be omitted to
  obtain a passing report. Record exact tool/source/model/backend versions.

The honest completed claim would be generated PCM16 WAV parity at22050Hz,
mono/stereo only. PCM24/32, float WAV, FLAC, MP3, multichannel layouts and
fallback decoders remain independent follow-ups.

## Subsequent resampling proof and licensing

Next add generated mono/stereo44100Hz and48000Hz fixtures plus an upsampled
source rate such as16000Hz. Include silence, DC, impulses at start/middle/end,
low/high tones, an above-target-Nyquist tone, stereo cancellation, and lengths
around fractional output boundaries and native block boundaries. Export the
actual upstream float64 resample and final float32 waveform. Require exact
output length and rate; propose float64 max absolute error<=1e-7 and final
float32 `atol=1e-6, rtol=1e-6`, with existing mel/logit/event bounds retained.
Measure candidate output before adopting these limits. Do not relax thresholds
solely because an alternate algorithm fails. Include peak/RMS errors and
endpoint errors, not only aggregate similarity.

The lowest algorithm mismatch risk is an optional developer-only dynamic
libsoxr binding matching the pinned wrapper; explicitly record native version,
build and configuration. An independently implemented permissive Rust
resampler is another experiment, with parity unproven until measured. Neither
choice belongs automatically in the base player.

[Beat This license](https://github.com/CPJKU/beat_this/blob/b95c8ab0c58c2d9fcfd40508ae8dffbc05ac4f5c/LICENSE)
is MIT; retain its existing notice for substantial adapted code. The
[python-soxr license](https://github.com/dofuuz/python-soxr/blob/v0.5.0.post1/LICENSE.txt)
and [libsoxr license](https://github.com/chirlu/soxr/blob/master/LICENCE)
are LGPL2.1-or-later, and the native project flags separate PFFFT terms for
builds using that source. `THIRD_PARTY_NOTICES.md` already limits the Python
package to the isolated experiment. Future runtime binary distribution needs
review of exact linkage, replacement/relinking obligations, corresponding
source and bundled FFT notices before packaging; upstream MIT does not extend
to every dependency. No license assessment here authorizes a new production
runtime dependency or distribution. Synthetic generated fixtures need no
third-party music grant. Numerical parity still establishes no musical accuracy.

## Follow-up: use the existing FFmpeg process boundary for MP3

Reviewed the active `feature/beat-this-wav-decode` worktree on2026-12-07.
The earlier WAV recommendation is now being implemented separately; its CI
result is not established by this research. The frontend's earlier30second cap
in the table above describes the previous milestone; the current worktree has
separate whole-waveform work. Neither change proves MP3 decode/resampling.

**Yes: the next smallest MP3 path can be an external FFmpeg subprocess followed
by explicit Rust float64 averaging.** It needs no new codec implementation and
no base-app dependency. `crates/amp-core/src/lib.rs:441` already resolves audio
tools beside the running executable, then PATH, and hides Windows process
windows. Existing analysis/sampler code demonstrates pipe reading and child
cleanup. For the isolated checker, prefer an explicit provisioned executable
argument and a small bounded adapter; importing the entire base crate solely
for command resolution would enlarge this proof unnecessarily.

Repository packaging/install scripts recognize `ffmpeg`, `ffprobe`, `ffplay`
next to the app. `tools/setup_ci_ffmpeg.py` presently pins Windows9.1 tooling;
the isolated Linux Beat This job provisions distro FFmpeg and selects TORIO6.
These are distinct environments. `THIRD_PARTY_NOTICES.md` still says desktop
audio tools are external; do not treat that sentence as evidence of every
current installer payload. Inspect actual package receipts for a shipped claim.

The proposed command shape for a fixture with exactly one audio stream is:

```text
<explicit-ffmpeg> -nostdin -hide_banner -loglevel error -i <fixture.mp3>
  -map 0:a:0 -vn -sn -dn -c:a pcm_f32le -f f32le pipe:1
```

Do not add `-ac`, `-ar`, gain/filter processing, seek, duration trimming, or an
async timestamp compensator. Probe metadata independently with bounded
`ffprobe` JSON (`sample_rate`, `channels`, stream index); raw PCM contains no
rate/channel header. Require declared supported rate/channels and exact byte
alignment. Reject too much output before allocation growth; on error, timeout
or cancellation kill and reap the child. Drain or cap stderr so it cannot block
stdout. Resolve executables explicitly and pass arguments directly, without a
shell. These are adapter requirements, not implemented changes.

[FFmpeg's command documentation](https://ffmpeg.org/ffmpeg.html#Audio-Options)
describes output audio rate/channel options and explicit stream mapping.
The [TorchAudio2.5.1 backend source](https://github.com/pytorch/audio/blob/v2.5.1/src/torchaudio/_backend/ffmpeg.py#L33-L86)
uses its default audio stream, processes all packets, and for a full normalized
load adds `aformat=sample_fmts=fltp`. It does not request a new rate/channel
count. Therefore source-rate/source-channel CLI float output is a plausible
matching adapter. This is shared FFmpeg decoding through different callers,
not independent MP3 decoder mathematics; actual equality still needs measuring.

Use `torchaudio.load(path, channels_first=False, backend="ffmpeg")` as the
explicit oracle. Export its decoded float32 channels first, then promote each
to float64 and compute the ordinary channel mean. Require exactly matching
rate, channel count and sample count before assessing errors. Start with exact
float32 equality on the same installed libraries; if it fails, diagnose decoder,
SIMD/build, conversion and gapless policy before selecting a numerical bound.
Do not compare lossy decoded samples with the original generated PCM as a
parity test. That tests codec distortion instead of caller parity.

[FFmpeg6.1.1's MP3 float decoder](https://github.com/FFmpeg/FFmpeg/blob/n6.1.1/libavcodec/mpegaudiodec_float.c#L103-L122)
is named `mp3float` and exposes float sample formats; fixed-point or external
MP3 decoders are not automatically interchangeable. Do not force this decoder
only on the CLI side while leaving the reference unspecified. Record/verify
both selected decoders, or explicitly restrict qualification to the observed
same-default build. The
[generic decoding code](https://github.com/FFmpeg/FFmpeg/blob/n6.1.1/libavcodec/decode.c#L285-L367)
consumes skip/discard side data. The
[MP3 demuxer](https://github.com/FFmpeg/FFmpeg/blob/n6.1.1/libavformat/mp3dec.c)
parses encoder padding information. Preserve metadata and test beginning/end
samples: MP3 duration estimates are not a substitute for decoded length, and
manually shifting samples would conceal an encoder-delay mismatch.

### Legal generated fixtures and receipts

Generate a deterministic mono and unequal-stereo signal locally, encode once
with the provisioned FFmpeg `libmp3lame` encoder, and hash those resulting MP3
bytes. Record encoder arguments, build and generated-source hash; perform both
decodes on the same resulting file. Include a no-resample22050Hz case first,
then44100/48000Hz with explicit resampling as a separate comparison stage.
An8second rhythmic fixture plus a short non-frame-aligned fixture with endpoint
impulses exercises actual codec padding. One CBR and one VBR/Xing fixture would
cover more than a single encoder mode. This requires no owner music, recording
rights or externally downloaded song. Do not claim all MP3 variants from two
fixtures. Keep malformed-file failure and resource-limit checks in the adapter.

The [TORIO loader](https://github.com/pytorch/audio/blob/v2.5.1/src/torio/_extension/utils.py#L90-L133)
uses `TORIO_USE_FFMPEG_VERSION=6` to choose the FFmpeg6 extension/library ABI;
it does not choose the CLI executable. The
[utility API](https://github.com/pytorch/audio/blob/v2.5.1/src/torio/utils/ffmpeg_utils.py)
provides library versions and decoder availability. A useful receipt includes:

- CLI resolved path/hash, `ffmpeg -version`, `-buildconf`, `-decoders`, and encoder
  identity; ffprobe path/version and probed metadata.
- Torch/TorchAudio versions, explicit backend, `get_versions()`, actual shared
  libavcodec/libavformat/libavutil/libswresample paths and distro package versions.
- CPU architecture/SIMD environment and thread policy; input/decoded/mono hashes,
  exact sample counts, per-channel peak/RMS errors, and endpoint comparisons.
- MP3/Xing metadata presence and complete command arguments. If CLI and TORIO
  use different library builds, record that difference and qualify that pair
  only. Major version6 alone is insufficient; package upgrades can alter results.

### Direct dynamic SoXR boundary with the least additional code

Keep decoding and resampling separate. A narrowly scoped developer-only dynamic
libsoxr adapter avoids the extra behavior of FFmpeg's resampler wrapper. Load an
explicit library path, fail if missing, and retain the handle for the entire
session. Use the C ABI from the reviewed header, with correct `repr(C)` structs,
`size_t`, C enum and `unsigned long` sizes; do not assume Windows/Linux struct
layouts match. Bound allocation arithmetic before entering native code.

Matching settings are one mono channel, float64 interleaved I/O in and out,
`soxr_quality_spec(SOXR_HQ, 0)`, and NULL runtime spec. Use the constructor
functions rather than hand-filling quality defaults. Query native version and
engine. Process all input, account for actual consumed/produced counts, flush
with NULL input, and delete the handle on every exit. Explicitly bypass the
resampler for22050Hz input as upstream does.
[API and type reference](https://github.com/chirlu/soxr/blob/master/src/soxr.h).

For comparison with python-soxr's full-buffer function, match its internal input
partition size `floor(max(1000, 48000 * in_rate/out_rate))`, output capacity
`floor(N*out_rate/in_rate)+1`, and final flush. This minimizes differences
introduced by calling strategy; the returned produced count is authoritative.
[Exact wrapper native routine](https://github.com/dofuuz/python-soxr/blob/v0.5.0.post1/src/soxr_ext.cpp#L163-L223).
Do not use the C oneshot default quality or FLOAT32 I/O. There is no need to
copy the Python extension or its C++ implementation into Rust.

A significant version boundary: python-soxr's
[build configuration](https://github.com/dofuuz/python-soxr/blob/v0.5.0.post1/CMakeLists.txt#L25-L104)
defaults `USE_SYSTEM_LIBSOXR` OFF, links bundled static libsoxr, and disables
OpenMP for that build. A distro `libsoxr.so.0` may have another source revision,
FFT backend and build options despite reporting the same release number.
Record wheel hash, Python extension hash, `__libsoxr_version__`, loaded native
library path/hash/package, `soxr_version()` and `soxr_engine()`. First measure
wheel-versus-system parity; do not silently rebuild the Python oracle against
the system library and claim it represents the original wheel environment.
A separate explicitly labelled same-library experiment can isolate ABI plumbing.

Using FFmpeg `aresample=resampler=soxr` is a possible later reduced-code
candidate, but is not automatically identical. The
[FFmpeg6.1.1 adapter](https://github.com/FFmpeg/FFmpeg/blob/n6.1.1/libswresample/soxr_resample.c#L28-L54)
constructs quality from precision, may override passband cutoff, and uses its
own buffering/flush integration. Its
[resampler documentation](https://ffmpeg.org/ffmpeg-resampler.html)
specifies swr as the default engine, with SoXR selectable only where built in.
Direct C API matching gives a narrower parity target than guessing filter
options. Existing FFT/mel/model/event limits remain unchanged by this proposal.

The [FFmpeg licensing statement](https://ffmpeg.org/legal.html)
explains LGPL2.1-or-later as the base and GPL implications of enabled optional
parts. The exact provisioned executable's configuration governs its license;
invoking that external tool does not copy its implementation into our crate.
This research proposes no new codec redistribution. Dynamically loading a
provisioned developer libsoxr also does not establish permission to bundle it
in a released runtime: keep the existing LGPL/PFFFT review and corresponding
source/replacement obligations separate. A future optional worker needs its own
complete dependency/license manifest; no base player linkage is proposed.
