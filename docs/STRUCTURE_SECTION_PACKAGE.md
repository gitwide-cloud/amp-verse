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

This is an installation component, not an enabled application feature or a
published model pack. Host admission/cancellation, song-to-stem association,
whole-song bounds, section proposals/bar counts, Windows inference resource
qualification and musical accuracy remain separate work. RC49 is unchanged.
The PR197 storage tests passed on Windows/Linux, and the actual qualified-pack
round trip passed on Linux. Windows inference and real-pack replay are now in
qualification; no result is claimed before their workflow completes.
