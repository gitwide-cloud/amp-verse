# Complete original NATTEN package gate

Developer-only prerequisite to original All-In-One model parity. The previous
minimal extension verifies original scalar kernels, not the complete package or
its normal build. This experiment does not run a complete model or load checkpoints.

Fetch the entire MIT NATTEN0.14.6 source archive at pinned commit, byte count and
SHA256. Reject escaping/duplicate paths, links, special files and oversized input;
write only to new developer output. Run its complete unchanged setup.py with
CPU Torch2.6.0, one compiler job and an explicit compiler identity. Verify the
compile log includes the original -O3, AVX_INT and TORCH_113 flags. No source
patch, synthetic package, alternate bindings or scalar retry is permitted.

Import the real original Python package and its newly built extension; assert
both module paths. Compare its public functional QK/AV APIs with the unchanged
pinned ClubCraft gather exporter on six deterministic synthetic cases, using
the checkpoint's two12-wide heads, including dilation2048 and specialized/generic
2D shapes. Fixed comparison tolerances remain atol2e-6/rtol1e-5. Corrupted/nonfinite
outputs must fail; original source/exporter/compiler/helper hashes must remain
unchanged. Retain MIT notices with the archive; no package goes into the base app.

The external supervisor enforces300s and owns the child process group. Original
build has a240s limit, one compiler job and inherited8GiB virtual-address ceiling;
Python peak RSS must stay below2GiB, child peak is reported separately. Preserve
compile logs and failure receipts, including API/build incompatibility. Abrupt
runner loss can still prevent final receipts. No checkpoint or owner media.

Acceptance: unchanged original package builds/imports with its normal CPU flags,
all six public-API comparisons pass and resource/hash gates pass. Qualification
is pending. A failed reference build is a recorded prerequisite failure, never
permission to silently replace it. Whole-model/fold parity, short-song behavior,
ONNX/runtime parity and annotated accuracy remain separate work. Model approval
stays disabled; published RC47 remains unchanged.
