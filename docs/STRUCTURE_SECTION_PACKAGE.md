# Optional section-model packages

Section models use the existing `amp_structure::store::Store`, version directory,
archive limits, extraction checks and exclusive installation lock. There is no
second installer or model download service. Existing beat APIs and the strict
`selected.json` format are unchanged. Section active/previous selections live in
`sections-selected.json` under the same store root, so installing or rolling back
a section model cannot replace the selected beat model.

A section archive has `structure-package.json` with component
`amp-structure-sections`, schema 1, a numeric model version, source revision,
OS/architecture, `worker/manifest.json` and its SHA-256, preprocessing recipe
`amp-stems-mono44100-logbands81-1`, `qualification.json`, and a complete asset
inventory. The worker manifest is checked by the eight-fold section-pack reader.
It pins the original eight exports and ONNX Runtime 1.22.0. Beat packs retain
their separate 1.22.1 runtime identity.

Windows section packs also declare the official 1.22.0
`onnxruntime_providers_shared.dll` as `runtime_support`, beside the main runtime.
Its size and digest are pinned, and both files are checked before and after
inference. Linux packs use no support asset; the absent optional field still
loads as an empty list. Windows manifests missing this component are rejected.

Qualification records describe operational comparisons, never musical accuracy:
matching worker/runtime/model identities, four or more frontend cases, ordered
inference lengths including 65 and 10,241 frames, unchanged numerical tolerances,
native peak RSS and elapsed time, unchanged inputs and no preparation writes.
These records are integrity-checked package metadata. Publisher trust comes from
the external verified catalog digest or the explicit local import decision;
calculating a checksum alone does not establish publisher trust.

The same staged transaction verifies the entire archive before atomically changing
the appropriate selection. A bad archive, wrong component or failed rollback keeps
the working selection. Stored versions survive app updates. No inference executes
during installation, refresh or rollback, and no automatic fallback occurs.

Public APIs: `selected_sections`, `install_sections` and `rollback_sections`.
The explicit diagnostic accepts the same actions as the beat diagnostic:

```text
cargo run --locked -p amp-structure --features installation --example section_model_store -- STORE install ARCHIVE SHA256
cargo run --locked -p amp-structure --features installation --example section_model_store -- STORE inspect
cargo run --locked -p amp-structure --features installation --example section_model_store -- STORE rollback
```

`tools/package_section_model.py` packages an already-qualified worker and frontend
receipt. It verifies the staged bytes, includes the ONNX Runtime license and
third-party notices, and emits an `.ampmodel` archive plus its checksum receipt.
It performs no downloads, inference, installation or selection. The installation
qualification uses this same builder, rather than maintaining a second package
layout. The workflow retains the real installed/rolled-back archives for 90 days
after the numerical and source-job checks succeed. These artifacts are release
inputs, not a public updater catalog or an enabled application feature.

```text
python tools/section_worker_licenses.py --manifest ABSOLUTE_SECTION_WORKER_CARGO_TOML --output NEW_ABSOLUTE_WORKER_NOTICES
python tools/package_section_model.py --worker-proof ABSOLUTE_WORKER_PROOF --features-proof ABSOLUTE_FRONTEND_PROOF --runtime-notices ABSOLUTE_ORT_PACKAGE --worker-notices NEW_ABSOLUTE_WORKER_NOTICES --version 0.1.0 --revision FULL_SOURCE_SHA --output NEW_ABSOLUTE_OUTPUT
```

The existing store remains the authoritative archive inspector: exact pinned
model/runtime identities, size limits and selection transactions are unchanged.
Operational Windows/Linux host, inference, MP3 source-job and storage checks have
passed in their component PRs. They do not establish musical accuracy or owner
device acceptance. Full-length capacity, application proposal controls and public
model-pack delivery remain open. RC49 is unchanged.

Executable packs include a single combined Rust dependency-notice file. The
collector traverses the locked native worker's selected normal/build dependency
graph, excluding development-only edges, and copies original license/copyright
files with package attribution. Missing material fails packaging. The exact
RealFFT 3.5.0 published crate omits a standalone license, so its pinned release's
original Cargo declaration and README are retained alongside the standard MIT
permission terms; no copyright year or holder is invented. Collection performs
metadata resolution only, never inference or compilation.
