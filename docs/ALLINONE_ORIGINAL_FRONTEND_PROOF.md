# Original section frontend qualification

The first frontend proof matched the pinned ClubCraft NumPy implementation on
Windows and Linux. This next developer experiment executes the original AIO
extractor and its madmom processors, so agreement with a rewritten reference
alone cannot be mistaken for original-model input compatibility.

The source and environment pins are documented in
[the input research](research/ALLINONE_MODEL_INPUTS_20261208.md). A Linux
CPython 3.11 job builds the unmodified madmom source at
`27f032e8947204902c675e5e341a3faf5dc86dae` using the explicit requirements file.
It uses an editable installation to preserve Git's uninitialized `models`
namespace. The actual import path, untouched tracked source and absence of all
model payloads are checked. No namespace stub, import bypass, monkey patch or
alternate extraction path is introduced. If that installation or import fails,
the experiment fails and retains the CI log; it does not try another method.
Tracked-source checks compare against HEAD both before and after execution,
including staged changes. A generated temporary Git repository tests rejection
of both unstaged and staged edits. Receipts retain the resolved import/namespace
paths, package versions and the explicitly selected native compiler details.

The original AIO `spectrogram.py` is fetched at
`18e78903c0365147a2c5d4e5e57ebf88cb7d800e`; its complete SHA-256 must be
`14fb203a73e44e2b0a585e5b829b4e2964e5839ea8dd4bd9e4a5fea2c5a23cf9`
before it executes. It is imported directly, without the allin1 package's model,
Demucs or other unrelated dependency tree. Its four-stem extraction runs with
multiprocessing disabled. Optional pyfftw is absent; this run qualifies only
the documented SciPy FFT reference path.

Three sets of generated mono 44,100 Hz PCM16 WAVs cover edge impulses, a partial
hop and a signal lasting 103 seconds. Each set contains bass, drums, other and
vocals in the original order. The original output must be exactly
`[4, ceil(samples / 441), 81]` and finite. Each stem is compared against the
already qualified Rust/NumPy paths on the same quantized samples normalized by
the integer dtype maximum, matching the original FFT-window normalization.
This isolates frontend math from differing decoder gain conventions.

The declared limits remain maximum absolute error `1e-5` and RMSE `2e-6`.
Reports retain per-stem errors, hashes, source revisions, package versions and
observed process peak RSS. WAV inputs must stay unchanged. Work and report paths
must be new; all writes belong to generated fixtures. The existing native CLI
checks also verify rejection of attempts to overwrite its input/output.

This is a pending experiment, not an acceptance claim. Even a pass would not
qualify a normal wheel installation, real decoded/separated stems, checkpoints,
NATTEN, an exported model, short-track model behavior, worker limits or musical
accuracy. No trained data, model execution, owner music, preparation, installed
application or update feed is changed by this source increment.

## Qualification result

Final code `f607d6e` passed Linux workflow `48171416467`, including the real Git
staged/unstaged regression test and all three original four-stem fixture sets
(12 stem comparisons). Maximum absolute error was `9.834329830482602e-7`;
maximum per-stem RMSE was `1.6144445666459903e-7`. Both are below the declared
limits. The unmodified editable source imported with an empty model namespace;
no payload, stub or alternate import path was used.

The durable report, observed compiler and resolved environment are in
`docs/benchmarks/allinone-original-frontend-{linux.json,compiler.txt,environment.txt}`.
The observed compiler was Ubuntu GCC 13.3.0, Python 3.11, NumPy 2.1.3 and SciPy
1.14.1. Process peak RSS was 877,128 KiB for these generated frontend fixtures,
not for model inference. The report records the exact source/import/namespace
paths and hashes. All WAVs remained unchanged; no model inference or owner
preparation writes occurred.

Earlier review found that a working-tree/index diff missed staged edits and that
compiler/namespace receipts were incomplete. Both are corrected and the final
source has independent Spec/Standards reviews with zero findings. The initial
workflow command also needed a block scalar for its colon-containing pip option;
that was fixed before this dedicated experiment ran. Earlier sources remain
unqualified. Checkpoint/NATTEN/model and real-song acceptance remain open.
