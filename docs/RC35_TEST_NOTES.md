# RC35 test update

Candidate source for testing, not a statement that publication or installation has finished.

## What to try

- Open the connected computer's web DJ or Android Remote Control, choose Requests,
  and search by title or artist. Results identify the host and song. Requesting a
  song queues it without starting Auto Mix or taking over the current audio.
- Try a manual DJ session as well as an Auto Mix playlist. Smart Playlist filters
  and exclusions remain in force; a rejected request explains why.
- Start phone live broadcasting. Startup waits for the encoder consumer before
  capturing current audio, preventing the reproduced startup queue overflow.
  A sustained overload still reports an error rather than silently dropping audio.
- Use Balanced playback length. It now lets a substantial passage play before an
  automatic transition, while saved manual exit points remain authoritative.
- Prepared native playback uses main-section loudness where available and does not
  run a second live loudness follower on normalized DJ output. Saved trims remain.

## Known limits

Task 24 is not complete. Android normalization/limiter parity, a shared target
setting, limiting telemetry and representative real-song acceptance remain open.
The newer unprepared-native-source probe on the separate Task 24 branch is not
included in this test update. R&B metadata conflicts also remain unresolved.

No physical phone or receiver was connected during this candidate's local checks.
Automated native-codec and emulator tests do not establish speaker or musical quality.
