# Original complete section-model parity

Developer-only Task7 gate, after original frontend, restricted checkpoint,
scalar attention and complete original NATTEN package verification. No library
analysis, separation, model approval, app dependency or published-release change.

Use the complete unchanged pinned All-In-One package at18e78903 and its actual
AllInOne/Ensemble classes, with the genuine compiled original NATTEN0.14.6 package
from the same CI job. No fake namespace, replaced operator, patched source or
moving/unsafe official checkpoint loader. The native prerequisite must pass and
its source/extension hashes must still match before and after inference.

The complete original root package imports audio and visualization dependencies.
Use the existing unmodified madmom reference revision27f032e, and an explicit
developer-only import environment. [Official Demucs4.1.0 metadata](https://pypi.org/pypi/demucs/4.1.0/json)
supports Linux Torch>=2.1 without the old inference torchaudio constraint.
This dependency is imported only; no separator or pretrained Demucs model runs.
All original modules must import normally; record environment/pip checks.

Fetch all eight official fold files at existing byte/hash pins. Load each once
with the shared restricted checkpoint validator: weights_only=True, no added safe
globals or unrestricted retry, bounded plain config and finite CPU tensors. Use
strict state dictionaries for both original and unchanged pinned gather models.
Do not copy training paths/raw configuration into receipts or publish checkpoints.

For every fold compare all13 output logits on deterministic65-frame four-stem,
81-band synthetic input. On fold0 also compare17- and10241-frame inputs, covering
short and nondivisible full-window cases. Compare the actual original and gather
eight-fold ensemble outputs on the65-frame case. Capture shape/finite checks,
max/RMS errors and input/output hashes; reject any input/source/weight mutation.

Fixed tolerances: full-model logits atol1e-4/rtol1e-4, ensemble probabilities
atol1e-5/rtol1e-5. These are numerical FP32 parity gates, not beat or label accuracy.
Never widen tolerances automatically after a failure.

Inference has its own300s supervised deadline, two Torch threads,8GiB address
ceiling and2GiB Python peak RSS budget. Native compilation has a separate bounded
budget and may not consume the inference allowance. Retain logs and failure
receipts. Artifacts exclude checkpoints and raw training config.

Acceptance is pending: eight folds, both extra lengths and actual ensemble all
pass, genuine modules/inputs remain unchanged and resource gates pass. ONNX/runtime
parity, real separated stems, hand-annotated accuracy and deployment remain open.
