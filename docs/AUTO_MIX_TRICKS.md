# Auto Mix technique decisions (Task 29 candidate)

This source candidate is stacked on the Library grid-review draft. It is not
part of the published app downloads.

The RC34 source already contains an automatic incoming-drum Scratch path.
This change preserves that implementation and makes its prerequisites visible
before selecting it. It does not add the new scratch patterns from Task 27.

On the configured Nth handoff, Auto Mix starts with the preferred enabled
technique, then tries the other enabled techniques in rotation. It checks both
grids for beat-synced techniques, available stems for stem techniques, remaining
audio for Scratch/Loop Build, and whether the outgoing deck can transition
safely. Brake and Filter use time envelopes and do not require a beat grid or
an invented BPM. If no enabled technique can run, the decision says why a
clean handoff was selected. The user's effect spacing remains unchanged.

DJ Settings → Transitions and effects shows the current playlist's reliable
grid count, a Review grids shortcut, and the latest technique decision with
skipped requirements. The count updates on library/grid/source changes and
can be refreshed explicitly; it does not poll a server.

Technique decisions are queued without blocking once per admitted handoff. An
event-driven worker batches local disk writes to the
`transition-tricks.json` settings file. Admission is bounded; a full queue
is reported without delaying audio. It keeps the last 500 records across
restarts and records song IDs, titles, time and selection/rejection reasons.
A damaged log is reported and retained. This is selection evidence, not a
claim of audible success. Task 23 still owns the full transition report,
flagging and export of energy/cues/gain/candidate scores.

Validation includes pure selection tests (ten handoffs with reviewed and
unknown grids), spacing/disabled-technique tests, persisted-history tests,
existing sample-clock Scratch renders, and a new Linux silent-output scenario
that requests ten actual ungridded Auto Mix handoffs and requires Brake/Filter
to engage. Physical listening is a separate release qualification step.
