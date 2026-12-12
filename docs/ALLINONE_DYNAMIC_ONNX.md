# Dynamic-length section-model export pilot

Developer-only next gate after full original/gather model parity. That prerequisite
passed eight folds, actual ensemble and short/full-window cases in run48990593606
at sourcea0e4461d; artifact16624087473 was independently checked. The reference
here remains the complete unchanged pinned MIT gather model and the same safe
checkpoint pins; it is not relabeled as a new original-package comparison.

The upstream exporter traces only long inputs. This candidate retains its model
architecture and strict weights but replaces candidate-only Python padding
branches with tensor shape arithmetic and unconditional Pad. Reference modules,
classes and objects stay unchanged. This is an explicit MIT candidate adaptation,
not patched reference code. Both original and candidate eager outputs must match.

Pilot scope: fold0 only, raw13-channel logits. Export opset17 at10740frames,
then compare actual ONNX Runtime1.22.0 CPU outputs at1,17,65,10240,10241 and16387
frames, including longer-than-trace input. Preserve fixed logits tolerances
atol1e-4/rtol1e-4, shape/finite checks, input/output hashes, model/source/checkpoint
hashes and resource receipts. Check the ONNX graph and reject external tensor files.

Run with two Torch/runtime threads,300s supervised deadline,8GiB address ceiling
and2GiB Python peak RSS. Retain failure evidence; no silent short-input substitute
or tolerance widening. Model artifacts are developer candidates, never an app
release or automatic deployment. No owner audio or preparation is opened.

The initial run48993013304 matched all six numerical cases but failed its
2GiB RSS budget (2180276224bytes). The verifier now releases its tracing input
and cyclic exporter graph before runtime loading, and releases each completed
case before allocating the next. The memory ceiling and numerical thresholds
are unchanged; the initial failure receipt is retained.

Qualification passed at source548da95fded789bf907c6dce149cfa90143fa22d in
run48994307078; all six eager/reference/runtime comparisons passed, maximum
runtime difference7.62939453125e-6 and lifetime peak1520070656bytes. All required
Windows/Linux/Android checks passed before PR176 merged. This does not qualify all eight exported folds, Rust runtime parity,
model packaging, real stems or musical accuracy. Model approval stays disabled;
RC47 remains unchanged.
