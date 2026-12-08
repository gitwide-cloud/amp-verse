# Task 6: explicitly different selected-FFmpeg preprocessing

2026-12-07; research only. Inspected proposal-publication HEAD `bcf42a05bcbbf8b594d6f32088b1da942577c17e`, existing experiment/oracle tools and prior decoder research. No executable/model ran, binary downloaded, dependency installed, implementation changed, or owner media read. This note records the research supporting the separate generated-fixture experiment.

## Decision and identity

The smallest useful next increment is a generated-fixture developer experiment named **`beat-this-ffmpeg-swr64-k64-c095-v1`**, using the already selected FFmpeg process. Keep the existing HQ reference separately named and unchanged. This is an explicitly different frontend, not a fallback or a SoXR-compatible implementation. The retained Windows binary SHA256 `ed8f66cb877087a96f5bbb40a2944f0e764f2ad8870d5cb647360d912e62bc07` has a saved synthetic probe failure: exit -22, requested resampling engine unavailable. Evidence: [probe receipt](retained-decoder-soxr-probe.json). A successful SWR experiment cannot clear that HQ blocker.

Pinned Beat This averages channels, resamples only when input rate differs from 22050, then casts to float32; its call leaves quality unspecified. [Beat This source](https://github.com/CPJKU/beat_this/blob/b95c8ab0c58c2d9fcfd40508ae8dffbc05ac4f5c/beat_this/inference.py#L251-L258). The pinned python-soxr wrapper defaults to HQ and preserves ndarray dtype. [Wrapper](https://github.com/dofuuz/python-soxr/blob/ebe422ceaf44c240bfc8e43a7e1dc023d9d584ba/src/soxr/__init__.py#L155-L198). SWR has its own filter design; matching output rate or observing similar events does not establish DSP equivalence.

## Proposed explicit pipeline

1. Freeze the configured FFmpeg/FFprobe absolute paths, bytes/hashes and version/build configuration. Decode one explicitly selected MP3 audio stream to native-rate, native-channel `pcm_f32le`. Do not request `-ar` or `-ac` during compressed decode. Initially admit mono/stereo, reject ambiguous streams, malformed/incomplete PCM, nonfinite values and unsupported rates. Preserve normal decoder gapless handling and measure it separately.
2. Independently written AMP arithmetic promotes each f32 sample to f64, computes framewise equal channel mean in channel order, and retains doubles. Do not use FFmpeg's layout-sensitive downmix. Keep the existing native-rate f32 decode/f64 mean oracle checks.
3. Bypass resampling at 22050. Otherwise feed the same executable raw mono f64 input with input arguments `-f f64le -ar SOURCE_RATE -ac 1 -i pipe:0`. Use the following **candidate, not yet qualified** filter as one argv element:

```text
aresample=22050:resampler=swr:tsf=dblp:osf=dbl:ochl=mono:filter_size=64:phase_shift=10:exact_rational=1:linear_interp=1:filter_type=kaiser:kaiser_beta=9:cutoff=0.95:flags=0:dither_method=0:async=0:min_comp=3.4028234663852886e+38:max_soft_comp=0
```

Output `-map 0:a:0 -c:a pcm_f64le -f f64le pipe:1`; cast once to f32 in AMP after validating the collected doubles. Use `-nostdin`, one decoder/filter thread, concurrent bounded stdin/stdout/stderr, deadline and cancellation handling. Do not put paths in filter expressions. Reject filter failure or unexpected negotiated formats rather than retrying another engine.

The pinned option table exposes these formats, engine, Kaiser/filter and compensation controls. Omitting `first_pts` deliberately retains its unset sentinel. `precision`/`cheby` are SoXR-specific, so do not include them. [Pinned options](https://github.com/FFmpeg/FFmpeg/blob/74e4393595cf2b5857f0da925c4e0dd74ea306e5/libswresample/options.c#L36-L110). `dblp` selects double internal filtering, not merely double output. Size64/cutoff0.95/beta9 is a proposed quality/cost choice, not an official HQ preset: cutoff trades high-frequency bandwidth for transition room; increased filter size costs work/delay. Exact rational phases cover the proposed rates (e.g. 147 phases at48000→22050); otherwise the phase cap and interpolation apply. [Pinned filter construction](https://github.com/FFmpeg/FFmpeg/blob/74e4393595cf2b5857f0da925c4e0dd74ea306e5/libswresample/resample.c#L174-L254). Official documentation distinguishes SWR cutoff's 6dB meaning from SoXR's 0dB meaning. [Documentation](https://ffmpeg.org/ffmpeg-resampler.html#Resampler-Options).

## Length, flush and time contract

Read through natural EOF and successful process exit; do not stop when an estimated output count arrives. FFmpeg's filter drains with null input and publishes only returned samples. Its timestamps account for converter delay. [Pinned filter](https://github.com/FFmpeg/FFmpeg/blob/74e4393595cf2b5857f0da925c4e0dd74ea306e5/libavfilter/af_aresample.c#L230-L307). SWR internally reflects tail samples and has special initial buffering; tiny clips are an explicit risk. A source inspection does not establish universal equality to SoXR's rounded length. [Pinned boundaries](https://github.com/FFmpeg/FFmpeg/blob/74e4393595cf2b5857f0da925c4e0dd74ea306e5/libswresample/resample.c#L407-L466).

Retain actual raw-byte count/8 as this variant's output count; report its difference from HQ, including empty output. No trim, `apad`, duration option, artificial silence, `first_pts=0`, timestamp repair, or post-hoc sample-count repair. Event zero is sample-index zero of decoded audio; raw output has no container timestamps. Test impulse alignment rather than subtracting the FIR delay again. Null-input flushing and delay-compensated timestamps are distinct API concepts. [Pinned API contract](https://github.com/FFmpeg/FFmpeg/blob/74e4393595cf2b5857f0da925c4e0dd74ea306e5/libswresample/swresample.h#L279-L316).

## Qualification and acceptance

Run initial developer Linux CI, then exactly the retained Windows executable locally; Linux success does not qualify Windows. Pin each platform's binary, CPU/flags, libraries, thread counts, command, seed, input hashes and reference environment. Fixed arguments establish a reproducible recipe; do not promise cross-build/CPU bit equality.

Reuse all13 resample oracle cases, rates16000/44100/48000, tiny lengths1/513/1001 and8seconds+17, plus22050 bypass. Add impulses at both boundaries, DC, silence, stereo antiphase, sweeps/near-Nyquist tones and generated rhythmic clips. Report actual counts, duration error, finite/peak/RMS, max/RMS waveform delta to HQ, boundary/interior error separately, impulse offset, passband ripple and alias rejection. Preserve failures; changing parameters creates a revised identity.

Use a two-axis comparison: (a) Python/ORT and Rust processing the **same SWR waveform** must retain existing logit tolerances `atol=.001, rtol=.0001`; (b) SWR versus HQ runs the unchanged model/frontend/postprocessor and reports max/RMS/percentile logit deltas, spectrogram/frame counts, beat/downbeat counts and paired event deltas. Initially require equal nonzero counts and every corresponding event within10ms on generated rhythmic cases. Do not reuse waveform HQ parity tolerances as a claim of SWR equivalence, tune thresholds after seeing results, or hide unmatched events through nearest-neighbor matching. Current export acceptance is in [experiment notes](../../Worktrees/beat-proposal-publication/docs/BEAT_THIS_EXPORT_EXPERIMENT.md).

Then add a generated compressed case crossing the1488-frame chunk step, plus pipe fragmentation, repeatability, failed child, malformed input, size/deadline exhaustion and cancellation. Start with30-second/two-channel limits. Real annotated musical accuracy remains a later authorized evaluation; synthetic agreement alone cannot establish it. No worker integration or proposal publication in this increment.

## Permissive Rust alternative

Rubato0.16.2, pinned `c20dfb7fa80fa43d0781312be67efe81f2607219`, declares MIT; its notice must accompany copies. [Manifest](https://github.com/HEnquist/rubato/blob/c20dfb7fa80fa43d0781312be67efe81f2607219/Cargo.toml), [license](https://github.com/HEnquist/rubato/blob/c20dfb7fa80fa43d0781312be67efe81f2607219/LICENSE.txt). It accepts f64, offers sinc and FFT designs, and documents explicit delay removal/final partial-block handling. Disabling its FFT feature can reduce dependency/binary cost. [Pinned README](https://github.com/HEnquist/rubato/blob/c20dfb7fa80fa43d0781312be67efe81f2607219/README.md#resampling-a-given-audio-clip). These are different algorithms and boundary contracts; no primary-source evidence establishes reference-HQ compatibility. It also leaves compressed decoding necessary. Thus it is a plausible future independent variant, not the lighter *reference-compatible* solution. Prefer the existing external decoder for this bounded experiment. Copy no FFmpeg/SoXR GPL/LGPL implementation, add no installer payload, and make no new distribution clearance claim.

## Current qualification increment

The first experiment covers the existing13 boundary/rate cases and two generated
MP3s (44.1/48kHz). It records actual lengths, empty tiny outputs and waveform
deltas. The model checks compare Python/ORT on the same SWR waveform, then
SWR/HQ event counts and timing using the predeclared10ms bound. It does not yet
qualify production input, long/chunked compressed audio, spectral rejection,
impulse alignment or real-song accuracy. No stage repairs output length or
automatically substitutes a different resampler. The candidate is **disqualified**. Native run47970789660 matched44.1kHz
(29beats/12downbeats) but48kHz returned33/13 versus HQ32/12. Python/ORT on the
same SWR waveform matched logits within1.81e-5. This is a preprocessing effect,
not an export mismatch. No threshold, count or output length was repaired.
Receipt: `benchmarks/beat-swr-disqualified.json`.

The regular HQ reference qualification stays unchanged. This separate candidate
runs only when explicitly requested with `--swr-experiment` (or the matching
manual workflow input); failure still exits nonzero and retains its report.
The command is an experiment, never an automatic alternate production route.

Before the numerical rejection, run47970314633 exposed an incorrect `.numpy()`
call on the upstream postprocessor's already-NumPy event array. Corrected to
preserve its actual output, then reran. Review also found early exceptions lost
the receipt; an injected-error regression failed, then passed after the finally
writer was added. Six recipe/failure-receipt and nine binary-process tests pass
locally. The retained Windows decoder accepts the recipe on generated input,
but that probe does not qualify HQ equivalence or model inference.

Regular HQ qualification after rebase onto Library mainb405f499 passed native
run47973352960:41 checker,38 worker,6 host tests (1 fixture ignored), strict
Clippy and15 Python checks. All five actual worker/host cases matched events
at0ms and preserved preparation/audio. Receipt:
`benchmarks/beat-swr-reference-baseline.json`. This does not qualify SWR.
