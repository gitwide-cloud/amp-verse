# Beat This: bounded whole-piece chunk parity target

Reviewed 2026-12-07 against commit `b95c8ab0c58c2d9fcfd40508ae8dffbc05ac4f5c`.
This extends the developer-only proof in `BEAT_THIS_RUST_EVENTS.md`,
`tools/experiment_beat_this_export.py`, and `tools/beat_this_ort_check`.
It establishes source semantics and proposed acceptance cases, not executed
chunk parity, musical accuracy, production integration, or streaming behavior.
No owner music or installed app is needed.

## Exact split and merge contract

The pinned function is named `split_piece`, not `split_spectrogram`.
[`Spect2Frames.spect2frames`](https://github.com/CPJKU/beat_this/blob/b95c8ab0c58c2d9fcfd40508ae8dffbc05ac4f5c/beat_this/inference.py#L233-L254)
uses chunk size C=1500, border B=6, `keep_first`, and
`avoid_short_end=True` through `split_predict_aggregate`.
At the existing 50fps event rate these correspond to 30s input chunks,
120ms discarded on each side, and a regular stride of 1488 frames/29.76s.

The actual [split implementation](https://github.com/CPJKU/beat_this/blob/b95c8ab0c58c2d9fcfd40508ae8dffbc05ac4f5c/beat_this/inference.py#L90-L135)
for a spectrogram with L time frames is:

- Generate starts `arange(-6, L-6, 1488)`, with an exclusive stop.
- If L>1488, replace only the final start with `L-1494`.
- At start s, slice input `[max(s,0), min(s+1500,L))`; prepend
  `max(0,-s)` zero frames and append `max(0,min(6,s+1500-L))` zero frames.
- Thus L<=1488 produces one chunk of L+12 frames. Longer pieces produce
  full 1500-frame chunks. The operation does not pad every short input to1500.

The source docstring understates regular input overlap: the code gives **12**
frames between regular chunks, because stride is C-2B. Retained interiors
abut. Moving the final chunk left can produce much greater overlap. The actual
short-piece threshold is1488, despite the docstring's wording about chunk_size.
These are deductions from the code above, not alternate algorithms.

[Aggregation](https://github.com/CPJKU/beat_this/blob/b95c8ab0c58c2d9fcfd40508ae8dffbc05ac4f5c/beat_this/inference.py#L138-L230)
removes the first and last6 output frames from each head, initializes each
whole-piece head with -1000, then assigns retained logits to
`[s+6, s+1494)` (the destination slice clips to L). `keep_first` traverses
chunks in reverse so the earliest original chunk wins every shared position.
There is no averaging, maximum, sigmoid, taper, or crossfade. `keep_last`
uses forward assignment; the public wrapper selects `keep_first`.
Each model invocation receives `[1,T,128]`, and the returned batch dimension
is removed before merging. No mask is passed to the model or aggregate helper.
For the valid default split, every original frame is covered; the -1000 initial
value must not conceal an uncovered frame in the Rust proof.

Derived boundary examples (half-open intervals; lengths include zero padding):

| L | Starts | Model input lengths | Retained global intervals before winner selection |
| --- | --- | --- | --- |
| 1 | -6 | 13 | [0,1) |
| 1487 | -6 | 1499 | [0,1487) |
| 1488 | -6 | 1500 | [0,1488) |
| 1489 | -6,-5 | 1500,1500 | [0,1488),[1,1489) |
| 1500 | -6,6 | 1500,1500 | [0,1488),[12,1500) |
| 2976 | -6,1482 | 1500,1500 | [0,1488),[1488,2976) |
| 2977 | -6,1482,1483 | 1500,1500,1500 | [0,1488),[1488,2976),[1489,2977) |

Exact descriptors for the requested boundary cases, derived from the same split
and assignment expressions. `Input source` refers to the original spectrogram;
`logit source` refers to the model output for that chunk. All ranges are half-open.
The signed start is in original-piece coordinates before clipping/padding.

| L/chunk in original order | Signed start | Input source | Left/right zero frames | Actual T | Retained logit source | Global destination |
| --- | --- | --- | --- | --- | --- | --- |
| 1/0 | -6 | [0,1) | 6/6 | 13 | [6,7) | [0,1) |
| 1488/0 | -6 | [0,1488) | 6/6 | 1500 | [6,1494) | [0,1488) |
| 1489/0 | -6 | [0,1489) | 6/5 | 1500 | [6,1494) | [0,1488) |
| 1489/1 | -5 | [0,1489) | 5/6 | 1500 | [6,1494) | [1,1489) |
| 1500/0 | -6 | [0,1494) | 6/0 | 1500 | [6,1494) | [0,1488) |
| 1500/1 | 6 | [6,1500) | 0/6 | 1500 | [6,1494) | [12,1500) |
| 2976/0 | -6 | [0,1494) | 6/0 | 1500 | [6,1494) | [0,1488) |
| 2976/1 | 1482 | [1482,2976) | 0/6 | 1500 | [6,1494) | [1488,2976) |
| 2977/0 | -6 | [0,1494) | 6/0 | 1500 | [6,1494) | [0,1488) |
| 2977/1 | 1482 | [1482,2977) | 0/5 | 1500 | [6,1494) | [1488,2976) |
| 2977/2 | 1483 | [1483,2977) | 0/6 | 1500 | [6,1494) | [1489,2977) |

`keep_first` assignment order is0 for the single chunk;1 then0 for the
two-chunk cases;2 then1 then0 for2977. Consequently at1489 chunk0 owns
[0,1488) and chunk1 owns only[1488,1489); at1500 chunk0 owns[0,1488)
and chunk1 owns[1488,1500). At2977 chunks0,1,2 own[0,1488),
[1488,2976),[2976,2977), respectively. Do not trim input overlap before
inference: its context affects retained logits even when most tail predictions
are subsequently overwritten.
## Masks and events

[`Audio2Frames` and `Audio2Beats`](https://github.com/CPJKU/beat_this/blob/b95c8ab0c58c2d9fcfd40508ae8dffbc05ac4f5c/beat_this/inference.py#L260-L311)
build the spectrogram for the whole signal, split/merge frame logits, and invoke
the postprocessor **once on the complete merged heads**. Splitting waveforms
and independently recomputing spectrogram edges is outside this target.
Discarded chunk borders are not postprocessor masks. The normal inference
wrapper supplies no padding mask, so all L merged frames are valid.

The pinned [minimal postprocessor](https://github.com/CPJKU/beat_this/blob/b95c8ab0c58c2d9fcfd40508ae8dffbc05ac4f5c/beat_this/model/postprocessor.py#L35-L125)
uses seven-frame max pooling (stride1, padding3), equal-maximum retention,
and strict logit>0. Deduplication uses width1 against a running mean,
then divides fractional frame indices by50. Downbeats snap to the nearest
computed beat time with no distance cutoff and become sorted unique times;
with no beats they keep their own times. See the existing event research for
exact tie and endpoint cases and the
[pinned deduplication code](https://github.com/CPJKU/beat_this/blob/b95c8ab0c58c2d9fcfd40508ae8dffbc05ac4f5c/beat_this/model/postprocessor.py#L162-L184).
Chunk-local decoding followed by concatenating events changes pooling,
deduplication and nearest-beat matching at seams.

If masks are later supported, false positions become -1000 **before** pooling,
then boolean mask selection compresses the time axis **after** pooling. Holes
therefore change event indices. Full-valid-only proof may explicitly reject
masks; it must not silently claim generic mask parity. Empty input is also a
separate explicit rejection policy; the split helper creates no chunks at L=0.

## Proposed bounded acceptance proof

Keep this in the standalone checker. Define a checked total-frame bound distinct
from the existing1500-frame per-inference bound; bound chunks, allocations,
fixture sizes and event counts. Retain the per-call bound1500, batch1,128 bins,
finite float32 input/output, fixed50fps, all-valid mask, CPU inference. A finite
long-input bound is a proof limit, not an arbitrary-song claim. The existing
postprocessor's1500-frame validation must be addressed deliberately for merged
heads rather than bypassed accidentally.

Use a clean pinned upstream checkout as the independent Python oracle. Emit
hashed input bytes, signed starts, chunk lengths, padded chunk inputs, per-chunk
heads, merged heads, and float64 ordered event arrays. Compare actual Rust ORT
chunk outputs, actual Rust merge, and actual Rust decoding against those
oracles. Preserve source/checkpoint/export hashes and runtime versions in the
receipt. Existing logit tolerances (`atol=.001`, `rtol=.0001`) and model-event
count equality/time error<=10ms can remain explicit proof thresholds. Exact
synthetic merge fixtures should require identical logits, and synthetic events
should retain the existing1e-12s tolerance; neural logit tolerance cannot prove
correct tie/threshold decisions.

Acceptance cases derived from the pinned operations above:

- Split lengths1,1487,1488,1489,1499,1500,1501,2975,2976,2977 and a declared
  maximum; verify input-index ramps, zero borders, full coverage and tail shift.
- Give overlapping chunks deliberately different per-head logits; prove earliest
  winner at every overlapping position, including the almost-duplicate tail at2977.
- Put high logits only in discarded borders: they must never create merged events.
- Across global seam1488, test unequal peaks within3 frames (one suppresses the
  other), peaks4 frames apart, equal maxima, and adjacent equal peaks1487/1488
  (dedup mean1487.5 =>29.75s). Test a plateau spanning the seam.
- Put a downbeat on one side and its nearest beat on the other, with no local beat;
  test many-to-one snapping across the seam, no beats, no downbeats, and distant
  snapping. Test frame0 and L-1 after padding/discard.
- Include silence/zero logits, tiny positive logits, distinct heads, seeded long
  log-mel input, and generated whole-waveform frontend input. Explicitly reject
  zero/over-limit frames, nonfinite values, malformed shapes and unsupported masks.

## Notices and scope

The pinned [MIT license](https://github.com/CPJKU/beat_this/blob/b95c8ab0c58c2d9fcfd40508ae8dffbc05ac4f5c/LICENSE)
names copyright2024 Institute of Computational Perception, JKU Linz, Austria;
retain the full copyright, permission and warranty notice in the existing
`licenses/beat-this/LICENSE` and preserve its `THIRD_PARTY_NOTICES.md` entry when
adapting substantial source. The
[pinned README License section](https://github.com/CPJKU/beat_this/blob/b95c8ab0c58c2d9fcfd40508ae8dffbc05ac4f5c/README.md#license)
explicitly states that code **and published model weights** are MIT, while noting
copyright or limited Creative Commons terms on some training files. Record the
actual checkpoint provenance separately. This proof adds no model pack,
production neural dependency, resampling/decoder claim, annotated accuracy
claim, library reanalysis, reviewed-grid replacement, or release authorization.

