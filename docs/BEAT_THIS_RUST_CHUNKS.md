# Task6: bounded whole-piece chunk proof

Scope: standalone developer checker only. The base player, optional engine packs,
owner music and reviewed preparation are unchanged. This is not production
whole-song decoding/resampling, a model-pack release or an accuracy claim.

The contract and pinned primary-source links are in
`BEAT_THIS_CHUNK_RESEARCH.md`. The planner preserves the upstream1500-frame
input size,6-frame borders,1488 stride, asymmetric final padding and keep-first
reverse overwrite. A short piece is padded to L+12, not blindly to1500. All
original frames must be covered. Each model call remains batch1 with128bins.
The proof has a separate30000-frame total bound, finite data/shape checks and
hash-verified fixture bytes. Unsupported/malformed input returns an error.

Schema4 adds eight exact helper oracles at lengths1,1487,1488,1489,1500,2976,
2977 and6001, plus one seeded3001-frame actual-model case. Python calls the
unmodified pinned `split_piece` and `aggregate_prediction` helpers; Rust checks
descriptors, padded input bytes, per-chunk model logits, merged heads and global
events. Helper cases explicitly exercise adjacent equal seam peaks, a seam
plateau, four-frame peaks, many-to-one downbeat snapping and a no-beat whole
piece; context-dependent negative baselines retain overlap-precedence checks. The decoder runs once after merging, preserving pooling/deduplication
and nearest-beat selection across seams. The legacy1500-frame decoder bound
remains; the explicit whole-piece entry point has the separate proof limit.

The new helper import needs `soxr==0.5.0.post1`, only in the developer environment
(see THIRD_PARTY_NOTICES). Primary wheel metadata supports Python3.12 and has no
NumPy upper bound; actual Linux import and parity passed in the workflow below.

## Evidence and open work

Stub first:8new chunk tests failed (`Build/beat-this-export/chunk-red.log`).
Implemented planner/merge:20tests passed; after global seam/bound tests and oracle
wiring,22tests passed (`chunk-wired-tests.log`). Strict local Clippy and Python
syntax passed (`chunk-clippy.log`). Independent schema4 oracle47902319162 passed on source0013518, including all
nine chunk cases and the explicit seam patterns. Event timing errors were0ms.
The3001-frame model case used three chunks and had maximum logit error
0.0000023841858; event counts matched. Verbatim evidence:
`benchmarks/beat-this-chunks-rust-report.json` and its provenance sidecar.
These are synthetic results; real-song accuracy is still unmeasured.

Still open: production audio decode/resample parity, whole-waveform frontend
parity over song lengths, optional runtime/pack integration, variable-grid
proposals/confidence and hand-annotated real-song evaluation. A successful
synthetic chunk proof will not establish bar1 or musical timing accuracy.
