# Transition reports — Task 23, in progress

The shared report format, background storage, desktop capture, desktop controls
and Remote web feedback are implemented in this source candidate. Android local
capture and controls have passed the candidate Android workflow. Native Android
Remote flagging and server-owned radio reports are now implemented; their new
qualification results must be recorded separately. This is not a released feature.

Desktop DJ has a Flag last mix button; its context menu offers quick reasons.
DJ Settings opens Mix reports, with flagged JSON and CSV exports. Remote uses the
same authenticated command connection and change-driven state events. Export file
selection runs outside the UI thread.

Scheduled fades become flaggable only after the render-side fade progress starts,
not when a future fade is queued. Reports retain active, completed and cancelled
states; finishing a mix preserves a flag applied during it. Terminal updates wait
through queue backpressure and retry on worker notifications, without a timer.
Candidate evidence is tied to the selected song and library generation; a manually
loaded handoff without that evidence explicitly has no ranking trace.

A report holds the outgoing and incoming song identities, names, artists and
paths; mix style and technique; target and measured energy; entry/exit positions;
deck gains; candidate scores and the selection reason. Unknown measurements are
null rather than invented zeros. A fixed playlist order or direct request has no
musical ranking score.

The journal retains the last 500 transitions. Flags identify one stable transition
and optionally record repeat song, beats off, bad timing, volume jump, energy jump
or vocal clash. JSON and CSV exports contain flagged transitions only. Neither
reporting nor flagging changes song preparation.

The bounded worker receives events; it does not poll. Disk work stays off the
handoff caller. It processes at most 16 queued events per batch, writes exports
without accumulating snapshots, and retains dirty data for a subsequent save.
Failures stay visible instead of being erased by a later successful operation.
Damaged existing history is retained without replacement.

One canonical journal identity owns the file lock for the worker's lifetime.
Exporting over that journal or its ownership lock is rejected. Notifications also
deliver the current state when a consumer first attaches.

Verification commands:

```sh
cargo test -p amp-core --lib transition_report::tests
cargo clippy -p amp-core --all-targets -- -D warnings
node --test tools/test_remote_mix_report.cjs
cargo test -p amp-player --bin amp-player transition_reports::tests
```

The tests exercise ten records/two flags, restart and export, 500-record retention,
damaged history, export collisions, late notification attachment, failed saves and
retry, asynchronous error visibility, and oversized flag rejection. Linux also
checks aliases sharing the same ownership lock. Platform results and end-to-end
mixing acceptance must be recorded separately.

The existing clocked-audio test
`ten_ungridded_auto_handoffs_apply_time_effects_and_record_grid_skips` also checks
ten completed report records, two flags, both exports and unchanged fixture audio
and preparation. It is ignored in ordinary unit runs; run it explicitly with
FFmpeg and a clocked silent audio output. Synthetic checks do not qualify musical
quality on the owner's tracks or physical phone playback.

## Android candidate

The phone DJ has Flag last mix (hold for a reason) and Mix reports. JSON/CSV
exports use Android's share/save chooser. Only the exports folder is exposed by
the file provider; private history and pairing data stay private.

Capture starts when the incoming deck is playing and the crossfade has advanced
to nonzero volume. Staging/loading is not a transition. Completion/cancellation
updates preserve earlier flags. Worker completion notifications retry terminal
updates under backpressure; there is no history polling. Local journal writes
use AtomicFile and an ownership lock. Invalid existing history is retained and
reported instead of replaced. A flag uses the admitted transition identity even
before its background write finishes. Close drains accepted events before
releasing ownership.

Live Android ranking records the same candidate costs used for selection,
bound to the outgoing identity, selected incoming identity and style revision.
Explicit requests, fixed order and unmatched traces carry a clear explanation
and no invented scores. Deck gain is the phone master gain before the moving
equal-power fader; unknown energy stays null.

Local model tests cover ten mixes/two flags, restart/export, bounded retention,
CSV escaping, duplicate/damaged history, invalid reasons and unchanged input.
A real Android AtomicFile/worker restart test is included in the card workflow.
Source type-checks do not replace APK builds, lint, device controls or listening
acceptance. This candidate is not a released phone update.
## Server and native Remote candidate

The native Android Remote screen uses the existing authenticated command and
pushed desktop status to flag the last transition. Missing or failed report
status disables the action. It does not discover another source or alter audio.

Server radio records the first successfully written mixed PCM block, then marks
the transition completed or cancelled. Decode and scheduling alone do not create
a record. Report persistence uses the same bounded background journal, under the
configured device-local server settings directory. Pending terminal events retry
on worker completion notifications; there is no report polling. Energy profiles
are parsed once per transition rather than once per audio block.

The server studio offers a reason, Flag last mix, and explicit JSON/CSV downloads.
The authenticated routes are POST `/api/mix-reports/flag` (stable transition ID)
and GET `/api/mix-reports/export/{json|csv}`. Exports contain only flagged records,
are non-cacheable, and are generated in memory on a blocking worker; no export
files are left on the server. All platforms export a JSON array of transitions;
the private persisted journal remains a versioned object.

New tests cover ten admitted handoffs/two flags, cancellation, damaged history,
authentication, and unchanged playback/preparation. The existing ignored real
FFmpeg handoff test also checks a server report and export after actual encoded
audio. These synthetic and isolated checks do not qualify physical speakers,
LAN reliability or musical quality on the owner's tracks.
