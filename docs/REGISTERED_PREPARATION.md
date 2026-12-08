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
resetting the library to format2. The explicit activation transaction below publishes the marker only after
reviewed verification; normal scans do not invoke it automatically.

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

## Explicit activation and interruption recovery (in progress)

`StagedMigration::activate(plan, progress)` is an explicit reviewed operation.
It initializes verified ID records (catalog batch or insert-only JSON records),
rechecks source/preparation evidence under metadata locks, and writes a bounded
activation journal containing the exact previous marker/registry bytes. A short
format4 fence rejects ordinary preparation reads/writes while the proposed
registry is published. The final format3 marker is the authority commit point.
The fence binds the immutable journal payload by SHA256. Original audio and
legacy preparation remain unchanged.

`recover_activation(root)` restores exact old registry/marker bytes if interrupted
before commit. If the format3 token already committed, recovery completes the
journal and does not revert newer cue edits. Unexpected registry/marker state is
retained for review. Cancellation is honored during pre-commit verification;
the short authority commit is non-cancellable. The journal byte budget is128MiB;
exceeding it fails before fencing rather than allocating without a bound.

This first transaction handles one physical root. Additional sources are rejected
explicitly until their ownership/reference migration is implemented; no other
source is silently enrolled. Normal scan/adoption UI is not enabled, and live
playback/analysis handoff and real-NAS durability are not yet qualified. Unit
checkpoint unwinding simulates interruption after atomic writes; it is not a
claim of completed abrupt-process-kill or power-loss acceptance.

Recovery is invoked by normal scan entry points. With no pending journal it is
read-only. Completed journals are archived under
`ampdj/identity-activation-history/<token>.json` and removed from the live path.
A terminal rollback record must match the exact restored bytes before cleanup.
Current clients reject late additional-source publication under the same root
migration lock; activation also rechecks source enrollment before commit.
Migration requires exclusive maintenance with older clients closed: arbitrary
external filesystem writes and old clients are not claimed to obey this fence.

Activation qualification checkpoint: 385 core tests passed (5 existing ignored).
Strict Clippy and final recovery-evidence review are still in progress. These
are temporary-fixture results, not household-library adoption or power-loss proof.

### Registered rescan follow-through

The next change must enumerate audio without preparation first: normal metadata
lookup cannot resolve a moved path against the old ledger. Hash the complete
source snapshot on a worker, reconcile paths by content, verify existing ID
records, and publish the location ledger before producing the normal Library
snapshot. A new file must receive an initialized ID record before its new ledger
entry becomes visible; a replacement at an old path cannot inherit old cues.
Keep registry publication in migration → document lock order. Revalidate source
and registry evidence at publication; incomplete/offline scans cannot clear
other source locations. Prove twenty external moves, old-path reuse, fresh files,
missing canonical records, duplicate content and cancellation through scan(),
not only the pure ledger reconciler. Additional-source ownership is the next
separate dependency; do not silently route its preparation to a physical root.

## Registered location rescan (in progress)

The location-only refresh enumerates audio before metadata lookup, hashes it,
reconciles registered content, validates canonical records and publishes the
updated registry under migration/document locks with a revision check. New IDs
are rejected before publication until registered new-file enrollment is wired.
This preserves existing IDs for external moves but does not complete Task31.
The new twenty-move fixture checks normal scan cues and retained Reference
resolution; full application playlist/smart/log/Companion/offline consumers,
path reuse, casing, multi-source ownership and tag-only identity remain open.
Review identified that offline retained IDs must also have canonical records
validated; the draft now validates all retained records and the real-directory authority before publication. Qualification pending.

Location-refresh qualification:390 core tests passed (5existing ignored), including
twenty normal-scan moves with cues/retained references, unknown new audio,
missing online preparation and missing offline preparation. Strict all-target Clippy passed. Earlier preliminary compilation was canceled deliberately to incorporate
the offline-record review fix; it is not a failed-test receipt. Independent
scoped spec and standards reviews are clear. This does not qualify actual
playlist/smart/log consumers or new-file enrollment.


## Beta activation with backup and rollback (in progress)

The owner now authorizes permanent IDs in the next test RC. `activate_with_backup`
holds the metadata migration lock across a full pre-initialization snapshot,
canonical initialization and the authority commit. The snapshot is SHA256-verified
and marked complete only after a second source inventory matches. Audio files
are excluded; catalogs, shards, path/ID preparations, playlists, smart settings,
legacy metadata directories and adjacent AMP sidecars are included. Backups must
live outside the music root. Standalone backup utility also snapshots each saved
additional source and emits a complete group receipt only after all succeed.

Rollback verifies the original snapshot, archives all current metadata separately,
fences readers, restores metadata and publishes the original marker last. A
separate pending record lets normal reopen complete an interrupted restore.
Permanent lock files are retained. Backup targets are restricted to AMP metadata,
and all destination ancestors are checked for links/containment before fencing.
Rollback deliberately restores the pre-activation snapshot; later edits remain
recoverable in the safety archive, explained beside the button.

Desktop Library has a dedicated Library data & rollback category. One successful
status inspection is required before action. Manual and queued activation share
one idle gate (playback, broadcast, automation, previews, analysis, loading, stems,
Lab). An owner-scoped request is consumed once; errors require explicit retry.
Only the owner library's matching identity can request automatic activation.
The fresh worker snapshot replaces local playlist inventory while retaining the
queue mapping; stale in-memory revisions cannot override an explicit rollback.

Fresh-content registration now initializes canonical preparation before ledger
publication. Foreign preparation, conflicting exact-copy cues and old cues at a
reused filename are explicit errors. Existing missing records stay errors.
Smart allowed/excluded/preferred/recognition IDs normalize aliases on read,
without rewriting saved rules. Missing legacy paths can resolve through the
registered content location. Additional-source adoption remains explicit and
unsupported until ownership is wired; no activation is claimed live yet.

## Mixed-source playlist identity routing (qualification)

A playlist can reference songs from more than one physical Library. Source
references carry optional `_amp_owner: {library_id, source_id}` alongside the
existing song ID and path hint. Local references omit that field, preserving the
old JSON shape. The public `Playlist`/`Reference` structs retain the owner through
load, clone, refresh and save; passing a foreign reference to an unscoped registry
index is rejected.

The projection groups entries by physical owner and uses each owner's existing
registered-reference resolver. Order and repeated entries survive. Each used
source's identity/storage binding and ledger revision are captured once, then
rechecked before the new in-memory document is adopted. Selected-file sources
reject unselected siblings both before and after ID projection. A move outside a
selected-file set currently requires explicit selection review; automatic
selected-source relinking belongs to the remaining group activation work.

No migration is started by ordinary playlist reads/saves. A main Library with no
registry keeps legacy path-only documents unchanged. Once it has registered
entries, a mixed playlist requires the foreign source's registered identities;
missing ownership never becomes a substituted filename or empty preparation.
This is reference routing, not multi-root activation: physical-root planning,
smart/sync ownership and recoverable group backup/rollback remain required before
enabling the owner's NAS-plus-Downloads Library.
