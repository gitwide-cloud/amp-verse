# Task6: compressed audio decoder proof

Developer-only increment after the PCM16 proof. Generate a stereo MP3 from
our synthetic WAV, decode independently through explicitTorchAudioFFmpeg and
provisioned /usr/bin/ffmpeg, and compare source sample/channel counts, decoded
interleavedf32, explicitf64means and finalf32mono before frontend/model/events.
No channel conversion, rate conversion, normalization or decoder fallback.
Rust probes stream metadata and requires exactly one22050Hz mono/stereo stream.
Hash-verified fixtures and exact mandatory case identities remain required.

Native subprocesses use argument arrays, no shell, restricted file/pipe
protocols, bounded output and event-based deadlines with kill/reap on timeout.
Tests cover deadline termination and output overflow. wait-timeout0.2.1 is an
isolated MIT/Apache developer dependency; no base-player dependency is added.
Record both actualCLI and linkedTorchAudioFFmpeg versions/builds: TORIO6 alone
does not select the CLI binary. No MP3 decoder implementation is copied.

This proves one generated source-rate22050 stereoMP3 only once qualified.
Resampling, other source rates/codecs, whole-MP3 chunk joining, optionalworker/
modelpack and annotated musical accuracy remain open. No owner audio,
preparation, cue, playlist, household install or release asset changes.

Qualification pending: local tests/lint, fresh review and independent oracle.

Receipt restriction: resolve loadedTorchAudio libraries from /proc/self/maps and
CLI dependencies fromldd; require identical observed libavcodec/libavformat/
libavutil paths, record all relevant native library hashes/package identities,
and limit qualification to those same default decoder builds. This does not
claim codec parity across other distributions or decoder selections.

## Qualified generated-MP3 increment

Source d9724aa passed independent oracle47914621334. Exact source metadata,
decoded interleavedf32, f64means and f32mono matched. The generated MP3 case
had17beats/16downbeats and0ms event differences; maximum melerror0.0000707734,
maximum logiterror0.0000209808. These are synthetic parity counts, not musical
truth. Local33tests/strictClippy/Python syntax passed; fresh reviews resolved
native library identity and shared encoded-variable naming findings. Reports,
actual library paths/hashes/package versions and provenance are checked in.
No code/model inputs changed after the qualifying source, only evidence/docs.
Broader app inputs remain byte-identical to240b204, whose Windows/Linux build
run47907895087 completed successfully. Duplicate app runs were canceled, not
represented as passes. No runtime/model pack or source-rate conversion shipped.
