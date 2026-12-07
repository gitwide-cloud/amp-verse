# Preparation addressed by permanent song ID

Task31 source foundation. Formats1/2 keep their existing preparation route;
format3 routing is qualified in fixtures below, without production activation.

`song_registry::load_preparation(root, reference)` returns a `PreparedSong`
snapshot. Its `reference()` supplies the current location and permanent ID;
`preparation()` supplies the saved data. `save(proposed)` is an explicit user
edit guarded by the exact persisted revision, source content, library identity
and storage authority. It is not an automatic-analysis publication interface;
existing reviewed/manual-data protections must remain in that route.

Records use `ampdj/tracks/song-id/<permanent-id>.json`, which the existing
JSON/catalog/shard storage already supports. Copies of the same registered song
share this record. Its identity, verified source SHA256 and library revision
markers are required. Missing, corrupt or foreign records produce errors;
filename-based preparation and default empty data are never substituted.

Catalog conversion invalidates already-open file-backed snapshots. An unavailable
declared catalog never selects an old physical record. Publication uses the
existing metadata migration → document → catalog lock order and atomic writer.

Call on a bounded worker, not UI paint: this first implementation verifies the
whole source file. It does not claim a playback-latency or large-library result.
Before activation, migration must initialize every ID record from reviewed scan
evidence, retain originals, qualify resource use and compatibility fencing, and
route existing readers and guarded automatic writers through the shared identity.

Qualification: 333 local core tests passed with `analysis` enabled, five existing
tests ignored, and strict all-target core Clippy passed. Seven new workflow tests
cover twenty moved songs saved from pre-move snapshots, cue/region preservation,
shared-copy edits, stale writers, replacement audio, missing/corrupt records,
catalog conversion, actual catalog loss after opening a snapshot, and identity
markers. An additional library-marker symlink fixture awaits Unix CI.

Evidence: `V:/AMPVerse/Build/library-identity/registered-preparation-core-analysis-tests.log`
and `registered-preparation-analysis-clippy.log`. Full current-head platform CI
and real-application migration acceptance remain required. Original audio and
legacy preparation records are unchanged by these fixture workflows.

## Reviewed conversion plan (follow-up)

`ScanPlan::into_preparation_migration(actor)` creates a read-only plan. Its
`records()` iterator builds one canonical record at a time, retaining unknown
cue/region data and recording the original revision provenance. Equal copies
share one record; conflicting preparation requires review. Known missing songs
retain their saved preparation, and missing duplicates are checked even when
another copy is online. Missing preparation is not guessed for an offline song.

`verify()` rechecks source bytes, registry revision, library and per-source
storage authority, old preparation revisions and previously absent historical
records. It also validates every generated record, regardless of whether a
caller has already iterated. A future publisher must hold the shared metadata
lock across verification and publication. No production seeding, compatibility
fence, reader switch or activation is included in this step.

## Durable inactive staging

`PreparationMigration::stage(progress)` stores one candidate record at a time
under `ampdj/identity-staging/<manifest-hash>/`, outside the catalog namespace.
Its manifest binds the library, backend, proposed registry and every record hash.
The same reconstructed plan resumes verified existing records; it never replaces
an altered candidate. Cancellation leaves the partial candidate available for
retry. A changed plan has a different directory; no automatic candidate sweeping
or deletion is performed.

After all I/O, staging takes the root metadata migration lock, revalidates the
live plan, current audio content and staged records, then atomically writes
`ready.json`. Audio verification checks cancellation within 1 MiB reads; it does
not trust file size and timestamps as content proof. Existing candidate reads
are capped at their expected generated size before and during I/O. Candidate
writes use the existing synced-file/atomic-rename helper. Original preparation,
audio, the active registry and canonical ID records remain unchanged. Public
`StagedMigration::verify(plan)` also requires the completion marker and rejects
changed live evidence; a saved marker alone never authorizes publication.

