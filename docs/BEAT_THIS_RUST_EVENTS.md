# Task6: bounded Rust minimal beat-event decoder

This continues the isolated developer proof after PR67’s Rust log-mel frontend.
It does not install a neural engine/model pack, change the base player, analyze
owner music, or overwrite reviewed preparation. RC37 remains unpublished; the earlier candidate31e0d27 is held for a compact
UI correction. The next cut includes all finished work on main.

## Contract

`tools/beat_this_ort_check/src/postprocess.rs` adapts the pinned MIT Beat This
minimal decoder documented in `BEAT_THIS_EVENT_RESEARCH.md`: full-valid unbatched
finite logits, fixed50fps, equal heads containing1–1500frames. Seven-frame max
pooling retains positive equal maxima. Deduplication uses a running mean with
width1; fractional times remain float64. Downbeats snap to the first computed
nearest beat and become sorted unique times; if no beats exist their own times
remain. No distance cutoff, mask handling, resampling or chunk stitching is
claimed.

Fixture schema3 carries hashed little-endian float64 event oracles alongside the
existing float32 logits. The Python producer uses pinned upstream PyTorch code;
Rust compares its actual ONNX outputs’ ordered events/counts against those
oracles within10ms. Eight additional exact synthetic head cases exercise ties,
plateaus, boundaries, missing beats, duplicates and distant snapping independently
of the neural model, with a1e-12second tolerance so half-frame timing loss cannot
pass the exact synthetic check. Fixture byte identity is checked on the bytes consumed.

## Current evidence and limits

The new module first failed7behavior tests with its stub, then all12unit tests
(including the existing4frontend tests) passed locally. Strict local Clippy and
Python syntax checks passed after wiring the oracle protocol. Independent Python/Rust oracle workflow47831010486 passed on source
3e3e19eb79761b761c3cda98be26826723ed717b. All five model cases and eight
adversarial event cases had matching counts and zero event-time error. Full
workspace/build47831010457 and Android beta47831010474 also passed. The
verbatim Rust receipt is `benchmarks/beat-this-events-rust-report.json`. Model
export hashes can vary between exports; this receipt records the actual model
used in this run rather than assuming an earlier export hash.

Still required for Task6: production decoding/resampling and whole-song chunk
parity, optional pack/runtime integration, variable beat/downbeat proposals and
confidence, and annotated real-song accuracy. Synthetic parity alone cannot prove
bar1 or beat accuracy. Manual/reviewed grids and cues remain protected; no library
reanalysis starts through this tool. Code copyright/permission notice is retained
in `licenses/beat-this/LICENSE` and THIRD_PARTY_NOTICES.

The subsequent bounded schema4 whole-piece chunk extension is documented in
`BEAT_THIS_RUST_CHUNKS.md`. Its independent schema4 oracle47902319162 passed; the receipt
above remains the earlier completed schema3 milestone.
