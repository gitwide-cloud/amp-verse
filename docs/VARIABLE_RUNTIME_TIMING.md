# Reviewed variable timing: first runtime consumer

Task6 increment, source only. The server station handoff now asks Core for an
actual source-time boundary instead of treating every track as a periodic grid.
This does not enable model-grid approval in the UI, create reviewed records,
reanalyze a library or change saved preparation. Desktop/Android timing consumers
and continuous tempo-drift synchronization remain unfinished.

`mix_schedule::aligned_before` parses explicitly reviewed timelines on the
control path, outside the render callback. It chooses the last observed boundary
matching the incoming entry phase at or before the desired outgoing source time.
Beat positions use actual adjacent events. Bar positions use supplied downbeats,
including unequal bar lengths; counted phrases require explicit phrase anchors.
Neither an unobserved intro/tail nor a missing bar/phrase anchor is extrapolated.

Mixed variable/scalar pairs require a reliable scalar partner. Local beat
intervals at the selected boundary/entry must agree at the actual playback rates;
requested bar/phrase landings must also align beat phase within10ms. Unsupported
half-time interpretations are not invented for variable grids. This aligns one
launch, not the beats throughout a drifting overlap. Existing server rate/entry
selection is unchanged: a variable pair whose local intervals do not match those
chosen rates is explicitly unquantized. Coupled local-tempo/entry planning is still
needed before enabling model-grid approval.

Invalid reviewed identity/version, unobserved intervals, missing anchors or local
tempo/phase incompatibility return a reason. The server reports it to its log and
retains the existing unquantized handoff; it does not reinterpret the reviewed
grid as constant BPM or stop audio. Legacy pairs keep their existing policy and
one-millisecond boundary tolerance. Manual cue-out and the existing listening
budget still determine the requested handoff horizon.

Eight focused Core tests passed locally: drifting events versus nominal BPM,
mixed partners, actual rate matching, unknown intervals, invalid identity/version,
three/five-beat bar intervals, anchored phrases and legacy boundary choices.
The initial test filter matched zero tests and is not counted as a pass. The first
proper run had7passes/1fixture failure because its desired time lay beyond the
last supplied downbeat. The fixture now supplies its real next downbeat; no
extrapolation rule or tolerance changed. Existing failed logs are retained under
`V:/AMPVerse/Build/variable-runtime-timing-r1/`.

Strict Core/server Clippy (all targets, warnings denied) passed locally. Platform
checks, reviews and runtime render qualification are pending. Passing these arithmetic tests does not establish full AutoMix,
physical listening, model accuracy or safe UI activation. Keep the approval UI
disabled until every required timing consumer and manual-edit precedence is wired.
RC43 and its published assets remain unchanged.