This is inactive recovery staging, not a production migration or old-client
compatibility fence. Filesystem power-loss/SMB durability and a full process-kill
acceptance run are not claimed by callback-interruption fixtures.

Before production adoption, preserve `preparation::save_record`'s existing
three-way edit merge, grid guards, leases and protected automatic-analysis
proposals when changing its storage target. The new `PreparedSong::save` API is
an explicit editor snapshot; substituting it for the automatic writer would
remove required protections. Compatibility fencing must reject old writers
before canonical preparation becomes authoritative, including additional-source
owners. Recovery staging alone does not establish that fence.

Staging qualification: the first six staging fixtures passed in a346-pass core
suite (5 existing ignored). After the final cue-edit race fixture and correction,
all43 identity tests and strict all-target core Clippy passed. Seven staging
fixtures exercise interruption and reconstruction at every record, corrupted
candidates, valid cue edits during final rehash, same-length timestamp-preserving
audio replacement, bounded oversized reads and cancellation within audio hashing.
Independent standards/spec reviews completed; three spec findings were fixed and
re-reviewed. Staging ee2c2ff passed Android47888641289, engine47888641196 and full Windows/Linux
47888641341, then merged in PR73 at7367819.
Evidence: `V:/AMPVerse/Build/library-identity/migration-staging-final2-tests.log`
and `migration-staging-final2-clippy.log`; initial full suite in
`migration-staging-qualified-tests.log`.

## Gated normal preparation routing (follow-up)

Format3 declares `preparation: "song-id"` and an explicit `store` of `json` or
`catalog.ampdb`. Normal preparation reads, guarded editor/analysis writes and
analysis leases then address the same registered ID document. Formats1/2 retain
their existing route. Catalog conversion must preserve format3 rather than
resetting the library to format2. No production API publishes this marker yet;
only isolated fixtures activate it in this increment.

The existing writer still performs three-way merges, grid guards, lease checks
and protected automatic-analysis proposals. Identity/source/library validation
runs on the merged result before publication. Missing/corrupt ID records and
missing declared catalogs are errors; old filename records are not substituted.

Registered reads currently hash the whole audio file for content verification.
They must run on a worker. This increment makes no paint-thread latency or large
library acceptance claim; scan/adoption scheduling and resource qualification are
still required before activation. Moving songs is tested after verified registry
reconciliation, not claimed as a completed normal-app rescan workflow.

Missing identity markers with surviving registry/ID-record evidence reject reads,
saves, claims and re-enrollment, including after cold root discovery for nested
audio. Initial registry publication establishes the library identity first; later
marker loss cannot silently create a different identity. Retained filename
records are left untouched for review/recovery.

Routing qualification:353core tests passed with analysis enabled (5existing
ignored), followed by strict all-target Clippy after an equivalent range-pattern
style correction. Six integrated fixtures cover20registered moves with normal
reads/guarded saves; identity/hash rebinding and missing records; protected
analysis publication on the shared ID lease; format-preserving catalog conversion
and loss; missing marker guards; and uncached nested-folder root discovery.
Independent Standards review found no actionable violations; Spec review's two
marker-loss gaps were fixed and re-reviewed. Exact rebased-head platform CI is
pending. No full-app activation, old-binary test or real-library migration is
claimed. Evidence: `registered-routing-qualified2-tests.log` and
`registered-routing-final-clippy.log` in the NAS identity build directory.

CI330a369 passed Android/engine checks but exposed a Windows Lab compatibility
regression: a successfully written MP3 must still scan as a clip when portable
metadata cannot be saved into an unadopted output folder with an invalid identity
marker. ID routing now selects strict marker validation only for a format3
declaration or surviving registered data. Unadopted read behavior remains intact;
saving still rejects the invalid marker without altering it. The focused core
regression checks that seam; the original real-codec Lab fixture remains required
in platform CI. Linux's first attempt timed out downloading system packages,
before source checks. Neither failed run is counted as a passing build.

