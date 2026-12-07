# Android TV parity checkpoint - 2026-12-06

Branch: fix/tv-library-parity. Base fe4d81b (Downloader host draft, RC35 unchanged).

## Changed
- Playlists uses the same PhoneLibraryPanel as the phone: saved server identity, sync settings, server/local cards, offline download and Player/DJ destinations.
- Explicit Send to DJ calls the shared DjEngine.startPlaylist. Browsing alone never switches playback.
- Previously saved station albums remain available through a separate visible action.
- Direct Add-ons & Updates navigation uses the existing ModuleManager. Settings links there instead of maintaining its own download/update controls.
- TV Player exposes Chill / Steady / Hype using existing shared engine style control. Choosing a style alone does not start playback.
- D-pad focus treatment includes playlist image buttons; existing navigation/background-owner test expanded and shared-library/no-takeover test added.

## Verification
Full-source javac check passed including the style control. TV instrumentation source also type-checks against cached Android/test dependencies. Gradle Full debug source and Android-test compilation passed (31m55s); shared native build skipped for this Java-only compile check. No claim of a packaged/release APK or executed instrumentation tests yet.
No Android/TV device connected at 12:36 UTC. TV receiver implementation is still pending: this change adds library/control parity, not a live-audio receiver. Do not claim full TV parity or transplant the phone touch deck to TV.

## Next
Complete Java/test compilation, run D-pad tests on Android TV emulator or SHIELD, verify streamed playlist to Player and DJ and offline completion. Then qualify a signed update through the normal app/GitHub route. Do not USB sideload or change signing identity.

Server audit: OFFICECOMP /api/status is reachable, RC22, 18,143 tracks, idle, no error. No server update/config/playback mutation. Server source and cross-device acceptance need separate work before promising deployment.

CI now explicitly includes TvDeviceTest in the emulator class list. Earlier green Android card runs did not execute this class. Emulator navigation does not replace physical SHIELD/audio checks.

First explicit TV CI run7987929: 60/61 pass. Shared Library/no-takeover passed; navigation failed while requesting focus (TvDeviceTest:42). TV Button/ImageButton focus was enabled only outside touch mode. Enable focus-in-touch-mode for the TV controls and retain assertions, now with destination names. New run required; no claim of pass yet.

## Verified focus correction

Source1ab77f9: Android emulator job146097561717 passed: OK(61 tests), including TvDeviceTest. The first failure remains recorded above; its focus assertion was retained. This proves emulator navigation/shared-Library behavior, not SHIELD speakers or a physical update. PR56 metadata is current.
