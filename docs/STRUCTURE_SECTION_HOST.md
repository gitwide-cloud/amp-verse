# Section host transport increment

The shared `amp-structure-host` now has bounded entries for one native SCNet CPU
window and one section-worker request. These reuse its existing owned process
tree, bounded streams, pushed cancellation and cleanup. Beat JSON and decoder
limits are unchanged. There is no process-status polling.

`run_stem_chunk` accepts at most 485,100 stereo float32 frames plus a 1,024-byte
header (about 11 seconds at 44.1 kHz); four output parts have a separate explicit
cap. The offline chunk deadline is 60 seconds. `run_section` allows a 16 KiB
request and a 250-second host deadline, leaving cleanup margin after the child's
240-second deadline. Both retain bounded stderr and terminate their owned tree
on cancellation, deadline or a failed stream.

`stem_window::Request` retains identity and frame count, encodes the existing
native SCNet request and validates its response. It requires CPU execution,
the explicit 3 GiB native memory policy, four correctly ordered finite stereo
parts and exact payload length. Stereo means use f64 arithmetic and return mono
bass/drums/other/vocals in the section frontend's feature order. Source and model
selection are the caller's responsibility; this parser cannot authenticate a
worker or establish the source song's identity by itself.

The native separator already emits vocals/drums/bass/other. The existing saved
cache combines parts into vocals/instruments/drums; that three-part MP3 cache is
not input to this four-part protocol. SCNet separation is an explicit variant
of the upstream Demucs-based analysis pipeline and needs its own musical checks.

This increment does not start separation, install components, assemble a complete
song, render labels or publish preparation. The next caller must verify selected
executables/model/runtime assets, admit memory/concurrency, snapshot source and
revision, overlap raw windows, own temporary files and pass cancellation through
both workers. Only a validated result may reach the existing guarded proposal API.
Whole-song capacity and musical accuracy remain open. No owner data is changed.

## Selected native separator increment

`separator::Separator` verifies the explicitly selected worker and pinned SCNet
model, uses the selected section pack's verified runtime/support files, and
launches one CPU request with the existing 3 GiB native worker policy. Assets are
checked again before accepting its output. No tools are found on PATH and no
model is downloaded by the host.

`separator::Admission` requires 4 GiB available memory and shares the beat host's
single-job gate. Hold it for the complete song job and pass it mutably through
separation stages. Its drop releases admission on errors and cancellation. This
is a per-process admission guard, not a claim of a machine-wide resource broker.

The `separate_window` diagnostic and generated-stereo qualification exercise the
selected native worker, four-part reconstruction, source preservation and
existing-output rejection in disposable storage. PR200 passed actual native
execution on Windows and Linux for a one-second generated source. This is
operational evidence, not musical or maximum-window accuracy.

## Complete snapshot assembly increment

`section_audio::Assembly` plans 485,100-frame windows with 22,050-frame overlap.
It validates every four-part mono result before changing state, blends the
retained tail linearly, and emits every source frame exactly once. The final
partial window is retained, including a one-sample tail; an incomplete stream
cannot finish. It keeps only the pending half-second tail between calls.

`section_stems::separate` streams an explicitly selected stereo float32/44.1kHz
snapshot through the selected separator. It holds the caller's admission for
every window, checks the full snapshot hash before and after execution, and
writes four raw mono files into a newly owned temporary directory. Errors and
cancellation discard that directory; dropping a successful artifact also cleans
it. This does not reuse or alter saved MP3 stem caches.

The complete input bound matches the existing frontend: 14,450,688 source frames
(327.68 seconds). Longer input is rejected, never truncated. The four stem files
use at most 231,211,008 bytes per job; this is a size bound, not a free-disk
guarantee. Each native process still has its 60-second deadline and 3GiB policy.
Whole-song capacity at the bound remains unqualified. The generated diagnostic
now includes two native windows and checks their join, one-sample tail and
temporary-file cleanup; those new results are pending.

Compressed-source decoding, section classification and guarded preparation
proposals are not connected by this increment.

## Owned section-worker stages increment

`section_inference::classify` runs the prepared-stem frontend followed by all
eight section folds through the same owned, cancellable process transport. The
selected worker pack is rechecked before and after each stage. Every response
must match the source/revision/job identity, shape, hashes, recipe and native
resource policy. Inference additionally checks all eight model identities,
runtime, CPU provider and thread settings. Output files stay in the owned stem
directory; the host checks their exact byte counts, fingerprints and finite
float values before returning raw logits.

