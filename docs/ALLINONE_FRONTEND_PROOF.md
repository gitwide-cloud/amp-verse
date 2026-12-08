# Optional structure frontend — developer proof

This isolated tool tests the All-In-One input math before any optional model
integration. It is outside the Cargo workspace and absent from the base player,
analysis engine and model packs. It runs no model, decoder, separator or owner
music; it does not produce labels, cues, accuracy scores or preparation.

The frontend uses mono44100Hz samples: centered2048-sample symmetric Hann frames,
hop441 (100fps), magnitude FFT excluding Nyquist,81 normalized logarithmic bands
from30–17000Hz and log10(1+x). It is distinct from BeatThis's128bin/50fps input.
The raw float32 format is an explicit input contract, not automatic sample-rate
or channel detection. Production decoding/resampling and stem-order integration
are not qualified by this probe.

Rust and NumPy implementations adapt the pinned MIT ClubCraft frontend:
`9672620d024ff7010e2a043b81b1c49341cdcb12`, `crates/analysis/src/allinone.rs` and
`tools/model-export/export_allin1.py` (blobc00849c8f19f462fece4ee31c3cd448a81d2b87a).
The full copyright/permission notice is beside the tool and referenced in
THIRD_PARTY_NOTICES. No madmom implementation/dependency or neural code is copied.

The Rust probe reuses fixed FFT buffers and rejects empty/nonfinite/oversized
inputs or failed/overflowed transforms. Its developer limit is180seconds, not
a production model limit. Centering zero padding is part of the defined STFT.
No stem truncation, resampling or replacement algorithm hides an error. Output
files are created exclusively and cannot replace inputs or existing results.

`verify_allinone_frontend.py` generates ten mono fixtures: silence, centered and
hop-boundary impulses, DC, seeded noise, four distinct synthetic stem signals,
and a103second signal crossing the reference exporter's102.4second threshold.
Each is compared to the separate NumPy FFT/filterbank path, including partial
hops and centered edge padding. Required maximum absolute error is1e-5 and
RMSE2e-6; reports retain observed errors, shapes and hashes. Existing-output and
invalid-input checks run through the actual native CLI. Work/report paths must
be new; generated fixtures remain available for inspection.

Run with a Rust toolchain and NumPy2.1.3:

```sh
cargo test --manifest-path tools/allinone_frontend_check/Cargo.toml --locked
cargo build --manifest-path tools/allinone_frontend_check/Cargo.toml --release --locked
python tools/verify_allinone_frontend.py --binary tools/allinone_frontend_check/target/release/amp-allinone-frontend-check --work-dir new-fixtures --output new-report.json
```

Windows executable names add.exe. The Windows/Linux workflow records source,
tested merge, binary hash and NumPy version. Passing numerical parity would not
prove equivalence to an independently executed original madmom extractor,
original-vs-rewritten NATTEN parity, checkpoint correctness, short-input
graph support, inference memory/cancellation behavior or real-song section/bar
accuracy. Those remain separate gates before an optional structure pack ships.
No library reanalysis or model activation is enabled by this increment.
