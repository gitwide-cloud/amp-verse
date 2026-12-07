# Preparation addressed by permanent song ID

Task 31 source foundation; normal readers and analysis writers are not switched.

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
re-reviewed. Exact-source platform CI remains required before merging this step.
Evidence: `V:/AMPVerse/Build/library-identity/migration-staging-final2-tests.log`
and `migration-staging-final2-clippy.log`; initial full suite in
`migration-staging-qualified-tests.log`.
