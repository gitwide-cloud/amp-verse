# AMP Verse — current delivery order

Owner update, 2026-12-15. This supplements the improvement queue and fix backlog;
it controls the next delivery order. Item numbers match the supplemental fix list.

## First

Publish frozen RC53 after owner signing. Merge qualified PR233 separately; it is
after the frozen RC53 cut. RC53 contains fluid keys; later queued-section and
countdown merges are not silently included in its frozen assets.

## Do next — target RC54 / RC55

1. Playlist sync: 2.2 add/remove/reorder/rename and Smart rules offline;
   2.3 phone dislikes feed learning; 2.4 two-way Update download with change
   counts and safe cleanup; 2.5 one conflict review preserving both versions;
   2.6 optional home-Wi-Fi updates; 2.10 per-playlist Sync to server with
   resumable, identity-matched missing-song uploads; 2.10a Auto/manual sync in
   Settings and setup. Extend the existing draft/sync implementation.
2. Desktop Downloader/Lab: 11.4 focus the new Library song and show Added;
   11.5 one Play/Pause, Stop, playhead and seek for the current Lab edit;
   11.6 completed-download Preview and Send to Player. Covers both repositories.
3. Phone: 1.3 playback-source cards; 1.4 analysis waiting count and Update;
   3.2 two-line playlist names with full menu title; 8.4 top-level Web UI;
   8.5 Connected host status line; 8.6 server management only in Remote;
   8.8 plain words. Verify existing code before rebuilding reported gaps.
4. Devices: 9.1 setup name; 9.2 Settings rename propagated by stable ID;
   9.6 required server management password; 9.6b optional device-control password.
5. Review follow-through: confirm read/control separation, startup readiness,
   revision-safe learning saves/session clocks, event scheduling and shared
   stream checks. Finish attempt limits/deadlines, snapshot/recovery and playback
   reliability. Detailed audit findings remain private; lyrics source fix merged.

## Bigger features — after the preceding releases

Batch7: ampverse.local/mDNS, network web-page directory, shared app/web UI and
in-app page list. Batch10: Private/Unlisted/Public with remembered defaults,
requests, now-playing/Join and sharing settings. Batch11: one provider ZIP per
source (YouTube private; Bandcamp), Android Python ZIP import. Batch12: all-in-one
Server, Client Basic/Full, Add-ons, DJ engine with DJ add-on, grouped releases.
Desktop mockup screens remain item5.2.

## New requests — only after First and Do next have released

- Batch13: always-visible Library player and temporary editable queue; green
  playing, yellow next, orange queued, red played, plus words/icons.
- Batch14: measure and reduce server/client RAM on Windows/Linux; standby and
  load only what is needed.
- Batch15: bounded reusable stem cache, shared model/two-stem mode; direct AMP
  stream, receiver delay readout and synchronization.
- Batch16: Hype = wave/up/breather/higher; Balanced = mid/high; Chill = low/mid;
  Basic = plain Auto Mix; Mashup = vocals over another beat; Festival = drop to
  drop with hype shouts only. These are requests, not available modes yet.

## Delivery rules

One PR per item or small group, merge after checks. Use temporary profiles.
Before calling an item done, test on a real Android phone and Windows PC;
otherwise label source qualification separately. Release notes start with plain
**Not in this build yet**; planned work never appears as finished in documentation.
No music/tag/cue/playlist changes outside the tested feature. No new signing keys
or agent-entered passwords; owner signs. Private findings stay out of public work.
Each release report gives what shipped, at most five test steps and what remains.
