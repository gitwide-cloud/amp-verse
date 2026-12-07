# Task 6: optional Beat This export experiment

Developer tooling only: no installed analysis engine, model pack, library
reanalysis, user-audio upload, cue edits or music-file reads. The base player
and existing analysis are unchanged.

The experiment pins [Beat This source](https://github.com/CPJKU/beat_this/tree/b95c8ab0c58c2d9fcfd40508ae8dffbc05ac4f5c)
at `b95c8ab0c58c2d9fcfd40508ae8dffbc05ac4f5c`. The upstream final0 checkpoint
was measured locally, using the URL in its inference loader:

- URL: `https://cloud.cp.jku.at/public.php/dav/files/7ik4RrBKTS273gp/final0.ckpt`
- Size: 81,058,141 bytes.
- SHA-256: `8c328b45f59d8dd3dff219253ff6a8d6482be57d0133a29140e2febbf8eb8331`.

Local receipt: `V:/AMPVerse/Build/beat-this-export/checkpoint-receipt.json`.
This identifies measured bytes, not merely a source revision. Changed weights
or dirty/different source fail explicitly. No alternative checkpoint,
inference engine or unsafe pickle mode is selected.

## Execution

The dedicated Linux CI provisions CPU-only developer tools, verifies the
checkpoint, and loads it with `weights_only=True`. It attempts one explicit
ONNX opset-17 export at batch size one with dynamic time frames. Export-side
rotary caching is disabled to avoid a length-specific traced cache; reference
PyTorch caching stays unchanged. Weights and model math are not rewritten.

The experiment validates the ONNX graph and compares CPU logits at128,300,511
and1500frames, plus an eight-second generated rhythmic signal through the
upstream log-mel frontend. Logits must agree within `atol=0.001, rtol=0.0001`.
Upstream minimal postprocessing must produce equal beat/downbeat counts and
times within10ms. Synthetic inputs establish numerical export parity only;
they do not establish beat accuracy on music.

The frontend uses the upstream implementation:22,050Hz,FFT1024,hop441,
128Slaney mel bands, magnitude spectrum with frame-length normalization,
30–11,000Hz, `log1p(1000 * mel)`. Source:
[preprocessing.py](https://github.com/CPJKU/beat_this/blob/b95c8ab0c58c2d9fcfd40508ae8dffbc05ac4f5c/beat_this/preprocessing.py).
This does not yet verify a Rust frontend.

CPU pools are capped at two threads (ORT inter-op one); the CI job is bounded
to25minutes. Only report/environment evidence is uploaded. ONNX/checkpoint
weights are not published as add-ons. Failure saves the actual traceback and
exits nonzero, without retry or substitute inference. Dependency versions are
pinned and the resolved environment is recorded; a redistributable worker
still needs complete dependency/license review and a model manifest.

## Qualification and open work

Initial exact-source experiment81df7af passed in workflow47805253615. All five
dynamic-frame/synthetic-audio cases passed reference-logit and event parity;
the audio case produced26beat and6downbeat events, so that event comparison
was not vacuous. Maximum absolute logit error was0.00002193450927734375.
The exported model was82,098,838bytes with SHA-256
`18eb3d1fbdd9c2732ff984d51c273d120f7642af9455bd991bbb6f6233f369ac`.
Receipt: `V:/AMPVerse/Build/beat-this-export/report-81df7af.json`.

A follow-up records measured event deltas and process peakRSS explicitly;
its execution remains pending. ONNX feasibility on these synthetic inputs is
proven; Rust integration, real-song parity, tempo-drift accuracy and model
quality are not. Continue from the actual experiment result, then verify real
audio/chunk/postprocessing parity, Rust ORT, resources and optional signed
model packs. Evaluate10–20manual reference tracks with the merged
`tools/evaluate_beat_grid.py` harness.
