# Section controls acceptance contract

Task9 is in progress. This contract is not a completion or release claim.

Existing pieces inspected on fluid-key3b692dc:
- section_controls.rs already queues a decoded same-track landing, preserves saved preparation and can cancel a pending decoder. Alt-click waveform currently means timed section selection; Shift has existing deck-selection meaning on stacked waveforms, so add Shift-click behavior on actual section strip/buttons rather than stealing global waveform gestures.
- mixer::schedule_section -> DecodeOptions.section -> SectionChange provides a privately prepared source, generation guard, cancel and per-frame clock. Existing arming computes the next periodic grid only after priming. Task9 needs an explicit fixed source boundary: retain the selected current section END before decoding, arm only that boundary, and refuse a late/unprimed action instead of silently moving to the next phrase.
- SectionChange.at already exists internally but is populated after priming. Extend explicit boundary in the control message/options rather than a UI timer. Never add allocations/locks/logging in the callback.
- Functional energy Profilev3 has label/bars/start_bar/confidence/source and EDM annotations; reviewed_beat_timeline supplies actual variable downbeats. Use event counts for bar countdown; don't round odd-length sections or call estimated bars reviewed.
- Existing hotcue UI has saved manual data. Generated fixed-slot cues must remain proposals, never overwrite cue banks or silently fill a track with saved cues.

Acceptance before claiming complete:
1. Fixed-boundary render: current section END fires to exact target with all sample clocks, rates and cancellation; late decode keeps current audio and reports failure. Exercise90/128/174BPM plus variable reviewed events.
2. Repeat selection cancels pending action, including decoder epoch races. Manual DJ lock and looping/scratching protection retained.
3. Phrase-sync bounded by one source section, whole observed beats, variable-event phase alignment; unknown/unreviewed timing visibly estimated or unavailable.
4. Bar counts preserve9/10/12 and partial tails; no fake downbeat claim.
5. Fixed cue slots1–8 and rules are source-bound preview proposals. Empty saved-cue requirement, explicit apply, revision conflict and undo through existing preparation review.
6. Playlist learning aggregates label+bar-offset support;10fixturetracks reproduce8bar/4bar/verse-start pattern, uncertainty and minority cases stay proposals.
7. Native adaptive layout and Android Remote command parity, not a second scheduler.

Task0 file split stays postponed until Task32 shared Library merges. Task8 must qualify and merge independently. Initial pure shared-policy planners are implemented and passed isolated generated-clock tests; runtime/UI wiring, cue proposals, playlist learning and full platform/render qualification remain open.

Runtime checkpoint: native renderer now accepts an optional immutable fixed-boundary plan through the existing section command. Existing grid behavior is unchanged when absent. Added render regressions for90/128/174BPM one-shot boundary launch and late unready decode retaining current audio. These new render tests await CI; there is no UI entry point yet.

Independent review corrected fixed-deadline comparisons to use full source coordinates (including a nonzero cue-in or previous section origin) and the render callback's captured rate. A request a full output sample late now expires with bounded floating-point tolerance. New regressions cover a second jump after source origin changes and a concurrent pitch edit during rendering. Six isolated planner tests pass; the expanded render tests still need platform CI.

A further callback-boundary review now retains the actual preceding source step in the pending render plan, so a pitch change between callbacks cannot invalidate a boundary already crossed on the previous step. An actual two-callback rate-change regression was added; full render qualification remains pending.

Native section strip wiring is now implemented but unqualified: Shift-click queues the target at the playing section's end; the queued target blinks and a repeated click cancels. A fixed jump uses a short click-safety blend with no target pre-roll. Paused, looping, scratching and already-changing decks are rejected before automation changes. Saved data remains untouched. Phrase sync/countdown UI, cue proposals, learning and Android Remote parity remain open.

Queue preview metadata now commits only after successful scheduling, retaining the prior pending target when a replacement is rejected. Fixed-boundary status names its deadline rather than promising a readiness-triggered mix. A protected/missing-audio action regression verifies unchanged pending preview and preparation.

Platform tests reached and passed the new render cases; the old waveform test expected an intent to appear as pending even with no audio engine. It now checks section-target selection independently and requires no phantom pending action when scheduling was rejected. No audio/grid threshold was relaxed. Full updated-source gates remain pending.

Auto Mix now retains accepted section intent synchronously until the renderer acknowledges its request serial, including stale failure-state and replacement cases. Both new automatic selection and an already-ready handoff consult that busy state. The command-queue regression awaits updated-source CI.

The full native deck section strip now uses cached validated observed downbeats for total/remaining bars, preserving odd and fractional bars. Missing legacy timing keeps an explicitly approximate BPM estimate; present invalid/out-of-coverage variable records do not borrow that estimate. Runtime caches are excluded from saved sessions and cleared for empty deck cards. Added nine-bar variable-meter countdown and cache invalidation cases; latest source still needs platform/UI qualification.
