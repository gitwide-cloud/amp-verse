# Playback notification lifetime (RC37 follow-up)

RC37 candidate891c43a native run47808489193 passed15of16cases. External
Open-with playback stopped after an unreadable second request. Diagnostics
showed Player idle, play requested, no decoder/hardware error, and an active
shared master. The log records SystemUI sending Stop at11:27:58 while the
new session was becoming ready. That failed evidence is retained under
`V:/AMPVerse/Build/rc37-delivery/native-failure.{log,zip}`. Signing is held.

The same log shows delayed SystemUI background work from prior sessions and
the reused notification key `0|cloud.gitwide.ampverse|1001|null|...`. Android15's
[MediaDataProcessor dismissal](https://github.com/aosp-mirror/platform_frameworks_base/blob/android15-release/packages/SystemUI/src/com/android/systemui/media/controls/domain/pipeline/MediaDataProcessor.kt#L560)
looks up the session by key in queued background work and sends Stop. The
inference is that a retired notification's delayed dismissal can resolve the
replacement session when AMP reuses that key.

The candidate allocates a different notification ID per service lifetime,
while all Player/DJ sessions in that service still share one current room
notification. It does not reject platform Stop commands, retry stopped audio,
change source ownership or select another audio path. IDs have a process-time
seed and monotonic allocation; no music/catalog/settings writes are added.

A new native regression replaces the service, checks that the active
notification key changes, cancels the retired key and sends Stop through its
retired platform token. Current PCM must keep advancing. Sending Stop through
the current token must still stop playback. A second regression repeats the
actual Open-with/background/unreadable-request flow across three cold service
lifetimes, without adding settling sleeps or retrying failed playback. Existing notification assertions
and the traced provider use the active lifetime's ID.

All251current Java sources compiled with the extra cold-open test. Source2a462e3 passed18native checks (47813955982),80card UI checks (47813955981), and Android beta build (47813956029). Both incremental reviews found no actionable issues. The failing
RC37 source is not cleared by an unchanged retry. After this increment is
verified and merged, refresh RC37's source/packages and qualify that new
candidate before signing/publishing. Original music and household installs
stay untouched.
