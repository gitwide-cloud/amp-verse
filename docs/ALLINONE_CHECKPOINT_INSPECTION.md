# Official section-model checkpoint inspection

Developer experiment only. This does not install an engine, export an ONNX model,
run section inference, separate stems, analyze music or change preparation.
The original frontend has already been independently qualified; see
[its proof](ALLINONE_ORIGINAL_FRONTEND_PROOF.md).

The [official loader](https://github.com/mir-aidj/all-in-one/blob/18e78903c0365147a2c5d4e5e57ebf88cb7d800e/src/allin1/models/loaders.py)
requires eight Harmonix folds, each with config and state_dict. The
[pinned inventory](research/ALLINONE_MODEL_INPUTS_20261208.md) records their exact
filenames, sizes, SHA256s and hosted MIT declaration. This experiment downloads
those 11,204,568 bytes into a fresh developer directory and independently verifies
each payload before inspecting it. No alternate folds or moving revision.

The standard-library pass inventories ZIP members and pickle opcodes without
executing them. It is an inventory, not a proof that arbitrary pickle is safe.
The explicit CPU CI pass uses PyTorch2.6.0+cpu's unsafe-global inspection and
weights_only=True, with no added safe globals and no unrestricted-load retry.
See [versioned serialization documentation](https://docs.pytorch.org/docs/2.6/notes/serialization.html).
Config must be bounded plain JSON-compatible data; state entries must be CPU
tensors with matching names/shapes/dtypes across folds. No model class is imported.
Receipts record config keys/hash, an explicit whitelist of architecture/frontend
settings and tensor shapes, not a copied full training configuration or dataset
paths. Model settings and tensor signatures must agree across all eight folds.
Inputs are hashed again after inspection.

Each run owns new output. Rejected downloads and failed receipts remain; existing
files are never overwritten. CI limits this process to five minutes, two Torch
threads and8GiB virtual address space, and fails if observed RSS exceeds2GiB.
An external supervisor preserves the process log and a failure outcome even when
the deadline kills the worker before it writes its own receipt. Abrupt runner
loss cannot guarantee final receipts. The ordinary unit tests require no neural
dependency. The base player has
no new dependency or code path. The model files are not published as CI artifacts.

Qualification is pending. Passing restricted loading would establish the actual
checkpoint/config/tensor contract only. Original NATTEN parity, model export,
short-song behavior, worker resource budgets, real separated stems, section labels
and hand-annotated accuracy remain separate work. Task7 is not complete.
