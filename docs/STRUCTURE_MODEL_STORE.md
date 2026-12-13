# Optional structure-model storage

The shared `amp-structure` crate now reads the complete model bundle and provides
an opt-in `installation` feature. It contains no neural inference or native-library
loading. The desktop installation screen and song-analysis caller remain separate
work; this storage API alone does not enable beat analysis.

`Store::install` requires an explicit archive and external SHA-256. Catalog callers
must use their verified catalog digest. A future local-import UI must make the
user's trust decision explicit: a locally calculated digest detects changes but
does not authenticate a publisher.

Installation snapshots the archive, verifies its digest, then checks ZIP directory
bounds before invoking the ZIP parser. ZIP64, links, traversal, case aliases,
unexpected payloads, wrong hashes and incompatible build/ABI records are rejected.
The archive limit is 128 MiB; unpacked payloads remain bounded at 256 MiB, with at
most 41 files including the header. A staged package passes both bundle and worker
integrity checks before it becomes a content-addressed version directory.

A single exclusive install lock serializes writers. The active/previous selection
is replaced atomically only after verification. Failed updates preserve the active
selection; reimporting the same header in a repacked ZIP retains the real previous
version. Rollback revalidates the previous bytes before switching. Version folders
are retained across app updates. There is no automatic cleanup or fallback to a
corrupt older version. Refresh and job admission perform integrity checks; callers
must not hash models during every render frame.

Examples (explicit scratch storage, never an owner library):

```text
cargo run --locked -p amp-structure --features installation --example model_store -- STORE install ARCHIVE SHA256
cargo run --locked -p amp-structure --features installation --example model_store -- STORE inspect
cargo run --locked -p amp-structure --features installation --example model_store -- STORE rollback
```

Windows tests cover restart, update/rollback, malformed archive preservation,
transport repackaging, concurrent writers and directory allocation limits. The
optimized private model archive also passed full bundle inspection without loading
code. Actual private debug → optimized archive installation, restart inspection and
rollback in both directions also pass in disposable local storage (no code loaded).
Private receipt: `Build/structure-pack-release-r1/STORE-ROUNDTRIP.json`. Linux CI
is still pending; no
household installation, owner analysis or annotated musical accuracy is implied.
