# Optional section-worker runtime

This is the bounded inference component for Task 7. It is not enabled in the
player and is not a complete song-analysis feature. The host, real stem frontend,
model-store integration, section decoding and accuracy checks remain separate work.
RC49 does not include this worker.

The standalone process receives a pinned manifest and one JSON request on stdin:

```text
amp-section-worker SECTION_MANIFEST MANIFEST_SHA256 < request.json
```

The manifest declares `analysis: "allinone-sections"`, protocol 1, CPU, the current
OS/architecture, ONNX Runtime 1.22.0, the worker, runtime, notices and eight ordered
`models` assets. Every asset has a relative file, byte count and SHA-256. The model
identities are the eight exports qualified against the original model in PR177;
`crates/amp-structure/src/section_pack.rs` pins them. This inspector reuses the
existing pack filesystem and inventory checks. It does not create another registry.

Requests name `operation: "section-logits"`, a 32-character job ID, the audio,
preparation-revision, manifest and feature SHA-256 values, absolute `input` and
`output` paths, and `frames`. Input is little-endian float32 `[1,4,T,81]`, with
bass/drums/other/vocals stems at 100 frames/second from the qualified frontend.
The output must be `section-logits-<job_id>.f32` in the input job directory.
Existing output files are never replaced.

Each job accepts at most 32,768 frames. This is a window bound, not permission to
truncate a song. Longer-song orchestration must be qualified before app integration.
The process runs one fold at a time, CPU intra/inter threads 2/1, arena/pattern
allocation disabled, a native 2 GiB process limit and a 240-second deadline.
Exactly eight successful finite outputs are averaged as raw logits before any
sigmoid/softmax. A failed fold fails the whole job. The result is a finite
little-endian `[1,T,13]` file and a bounded JSON identity/resource receipt.

No download, audio decode, label confidence, reviewed grid, saved preparation,
manual cues or musical-accuracy result is produced by this runtime alone. Its
native RAM/time and eight-fold numerical acceptance still need to run on the
compiled worker; prior export/Python measurements are not that qualification.
