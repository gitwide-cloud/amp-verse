# Task 6: minimal Beat This event research

Developer proof only, following the bounded Rust log-mel frontend. This research
establishes a parity target; it does not qualify real-song accuracy, production
packs, whole-track processing or a release. The base player must retain no neural
dependencies. Library PartB31-41/43 and RC publication belong to their existing
owners.

## Pinned behavior

Reviewed 2026-12-07 against
[postprocessor.py, pinned source](https://github.com/CPJKU/beat_this/blob/b95c8ab0c58c2d9fcfd40508ae8dffbc05ac4f5c/beat_this/model/postprocessor.py#L35-L125)
and its [deduplicate_peaks helper](https://github.com/CPJKU/beat_this/blob/b95c8ab0c58c2d9fcfd40508ae8dffbc05ac4f5c/beat_this/model/postprocessor.py#L162-L184).

Minimal mode consumes logits directly, independently per head. Invalid-mask
positions become -1000 before pooling. Pool kernel7/stride1/padding3 keeps
values equal to the local maximum, then requires strictly >0. At50fps the
radius is3frames/60ms; the source's70ms comment is not the numerical rule.
All equal maxima survive. Boolean mask selection then compresses frame indices.
Both heads use width1 deduplication: compare the next index against the current
running mean, joining when distance <=1. This is not comparison with the previous
index. Fractional means are retained, then divided by fps. Window size is fixed
if fps changes. Unbatched input returns two arrays; batched input returns tuples
of arrays. Default mask includes every frame. There is no input validation.

## Supporting primitive semantics

[PyTorch max_pool1d](https://docs.pytorch.org/docs/2.15/generated/torch.nn.functional.max_pool1d.html)
defines implicit boundary padding as negative infinity, distinct from the
explicit masked-position sentinel. Endpoint windows therefore contain only
in-range competitors for finite inputs.

[NumPy argmin](https://numpy.org/doc/stable/reference/generated/numpy.argmin.html)
chooses the first minimum. Matching occurs in float64 seconds, so an exact
computed tie selects the earlier beat; nominal mathematical midpoints can differ
through floating-point rounding.
[NumPy unique](https://numpy.org/doc/stable/reference/generated/numpy.unique.html)
returns sorted unique values.

## Parity cases

The following expected cases are deductions from the pinned operations, awaiting
execution against the fixture oracle. Use negative background logits and adequate
spacing unless stated otherwise. Times are seconds at50fps.

| Case | Expected result |
| --- | --- |
| Single positive endpoint; one-frame positive input | Endpoint survives; frame0 gives0s |
| Negative, zero, smallest positive finite logit | First two absent; positive survives if maximal |
| Unequal peaks3frames apart | Smaller suppressed |
| Unequal peaks4frames apart | Both survive |
| Equal positive indices0,2 | Both survive, at0 and0.04s |
| Constant positive indices0..3 | Dedup means0.5,2.5; times0.01,0.05s |
| Mask hole between original indices0,2 | Pool first; compressed retained indices0,1 can merge |
| All-false nonempty mask | Empty event arrays |

Downbeats snap to the nearest beat without a distance limit; duplicates collapse.
With no beats they remain at their own times. Test no-downbeat, no-beat,
many-to-one snapping, far-away snapping, and a computed midpoint tie. Compare
ordered arrays and counts, including fractional times, rather than rounded grids.

## Provenance and bounded implementation

The pinned [MIT license](https://github.com/CPJKU/beat_this/blob/b95c8ab0c58c2d9fcfd40508ae8dffbc05ac4f5c/LICENSE)
is copyright2024 Institute of Computational Perception, JKU Linz, Austria.
Copies or substantial portions require its copyright and permission notice.
Record independent Rust implementation provenance and retain applicable notices;
this code license alone does not establish checkpoint or training-data rights.

Recommended proof contract: equal finite heads, fixed50fps, nonempty bounded
frame count, and explicit mask support or explicit rejection. Test length1 and
shorter-than-kernel inputs. Reject NaN/infinities and mismatched shapes explicitly;
those exclusions are deliberate limits, not upstream parity claims. Empty time
axes and zero batches need explicit policy rather than assumptions about pooling
or executor behavior. Reference versions and source hash belong in receipts.

A direct seven-point scan is linear in frames. Bound frames/events before
allocations; straightforward nearest matching is quadratic in beat/downbeat
counts, acceptable only within declared bounds. Avoid unconstrained batch
threading in the isolated checker. Chunk boundaries need neighboring context and
cross-boundary deduplication; this proof should not claim streaming parity.
Small logit errors near zero, tied maxima or nearest-distance ties can change
event counts, so logit tolerance alone cannot prove event parity. Generated
adversarial head fixtures plus the existing generated-waveform comparison should
exercise the actual Rust path, without music-file reads or installed-app changes.
