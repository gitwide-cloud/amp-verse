# Optional section hints

This follow-up adds Build, Drop and Pre-chorus hints to explicit section
suggestions. It does not change Auto Mix timing or automatically analyze songs.
The original model label, times, energy, IDs and observed bar counts stay intact.
For example, a model Chorus can also have a separate heuristic Drop hint.

Hints are optional metadata on version-3 energy sections. The existing model
label enum is unchanged, so older readers can ignore the additional annotation
field and retain the functional profile. Missing annotations remain missing.

The provisional DSP rules use current, normalized activity features from the
same preparation. Builds require 4–16 observed bars and rising energy, onset
activity and high percussion before a strong section. Drops require a sustained
energy jump after a break/build, low-band weight and percussion activity.
Pre-chorus hints require 2–8 observed bars between an existing verse and chorus,
with a measured change from the verse. No chorus or bar count is invented.

Evidence strength is a heuristic score, not a calibrated probability. The
proposal view shows it separately from model confidence, with the measured reason
on hover. Missing features produce no hint; malformed or incompatible features
are reported rather than used. Run ordinary analysis first when features need
refreshing. No additional neural model, decoder or audio pass is introduced.

Manual sections and existing hints are preserved by classification. Editing the
profile in preparation invalidates its generated hints because neighboring
sections can affect them. Applying the new profile still requires the existing
explicit review and save workflow. Cues, reviewed grids, tags, audio and playlist
membership are unchanged by generating or viewing hints.

The thresholds are starting rules, with synthetic regression coverage; real-song
label accuracy and customizable section colors remain separate acceptance work.
