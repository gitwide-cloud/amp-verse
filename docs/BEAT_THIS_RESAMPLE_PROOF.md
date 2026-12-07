# Task6: bounded native resampler parity

Developer-only proof, not a production runtime/dependency. Use the pinned
python-soxr0.5.0.post1 wheel's actual defaultHQ float64mono path as the oracle.
The Rust adapter dynamically loads the explicitly provided, hash-verified
system libsoxr. These are separately recorded native builds; never silently
change the Python wheel to make the comparison pass.

A compiled C probe checks sizes, alignments, offsets, enum/unsignedlong widths,
constants and native version before Rust invokes typed symbols. repr(C),
portablec_ulong, constructor returns-by-value, split-channel pointer arrays,
HQ4/flags0, bounded chunks and one outerNULL flush follow the primary contract
in BEAT_THIS_SOXR_ABI.md. Handles are destroyed on every success/error path,
and the library stays alive. No DSP implementation is copied.

Thirteen mandatory hash-verified cases cover16000/44100/48000Hz, lengths1/513/
1001/8seconds+17 and the22050Hz bypass. Compare exact output lengths, f64max
error<=1e-7 and f32max<=1e-6, plus RMS/endpoint errors and flush/engine receipts.
Inputs must be finite and bounded to30seconds output. Local tests/lint,
independent nativeABI/resampling execution and fresh reviews are pending.

This increment tests resampling separately. Existing frontend/model/event and
decode fixtures remain required; a joined source-rate-resample-model case,
whole-decoded-song integration, optionalworker/modelpack and annotated musical
accuracy remain open. No owner audio/cues/preparation/library/install changes;
base-player manifests are untouched. No native resampler binary is distributed.

Oracle identity: exact CPython312/Linux wheel248455bytes, SHA256
`a3f16810dd649ab1f433991d2a9661e9e6a116c2b4101039b53b3c3e90a094fc`,
from https://pypi.org/pypi/soxr/0.5.0.post1/json . Generation checks package
version and actual loaded wrapper/extension bytes against that archive;
Rust requires the declared pinned wheel/version in its manifest. The ABI
builder records actual compiler-selected header, compiler, probe executable
and linked native library hashes; Rust verifies them before typed calls.
Fresh Spec review identified these missing bindings; both are now explicit.

## Qualified isolated resampling increment

Source d611884 passed independent native workflow47925412605. All13cases
matched exact output lengths, with maximumf64error0 and maximumf32error0.
Enginecr32s/native libsoxr-0.1.3 and matching-rate bypass were reported; ABI,
header/compiler/probe/library hashes and pinnedwheel bytes verified. Local35
tests, strictClippy and Python syntax passed. Fresh reviews' oracle/probe
identity findings were fixed and re-reviewed. Verbatim Python/Rust results
and artifact provenance are in benchmarks/beat-this-resample-*.json. These
are synthetic rate-conversion results, not annotated musical accuracy or a
qualified production worker. No code/model/proof inputs changed after this
source; follow-up evidence/documentation only.
