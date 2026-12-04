# Beat This final0: incremental export feasibility

Reviewed 2026-12-03. Supplements [the existing contract/licensing report](STRUCTURE_MODELS_PRIMARY_SOURCES_20261202.md); does not repeat its frontend/postprocessing specification. Research only: repository text, package metadata and one checkpoint HTTP HEAD request. No weights, packages, UI, export, inference, benchmark, commit or push. RC34 is separate from this future optional feature.

## Checkpoint identity gate

**Verified:** the pinned loader constructs the exact official URL [final0.ckpt](https://cloud.cp.jku.at/public.php/dav/files/7ik4RrBKTS273gp/final0.ckpt) from `CHECKPOINT_URL` and the `final0` short name. It uses checkpoint hyperparameters and removes the `model.` state-dictionary prefix. A source pin is not a weight revision. [Pinned loader](https://github.com/CPJKU/beat_this/blob/b95c8ab0c58c2d9fcfd40508ae8dffbc05ac4f5c/beat_this/inference.py).

The HEAD response on this date was HTTP 200, Content-Length **81,058,141**, Last-Modified **Mon, 01 Jul 2024 19:40:19 GMT**, ETag **`"16b9fd56ab436abbf2779aa85e2b5a87"`**. Neither `Digest` nor `Content-Digest` was supplied. These are observed server metadata, not a cryptographic identity or an immutable checkpoint revision. Do not reinterpret the ETag as MD5/SHA. No published checkpoint SHA/signature was found in the inspected loader, README or release material. This is a bounded search, not proof that none exists elsewhere. The [1.1.0 release](https://github.com/CPJKU/beat_this/releases/tag/v1.1.0) says models were unchanged while download handling changed.

**Next gate:** in a separately scheduled provisioning experiment, download from that URL once, record date, final URL, byte length and locally calculated SHA-256, inspect hyperparameters, then retain those exact bytes. Label the hash locally measured, not maintainer published. Produce a separate hash for the converted graph and any external data. Do not put an invented checksum into an install manifest.

## Export route and actual obstacles

**Verified source:** Beat This attention calls ordinary PyTorch `scaled_dot_product_attention` with zero dropout in evaluation. Rotary transforms happen before attention; gating follows it. This is not NATTEN or a proprietary custom kernel requirement. [Pinned attention](https://github.com/CPJKU/beat_this/blob/b95c8ab0c58c2d9fcfd40508ae8dffbc05ac4f5c/beat_this/model/roformer.py).

**Supported exporter mechanism, not a verified Beat This export:** PyTorch 2.15 recommends `torch.onnx.export(..., dynamo=True)`, supports `dynamic_shapes`, ONNX Script translations through `custom_translation_table`, diagnostic reports and ORT verification. Prefer a tuple-returning wrapper around the model, named input `spectrogram`, outputs `beat_logits` and `downbeat_logits`; this avoids accidental dictionary order assumptions. Export only float32 spectrogram-to-logits inference in evaluation mode. [Official exporter API](https://docs.pytorch.org/docs/2.15/onnx.html).

PyTorch's versioned translator explicitly registers SDPA at **opset 23**, attempts ONNX `Attention`, and provides a mathematical graph fallback. This supplies a credible first experiment without rewriting attention. It does not prove every resulting operator has a kernel in the selected runtime. Start with opset 23 and inspect the graph/runtime result; do not silently downgrade opset or assume a generic older ORT table proves support. [PyTorch 2.15 translator](https://github.com/pytorch/pytorch/blob/v2.15.0/torch/onnx/_internal/exporter/_torchlib/ops/nn.py).

**Likely obstacle, untested:** the external rotary package has cached-frequency buffers, sequence-length Python branches and slice assignments. Capture can specialize cache state or reject dynamic shape guards. Current inspected dependency source revision is `6d7071e10d8aefa651526b797c00d33d106f1473`; it is not a dependency pin inherited from Beat This. Disable `cache_if_possible` on every rotary module in an export-only copy, then compare that copy with the untouched reference first. Retain identical frequencies and rotation math. Test cold and warmed reference caches. Einops reshapes and short-length convolution constraints also require observed shape coverage. Do not substitute a standard RMSNorm: upstream uses L2 `F.normalize` with its own scale. [Rotary implementation](https://github.com/lucidrains/rotary-embedding-torch/blob/6d7071e10d8aefa651526b797c00d33d106f1473/rotary_embedding_torch/rotary_embedding_torch.py).

If SDPA lowering fails, stop and retain the exporter report. A narrowly scoped ONNX Script decomposition of the no-mask, no-dropout evaluation case is the next experiment; compare it against untouched attention before full export. It is an untested fallback, not shipped upstream support. Fixed 1500-frame success alone does not authorize padding all short tracks to 1500: extra keys change unmasked attention.

## Current versions: candidate environment, not a tested lockfile

Official package-index metadata queried today gives PyTorch **2.15.0**, TorchAudio **2.11.1**, ONNX **1.23.2**, ONNX Script **0.7.2**, Python ONNX Runtime **1.32.0**, rotary-embedding-torch **0.9.2**, einops **0.8.2**. Use Python 3.11 or 3.12 for the candidate experiment (torch and current ORT require >=3.11). Exact platform wheels and the entire resolved environment still need installation verification. [Torch metadata](https://pypi.org/pypi/torch/json), [TorchAudio metadata](https://pypi.org/pypi/torchaudio/json), [ONNX metadata](https://pypi.org/pypi/onnx/json), [ONNX Script metadata](https://pypi.org/pypi/onnxscript/json), [ORT metadata](https://pypi.org/pypi/onnxruntime/json), [rotary metadata](https://pypi.org/pypi/rotary-embedding-torch/json), [einops metadata](https://pypi.org/pypi/einops/json).

The differing Torch/TorchAudio numbers are intentional: official TorchAudio 2.11 documentation declares stable ABI support for PyTorch 2.11 and subsequent releases; metadata declares `torch>=2.11`. Earlier TorchAudio releases require their matching PyTorch release. [Official compatibility guidance](https://docs.pytorch.org/audio/stable/installation.html).

The Rust binding's latest documented version is **ort 2.0.0-rc.15**, requiring **Rust 1.92**, and its manifest targets **ONNX Runtime 1.31**, default `api-31`. Defaults include `download-binaries` and `copy-dylibs`. For a reproducible cross-language experiment select Python ORT **1.31.0** explicitly (published metadata confirms availability) and the same native runtime build in Rust; this is a candidate match, not a tested compatibility claim. Use an isolated optional worker, disable default features, and choose explicit runtime loading rather than introducing automatic downloads into the base player. [Versioned ort manifest](https://github.com/pykeio/ort/blob/v2.0.0-rc.15/Cargo.toml), [Python ORT 1.31 metadata](https://pypi.org/pypi/onnxruntime/1.31.0/json). Resolve actual operator/IR support against that runtime before accepting an artifact; the [public ORT compatibility table](https://onnxruntime.ai/docs/reference/compatibility.html) currently stops at 1.20 and cannot certify this pair.

## Minimal bounded CPU parity experiment (proposed; not run)

1. Schedule outside the Zoom restriction; provision one isolated environment. Limit PyTorch/ORT to two CPU threads, one session/job, no GPU, no automatic library scan; cap the experiment at 15 minutes and stop on the first export failure. Record versions, checkpoint SHA, hyperparameters and runtime build.
2. Use seeded float32 spectrograms with batch 1, 128 bins and lengths 64, 1499, 1500. Compare untouched reference versus cache-disabled export copy. Export once with dynamic time bounded to the supported chunk range, opset 23, diagnostics and verification. Run ONNX checker, inspect domains/opsets/IR and ensure no unsupported custom nodes. Test unseen length 257 and two successive calls at different lengths. Very short valid-length boundary must be discovered and documented, not guessed.
3. Compare each output's shape, finite values, maximum absolute/relative error and mean absolute error. Initial acceptance proposal: `rtol=1e-4, atol=1e-4`; report observed errors and investigate violations before relaxing tolerances. These are proposed gates, not measured accuracy.
4. Using the same saved tensors, repeat inference through Rust ort with the identical native runtime and compare against Python ORT. Then use one user-authorized <=65-second audio excerpt plus silence/impulse fixtures: compare Rust frontend tensors with upstream frontend, preserve short chunks and the existing 1500/6/keep_first aggregation, and compare final minimal-postprocessor beat/downbeat frame indices across the 1488-frame stride boundary. Require identical peak decisions on these fixtures; investigate logits near zero and tied maxima separately.
5. Save hashes, fixtures, numerical results, event differences, export report and bounded resource observations. This proves only the tested conversion/fixtures. Broader music coverage and CPU cost are separate gates. Store probabilities as model scores, with provenance; sigmoid scores are not calibrated confidence. Install no model in the base player and never overwrite manual/reviewed preparation while experimenting.

**Decision:** practical export remains a credible, bounded feasibility task. Checkpoint identity, capture success, native operator support, exact frontend/event parity and a tested dependency lock remain open. No neural runtime availability, speed, musical accuracy or production readiness is asserted here.

## Follow-up: exact environment and entrypoint checks

The version-specific [TorchAudio 2.11.1 PyPI metadata](https://pypi.org/pypi/torchaudio/2.11.1/json) returns precisely `Requires-Dist: torch>=2.11`, **not** `torch==2.11.1`. The official [installation page](https://docs.pytorch.org/audio/stable/installation.html) explicitly states TorchAudio 2.11 uses PyTorch's stable ABI and supports 2.11 and subsequent versions. Therefore torch 2.15.0 / torchaudio 2.11.1 is metadata/documentation-compatible; execution and frontend parity remain untested.

The [official CPU torch index](https://download.pytorch.org/whl/cpu/torch/) lists `torch-2.15.0+cpu-cp312-cp312-manylinux_2_28_x86_64.whl`; the [official CPU TorchAudio index](https://download.pytorch.org/whl/cpu/torchaudio/) lists `torchaudio-2.11.1+cpu-py3-none-manylinux_2_28_x86_64.whl`. The latter is Python-version-independent, so searching only for `cp312` would incorrectly miss it. Both are candidate Python 3.12 Linux x86-64 wheels requiring a compatible manylinux/glibc 2.28+ host. Index-declared SHA-256 values are respectively `0955c7e3446326293f48af18fad67872fa31dee5a36a87690eb9e5be8b465be3` and `fc050a1aeb556f8a7f5ee01531e6ae9f130aed81452da6d9052d3429e3a68d9e`; these are **package wheel** hashes, never checkpoint hashes. Only index HTML was fetched; no wheel was downloaded or installed. Pin explicit `+cpu` versions in a future Linux experiment rather than relying on a generic resolver to choose CPU builds.

**Exact minimal direct inference imports:** `from beat_this.model.beat_tracker import BeatThis` imports torch, einops, rotary_embedding_torch and the upstream utils module (which imports numpy); model/package `__init__.py` files are empty. Thus spectrogram-to-logits direct inference needs torch, numpy, einops and rotary-embedding-torch, plus their resolved transitive dependencies. It does not import torchaudio or soxr. Conversely, `from beat_this.inference import load_model` eagerly imports soxr, the frontend and Postprocessor, so it also needs torchaudio even when only loading a model. No Lightning or training package is needed. madmom is lazy and needed only for DBN or audio fallback. The package's declared base dependencies include torch>=2, numpy>=1.20, torchaudio, einops, rotary-embedding-torch, soxr. [Package metadata](https://github.com/CPJKU/beat_this/blob/b95c8ab0c58c2d9fcfd40508ae8dffbc05ac4f5c/pyproject.toml), [utils imports/key replacement](https://github.com/CPJKU/beat_this/blob/b95c8ab0c58c2d9fcfd40508ae8dffbc05ac4f5c/beat_this/utils.py). Export additionally needs ONNX/ONNX Script; verification needs ORT. For frontend parity use `beat_this.preprocessing.LogMelSpect`, whose module imports torchaudio. Tensor fixtures avoid decoder dependencies (current torchaudio file I/O separately needs TorchCodec).

**Loader/constructor facts:** `BeatThis` accepts spect_dim, transformer_dim, ff_mult, n_layers, head_dim, stem_dim, dropout, sum_head, partial_transformers. Filter checkpoint `hyper_parameters` against its signature; do not assume checkpoint defaults. Upstream key replacement removes every occurrence of `model.`; the model's own loading override also removes `_orig_mod.`. Keep strict state loading. Its forward returns a dictionary with `beat` and `downbeat`, not a tuple. [Pinned model](https://github.com/CPJKU/beat_this/blob/b95c8ab0c58c2d9fcfd40508ae8dffbc05ac4f5c/beat_this/model/beat_tracker.py).

**Short chunk contract from source (not runtime tested):** for N spectrogram frames, starts are `arange(-6, N-6, 1488)`. When N>1488, shift the final start to `N-1494`. Slice real frames, zero-pad at boundaries by at most six frames each; a short input N<=1488 becomes N+12 model frames, not 1500. Discard six output frames at either edge, place output at start+6 and preserve earlier chunks in overlaps. Empty input yields no chunks and needs a caller policy. Preserve the source loop for cases where shifting produces duplicate/non-monotonic starts. The padded convolutions preserve time; the architecture has no documented positive minimum time length, but zero/very-short runtime behavior remains to be tested. [Pinned chunk implementation](https://github.com/CPJKU/beat_this/blob/b95c8ab0c58c2d9fcfd40508ae8dffbc05ac4f5c/beat_this/inference.py).

Concrete **proposed, unexecuted** export entrypoint (research pseudocode; source must be pinned on import path and local checkpoint already verified):

```python
import inspect
import torch
from beat_this.model.beat_tracker import BeatThis
from beat_this.utils import replace_state_dict_key

checkpoint = torch.load(local_checkpoint, map_location="cpu", weights_only=True)
params = inspect.signature(BeatThis).parameters
model = BeatThis(**{k: v for k, v in checkpoint["hyper_parameters"].items()
                    if k in params})
state = replace_state_dict_key(checkpoint["state_dict"], "model.", "")
model.load_state_dict(state, strict=True)
model = model.cpu().float().eval()
# Retain an untouched reference before this export-only cache change.
for module in model.modules():
    if hasattr(module, "cache_if_possible"):
        module.cache_if_possible = False

class ExportLogits(torch.nn.Module):
    def __init__(self, inner):
        super().__init__()
        self.inner = inner
    def forward(self, spectrogram):
        result = self.inner(spectrogram)
        return result["beat"], result["downbeat"]

wrapper = ExportLogits(model).eval()
example = torch.zeros(1, 1500, 128, dtype=torch.float32)
time = torch.export.Dim("time", min=13, max=1500)
with torch.inference_mode():
    program = torch.onnx.export(
        wrapper, (example,), dynamo=True, opset_version=23,
        input_names=["spectrogram"],
        output_names=["beat_logits", "downbeat_logits"],
        dynamic_shapes=({1: time},), report=True, verify=True,
        artifacts_dir=diagnostic_directory,
    )
    program.save(output_onnx, external_data=False)
```

The proposed minimum 13 represents one real frame plus upstream's 12 border frames, not a proven network restriction. Probe 1-frame real input and do not accept that dynamic bound until exported execution matches. Build wrapper/source/cache-copy parity before accepting `verify=True`; it tests example input only. No fallback checkpoint download belongs in this entrypoint.

## Exact reference APIs for generated-waveform fixtures

These are inspected source signatures, not executed APIs:

```text
beat_this.preprocessing.LogMelSpect(
    sample_rate=22050, n_fft=1024, hop_length=441,
    f_min=30, f_max=11000, n_mels=128, mel_scale="slaney",
    normalized="frame_length", power=1, log_multiplier=1000, device="cpu")
LogMelSpect.forward(self, x)
```

No-argument construction is supported. Input is a **1D torch waveform tensor**, output is **(frames, 128)**; use CPU float32 generated at 22,050 Hz to avoid resampling and file decoding. Forward applies `log1p(1000 * MelSpectrogram(x).T)`. It does not accept a sample-rate argument or average stereo itself. [Pinned preprocessing](https://github.com/CPJKU/beat_this/blob/b95c8ab0c58c2d9fcfd40508ae8dffbc05ac4f5c/beat_this/preprocessing.py).

```text
beat_this.inference.zeropad(spect, left=0, right=0)
beat_this.inference.split_piece(spect, chunk_size, border_size=6, avoid_short_end=True)
beat_this.inference.aggregate_prediction(
    pred_chunks, starts, full_size, chunk_size, border_size, overlap_mode, device)
beat_this.inference.split_predict_aggregate(
    spect, chunk_size, border_size, overlap_mode, model)
```

`split_piece` returns `(chunks, starts)`; `aggregate_prediction` expects **unbatched per-chunk dictionaries** and returns `(beat, downbeat)` tensors. `split_predict_aggregate` accepts `(frames,128)`, adds/removes batch 1 around each model call and returns the whole-piece dictionary. Exact reference call: `split_predict_aggregate(spect, 1500, 6, "keep_first", model)`. Use the tuple outputs from ORT to construct those same unbatched dictionaries before aggregation.

```text
beat_this.model.postprocessor.Postprocessor(type="minimal", fps=50)
Postprocessor.__call__(self, beat, downbeat, padding_mask=None)
Postprocessor.postp_minimal(self, beat, downbeat, padding_mask)
Postprocessor._postp_minimal_item(self, padded_beat_peaks, padded_downbeat_peaks, mask)
beat_this.model.postprocessor.deduplicate_peaks(peaks, width=1)
```

Use the public `__call__` on full-piece **1D logits**; it creates a boolean all-valid mask and returns `(beat_times, downbeat_times)` as numpy arrays in seconds, in that order. Lower-level `postp_minimal` expects batched logits/mask; `_postp_minimal_item` expects boolean peaks rather than logits. Adjacent peak means can be fractional frame positions, so compare timestamp arrays as well as raw detected indices. [Pinned postprocessor](https://github.com/CPJKU/beat_this/blob/b95c8ab0c58c2d9fcfd40508ae8dffbc05ac4f5c/beat_this/model/postprocessor.py).

Current primary package metadata additionally reports **soxr 1.2.0** (Python >=3.9) and **numpy 2.5.5** (Python >=3.12). The latter narrows the proposed latest-package candidate to Python 3.12+; use a separately pinned older numpy if choosing Python 3.11. These are availability metadata, not a verified numerical environment. [soxr](https://pypi.org/pypi/soxr/json), [numpy](https://pypi.org/pypi/numpy/json).

## Native seam: frontend defaults and ort rc.15 source APIs

Root reports the separate first Python conversion experiment passed in 54.8 seconds, peak 1.43 GiB on GitHub. That result was not run or independently inspected by this research task; it does not establish native frontend or Rust parity.

The exact effective frontend combines pinned Beat This explicit kwargs with **TorchAudio v2.11.1** defaults:

| Setting | Effective value |
|---|---|
| sample_rate / n_fft / hop_length | 22050 / 1024 / 441 |
| f_min / f_max / n_mels | 30 / 11000 / 128 |
| mel_scale / norm | `"slaney"` / **None** |
| power / normalized | 1 (magnitude) / `"frame_length"` |
| win_length / window_fn / wkwargs | 1024 / `torch.hann_window` / None |
| window periodicity | True (Hann function default) |
| center / pad_mode / pad | True / `"reflect"` / 0 |
| onesided | True internally; MelSpectrogram's public `onesided` argument is ignored |
| final transform/layout | `log1p(1000 * mel).T`, `(frames,128)` |

**Do not add `norm="slaney"`:** the frequency scale is Slaney, but the triangular filters have no area normalization. `normalized="frame_length"` enables STFT normalization (divide by sqrt(n_fft)=32 here), not the window-energy normalization used by boolean `normalized=True`. Centering adds 512 reflected samples at each side; reflect padding excludes the endpoint sample. Very short waveform reflection limits remain a caller input gate. [Versioned transform defaults and forwarding](https://github.com/pytorch/audio/blob/v2.11.1/src/torchaudio/transforms/_transforms.py), [normalization dispatch/STFT](https://github.com/pytorch/audio/blob/v2.11.1/src/torchaudio/functional/functional.py), [Hann periodicity default](https://github.com/pytorch/pytorch/blob/v2.15.0/torch/_torch_docs.py).

For an isolated native inference worker, the source-supported dependency declaration is:

```toml
ort = { version = "=2.0.0-rc.15", default-features = false, features = ["std", "load-dynamic", "api-31"] }
```

`std` is redundant because `load-dynamic` enables it; explicit inclusion documents intent. `load-dynamic` enables libloading/preload-dylibs and disables linking in ort-sys; `api-31` selects the expected native API. No ndarray, download-binaries, fetch-models, copy-dylibs, TLS or accelerator feature is needed for this path. No automatic binary or model acquisition feature is enabled. Requires Rust >=1.92. [Versioned feature declarations](https://github.com/pykeio/ort/blob/v2.0.0-rc.15/Cargo.toml).

The following is a **source-verified API sketch, uncompiled by this research task**; `runtime_path` and `model_path` must identify explicitly provisioned files, `flat` is owned contiguous time-major `Vec<f32>` and `frames` is the chunk length:

```rust
use ort::{ep, session::Session, value::Tensor};

let env = ort::init_from(runtime_path)?
    .with_name("beat-this-parity")
    .with_telemetry(false)
    .build()?;
let mut session = Session::builder(&env)?
    .with_execution_providers([ep::CPU::default().build()])?
    .with_intra_threads(2)?
    .with_inter_threads(1)?
    .commit_from_file(model_path)?;
let input = Tensor::from_array(([1usize, frames, 128], flat))?;
let outputs = session.run(ort::inputs!["spectrogram" => input])?;
let (beat_shape, beat) = outputs["beat_logits"].try_extract_tensor::<f32>()?;
let (downbeat_shape, downbeat) = outputs["downbeat_logits"].try_extract_tensor::<f32>()?;
```

Call `init_from` **before every other ort API** in a fresh worker process; rc.15 permits only one environment per process. It returns `Result<EnvironmentBuilder, LoadDynamicError>`; `.build()` returns an Environment, **not** the older global `.commit()` API. Session builder requires `&env`. CPU provider is always available; sequential graph execution is the default, so inter-op count 1 needs no parallel-mode option. [Environment source](https://github.com/pykeio/ort/blob/v2.0.0-rc.15/src/environment.rs), [CPU source](https://github.com/pykeio/ort/blob/v2.0.0-rc.15/src/ep/cpu.rs), [session options](https://github.com/pykeio/ort/blob/v2.0.0-rc.15/src/session/builder/impl_options.rs).

Owned `(shape, Vec<T>)` and `(shape, Box<[T]>)` tensors do not require ndarray. Extraction returns `(&Shape, &[f32])`, borrowing outputs; validate shape `[1,frames]`, finite values and lengths, then copy if retaining beyond output lifetime. Named indexing panics for absent names; production validation should prefer `outputs.get("beat_logits")` returning Option and handle missing names explicitly. [Owned tensor source](https://github.com/pykeio/ort/blob/v2.0.0-rc.15/src/value/impl_tensor/create.rs), [named-input macro](https://github.com/pykeio/ort/blob/v2.0.0-rc.15/src/session/input.rs), [extraction](https://github.com/pykeio/ort/blob/v2.0.0-rc.15/src/value/impl_tensor/extract.rs), [output lookup](https://github.com/pykeio/ort/blob/v2.0.0-rc.15/src/session/output.rs). Use a caller error type that can represent both LoadDynamicError and ordinary ort errors. This verifies API availability, not successful compilation/link/loading on any target.
