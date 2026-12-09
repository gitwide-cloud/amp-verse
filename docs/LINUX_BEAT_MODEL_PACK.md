# Linux optional beat-model candidate

Source qualification in progress. No Linux archive is published or installed by
this change, no library is analyzed, and Task 6 musical accuracy remains open.

The existing Beat This export workflow now builds its Linux preprocessing library
from the same complete pinned SoXR source used by the Windows pack. It no longer
uses an opaque system development package for this stage. The existing independent
Python resampling oracle and pinned model reference remain separate.

`build_linux_structure_soxr.py` verifies the complete source archive SHA256,
extracts into a new owned directory, preserves Unix aliases, builds an unmodified
shared library, requires all nine original tests to run successfully, and binds
the ABI probe to that actual library/header/compiler. The probe's loaded library
must match the selected source build. Errors retain logs; existing outputs are
never replaced and no alternative library is tried.

Pinned upstream source: [SoXR commit 945b592](https://github.com/chirlu/soxr/commit/945b592b70470e29f917f4de89b4281fbbd540c0).
The complete 215,329-byte archive was independently downloaded and verified as
`c3a73976077cdb7cd87325b449bb31296b377358ef00b41b91cc3623374356e2`.
This local download is source identity evidence, not a Linux build result.

For an explicit workflow dispatch, `linux_pack: true` additionally:

1. Requires the existing model/worker and nine-case decoded-host parity checks.
2. Packages their exact components, notices, complete SoXR source, ABI and
   successful source-build receipt with the existing shared package inspector.
3. Builds the current production proposal caller and replays four distinct,
   hash-bound generated MP3 fixtures from the new archive in fresh scratch.
4. Requires matching event counts/times within 10 ms, unchanged audio and no
   preparation writes before uploading a candidate artifact.

The caller proof binds source checkout/tree, executable, archive and decoder
hashes. CI build logs remain the evidence connecting compiled binaries to source;
a self-reported binary hash alone does not establish source provenance.
Previous proofs cannot be overwritten. Failed caller receipts and logs are kept.

The candidate is not a base-player dependency or automatic model download.
Distribution and installation remain explicit. Passing generated parity does not
establish performance on hand-annotated songs, meter confidence, Linux household
acceptance, speaker output or listening quality. Ubuntu 24.04 x86_64 is the intended
qualification runner; other Linux environments are not claimed qualified.

Local Windows preflight checks: five source-build tests passed, one Unix-alias
test skipped; six caller-preservation/archive checks and two explicit-native-choice checks passed. Actual Linux source
build, model execution, archive and production caller checks are still pending.


The first source review caught two wiring errors before qualification: oracle
identity still rediscovered a system library, and the nine-case host command did
not select native HQ. Both now carry the explicit source-built library and ABI
through every stage; the independent Python wheel remains unchanged. The caller
also distinguishes original MP3 identity from decoded worker-input identity,
matching the production protocol. Failed or unknown preparation-write status is
not reported as a successful no-write result. Runtime checks remain pending.


The first corrected dispatch48189309755 stopped during tool provisioning: the
Windows-qualified CMake3.31.8 version has no matching PyPI distribution. No native
or model check ran in that attempt. Linux CI now explicitly pins
[CMake3.31.10](https://pypi.org/pypi/cmake/3.31.10/json), whose published metadata
admits Python3.12 and provides Linux x86_64 wheels. This changes the declared build
tool; it does not substitute a runtime library or inherit earlier qualification.
The actual compiler/tool versions and hashes still have to appear in the receipt.

## Final candidate qualification (2026-12-08)

Source1100162eaf0c46032a8a9cf9b617d7553ed0a894 passed explicit Linux pack
run48190865027 and complete Windows/Linux workflow48190125150;
Android48190125209 and ordinary model48190125134 also passed. Earlier pending
statements above describe development checkpoints, not this final result.
The archive is84,062,405bytes, SHA256
`d8acb2c25bf893f14d592fe93e5fc741815e2efd4e321672aff9a7921e83a20a`.
Artifact16230439030 ZIP SHA256
`663398a8f41d1954855f70705c55ed4253f81169e9ab722a58ce892c19f5e7fc`;
evidence16232235386 ZIP SHA256
`1b552ecba24574675c25720015dc0fc3e4d805f78cbf3f66a292ba1c1eceb846`.

Independent post-download verification checked all18component hashes, the Linux
ELF executable mode, complete source and notices,9native tests,5worker cases,
9decoded-host cases and4production-caller cases. All event errors were0ms;
audio and active preparation unchanged, no household installation. The native
receipt records GCC13.3.0 and CMake3.31.10 with unmodified source. Evidence:
`V:/AMPVerse/Build/linux-beat-pack-r1/QUALIFICATION.json` and downloaded receipts.

This qualifies generated reference parity on Ubuntu24.04x86_64. Hand-annotated
accuracy, meter/confidence calibration, physical Sager acceptance and listening
remain open. RC43 combined checks/publication are separate and pending. The model
stays optional; this work never grants automatic grid approval or library analysis.
