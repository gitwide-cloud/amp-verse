# Auto Mix repeat identity — Task 22

Source candidate, not an installed update. This task builds on the grid-review
and trick-selection drafts. The owner queue remains
`AMP_VERSE_IMPROVEMENT_QUEUE.md`.

## Selection rules

Library song IDs remain path-based: playlists, exclusions and saved references
keep their existing IDs. Repeat detection additionally recognizes matching
decoded-audio hashes, exact source-file hashes, or normalized artist/title pairs.
It ignores case, feature credits and bracketed mix/remix/edit qualifiers, including
punctuation-separated labels. Meaningful parentheses such as “Part Two” survive.
Missing artist/title values do not identify unrelated songs as duplicates.

The current song is excluded before recent-history relaxation. Desktop Auto Mix
checks all six deck snapshots; it may reuse its own inactive destination's retained
song for a later occurrence, but cannot create a copy of another loaded deck.
Staged and pending transitions recheck identities before starting. Android uses
the same policy for automatic loading and replacement, retaining actual playing
and recent item snapshots even after those items leave the source playlist.

Smart shuffle completion uses heard identities, so an alternate edit cannot keep
a cycle permanently unfinished. Regular ordering keeps every deliberate repeated
entry and separates adjacent copies when a valid gap exists. The playback guard
stops rather than mixing a song into itself when no distinct next song exists.

## Hashes and existing preparation

New explicit analysis also hashes the decoder's mono 11,025 Hz float stream,
with a versioned domain prefix, as `audio_sha256`. Tags and container bytes are
excluded. It is an exact hash of this canonical decoder representation, not an
acoustic-similarity score. Differently encoded audio may have different hashes.
`source_sha256` remains the full-file integrity hash.

Existing preparation is not automatically reanalyzed. Older songs use available
file hashes and known artist/title metadata until analysis is requested. No cues,
reviewed grids, key estimates, audio files or artwork are rewritten by selection.

The red X beside a desktop deck title is the existing Clear deck control; it is
not a failed-analysis marker. The reported alternate edits' different keys cannot
be adjudicated without listening to and analyzing those specific source files.

## Verification

The original duplicate-index regression failed before the fix: the picker chose
index 1 when every candidate was the playing song or an alternate edit. Coverage
includes current-index loss, equal audio hashes at different paths, recent edits,
alias-cycle completion, explicit-target ordering, all six loaded snapshots and
destination reuse. The real-decoder fixture compares two differently tagged WAV
files and requires different file hashes with the same decoded-audio hash.

Android unit cases cover normalization and hash identity. `SongIdentityDeviceTest`
uses actual MediaItems to check removed-source snapshots, history relaxation and
loaded-deck replacement; it runs in the existing Android card emulator workflow.
CI and physical-device results must be recorded separately from source completion.

Local base-engine verification: 211 tests passed, with two explicit codec cases
excluded from the ordinary unit run. Strict Clippy passed for all core, desktop
and server targets. The codec case is run separately with the optional `analysis`
feature enabled; a zero-test filter is not counted as a passing codec check.
