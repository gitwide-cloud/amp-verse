# Beat This local-pack dependency evidence

The published Beat This source **and published weights** are MIT, explicitly
stated in the pinned upstream README. Retain the full JKU copyright/permission
notice with AMP's ONNX conversion, and identify the conversion as AMP-produced.
The inspected final0 checkpoint SHA256 is
`8c328b45f59d8dd3dff219253ff6a8d6482be57d0133a29140e2febbf8eb8331`.
Sources: [pinned README](https://github.com/CPJKU/beat_this/blob/b95c8ab0c58c2d9fcfd40508ae8dffbc05ac4f5c/README.md#license),
[MIT license](https://github.com/CPJKU/beat_this/blob/b95c8ab0c58c2d9fcfd40508ae8dffbc05ac4f5c/LICENSE).
Training material has separate terms; it is not part of this worker/pack.

ONNX Runtime1.22.1 has a MIT top-level license and bundled third-party notices.
A version label alone is not a binary inventory. The following exact artifacts
were inspected without executing their binaries:

| Artifact | Bytes | SHA256 |
| --- | ---: | --- |
| Official Windows x64 CPU ZIP |73731806|855276cd4be3cda14fe636c69eb038d75bf5bcd552bda1193a5d79c51f436dfe|
| Linux CPython3.12 x64 CPU wheel |16475713|2d39a530aff1ec8d02e365f35e503193991417788641b184f5b1e8c9a6d5ce8d|
| Standalone Linux libonnxruntime.so.1.22.1 |21091568|ad9665887025474170d3e71cd28021e7e811c5bf201bc365f953e34a2c4989cc|

The Python wrapper is separate and is not needed by native C API loading.
Windows imports are Windows/VC/UCRT dependencies. Linux uses system glibc,
libstdc++ and libgcc; those OS prerequisites are not copied into the pack.
The source-copy rule for GPL-family projects does not imply a blanket ban on
ordinary operating-system runtime dependencies.

Preserve the actual ORT LICENSE and ThirdPartyNotices with any packaged runtime.
Eigen's MPL2 source-availability obligations remain applicable to covered
components: preserve its notice and the exact source revision/download pointer
from ORT's pinned dependency list. Do not summarize the full native payload as
MIT-only or replace its notices with AMP's license. No Eigen source is modified
by this worker. Existing Windows CRT redistribution provenance must also be
retained when producing a Windows module.
Sources: [ORT license](https://github.com/microsoft/onnxruntime/blob/v1.22.1/LICENSE),
[third-party notices](https://github.com/microsoft/onnxruntime/blob/v1.22.1/ThirdPartyNotices.txt),
[dependency pins](https://github.com/microsoft/onnxruntime/blob/v1.22.1/cmake/deps.txt),
[official release](https://github.com/microsoft/onnxruntime/releases/tag/v1.22.1),
[PyPI metadata](https://pypi.org/pypi/onnxruntime/1.22.1/json).

These are dependency/provenance facts, not a claim that an installable module
has shipped. Current workflow stores generated integration reports only. The
worker loads explicit local files and disables ORT telemetry. No libsoxr,
FFmpeg or Python binary is bundled in the worker. Production pack construction,
installer retention and cross-platform model execution remain qualification work.
Detailed archive/member/PE/ELF/source receipts are retained under
`V:/AMPVerse/Build/beat-this-export/runtime-audit/`.
