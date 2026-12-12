# Original section attention activations

Developer-only Task7 gate after the qualified integer-index proof. No checkpoints,
full model, ONNX export, application dependencies, owner media or preparation writes.

The experiment downloads complete, byte/hash-pinned MIT NATTEN0.14.6 CPU kernels
and their unchanged common header. Minimal local bindings call their original
QK-with-relative-bias and attention-times-value functions; no rewritten reference
attention formula. It imports the complete unchanged pinned ClubCraft exporter.
Both references and MIT notices are retained in the new experiment directory.

Deterministic CPU float32 tensors cover kernel5 with the actual checkpoint's
two12-wide heads (dim_embed24 / num_heads2, from the pinned restricted checkpoint
inspection), plus the earlier three32-wide-head controls. Both cover dilations
through2048, boundary/tail lengths, the five-row padded four-stem
specialized2D gather and generic dilated2D gather. Native attention uses softmax
between the two native kernels. Compare complete attention outputs with fixed
absolute tolerance2e-6 and relative tolerance1e-5; NaNs, infinities, shape mismatch
or an out-of-tolerance sample fail. These tolerances account for different float
reduction order and do not establish musical accuracy. Corruption tests exercise
the numerical rejection path with the actual CPU reference environment.

The existing external supervisor owns a five-minute deadline and process group,
retains the immediate compiler/process log and records failure even if the worker
is terminated. Compile one source at a time inside the8GiB address-space ceiling.
Receipt includes compiler/binding/extension/source hashes, versions, each case's
maximum/RMS error, Python peak RSS (must remain below2GiB), and observed child peak
RSS separately. Abrupt runner loss can still prevent final receipts. Original
source is never patched or retried through an alternate implementation.

Acceptance: original kernels compile unchanged; all34 synthetic activation cases
pass; source hashes remain unchanged; resource limits pass; failed assertions and
builds retain evidence. Qualification of the added head shape is pending. A build/API incompatibility is
an experiment failure, not permission to claim parity or replace the reference.

Whole-model/fold parity, short-song behavior, export/runtime parity, real stems,
annotated section accuracy and optional model deployment remain separate gates.
This minimal extension uses the original scalar CPU path with -O1, recorded in
the receipt. It does not qualify the upstream setup.py AVX_INT/TORCH_113 build
flags or the complete installed NATTEN package. Those need a separate gate before
claiming original-package model parity.

Historical source525c2968 passed17 three32-wide-head control cases in run48932677661;
artifact16599430242 and its tool hash were independently verified. Those results
do not prove the added two12-wide-head cases. The earlier comment describing
three32-wide heads as the model dimensions was incorrect and is corrected here.
Original upstream reference sources remain unchanged.

Model approval stays disabled. RC47 is already published and unchanged; these
developer experiments are for subsequent work.
