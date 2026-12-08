# Optional analyzer proposal publication

Task6 host-integration foundation. Optional neural analysis must produce a
reviewable suggestion on every song, including songs not yet marked reviewed.
The existing automatic heuristic publication remains unchanged.

`preparation::publish_proposal_claimed` uses the same source owner resolution,
metadata lock, revision transaction and storage-authority routing as normal
preparation. It requires an audio fingerprint, an exact preparation read snapshot
and an active, distinct optional-analysis lease. A primary heuristic job cannot
be completed through this API. A stale snapshot fails without modifying the
current preparation; the caller must reload and validate its result again.

Successful publication adds one attributable `analysis_proposals` entry, retaining
previous proposals and an existing recommendation. Active BPM/grid, cues, regions,
energy, waveform, identity and other fields remain intact. Candidate proposal/sync
metadata is stripped to avoid nesting prior proposals. Audio is checked again at
the commit boundary. Registered storage uses the current guarded route; a missing
registered record must fail, never fall back to legacy file metadata. No migration
is enabled, and no second writer is introduced.

Initial tests against the ordinary automatic path reproduced three gaps: active
unreviewed values were promoted, a missing fingerprint was accepted, and a stale
snapshot could publish after a manual edit. The proposal-only implementation passed
all363 core tests (5ignored), including six proposal tests and the registered
routing/missing-record acceptance test. Strict all-target core Clippy passed on
Windows. Fresh independent Spec and Standards reviews found no issues. Linux
workspace CI47951359593 and engine CI47951359765 are pending, not reported passed.
Receipt: benchmarks/optional-analysis-proposals.json.

This API does not launch a process, download/install a model or validate the
worker wire response. Host identity/bounds validation, cancellation immediately
before publication, explicit UI selection and real-model-to-library acceptance
remain subsequent integration work. No production queue calls this API yet.
All acceptance uses generated temporary libraries; owner media stays untouched.
