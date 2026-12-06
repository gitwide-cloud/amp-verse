# Field-specific content review (draft)

Task 25, source-only. Server capability `content_review: 1` advertises
`POST /api/library/content`. Older servers are unsupported for this action;
clients must not submit the whole preparation as an alternative.

The endpoint uses the existing private-Library authentication and identity
headers. It edits AMP preparation only. It never writes MP3 tags, starts or
stops playback, chooses a playlist, or issues a mix command.

## Request

```json
{
  "library_id": "selected-library-id",
  "path": "Artist/song.mp3",
  "expected": {
    "source_sha256": "0000000000000000000000000000000000000000000000000000000000000000",
    "extensions": {}
  },
  "next": "Explicit"
}
```

Use the actual preparation fingerprint and previous raw `content_advisory`
from the song's metadata, not the example fingerprint above. Prepared source
identity is required. `next` is `Clean`, `Explicit`, or `Unknown`.
`extensions` may contain only `content_advisory`: `{}` means absent;
`{"content_advisory": null}` means present null. A manual Unknown remains
an explicit choice; it does not fall back to embedded tags.

Only indexed portable paths in the selected, still-mounted library are
accepted. The server reloads current preparation, compares audio identity and
the prior marking, changes that field, and performs the existing
revision-checked save. Concurrent cue, analysis, artwork and other metadata
edits are preserved. Actual audio fingerprint verification occurs before save.
Requests are limited to 8192 bytes and one off-thread review job per process;
busy requests are refused rather than queued without a bound.

## Result

HTTP 200 contains `version`, `server_id`, `library_id`, `path`, the freshly
saved `preparation`, and its `revision`. This is persistence completion,
unlike an accepted playback command. Clients validate the receipt identity
and apply only the reviewed advisory to a still-matching loaded source;
updating current audio/preparation wholesale can reset playback or gain.
Use existing library subscriptions for later changes; do not add polling.

- 400: invalid fingerprint/path size or unrelated expected fields.
- 401: existing private-library access checks failed.
- 404: song is not in this catalog.
- 409: library, source, marking or save revision changed; nothing is
  overwritten using a stale baseline.
- 413 / 422: oversized / structurally invalid body.
- 429: another review owns the worker slot.
- 503: worker unavailable.

## Qualification and remaining work

The temporary-library route test covers authentication, library/path/body
bounds, stale marking, changed audio, unanalysed refusal, concurrent cue
preservation, and absent-vs-null marking. It checks that station generation
and selection stay unchanged. Exact receipts are in `CLAUDE_HANDOFF.md`.

Phone UI, offline-owner SQLite edits, metadata adoption without a decoder
reload, and current-deck policy actions are separate remaining integration
work. This endpoint alone is not a claim those flows are finished.
