# Section model: original attention-window index proof

Developer-only next step after the qualified frontend and restricted checkpoint
inspection. Integer indexing is qualified below; no model inference, exporter integration,
player dependency, library analysis or preparation writes.

ClubCraft's pinned MIT exporter replaces NATTEN with ordinary gather operations
to enable ONNX export. Before using that model rewrite, compare its actual
window-start and positional-bias indices with original compiled native functions.
This is exact integer indexing, not a comparison of complete attention kernels,
activation values, model padding/outputs or musical section accuracy.

The tool downloads and verifies the complete unmodified
[NATTEN header](https://github.com/SHI-Labs/NATTEN/blob/3b54c76185904f3cb59a49fff7bc044e4513d106/src/natten/csrc/cpu/natten_cpu_commons.h)
from v0.14.6 and the complete
[ClubCraft exporter](https://github.com/beneaze/ClubCraft/blob/9672620d024ff7010e2a043b81b1c49341cdcb12/tools/model-export/export_allin1.py),
with their MIT notices. Fixed byte sizes/SHA256s are in the tool. The C++ probe
includes the original header and calls its functions directly. No copied or
rewritten reference index formulas. The complete exporter imports normally;
no AST extraction, patched namespace or alternate gather implementation.

Cases include the actual kernel5 model layers and doubled dilation to2048,
just-valid sequence lengths, nondivisible tails and boundary positions, plus
other native kernels. Its four-stem attention uses the same one-axis helpers.
Every index must match exactly and remain inside native bounds. A single mismatch
fails; no numerical tolerance or alternative implementation. This does not
qualify the specialized 2D gather or full neural attention itself.

The process has a five-minute deadline,8GiB address-space ceiling and two Torch
threads; observed Python-process peak RSS must remain below2GiB. The explicitly
selected compiler hash/version, probe hash, source hashes and exact case counts
are retained. Existing outputs are never overwritten; failures retain logs and
receipts. A separate supervisor owns the worker process group, captures its log
immediately and records a deadline failure even when the terminated worker cannot
write its own receipt. Compiler timeouts retain captured diagnostics. Abrupt runner
loss cannot guarantee final receipts. Native compilation/probe child RSS is not
the reported Python peak.

All references are MIT. This experiment fetches developer reference source only,
with no checkpoints or trained models, and does not ship these dependencies in
the application. Next gates remain real attention/complete-model activations,
ONNX/runtime parity, resource bounds, short-song handling and real-song accuracy.


Final source84700b6 passed Linux run48198920453:64cases/86,609exact indices,
unchanged references, observed Python peakRSS304,644,096bytes. Three index tests
and five Linux supervisor tests passed, including an early failed worker with a
live child. Both final reviews clear. Artifact16235761108 SHA256
`92c75d72b72a0685b50618715ca712c9ff6bd44abb71c1762e33d3beda16f74e`
was independently downloaded and verified, including Git tool hash and supervisor
outcome. This is not complete attention activation or original-model parity.
