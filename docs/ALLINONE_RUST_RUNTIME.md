# Isolated Rust section-model runner

Developer-only consumer of the qualified dynamic ONNX model. Uses the existing
ORT2.0.0-rc.10 / runtime1.22.0 route. No workspace membership, base-player model,
library access, activation or audio decoding. It reads only explicit hash-checked
model/runtime and bounded synthetic raw float32 features, runs CPU inference,
then writes a new raw logit file and hash/shape receipt.

Require [1,4,frames,81] finite input,1..32768 frames, one input named spec and one
float32 output named logits with actual shape [1,frames,13]. Two CPU threads;
providers fail explicitly, no alternative runtime. Models are loaded from verified
bytes, input retained for identity checking, output never overwrites a file.

The Linux workflow first qualifies its current Python fold0 producer, regenerates
the identical six seeded synthetic inputs (checking prior hashes), then executes
the actual Rust binary and compares its outputs with pinned Python ORT at fixed
logits tolerances1e-4. Both phases have300s process-tree supervision and8GiB address
ceilings. Python and Rust process-lifetime peak RSS must each remain below2GiB.
The runtime DLL/SO and exact previously qualified fold0 model are pinned.

Initial CI failed on an incorrect TensorElementType import; corrected against the
pinned API. The next run compiled, tested and passed strict Clippy, then correctly
rejected an obsolete1.22.1 runtime hash before inference. The corrected1.22.0
library pin was independently derived from the official wheel with SHA-256
b978aa63a9a22095479c38371a9b359d4c15173cbb164eaad5f2cd27d666aa65;
its shared library SHA-256 is7520bc1b4f649ee8fa956442a66ded303e8fd3b465b0159b7e893bdc87df4e38.
Retain both failures; do not relax identity checks or retry a different runtime.

Binding qualification passed at source2d86f0ce4f8b7739cc89f50b9e9b8fae299e51b5
in run48997591425: compilation, unit test, strict Clippy and all six actual Rust
inference comparisons passed with zero numerical difference. Reported Python and
child-process lifetime high-water RSS were1918394368bytes; child accounting can
include inherited pre-exec memory, so this is a conservative resource gate, not
an isolated native-memory benchmark. PR178 reused PR177's fully passed platform
checks after verifying its six added files leave application/Android source
unchanged. The separate current-head platform rerun was pending at this checkpoint;
it is not claimed passed.
This is binding parity only, not eight-fold Rust ensemble integration, real-stem
frontend-to-model parity, section decoding/accuracy or model-pack deployment.
RC47 and owner data remain unchanged. Optional worker integration still follows.
