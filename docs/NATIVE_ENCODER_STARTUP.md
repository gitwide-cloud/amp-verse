# Native phone encoder readiness

The native broadcast check on commit `83c2ea5` failed before its first packet:
`preparationMs=13`, `firstPacketMs=-1`, no server start or upload, and the PCM
writer exhausted its unchanged 250 ms deadline. Evidence: Actions run
47338220868, artifact 15843462654. Its ZIP SHA-256 is
`bcbc431856fde7d284336b98e01d8ae78d92c16b2f2c2fd684f6ed6dbd4a6756`.

Opening a FIFO establishes a reader, not codec readiness. The old prepare
returned after that open, allowing live capture to begin during encoder startup.
The encoder now probes readiness before PhoneMasterBroadcast attaches capture:

```text
Open bounded pipes → encode bounded silence → observe complete MP3 frame
→ discard probe output → attach live master → existing guarded upload
```

The probe uses at most 32,000 PCM bytes (one sixth of a second), fixed small
buffers and a two-second startup deadline. It never reads music or saves audio. Bytes observed during the probe are
discarded before live capture; the codec may still have up to one sixth of a
second of priming silence in its pipeline. Cancellation stops the probe. Failure remains
an explicit startup error; it does not switch encoders, destinations or modes.
The live PCM write deadline, ring size, queue policy and upload checks stay
unchanged. MP3's existing frame delay still applies.

Tests cover readiness after 400 ms, a codec that never produces a frame, bounded
silence and cancellation, alongside the existing partial-frame/metadata prefix
tests. The real native MP3/HTTP fixture remains the acceptance gate; synthetic
tests do not qualify speaker playback or prove behavior under every CPU stall.
