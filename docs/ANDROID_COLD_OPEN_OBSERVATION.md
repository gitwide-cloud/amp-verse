# Android cold-open request observation

RC39 native run47982778535 passed17/18 tests. The remaining failure was
`ExternalAudioDeviceTest.repeatedColdOpenWithKeepsPlayingAfterInvalidRequests`:
“Playback service did not retire between cold-open cases.” The failed run and
original result remain evidence, rather than a passed native-suite claim.

Its instrumentation log shows the missing-file receiver being created after
the test had already checked the old playing item and scanned windows to close:
the second MainActivity was created at04:03:54.683 and resumed at04:03:54.796.
It stayed bound until instrumentation's final cleanup at04:04:03.977; after its
controller released, it stopped/destroyed at04:04:05.333/05.372 and the media
session retired. The500ms sleep did not observe completion of the new request.

The fixture now tags that request with a UUID and waits for its receiver's
visible rejection, using lifecycle/layout callbacks and a bounded latch. A
1500ms test-sender delay exercises the old ordering assumption. It then checks
that the original audio still plays and the saved library is unchanged before
cleanup. Every existing grant, playback, three-cycle and service-retirement
assertion remains. Callbacks are removed in `finally`, on the main thread.
No production service, playback or polling behavior changes.

The original artifact is SHA-256
`0beeee34de7a030609777ad7ddd406df4e3b01defd2580cd89b33b93aa08de0c`.
Private evidence: `Build/native-retirement-investigation/rc39`, from GitHub
artifact16133102621. Independent Spec/Standards reviews found no defects.
Both fixtures type-check locally against cached Android/test APIs (not an APK
test). Exact-source native emulator run48034477976 on source907ca32 passes all18
instrumentation tests, including the delayed missing-file request and three cold
cycles. Full/lite Gradle compile, unit tests and lint also pass in that run.
The original failure is retained; a release candidate still requires its own
source-bound qualification. PR120 is mergedc07617eb.
