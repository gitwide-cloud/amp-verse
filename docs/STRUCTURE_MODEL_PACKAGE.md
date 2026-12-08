# Optional structure-model package builder

`tools/package_structure_model.py` creates a new `.ampmodel` archive from explicit
local components. It performs no download, app installation, activation, library
scan or music write. The app's explicit local installer/caller is described in
`STRUCTURE_ANALYSIS.md`; a built archive alone does not enable analysis.

Inputs are a manifest-pinned worker pack, the hash-pinned Rust `inspect` example,
a matching nine-case model/proposal report, the selected resampler's native ABI
receipt, its successful source-build receipt and complete original source archive,
AMP's C probe/MIT license and rebuild instructions. The inspector uses the shared
Rust validator. The builder also pins audited ORT1.22.1 Windows/Linux x64 runtime
identities and requires their full license/third-party notices plus the model's
upstream notice. It rejects missing/different evidence, changed components and
duplicate receipt fields.
The C probe, AMP license and rebuild document must match the trusted repository
copies. The build receipt binds that probe source hash to the qualified probe
binary; unrelated nonempty files cannot stand in for required rebuild material.

The nine-case report must match the worker, manifest and native library, meet
the 10 ms event threshold and preserve all original audio/active preparation.
The native receipt must describe the unmodified upstream0.1.3 source, matching
compiler/library hashes, declared release configuration and nine passing upstream
tests. Recorded source-build evidence is provenance from the trusted build pipeline,
not a remote cryptographic attestation.

Archive contents:

- `structure-package.json`: component/version/platform, worker-manifest pin,
  preprocessing recipe and exact payload inventory.
- `worker/`: the unchanged, independently pinned worker/model/runtime pack.
- `preprocess/`: selected native library, ABI/build attestation and source receipt.
- `sources/`, `licenses/`, `REBUILD.md`: complete source, probe and applicable notices.
- `qualification.json`: compact, identity-bound qualification summary.

Every copied component is bounded and hashed while writing. ZIP member timestamps
and permissions are deterministic; worker executable permissions use its identity,
not its list position. Output publication uses an atomic hard link and fails if
the destination exists or the filesystem lacks that operation; it never replaces
an older package or chooses another publish recipe. Owned temporary scratch is
contained in the explicit output directory. Limits:40payload files,100MiB each,
256MiB total. No FFmpeg executable or Python environment enters the pack.

Run `python tools/package_structure_model.py --help` for explicit input arguments.
Build the read-only inspector with `cargo build --locked -p amp-structure --example inspect`.
The model experiment workflow includes the packaging unit checks. Actual component
archive validation and installation acceptance must be recorded separately.