The export compatibility correction passed all7routing tests and strict all-target
Clippy; independent re-review found no concrete findings. Original real-codec Lab
export and fresh platform qualification remain required. Evidence:
`registered-routing-export-tests.log` and `registered-routing-export-clippy.log`.

Normal registered-library scans must bypass the old path-keyed catalog cache and use the same ID reader as direct loads and edits. The scan regression deliberately keeps legacy cue0 and registered cue13 in the catalog, then requires cue13 plus the registered ID from the scan. Independent standards/spec reviews found no concrete findings; all8routing tests and strict all-target Clippy passed after the isolated original Lab export check. This corrects authority, not scan-performance qualification. Whole-file hashing and normal rescan/adoption scheduling still need qualification before enabling format3.

The original FFmpeg fixture
`lab_audio::render_tests::exported_mp3_remains_a_clip_when_portable_metadata_cannot_be_written`
passed locally at5d66636 (one test,727filtered). Receipt:
`registered-routing-real-lab-export.log`. The isolated cache correction f9649c3
passed all8routing tests; strict all-target Clippy passed. Receipt:
`registered-scan-cache-tests.log`. Source-equivalent cache changes are folded into
the PR74 branch; a fresh combined platform run is still required before merging.

## Catalog initialization after staging

`StagedMigration::initialize_catalog(plan, progress)` seeds unused ID preparation
records in an existing catalog. It requires a complete verified stage and a
still-current plan. It does not publish the proposed registry or change library
format; normal legacy reads and audio playback remain on their existing route.
JSON-only roots are explicitly outside this catalog-specific method.

The initializer snapshots the index and existing ID shards under publication,
then performs local insert-only work. Existing equivalent records are retained;
conflicting records require review. Progress/verification callbacks run outside
publication locks. The source is reverified and the live index fingerprint must
still match before one atomic index publication. A version1 catalog is copied
once per batch; version2 appends new immutable shards of at most500records and
retains all original snapshots. Failure before index publication can leave only
unreferenced new snapshots, never a partially visible set of ID rows. Repeating
a completed initialization is a no-op when records still match.

This is canonical-record initialization, not activation/recovery fencing.
Temporary disk use and real-NAS durability remain unqualified. Source-only
fixtures cover both catalog formats; verification is in progress.

Initialization cancellation is checked during both audio verification passes
(including within1MiB reads) and after staged-record checks before the final
source/revision check. Verification/progress callbacks remain outside catalog
publication locks. The final atomic publication boundary is not interruptible.
The initial six initialization fixtures passed; added initial/final rehash and
final-checkpoint cancellation regressions are undergoing full qualification.

Task31 next executable steps (not completed):
1. Finish catalog initialization tests and source merge. JSON-only initialization
   remains separate from this deliberately catalog-specific operation.
2. Add transactional registry/format activation with a recoverable journal and
   old-client fence. Inject interruption at each publication boundary; preserve
   original cues/records and reject unexpected concurrent changes on recovery.
3. Reconcile content before preparation lookup on normal rescans. Prove20external
   moves and reused filenames through the actual application, including casing
   and reviewed tag-only edits.
4. Finish smart/runtime/queue/consolidation/archive reference consumers, then
   server/Android/offline protocol integration. Preserve library scope and IDs.
5. Qualify resource limits and real-device acceptance before exposing adoption.

Catalog initialization qualification:363core tests passed with analysis enabled
(5existing ignored) and strict all-target Clippy passed. Eight initialization
fixtures cover both catalog versions, insert-only/no-op repeat behavior, preserved
original rows, conflicting cues, cancellation, failed final verification,
concurrent index edits and501new rows split500/1. Review's cancellation gap was
fixed and re-reviewed, including cancellation during initial/final audio hashes
and the final checkpoint. Platform CI is pending. Receipts:
`catalog-initialization-qualified-tests.log` and
`catalog-initialization-qualified-clippy.log` in the NAS identity build directory.
