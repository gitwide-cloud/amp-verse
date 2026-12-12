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

Acceptance pending. No Rust inference or native build is claimed before CI runs.
This is binding parity only, not eight-fold Rust ensemble integration, real-stem
frontend-to-model parity, section decoding/accuracy or model-pack deployment.
RC47 and owner data remain unchanged. Optional worker integration still follows.
