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
budget still determine the requested handoff horizon. The next source increment removes catalog prediction from the server handoff.
It waits for decoder completion as an async event while emitting bounded outgoing
PCM blocks, always finishing the in-flight write before handling that event.
The actual decoded index, preparation, rate and available overlap determine the
boundary. Content admission still rechecks at the final two seconds. If a decoded
boundary is already too late, the reason is logged; the station never seeks the
sounding deck backward. This remains one-launch alignment, not continuous drift
correction or a guarantee that a shortened blend lands a target section exactly
at its end. UI approval stays disabled. This continuation is source work pending
its own tests/review/platform qualification, not a change to RC43.

Eight focused Core tests passed locally: drifting events versus nominal BPM,
mixed partners, actual rate matching, unknown intervals, invalid identity/version,
three/five-beat bar intervals, anchored phrases and legacy boundary choices.
The initial test filter matched zero tests and is not counted as a pass. The first
proper run had7passes/1fixture failure because its desired time lay beyond the
last supplied downbeat. The fixture now supplies its real next downbeat; no
extrapolation rule or tolerance changed. Existing failed logs are retained under
`V:/AMPVerse/Build/variable-runtime-timing-r1/`.

Review found a server prediction/decoder mismatch: an outgoing reviewed timeline
with no reliable scalar BPM could trigger predicted pre-roll that decode would
not apply. Both now use the same session-only `prepare_start` policy. A regression
uses absent scalar outgoing timing and a fractional-beat fade, and also checks
that eligible scalar pre-roll remains unchanged. Both review axes are clear on
the correction. At source4d57dcf, all eight server entry tests and refreshed
all-target Core/server strict Clippy passed locally. Android48207134378 and
Windows/Linux engine48207134485 passed. PR140 merged64ea14d; broader full
packaging48207134430 was still running at that merge.

Runtime render qualification remains pending. Passing these arithmetic tests does not establish full AutoMix,
physical listening, model accuracy or safe UI activation. Keep the approval UI
disabled until every required timing consumer and manual-edit precedence is wired.
RC43 and its published assets remain unchanged.


## Prepared handoff continuation

`prefetch_during_audio` awaits the decoder and a pinned bounded emission future
with `tokio::select!`. It does not poll discovery or task status. Completing
preparation never cancels `write_all`: partial stereo samples must finish before
control returns to planning. The returned emitted-frame count updates the source
clock once. Decode failure reports that count so the outgoing remainder can
finish. The decoder task retains its abort-on-drop owner.

The first three isolated tests passed: completion during seven-byte pipe writes
against an uninterrupted PCM reference, failure accounting, and a zero remaining
handoff horizon. Review requested a positive horizon with decoder completion
explicitly withheld until its last byte, plus actual replacement/rate/short-overlap
and late-boundary planning regressions. Those two additions are compiling; the
expanded five-test run is not yet claimed passed. These tests use temporary
generated PCM, a Tokio duplex pipe and memory output, with no codec child, audio
device, network server, library save or household files. The prefetch result keeps
the actual prepared candidate identity/rate/entry.
