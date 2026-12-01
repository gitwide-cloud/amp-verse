# GitHub implementation reconciliation — 2026-11-30

GitHub `main` was `6c192f5da03db2147b0409a1f780ce787d74eae2` when this audit
started. The published RC29 source was `5b4f7ba36e07c048329d1363b81c11d560107778`.
The latter contains main's history, but the open proposals below target older
branches. A proposal remaining open is not proof its feature is missing.

| Open proposal | Current source evidence | Disposition |
| --- | --- | --- |
| [#2 — incremental browser catalog](https://github.com/gitwide-cloud/amp-verse/pull/2) | `apps/amp-cast/src/lib.rs`, `studio.rs`, `sharing.rs`, `crates/amp-core/src/lib.rs` contain snapshot refresh and stable track identities. | Incorporated and subsequently revised; do not merge the old snapshot over newer identity/sync work. |
| [#3 — browser access and ownership](https://github.com/gitwide-cloud/amp-verse/pull/3) | `apps/amp-cast/web/studio.js`, `studio-session.test.cjs`, `apps/amp-cast/src/studio.rs` contain the later scoped browser sign-in and output ownership implementation. | Superseded by current implementation; do not restore the proposal's timer polling or password-in-every-request behavior. |
| [#4 — analysis knowledge store](https://github.com/gitwide-cloud/amp-verse/pull/4) | `apps/amp-cast/src/knowledge.rs`, `analysis_worker.rs`, `crates/amp-core/src/knowledge.rs`, `analysis_chroma.rs`. | Implemented; preserve current bounded storage and FFT work. |
| [#5 — Lab recording](https://github.com/gitwide-cloud/amp-verse/pull/5) | `apps/amp-player/src/lab.rs`, `lab_recorder.rs`, `docs/LAB_RECORDER.md`. Recorder lifecycle and shutdown have later fixes. | Implemented; old branch is not an additional missing recorder. |
| [#6 — withdraw unbounded stem storage](https://github.com/gitwide-cloud/amp-verse/pull/6) | Current stems are managed by bounded live-worker and explicit playlist-preparation paths, not the withdrawn library-wide WAV/SQLite job. | Historical incident mitigation; do not reapply its blanket stem shutdown over the later implementation. |
| [#7 — live limits and playlist preparation](https://github.com/gitwide-cloud/amp-verse/pull/7) | `stem_capability.rs`, `playlist_stem_prep.rs`, `prepared_stem_cache.rs`, `prepared_stem_playback.rs`. | Implemented and revised; hardware qualification remains specific to the verified device/worker. |
| [#8 — card interfaces](https://github.com/gitwide-cloud/amp-verse/pull/8) | Desktop `workspace.rs`/`organized_library.rs`; Android library, DJ and Devices screens, with later workflow fixes. | Implemented and revised; this does not claim every earlier mockup detail or device issue has been accepted. |
| [#13 — frozen Android code 44 packaging](https://github.com/gitwide-cloud/amp-verse/pull/13) | Historical delivery workflow pinned to code 44; RC29 ships Android code 73. | Historical delivery only; never use it to build current downloads. |
| [#22 — frozen RC5 packaging](https://github.com/gitwide-cloud/amp-verse/pull/22) | Historical delivery workflow pinned to RC5; RC29 is the published release. | Historical delivery only; never merge it as a current feature. |

The nine open items returned by the GitHub issues endpoint were all pull requests;
there were no separate open issue records in that response. None of the nine old
head commits is a direct ancestor of the current branch; the dispositions above
are based on the current implementation, not an assertion of Git merge ancestry.

## New work in this source update

- Shared add-on roots with user overrides, portable-install reads, atomic writes,
  and removal markers preventing an older copy from becoming active again.
- Event-driven Add-ons inventory; cached package validity/version/preferences.
- Exact release-tag asset URLs, duplicate/ambiguous podcast rejection and
  release-scoped errors without silent selection of an older defective package.
- Desktop process modules, reviewed local installation and default-denied host
  permissions; bounded declarative UI and separate state; SDK and example.
- MIT license retained for application, contract, fixtures and packaging tools.

The implemented module protocol and its explicit limits are documented in
[PLUGIN_DEVELOPMENT.md](PLUGIN_DEVELOPMENT.md). Remaining design targets include
WebAssembly, Android module loading, additional brokers and independent plugin
docking nodes. They are not described as delivered by this source update.

Release binaries, physical devices and household servers require their own exact
build/runtime verification; updating source does not update an installed app.

## RC30 delivery

Application source: 91b11175ddce170872c763bbdc9aa1cd9e9cc9a0.
[RC30 downloads and verification](https://github.com/gitwide-cloud/amp-verse/releases/tag/v1.1.0-rc.30)
include matching Windows/Linux desktop and server packages, signed Android build 74,
the Windows setup and both desktop example modules. All five final-source CI
workflows passed. Fresh Windows setup/server fixtures and the packaged Windows
module were exercised; 53 Android interaction cases passed without skips.
Publication does not install an update on household devices or establish physical
hardware qualification. The release verification asset records exact evidence.
