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
existing-output rejection in disposable storage. These new execution results are
pending. Full-song overlap assembly, decoding, section classification and guarded
preparation proposals are not connected by this increment.
