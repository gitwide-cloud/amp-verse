# Server startup readiness

The server binds HTTP using its device-local server/station configuration before
canonicalizing the music root, looking up its library identity, reading the
startup catalog or scanning the music source. Slow/offline music storage therefore
does not prevent `/health` and static Studio/Cast pages from answering.

Until an initial root-bound catalog and real library identity are available:

- `/api/status` returns HTTP 503 with `catalog_state: loading`, stable local
  `server_id` and `station_id`, and `Retry-After: 2`. It does not advertise an
  empty track list or a temporary/null library binding.
- Playlist, audio and library-dependent control APIs return 503. Private controls
  still reject incorrect credentials, server/station identity and browser origin
  before reporting unavailable dependencies. Stop remains available.
- A failed scan or identity lookup keeps HTTP alive, reports
  `catalog_state: unavailable`, and retries cold bootstrap after 60 seconds.
  Failed blocking tasks, including loader panics reported as JoinError, are logged
  and retried using the retained loader. Unavailable responses use Retry-After: 60;
  normal in-progress loading responses use Retry-After: 2. A valid cached catalog
  remains ready if its disk refresh fails or panics; that completed warm bootstrap
  stops without initiating a retry or live replacement.
- A genuinely loaded empty catalog remains ready: playlist reads return an empty
  result and station Start retains HTTP 409.

The desktop Cast client distinguishes temporary 503 readiness from an empty
library. Android already rejects non-success status before applying connection
identity and includes the response body in its error; no Android change is needed
for this contract. Device/UI acceptance remains separate from source tests.

## Deliberate follow-up: live catalog refresh

This change publishes only the **initial** cached-or-scanned catalog. A warm scan
still saves a new startup catalog on disk for the next process start. It does not
replace the running catalog. This is the existing behavior, now guarded by a
regression test: a reordered refresh cannot change an active queue index,
now-playing title, library identity, Google Cast service/controller, audio stream,
server output or worker.

A live-refresh implementation must address all index users, not just the radio
worker: Studio exposes numeric IDs for preparation writes, audio, waveforms and
exports; Smart Sharing exposes numeric IDs for metadata/downloads and playlist
track lists. Replacing the Vec order lets an already displayed numeric ID target
a different song on the next request. Required follow-up contract:

1. Bind every external numeric ID to a stable relative path for the host lifetime,
   with removed IDs never reused, or require a catalog-version precondition on
   every reader/writer that consumes an index. Cover stale preparation saves and
   downloads, including removal and reorder races.
2. Pin immutable catalog/selection snapshots for active Player/Smart queues, with
   explicit rules for queue appends that reference newly discovered tracks.
3. Keep the existing Google Cast service, tokens, controller, station generation,
   recovery/HLS/output resources and active audio timeline across publication.
4. Publish a real root/library identity atomically with catalog readiness; retain
   old state on failure and never auto-rebind unsent playlist operations.

## Reproducible checks

Run with one Cargo build job and the shared server/core target cache:

```
CARGO_TARGET_DIR=/srv/sager-work/sager/cache/amp-verse-target CARGO_BUILD_JOBS=1 cargo test -p amp-cast --lib
CARGO_TARGET_DIR=/srv/sager-work/sager/cache/amp-verse-target CARGO_BUILD_JOBS=1 cargo check -p amp-cast --bin amp-cast
```

`catalog::tests::health_answers_while_production_loader_is_blocked` uses the actual
HTTP serve/bootstrap seam with a loader barrier, then verifies publication of two
tracks under unchanged server/station IDs. Before moving bootstrap behind serving,
it failed after 500 ms with `health waited for the blocked catalog loader`; after
the change it passes. Additional tests cover absent/offline roots, private-origin
and credential guards, loaded-empty semantics, scan failure, and refusal to
reindex an active catalog. These tests use temporary/generated data only.

Validation on the isolated RC14-based branch (2026-11-28 Pacific): server library
suite **97 passed, 0 failed, 12 existing ignored** with one test thread; server
binary check, workspace formatting check and diff whitespace check passed. Desktop
compile/device acceptance and the ignored FFmpeg/hardware cases remain unverified
by this patch. No release, installation or live server restart was performed.

The source review follow-up extracts the executable's bootstrap into
`startup_catalog::load_initial`. Its production helper tests use real temporary
root canonicalization/library identity/cache I/O and runtime.block_on publication,
then block or fail the scan. They prove the cache is ready before scan completion,
the successful refresh saves disk only, and a failed refresh remains ready without
retaining a retrying loader. A separate case runs the real scanner on an uncached
empty fixture and verifies the saved catalog. The device-profile identity provider
is substituted in tests to avoid touching the real installation's identity.
`loader_panic_keeps_http_alive_and_retries_to_ready` first failed on the old retry
loop after 1 second, then exercises a retry after a blocking-task panic while
health remains available. No panic is silently converted to success.

Delta validation after the source review: `cargo test -p amp-cast --lib
catalog::tests -- --nocapture --test-threads=1` passed **11 tests, 0 failures,
1 existing configured-catalog fixture ignored**. The substring filter includes
startup_catalog::tests, so both production-loader tests and existing cache
validation tests ran alongside the six readiness tests. The server binary cargo
check, workspace formatting check and diff check passed. Single-job/shared-cache
checks were serialized with the updater work; no desktop build, push, install or
device action was performed by this branch.