The caller still owns the complete source/revision check before handing a
proposal to the library. This layer returns row-major raw `[T,13]` values and
can decode unreviewed functional suggestions; it never grants authority to
replace saved preparation. It uses
the existing admission and 2GiB/240-second isolated-worker policy. The diagnostic
can explicitly request `--classify` to execute separation, frontend and inference
over the generated two-window snapshot; these combined results are pending.
Compressed decoding, UI and guarded proposal publication remain open. No neural
model is loaded into the base player.

`amp_core::functional_sections` independently postprocesses the documented
All-In-One head order (start/end/intro/outro/break/bridge/inst/solo/verse/chorus).
It uses stable sigmoid/softmax, explicit peak contrast and spacing, then averages
label probabilities over each section. Its97-frame local peak and12-second
nonmaximum windows follow the reference scale, with independent plateau and
contrast handling; upstream decoder parity and musical accuracy are not claimed.
Sections below0.2 top-label confidence remain unknown instead of forcing a label.
Boundary peaks within half a second of a file endpoint are ignored; endpoint
activation must not manufacture a20ms section. Internal odd bar counts remain intact.
Boundaries snap to supplied downbeat events when available. Bar counts use the
observed interval count, keeping odd lengths; missing events leave counts unknown.
`start_bar` is relative to the first supplied event, not a claim to have found
the song's absolute first bar. Exact audio duration retains a partial final hop.
Tests cover a9-bar chorus, a steady verse with no invented chorus, snapping,
extreme finite logits, malformed grids and exact tails. EDM build/drop annotations
and Profilev3/UI integration remain open.

## Compressed-source increment

`section_decode::prepare` accepts an explicitly selected MP3 and verified
ffmpeg/ffprobe tools. It checks one mono/stereo stream at22050/44100/48000Hz,
decodes float stereo at44100Hz, duplicates mono without automatic attenuation,
and explicitly requests soxrHQ when conversion is needed. Native44100Hz input
is not resampled. A missing codec/filter is an error; no alternate recipe runs.
The stream codec must actually beMP3 (the MPEG demuxer also admits LayerII).
Decode errors are fatal with `-xerror -err_detect explode`; damaged interior
packets must not silently yield a shortened successful snapshot.
The decoder transport also rejects error-level stderr on a successful exit,
covering codec versions that report packet errors without a failing exit code.
Other worker transports retain their existing diagnostic-stderr behavior.

The complete output has its own115,605,504-byte process cap and60-second
deadline. Existing beat and JSON caps remain unchanged. Nonfinite, partial,
empty or oversized output cannot become a snapshot, and longer songs are never
truncated. Source/tool hashes are checked around decoding. The output is a newly
owned temporary float file; cancellation/failure discards it, and the caller
keeps it alive through separation/classification. No source music is rewritten.

The combined diagnostic can use a generated gapless native44100Hz stereo MP3.
Its decoded frame count and reconstruction are checked against a separate direct
decode, then the same separated parts feed frontend, inference and suggestions.
Codec fingerprints and cleanup are recorded. Those new compressed execution
results, including damaged-frame and LayerII rejection, are pending;
22050/48000Hz musical/resampling accuracy is not established.
App selection, model-pack delivery, Profilev3 and guarded proposals remain open.

## Whole-source candidate increment

`section_job::analyze` owns one admission across decode, separation, frontend and
inference. It validates explicit source/revision/job identity and supplied
downbeats, retains temporary snapshots for their full use, and rechecks the
original compressed source immediately before returning a candidate. Cancellation
or a changed source discards the result. The returned candidate contains only
unreviewed suggestions and provenance; all temporary audio is released on return.

The caller must still hold a current library lease and use the guarded revision
and proposal API. This host does not write preparation, activate sections or
approve a grid. Its child-stage bounds do not claim a total NAS IO deadline.
The complete-job diagnostic exports a proposal only to a new disposable fixture
directory, then checks source identity, exact duration and cleanup. That new
execution proof is pending. Profilev3, app controls and model-pack delivery remain
open; no owner analysis is started by adding this API.


## Full-source capacity qualification

`tools/verify_section_source_capacity.py` generates a fresh 327.68-second MP3
(14,450,688 stereo PCM frames) and invokes the complete source-job diagnostic.
It checks all 32 separation windows, 32,768 inference frames, exact duration,
source/job identity, proposal-only output and temporary-audio cleanup. Native
separation and inference retain their original 3 GiB / 2 GiB ceilings, and the
inference deadline stays 240 seconds. The developer harness has a 600-second
end-to-end timeout; it does not change production worker bounds.

Windows and Linux receipts are uploaded even on failure. The workflow retains
model archives only after this check and the existing shorter parity/recovery
checks succeed. This is generated-audio operational capacity, never evidence of
section-label accuracy or owner listening. Results are pending until the platform
jobs finish; no full-source pass is inferred from the separate local Windows
inference-only capacity result.
