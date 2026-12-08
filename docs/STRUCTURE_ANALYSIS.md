# Optional beat suggestions in desktop preparation

The desktop Prepare panel has explicit model-pack controls and a “Suggest beat
grid” action. No model is bundled into the base player, downloaded automatically
or selected through a decoder fallback. Local imports warn that the pack contains
executable components and require a separate Install action. A failed installation
keeps both the previous version and the selected local archive for retry.

The action runs only for the selected MP3. The shared `amp-structure-host` crate
uses the qualified decoder, native HQ preprocessing and one isolated model worker.
It measures available memory before admitting one job per process (3 GiB minimum),
respects finite cgroup-v2 ancestor limits on Linux, and rejects unqualified
cgroup-v1 memory containers. The worker retains its 2 GiB hard limit and 120-second
deadline; the host owns child-tree termination and bounded streams. Cancellation
uses a pushed watch signal, not a process-status loop. A dropped source, missing
tool, incompatible model or failed decode returns a visible error.

The production loader accepts only the immutable native selection made by the
full pinned bundle reader, then rechecks native bytes and ABI before loading.
Build-machine compiler/probe paths are not required on the end user's computer.
Developer probe-based qualification still requires those original provenance
paths. Both paths share one native binding and streaming conversion implementation.

Preparation publication is proposals-only, through the existing owner routing,
lease and optimistic revision guard. The returned preparation and exact revision
travel together to the UI; a later manual cue edit cannot acquire an older draft
with a newer revision. Inline and modal preparation editing pause during the job.
Current cues, scalar tempo/grid, reviewed preparation and audio remain active.
A failed/cancelled attempt releases its own shared claim for immediate retry;
cleanup cannot release a newer owner's claim and does not hide the original error.
Alternative event counts and beat times are inspectable after the suggestion.

Library's grid-review editor can now compare saved suggestions with the current
grid: choose a suggestion to draw cyan beat estimates and stronger cyan downbeat
estimates on both waveforms. Event times remain variable and exact when zoomed;
the renderer bounds work to visible events and skips coincident pixels when zoomed
out. Invalid stored events show an error instead of drawing. Switching songs or
choosing Current grid only removes the overlay. Choosing an overlay alone does not change audio or mark the model's grid reviewed; the review button explicitly saves only the
current gold grid. No proposal is automatically accepted.

Still open: approval for the variable grid, its downstream consumers,
meter/confidence qualification and the owner's hand-annotated accuracy
set. This increment does not claim Task 6 complete or musical/listening acceptance.
No owner library is analyzed automatically, and household installations are not
changed by the source qualification.

Evidence is recorded in the current handoff. The original private pack failed the
first production replay because its worker predated the Windows canonical-path
fix; that failed receipt is retained. The corrected worker is independently rebuilt
from PR117 and must pass worker, decoder/proposal and production-caller checks
before its pack is offered for testing.

## Suggestion-metronome source increment (not in RC41)

In Library grid review, select a cyan suggestion, enable Metronome, then choose
Audition suggestion ticks and Play preview. The independent Library preview
hears the exact event times; stronger ticks follow reported downbeats, with no
assumed four-beat meter and no extrapolated ticks after the last event. Current
gold timing, live decks, cues and saved preparation remain unchanged. The normal
review button still approves only the gold grid, not the model suggestion. Switch
suggestion ticks off before reviewing or saving that different gold grid.

Mode changes use the existing bounded audio command channel, only on user events.
Immutable event buffers are allocated/retained outside render, limited to32 per
preview Engine, and released after stopping its stream. Rejected/full queues keep
the current mode and allow retry. Empty/invalid suggestions never silently select
the constant metronome. Choosing Current grid only explicitly restores its ticks.
Selecting a tick mode alone does not enable Metronome or open an audio output.

Local verification: irregular-pulse Core test, rendered source-event timing across
1/100-frame blocks, pause/disabled silence, explicit mode clearing, and15 grid
review/queue/ownership tests pass (one hardware-only test ignored locally).
Strict lint and exact-source platform checks remain pending. No musical accuracy
or physical listening acceptance is claimed. This work is separate from RC41.