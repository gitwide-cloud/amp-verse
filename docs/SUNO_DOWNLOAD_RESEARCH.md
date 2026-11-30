# Suno download research for AMP Verse

Checked 2026-11-30. Official public documentation only. Recommendations below are integration judgments, not confirmation of a Suno API contract.

## What public availability permits

Public/share links support listening and sharing on Suno; the download FAQ expressly separates unlimited on-platform playback/sharing from exporting files. A public song URL alone is not evidence that the listener can export that song. [Download FAQ](https://help.suno.com/en/articles/13614785)

Suno's mobile app supports offline listening to users' own playlists and public playlists. Those saves remain inside Suno, rather than becoming individual audio files available to another player. AMP Verse should therefore link users to Suno for that capability. [Offline playlists, updated November 12, 2026](https://help.suno.com/en/articles/14467265)

## Authorized exports

The documented file export workflow starts in the user's Library or Workspace: song menu → Download → available format. Multiple selected songs can be exported together as a ZIP. This describes an official user-facing route, not a permission to automate private endpoints or export every public song. [Download instructions, updated September 9, 2026](https://help.suno.com/en/articles/2409921)

MP3 is listed for all plans; WAV is listed for Pro/Premier on the website. Availability still depends on the song, device, feature and plan. Format availability does not itself establish download entitlement. [File types, updated September 9, 2026](https://help.suno.com/en/articles/13926081)

The terms effective September 3, 2026 require copies to come through Suno-provided download channels and prohibit stream ripping/recording. They prohibit defeating content protections and scraping. Paid commercial use depends on a permitted download and applicable rights; remixes retain personal/noncommercial restrictions. Broad language about copying Output published in third-party applications such as Discord also appears, but does not establish a general export right for Suno public-song pages. Treat that apparent tension conservatively and seek written clarification for a broader integration. [Suno terms](https://about.suno.com/terms)

## Documentation conflicts and limits

- The download article appeared in this researcher's search/open snapshot as a November 13 revision saying free accounts receive zero credits with purchases available. A separate current-page check by the coordinating agent saw a November 25 revision describing seven grandfathered free downloads and occasional trials for newer free accounts. Pro receives 20 monthly and Premier 60; Studio workflows are excluded from limits. This illustrates stale search/page snapshots: use the current signed-in account as the source for entitlement. [How downloads work](https://help.suno.com/en/articles/13876865)
- The FAQ edited November 25 still says free accounts have up to seven lifetime trial downloads for personal use, while repeating 20/60 paid limits. It also calls September 2026 changes upcoming despite its November edit date. Do not hardcode free entitlements from either article; the signed-in account and actual official Download control must determine availability. [FAQ](https://help.suno.com/en/articles/13614785)
- Older rights articles may describe rights by generation-time subscription alone. The current terms and newer download FAQ add approved-download requirements. Avoid promising commercial rights solely from public visibility or subscription status. [Rights documentation index](https://help.suno.com/en/categories/550145-rights-ownership)
- No official public third-party download API or general public-song export authorization was located in the reviewed sources. This is a search limitation, not proof that partnership APIs cannot exist.

## Practical AMP Verse options

1. **Open in Suno:** retain a source URL and offer a browser/app handoff for playback and official download actions. A locked or unavailable download should remain unavailable.
2. **Import an authorized local file:** let the user choose MP3/WAV exported through Suno's official control, then use the existing local-library workflow. Keep source URL and optional rights/provenance notes; preserve embedded provenance metadata.
3. **Creator-provided file:** accept a file supplied by its creator with permission covering the intended use and confirmation it came through an authorized export route. Creator permission alone does not turn an unofficial stream extraction into a Suno-approved download.
4. **Request a supported integration:** obtain written Suno approval and documented API/partner terms before implementing automated account exports, public-song downloads, or in-app streaming beyond a normal external-link handoff.

Do not infer authorization from a CDN URL, playable stream, cached mobile asset, or HTTP success. Do not implement decryption, key extraction, access-control workarounds, or rights-endpoint bypasses.

## Current AMP Verse state

The existing direct-file importer shipped in RC28/RC29. It accepts explicit downloadable audio and rejects records marked protected, encrypted, or download-disabled. This research does not add decryption support, change the app, or establish that any third-party downloader is authorized or reliable.
