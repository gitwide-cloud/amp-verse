# Waveforms follow reviewed event timing

Task6 display-consumer follow-up. Active reviewed timelines paint their actual
beat/downbeat coordinates in the shared desktop waveform, with stronger supplied
downbeats. Both old scalar drawing paths are suppressed whenever an active record
exists, including invalid/future/stale records. These display “grid unavailable”
with a reason on hover. Unobserved intros/tails stay empty; missing downbeats never
become estimated four-beat bars. Legacy scalar visualization is unchanged.

The Lane owns its cache. Admission reads only the known version1 fields; unknown
payloads are not traversed or copied. Arrays are capped at30000 values each before
copying. Unchanged paints compare bounded numeric keys (linear in event count,
at most120000 numeric checks), with no allocation, full grid parse or file IO.
Snapshots invalidate on interpreted record/source changes. No audio callback,
metadata write, library scan, worker or model-approval action is added.

Eight new cache/render regressions cover exact drift coordinates at300/800px,
zero downbeats, unknown intro/tail windows, invalid/repaired records, stale audio,
full event capacity, excess arrays and a100000-element uninterpreted payload.
An initial local cargo check found a test-only struct update on Lane (which has
Drop); the fixture now sets fields after Default. Failed log is retained.
Final execution and platform CI are pending. Both final source reviews clear;
source review is not execution or pixel/physical/listening acceptance.
