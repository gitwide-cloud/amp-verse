# Rebuilding the optional structure pack

The pack contains a separately loaded SoXR library, its complete original source
archive, original license notices, AMP's C ABI probe, model/runtime notices and a
source-build receipt. The base player remains MIT. No FFmpeg binary is included.

SoXR source: upstream 0.1.3, commit
`945b592b70470e29f917f4de89b4281fbbd540c0`. The complete source ZIP hashes to
`c3a73976077cdb7cd87325b449bb31296b377358ef00b41b91cc3623374356e2`.
Use the included original archive; keep its source and license files together.
The archive retains the licenses of its separate test components as well.

Extract the source into a new directory. On Windows, materialize the internal
`inst-check-soxr-lsr` alias from its `inst-check-soxr` target if your extractor
does not support Unix symlinks. Do not edit the DSP source.

In an x64 MSVC developer environment, using CMake 3.31.8:

```powershell
cmake -S SOURCE -B BUILD -G "NMake Makefiles" -DBUILD_SHARED_LIBS=ON -DBUILD_TESTS=ON -DBUILD_EXAMPLES=OFF -DWITH_OPENMP=OFF -DWITH_LSR_BINDINGS=OFF -DWITH_AVFFT=OFF -DWITH_DEV_TRACE=OFF -DCMAKE_BUILD_TYPE=Release
cmake --build BUILD --parallel 2
ctest --test-dir BUILD --output-on-failure
```

The qualified Windows build used MSVC 14.44.35207 and Windows SDK 10.0.26100.0.
Its DLL is `BUILD/bin/soxr.dll`; its import library is `BUILD/src/soxr.lib`.
Compile the included C probe against that build and its actual source header:

```powershell
cl /nologo /std:c11 /DSOXR_DLL /MD /I SOURCE/src sources/soxr_abi_probe.c BUILD/src/soxr.lib /Fe:abi-probe.exe
```

Run the probe with the selected DLL available. Bind its layout output to the
actual library, header, compiler and probe SHA-256 values. The build receipt must
record an unmodified source build, the listed configuration, and all nine upstream
tests passing. Re-run the generated waveform and nine-case model/proposal checks
against a rebuilt library before making a new pack. A different rebuilt DLL needs
its own hashes and qualification; it must never inherit an old library's receipt.

AMP source and packaging tool are MIT and available in gitwide-cloud/amp-verse.
`tools/package_structure_model.py --help` lists explicit local inputs. It verifies
the worker pack through the shared Rust inspector, binds the nine-case report to
the exact worker/manifest/library, includes source/notices, and creates a new
`.ampmodel` output without replacing an existing file. No network download or
household installation occurs during packaging. Installing, choosing or replacing
an optional pack is separate from ordinary base-app updates.

## Linux source qualification

The developer-only `tools/build_linux_structure_soxr.py` uses the same pinned
source and build configuration on Linux x86_64, with CMake 3.31.10 in CI. It creates
a new output directory, verifies nine successful upstream tests and the actual
loaded-library ABI, and records compiler/tool identities without editing source.
No alternative system resampler is substituted on failure. See
[Linux candidate qualification](LINUX_BEAT_MODEL_PACK.md) for the explicit model
archive and production-caller gates. Linux final-source generated parity passed in run48190865027; see the linked
qualification record for exact hashes and scope. This is not physical-device or
real-song musical acceptance; Windows evidence is not substituted for Linux.
