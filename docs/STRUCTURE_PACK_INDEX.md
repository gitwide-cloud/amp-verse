# Shared structure-analysis pack inspection

Task 6 continuation after the native HQ qualification in PR112. This introduces
`amp-structure`, a metadata/integrity crate with no inference runtime, model
dependency or dynamic-library loading. The base player does not depend on it yet.
An app caller and installable model pack remain separate work.

The shared crate provides a host-facing API and the isolated worker's validator.
The existing host checker retains its job-specific manifest checks; the app caller
has not been wired to this API yet. `pack::inspect`
checks the externally pinned manifest, checkpoint/runtime/platform, exact inventory,
safe paths, physical file aliases, declared sizes and every asset checksum. It
returns immutable metadata and canonical worker/runtime paths. Payload hashes use
64 KiB buffers; inspecting a pack never retains an entire model in memory and
never executes the worker or loads a native library.

`pack::load`, used by the worker, additionally requires the running executable
to match the declared worker. It reads the model once into owned, hash-verified
bytes for inference and verifies the runtime before returning. `Index::read_model`
rechecks a model if explicitly requested later, so changing it after inspection
does not make the earlier index authorize changed bytes. An index is a validated
snapshot, not a lock: a future installer/caller must coordinate replacement and
revalidate selected assets before use. No installation, download, selection or
automatic recipe substitution is added here.

The existing manifest protocol and worker response remain unchanged. Existing
path/link/alias/size checks move to the shared crate; the worker retains only a
re-export. New tests cover read-only host inspection, required worker identity,
post-inspection model tampering, external manifest pins, extra files, streaming
hash tails and overflowing byte limits. The model experiment workflow runs these
tests and lint on Linux and on explicitly requested Windows probes, and watches
changes in the shared crate.

Validation results and real model replay belong in the handoff once run; this
document does not claim production activation or real-song accuracy. Remaining:
model-pack builder/install/update, native build attestation, app/server caller,
resource admission, variable-grid consumers and owner-annotated evaluation.
