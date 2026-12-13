# Fluid key analysis — staged implementation

Task 8 will measure sustained key changes and use the key at the actual mixing
point. RC50 does not contain this feature.

The first source increment extracts AMP's existing 24-key chroma correlations
into `analysis_keys.rs`. Whole-track analysis calls the same estimator, retaining
the thresholds, confidence, spelling, stable tie order and unknown result. It
reuses the existing FFT; it adds no model, decoder, persisted field or audio path.

Next: bounded window summaries, sustained-change smoothing, validated timeline
proposals, longest confident stretch for display, and explicit transition-time
ranking context shared with Android. Reviewed/manual keys must keep precedence.
Unknown evidence must remain unknown. Section boundaries and verified variable
grids can guide windows; a scalar tempo alone does not establish bar 1.

Qualification still needed for the complete feature: steady and modulating
synthetic audio, brief/noisy changes, manual/review protection and cross-platform
ranking parity. Real-song accuracy remains a separate listening check. This
extraction does not complete Task 8 or change existing preparation.
