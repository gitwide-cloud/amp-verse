# Desktop reviewed-event launch timing (source work)

Task6 continuation after the server handoff fixes. This branch is not in RC43
or the RC44 cut. Model-grid approval remains disabled; it does not write
preparation, approve a model result, reanalyze music or change household installs.

## Clean blend control path

When a loaded pair contains an explicit reviewed variable timeline and no trick
is selected, the desktop uses `mix_schedule::aligned_before` with the actual
incoming source position, outgoing exit horizon and both effective playback
rates. Source-time events determine the launch; median BPM is not substituted.
The absolute source event is converted using the stable source-origin atomic,
then committed to the nearest source frame; rendering progress during timeline
parsing is never used to reconstruct that origin. A fixed local source-clock
deadline is sent to the mixer. The render callback
starts the incoming deck on that deadline without inventing a periodic Grid or
rolling a late command into another phrase. Existing periodic callers keep a real
grid, and immediate fades keep no deadline.

Invalid/unobserved timing, incompatible local rates or a boundary already behind
playback produces an explicit status and transition-log reason for the clean
unquantized blend. This aligns one launch only. It neither continuously warps
tracks through a drifting overlap nor guarantees a labeled target section lands
at its end. Manual cue entry/exit choices remain inputs, never rewritten.

## Keep periodic consumers honest

`timing_reliable` and the legacy `TrackTiming` snapshot represent periodic timing.
An explicit variable record (including an invalid/future record) cannot enter that
policy via a manual flag or displayed median BPM. The median metadata stays stored
for display. Event-aware consumers validate the record using `Timeline::read`.
Beat-synced tricks log that variable grids are not yet supported; enabled time-based
Brake/Filter effects remain eligible. No generic periodic reinterpretation occurs.

The internal scheduled command carries an optional real Grid and optional fixed
deadline. Public existing scheduling APIs retain their signatures. The new
`source_crossfade_at` requires prepared decks, finite inputs, paused incoming audio
and nonlooping outgoing audio. Callback changes are scalar condition checks only;
no new locks, logging, allocations or timeline parsing in the callback.

## Qualification status

Final source8d81ae52782d046c4176f31f40b10e49815895f2 passed full Windows/Linux
workspace tests, strict Clippy, release and packaging (48213432719), engine
checks (48213432644), and Android (48213432618). Both final review axes clear.
All four new render tests executed on both native platforms: event-derived
launch without BPM, independent physical-pair clocks, late next-frame launch,
and stable nonzero source-origin conversion while playback advances during
planning. Effect selection and periodic-policy guard tests also passed.
PR144 merged3145dcd after RC44; this feature is not in that published update.

The earlier local desktop build failed before rustc execution with OS193.
Retain `V:/AMPVerse/Build/desktop-variable-timing-r1/mixer-boundary-r1.log`;
independent CI compiled and ran final tests. Machine-readable evidence:
`V:/AMPVerse/Build/desktop-variable-timing-r1/final-ci-qualification.json`.

Do not enable model-grid approval until Android consumers, manual scalar-edit
precedence, status/waveform consumers, local-rate planning and musical accuracy
qualification are finished. No physical listening or annotated accuracy is claimed.
