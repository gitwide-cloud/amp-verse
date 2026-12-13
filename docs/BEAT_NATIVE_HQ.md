# Native HQ decoder experiment

Task 6 developer qualification. This does not enable model analysis in the app,
install a decoder, alter the base player or touch the owner's library. The host
selects this recipe explicitly; errors never select another decoder or recipe.

The existing decoder produces native-rate float32, promotes to float64, and
averages stereo channels equally. It writes bounded mono float64 to an owned
temporary file. The separately loaded HQ library processes 16,384-sample blocks,
drains its real EOF tail, and writes a mono 22,050 Hz float32 WAV. No guessed
padding, cropping or peak clipping is applied. Input/output duration is bounded
below ten minutes, temporary files are removed by their owners, process deadlines
and push cancellation remain in force. The native processing buffers are bounded;
the existing host's source/tool hash checks and model worker retain their existing
memory costs. Each proposal records decoder, probe and resampler hashes, version,
settings and drained sample count. Active preparation remains unchanged.

The extra host arguments, after the existing decoder/probe arguments, are:

```
--native-hq ABSOLUTE_LIBRARY SHA256 ABI_JSON
```

ABI_JSON binds the selected library, upstream header, compiler and C probe to
their physical paths and SHA-256 values. It includes the layout emitted by
`tools/beat_this_ort_check/soxr_abi_probe.c`. This deliberately remains a developer
contract: requiring an end user's compiler is not an acceptable production pack
design. A future pack needs verified build provenance and notices instead.

## Reproducing the Windows source build

Use upstream [SoXR 0.1.3 source](https://github.com/chirlu/soxr/tree/945b592b70470e29f917f4de89b4281fbbd540c0),
commit `945b592b70470e29f917f4de89b4281fbbd540c0` (annotated 0.1.3 tag).
The original GitHub source ZIP used here hashes to
`c3a73976077cdb7cd87325b449bb31296b377358ef00b41b91cc3623374356e2`.
Preserve that archive. On Windows its internal `inst-check-soxr-lsr` symlink can
be materialized from its `inst-check-soxr` target; record this extraction detail.
No DSP source edits are needed.

In an MSVC x64 developer environment, configure with CMake 3.31.8:

```powershell
cmake -S SOURCE -B BUILD -G "NMake Makefiles" -DBUILD_SHARED_LIBS=ON -DBUILD_TESTS=ON -DBUILD_EXAMPLES=OFF -DWITH_OPENMP=OFF -DWITH_LSR_BINDINGS=OFF -DWITH_AVFFT=OFF -DWITH_DEV_TRACE=OFF -DCMAKE_BUILD_TYPE=Release
cmake --build BUILD --parallel 2
ctest --test-dir BUILD --output-on-failure
```

The local MSVC 14.44 / SDK 10.0.26100 build passed all nine upstream tests.
Its DLL hash is `d289bc4830b067ce9f660587aa0320dc41e570e1bdb5e11dc931f2fb02f190b0`.
Build the AMP C ABI probe against the actual source header and import library
with `/std:c11 /DSOXR_DLL /MD`; run it with the selected DLL available.
The native Windows ABI uses 32-byte IO and 48-byte quality structs, 8-byte
alignment, 4-byte `unsigned long`, split-float64 enum 5 and HQ enum 4.

The source-built DLL independently matched twelve generated waveform cases and
three generated MP3 cases against Python's HQ oracle with identical counts and
zero float32 error. These earlier checks used the C API, not the new Rust
streaming adapter. Rust adapter/model qualification must be recorded separately.
Private receipts: `V:/AMPVerse/Build/beat-this-export/soxr-source-build/proof/`.

SoXR is an external LGPL component. No SoXR DSP implementation is copied into
AMP's MIT code. This experiment redistributes no DLL or decoder. Any future
optional distribution must carry the full applicable notices, exact source and
rebuild/relink information; this document alone is not distribution acceptance.
Production packaging/caller, resource admission, real-song accuracy and listening
remain open.

## Rust and model qualification

PR112 source `8d8009f` passed 44 checker tests and 17 host tests with strict
Clippy. Fresh Spec and Standards reviews are clear after fixes for same-runtime
cancellation, absolute tool selection and a shared WAV header. The cancellation
regression drives the actual conversion loop on a single-thread runtime.

Linux run47995897702 passed all thirteen native resampling oracles with identical
counts and zero float32/float64 error, plus all nine default host/model cases at
0 ms event error. Its tested merge `54c6520` and rebased source `f6ff1a0` have the
identical tree `032294b6470e5cb78749b0d5d102c8e6db30d6bf`. Android47995897671
also passed. This does not claim the still-running full packaging workflow passed.

On Windows, the existing essentials decoder plus the source-built DLL passed all
nine host/model cases, including the 60-second MP3: 0 ms beat/downbeat error,
one proposal per case, original audio and active preparation unchanged. The worker
separately passed its five cases. The suite retained its 130-second deadline. Repeating after the Library rebase
also passed all nine cases at 0 ms.
The first NAS-only run failed that deadline on the final long MP3; repeating the
same fixtures/binary on disposable fast local scratch passed. NAS latency is an
open performance issue, not a passed check. No owner files were copied into scratch.
The five worker runs measured approximately 258–263 MB peak RSS for short fixtures
and 863 MB for the 60-second fixture; these are not real-song or whole-library
resource requirements. Production admission remains necessary.

Committed summary: `benchmarks/beat-native-hq.json`. Private raw receipts:
`Build/beat-this-export/native-hq-model-local-rebased/`,
`native-hq-model-proof-r1/` (retained failed NAS run), and
`native-hq-linux-evidence.zip`. No app model pack or DLL was published.
