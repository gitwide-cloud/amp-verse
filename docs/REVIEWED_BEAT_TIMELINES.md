# Reviewed variable beat timelines — Task 6 foundation

The Core API validates source-bound variable timing and creates a review draft.
No user-facing approval action or playback consumer is enabled by this increment.
The optional model still publishes suggestions; manual review remains required.

`reviewed_beat_timeline` version1 contains a reviewed flag, source SHA-256 and the
bounded event grid. Missing data is legacy scalar timing. Present invalid data
is an error, not permission to silently substitute scalar timing. Runtime owners
must parse once outside the audio callback. A reviewed marker is protected from
automatic publication even when a newer/invalid record cannot be consumed.

`review_proposal` accepts the selected proposal key and a freshly measured audio
hash. It returns a preparation draft; it does not write files. A future UI must
save through the existing revision guard and reject stale audio/proposals.
The draft changes only the source hash and reviewed timeline; scalar BPM/offset,
whole-analysis review status, cues, regions and other preparation are preserved.

Beat position, beat advancement and nearest-event lookup use actual intervals.
They do not extrapolate before/after observed events or infer four-beat bars.
Missing downbeats remain unknown. Tests cover tempo drift, fractional round trips,
invalid/stale/empty proposals, field preservation and the real primary publisher's
protection against overwriting reviewed preparation. Generated fixtures only.

Bar position, source time at a bar and bar advancement use the actual supplied
downbeat intervals. Positions are zero-based from the first observed downbeat;
they do not establish where song bar one falls. A nine-bar span stays nine bars
even when beat counts and tempo vary. With fewer than two downbeats, bar timing
is unknown; there is no four-beat substitution or extrapolation into the intro
or tail. These Core operations do not certify meter or model confidence and do
not enable model approval, change saved preparation or activate DJ consumers.

Remaining before enabling approval: grid editor ownership/revision handling,
manual scalar-edit semantics, all relevant snapping/scheduling/audition readers,
confidence/meter calibration and annotated real-song accuracy/listening checks.
This API and generated-input parity do not establish musical accuracy.
