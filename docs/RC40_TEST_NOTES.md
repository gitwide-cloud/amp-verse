# RC40 test candidate

Not published yet. RC39 and Downloader0.1.4 remain immutable. Candidate versions:
1.1.0-rc.40, Android84. Root owns publication; ready main changes enter this cut.

Desktop adds explicit optional structure-model installation and rollback, a
bounded cancellable beat-analysis job and protected suggestions for a selected
MP3. No model is bundled in the base player or downloaded automatically. Existing
music, cues and reviewed preparation stay active; analysis does not run on its
own. Failed or cancelled jobs release their own claim so Retry works immediately.

Variable-grid comparison is merged in PR119 (c7b323cc). Its cyan beat/downbeat estimates are a
visual comparison with the current gold grid, not automatic approval or playback.
Three app state/egui paint tests and strict app lint pass; exact-source platform
build/packaging checks are still running. Test widths are320/1280/1920px.
The private Windows model pack is qualified on generated inputs, not published
or installed on a household device yet. Its publication and exact receipt must
be recorded separately before announcing it as available.

Library identity/rescan/owner-routing groundwork is included from main. Owner
permanent IDs remain unactivated. Physical multi-source/group reconciliation
and rollback stay with the Library workstream; Task32 is incomplete and Task0
still waits. Do not delete ownership markers or remove sources to enable it.

Normal Windows portable/core updates preserve installed external audio tools and
settings. Codec-bearing fresh installers remain omitted while historical decoder
source provenance is unresolved. New portable installs need compatible external
audio tools. Downloader0.1.4 is already published through its stable catalog.

Open acceptance: manual variable-grid approval and playback consumers, calibrated
meter/confidence, the owner's hand-annotated song accuracy, physical listening,
ten-transition loudness check, LAN device acceptance and the 24-hour soak. These
are not claimed complete by a build or generated test. The previous RC39 native
cold-open service-retirement failure was traced to a test observation race:
PR120 now passes18/18 native instrumentation tests on source907ca32. Final RC40
native acceptance still needs its own exact-source run; no old waiver is copied.

All final platform, UI, native lifecycle and packaging results must be recorded
against the actual candidate source before publication. No household installation,
owner music edit or unsolicited analysis is part of release qualification.
