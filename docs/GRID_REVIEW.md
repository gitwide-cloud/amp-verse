# Library beat-grid review (Task 28, items 11–14)

Source candidate only; not included in the published RC34 downloads.

Open Library → Review beat grid on a selected song, or use Review grids in
these results / Review playlist grids. The latter includes regular and Smart
Playlists. Previous/Next skips songs that are no longer available.

The overview jumps through the recording. The large waveform supports click,
drag and wheel scrubbing, zoom and Earlier/Later navigation. Low, mid and high
frequency content is colored red, green and blue; gold lines mark 4/4 bars.
These bars are a constant-tempo editing grid, not neural meter detection.

Play preview auditions an independent original-audio decoder. The optional
metronome follows source samples in that decoder's render callback. Library
preview stops when Player/DJ, live casting, another preview or another Library
owns the output. It does not load or move any live deck.

Set bar 1 at the playhead, adjust BPM (including ×2/÷2 or tapping), and nudge
the grid by 1 or 10 ms. Then choose **Grid looks right → mark reviewed**.
Saving checks that the preparation has not changed since opening; only tempo,
beat phase and bar/phrase anchors are copied into the saved preparation.
Existing cues, regions, tags, energy and proposals are retained. The audio
file is never rewritten, and existing playing-deck snapshots stay unchanged.

Library rows show None / Estimated / Reliable / Reviewed. Needs grid review
filters None and Estimated. Existing manual/reviewed grids retain their legacy
status. A newly edited grid is explicitly unreviewed until approved.

Closing retains an unsaved grid draft. Reopening another song asks the user to
save or discard that draft. Switching Library suspends the editor and refuses
any save into a different catalog.

Validation is tracked in the draft PR. Physical listening and desktop visual
acceptance must be recorded separately from pure math/render or fixture tests.
